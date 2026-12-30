//! A desk-local comparison. The selection survives a trip into an
//! instrument, but fetching and observing stop when the desk changes page.

mod plot;
mod series;

use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc};

use gpui_kit::{
    Bounds, ClickEvent, Context, Div, Entity, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, KeyUpEvent, ParentElement, Pixels, Render,
    StatefulInteractiveElement as _, Styled, Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    self as ui,
    closes::Problem,
    optics::{self, Tween},
    prism::{self, Prism},
    theme::Palette,
    watch::Watch,
    workspace::sidebar::DraggedRow,
};
use crate::{
    app::{App, Topic},
    format, portfolio,
    window::{self, Route},
};
use candlewick_prism::relief::{Light, Line, Relief, Sample};
use series::{Clock, Period, Series};

pub const LIMIT: usize = 4;

pub struct Selection {
    ids: Vec<String>,
    /// Symbols placed here from search. They are never subscribed to as
    /// part of the user's watchlist or written to preferences.
    guests: Vec<crate::model::Instrument>,
    period: Option<Period>,
    basis: Option<i64>,
    separated: bool,
    common: bool,
    #[cfg(feature = "test-support")]
    replay: Option<Replay>,
}

/// An exclusive in-memory source. A missing fixture cannot start I/O.
#[cfg(feature = "test-support")]
pub(super) struct Replay {
    pub at: i64,
    pub series: HashMap<String, Vec<crate::market::Candle>>,
}

impl Selection {
    pub fn new(app: &App) -> Self {
        let model = app.shared().model();
        let ids = model.settings.watchlist.iter().take(3).map(|row| row.id()).collect();
        Self::from_rows(ids, vec![])
    }

    pub fn comparison(items: Vec<crate::model::Instrument>) -> Self {
        let mut ids = Vec::new();
        let mut guests = Vec::new();
        for item in items {
            if ids.len() < LIMIT && !ids.contains(&item.id()) {
                ids.push(item.id());
                guests.push(item);
            }
        }
        Self::from_rows(ids, guests)
    }

    fn from_rows(ids: Vec<String>, guests: Vec<crate::model::Instrument>) -> Self {
        Self {
            ids,
            guests,
            period: None,
            basis: None,
            separated: true,
            common: false,
            #[cfg(feature = "test-support")]
            replay: None,
        }
    }

    #[cfg(feature = "test-support")]
    pub(super) fn replay(items: Vec<crate::model::Instrument>, data: Replay) -> Self {
        Self { replay: Some(data), ..Self::comparison(items) }
    }

    fn watch(&self, app: &App) -> Watch {
        let mut watch = Watch::read(app);
        if !self.guests.is_empty() {
            let model = app.shared().model();
            for item in &self.guests {
                if !watch.rows.iter().any(|r| r.id == item.id()) {
                    watch.rows.push(ui::watch::Row::read(&model, item, watch.now));
                }
            }
        }
        watch
    }

    fn initial_period(&self, watch: &Watch) -> Period {
        let selected = watch.rows.iter().filter(|row| self.slot(&row.id).is_some());
        let history = if selected.clone().all(|r| Period::Day.covers(r.class)) {
            Period::Day
        } else {
            Period::Month
        };
        // A watchlist item selected in search still has its local tape.
        // Start there only when every line has a common, finished span.
        if self.ids.is_empty()
            || selected.clone().count() != self.ids.len()
            || !selected.clone().all(|r| Period::Local.covers(r.class) && r.samples.len() > 12)
        {
            return history;
        }
        let lines: Vec<_> = selected.map(|r| Series::local(&r.samples, watch.now)).collect();
        if lines.iter().all(Series::usable)
            && Clock::common(lines.iter(), Period::Local).interval().is_some()
        {
            Period::Local
        } else {
            history
        }
    }

    pub fn slot(&self, id: &str) -> Option<usize> {
        self.ids.iter().position(|entry| entry == id)
    }
    pub fn full(&self) -> bool {
        self.ids.len() >= LIMIT
    }

    pub fn reconcile(&mut self, watch: &Watch, cx: &mut Context<Self>) {
        let n = self.ids.len();
        self.ids.retain(|id| {
            watch.rows.iter().any(|row| &row.id == id)
                || self.guests.iter().any(|item| item.id() == *id)
        });
        if self.ids.is_empty() && !watch.rows.is_empty() {
            self.ids.push(watch.rows[0].id.clone());
            cx.notify();
        } else if n != self.ids.len() {
            cx.notify();
        }
    }

    pub fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(index) = self.slot(id) {
            self.ids.remove(index);
            self.guests.retain(|item| item.id() != id);
        } else if !self.full() {
            self.ids.push(id.into());
        }
        cx.notify();
    }
}

pub fn color(slot: usize, p: Palette) -> Hsla {
    [p.glow, p.violet, p.brass, p.mint][slot % LIMIT]
}

struct History {
    period: Period,
    lines: HashMap<String, Result<Series, Problem>>,
    tasks: HashMap<String, Task<()>>,
    wake: Option<Task<()>>,
    fetched_at: Option<u64>,
}

const QUARTER: u64 = 900_000;
fn quarter() -> u64 {
    (portfolio::now_ms() as u64).saturating_sub(3_000) / QUARTER
}

impl History {
    fn disconnected(&self) -> bool {
        self.tasks.is_empty()
            && !self.lines.is_empty()
            && self.lines.values().all(|line| matches!(line, Err(Problem::Disabled(_))))
    }
    fn new(period: Period) -> Self {
        Self { period, lines: HashMap::new(), tasks: HashMap::new(), wake: None, fetched_at: None }
    }
}

struct Layer {
    id: String,
    series: Series,
    status: Option<String>,
}

struct Study {
    layers: Vec<Layer>,
    clock: Clock,
    basis: Option<i64>,
    extent: f64,
    glass: Arc<Relief>,
    aligned: Option<Arc<Relief>>,
    daily: bool,
    dark: bool,
    widest: Option<series::Gap>,
}

impl Study {
    fn new(layers: Vec<Layer>, period: Period, basis: Option<i64>, p: Palette) -> Self {
        let clock = Clock::common(layers.iter().map(|layer| &layer.series), period);
        let basis = basis.filter(|&at| clock.0.binary_search(&at).is_ok());
        let mut study = Self {
            clock,
            layers,
            basis,
            extent: 1.,
            glass: Arc::new(Relief { lines: vec![] }),
            aligned: None,
            daily: period.daily(),
            dark: p.dark,
            widest: None,
        };
        study.project(p);
        study
    }

    fn anchor(&self) -> Option<i64> {
        self.basis.or_else(|| self.clock.interval().map(|(a, _)| a))
    }

    fn project(&mut self, p: Palette) {
        self.dark = p.dark;
        let Some((first, last)) = self.clock.interval() else { return };
        let anchor = self.basis.unwrap_or(first);
        let mut extreme = 0_f64;
        let mut lines = Vec::new();
        for (index, layer) in self.layers.iter().enumerate() {
            let series = &layer.series;
            if !series.usable() {
                continue;
            }
            let Some(base) = series.at(anchor) else { continue };
            let mut points = Vec::new();
            for pt in series.within(first, last) {
                let Some(change) = format::change_pct(pt.price, base).filter(|n| n.is_finite())
                else {
                    continue;
                };
                extreme = extreme.max(change.abs());
                points.push(Sample {
                    x: ((pt.time - first) as f64 / (last - first) as f64) as f32,
                    y: change as f32,
                    gap: pt.gap,
                });
            }
            lines.push(Line { color: prism::rgb(color(index, p)), points, light: vec![] });
        }
        self.extent = prism::scale_for(extreme);
        let curves = self
            .layers
            .iter()
            .filter(|line| line.series.usable())
            .map(|layer| &layer.series)
            .collect::<Vec<_>>();
        self.widest = self.clock.widest(&curves, anchor);
        for point in lines.iter_mut().flat_map(|line| line.points.iter_mut()) {
            point.y /= self.extent as f32;
        }
        self.aligned = if self.daily {
            // Use exactly the same normalized vertices on both sides of the
            // transition. Only the horizontal coordinate and gaps change.
            let aligned = lines
                .iter()
                .map(|line| {
                    let points = (0..self.clock.0.len())
                        .map(|index| {
                            let t = self.clock.x(index, 0.);
                            let pos = line.points.binary_search_by(|p| p.x.total_cmp(&t)).ok()?;
                            Some(Sample {
                                x: self.clock.x(index, 1.),
                                y: line.points[pos].y,
                                gap: false,
                            })
                        })
                        .collect::<Option<_>>()?;
                    Some(Line { color: line.color, points, light: vec![] })
                })
                .collect::<Option<_>>();
            aligned.map(|lines| Arc::new(Relief { lines }))
        } else {
            None
        };
        self.glass = Arc::new(Relief { lines });
    }

    /// Once dates start to close up only actual common observations move.
    /// Prices and the percent axis remain fixed throughout the transition.
    fn planes(&self, phase: f32) -> Arc<Relief> {
        let Some(aligned) = &self.aligned else { return self.glass.clone() };
        if phase <= 0. {
            return self.glass.clone();
        }
        if phase >= 1. {
            return aligned.clone();
        }
        let mix = Clock::alignment(phase);
        if mix == 0. {
            // Withdraw records that are not common first, while the axis
            // and all shared points are stationary.
            let mut moving = self.glass.as_ref().clone();
            for line in &mut moving.lines {
                let mut previous = 1_f32;
                let mut index = 0;
                for sample in &line.points {
                    let point = if index < self.clock.0.len() && sample.x == self.clock.x(index, 0.)
                    {
                        index += 1;
                        1.
                    } else {
                        (1. - phase / Clock::FADE).max(0.)
                    };
                    line.light.push(Light { point, edge: previous.min(point) });
                    previous = point;
                }
            }
            return Arc::new(moving);
        }
        let mut moving = aligned.as_ref().clone();
        for line in &mut moving.lines {
            for (index, point) in line.points.iter_mut().enumerate() {
                point.x = self.clock.x(index, mix);
                let gap = index > 0 && self.clock.0[index] - self.clock.0[index - 1] > 86_400;
                let edge = if gap { ((phase - 0.60) / 0.40).clamp(0., 1.) } else { 1. };
                line.light.push(Light { point: 1., edge });
            }
        }
        Arc::new(moving)
    }
}

pub struct MarketView {
    app: App,
    selection: Entity<Selection>,
    watch: Watch,
    history: History,
    study: Study,
    width: f32,
    hover: Option<i64>,
    highlight: bool,
    layout: Rc<Cell<Bounds<Pixels>>>,
    projection: Prism,
    shift: Tween,
    dates: Tween,
    held: bool,
    drag_lane: f32,
    focus: gpui_kit::FocusHandle,
    _activation: Subscription,
    visible: bool,
    _visibility: Subscription,
    _quotes: Subscription,
    _selection: Subscription,
    _observers: Vec<Task<()>>,
}

impl MarketView {
    pub fn new(
        app: App,
        selection: Entity<Selection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let activation = cx.observe_window_activation(window, |this: &mut Self, window, cx| {
            if !window.is_window_active() && this.held {
                this.held = false;
                this.spread(this.selection.read(cx).separated, cx);
            }
        });
        let selected = selection.read(cx);
        let watch = selected.watch(&app);
        let open = selected.separated;
        let common = selected.common;
        let period = selected.period.unwrap_or_else(|| selected.initial_period(&watch));
        let quotes = ui::while_visible(&app, Topic::Quotes, window, cx, |this, cx| {
            if this.visible && this.history.period == Period::Local && this.history.wake.is_none() {
                this.schedule(cx);
            }
        });
        let visibility = cx.observe_window_visibility(window, |this: &mut Self, state, _, cx| {
            this.visible = state.is_visible();
            if this.visible {
                this.fetch(this.history.fetched_at != Some(quarter()), cx);
            } else {
                this.history.wake = None;
            }
        });
        let observers = vec![
            ui::closes::on_source(&app, cx, |this: &mut Self, source, cx| {
                let ids = &this.selection.read(cx).ids;
                let mut dirty = false;
                for row in &this.watch.rows {
                    if row.instrument.provider == source && ids.contains(&row.id) {
                        this.history.tasks.remove(&row.id);
                        this.history.lines.remove(&row.id);
                        dirty = true;
                    }
                }
                if dirty {
                    this.watch = this.selection.read(cx).watch(&this.app);
                    this.fetch(false, cx);
                }
            }),
            ui::observe(&app, Topic::Settings, cx, |this: &mut Self, cx| {
                this.watch = this.selection.read(cx).watch(&this.app);
                this.sync(cx);
            }),
            ui::observe(&app, Topic::Locale, cx, |this: &mut Self, cx| {
                this.watch = this.selection.read(cx).watch(&this.app);
                this.rebuild(cx);
            }),
        ];
        let subscription = cx.observe(&selection, |this: &mut Self, _, cx| this.sync(cx));
        let p = Palette::current(&app, cx);
        let mut view = Self {
            app,
            selection,
            watch,
            history: History::new(period),
            study: Study::new(vec![], period, None, p),
            width: 960.,
            hover: None,
            highlight: false,
            layout: Default::default(),
            projection: Default::default(),
            shift: Tween::new(0., f32::from(open), 415., cx),
            dates: Tween::fixed(f32::from(common), cx),
            held: false,
            drag_lane: 0.5,
            focus,
            _activation: activation,
            visible: window.is_visible(),
            _visibility: visibility,
            _quotes: quotes,
            _selection: subscription,
            _observers: observers,
        };
        view.sync(cx);
        view
    }

    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            cx.notify();
        }
    }

    fn available(&self, period: Period, cx: &gpui_kit::App) -> bool {
        let chosen = self.selection.read(cx);
        if period == Period::Local && !chosen.guests.is_empty() {
            let m = self.app.shared().model();
            if chosen.guests.iter().any(|item| m.settings.instrument(&item.id()).is_none()) {
                return false;
            }
        }
        self.watch
            .rows
            .iter()
            .filter(|row| chosen.slot(&row.id).is_some())
            .all(|row| period.covers(row.class))
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let desired = self.selection.read(cx).period.unwrap_or(self.history.period);
        let desired = if self.available(desired, cx) { desired } else { Period::Month };
        if desired != self.history.period {
            self.history = History::new(desired);
            self.selection.update(cx, |selection, _| selection.basis = None);
        }
        self.selection.update(cx, |selection, _| selection.period = Some(desired));
        self.hover = None;
        self.highlight = false;
        self.fetch(false, cx);
    }

    /// At most one wake for a burst of tickers. A quiet source does not
    /// keep a local comparison running. Remote histories have their own
    /// refresh clock even if none of the symbols is in the watchlist.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        use crate::tape::{HOUR, STEP};
        let local = self.history.period == Period::Local;
        let now = portfolio::now_ms() as u64;
        let wait =
            if local { STEP - now % STEP } else { QUARTER - now.saturating_sub(3_000) % QUARTER };
        let timer = cx.background_executor().timer(std::time::Duration::from_millis(wait));
        self.history.wake = Some(cx.spawn(async move |view, cx| {
            timer.await;
            let _ = view.update(cx, |this, cx| {
                this.history.wake = None;
                if !local {
                    this.fetch(true, cx);
                    return;
                }
                let now = portfolio::now_ms() as u64;
                let model = this.app.shared().model();
                let mut dirty = false;
                let mut pending = false;
                for row in &mut this.watch.rows {
                    if this.selection.read(cx).slot(&row.id).is_none() {
                        continue;
                    }
                    let samples = model.tape.samples(&row.id, now.saturating_sub(HOUR));
                    let open = |t: u64, clock: u64| t / STEP >= clock / STEP;
                    dirty |= !row.samples.same(&samples)
                        || row.samples.last().is_some_and(|s| open(s.at, this.watch.now));
                    pending |= samples.last().is_some_and(|s| open(s.at, now));
                    row.samples = samples;
                }
                drop(model);
                this.watch.now = now;
                if dirty {
                    this.rebuild(cx);
                }
                if pending {
                    this.schedule(cx);
                }
            });
        }));
    }

    fn fetch(&mut self, reload: bool, cx: &mut Context<Self>) {
        let period = self.history.period;
        let selected = self.selection.read(cx).ids.clone();
        if period == Period::Local {
            self.watch = self.selection.read(cx).watch(&self.app);
        }
        self.history.tasks.retain(|id, _| selected.contains(id));
        self.history.lines.retain(|id, _| selected.contains(id));
        if !self.visible {
            return;
        }
        let now = portfolio::now_ms() as i64 / 1000;
        if period != Period::Local {
            self.history.fetched_at = Some(quarter());
            for id in selected {
                let Some(row) = self.watch.rows.iter().find(|row| row.id == id) else { continue };
                #[cfg(feature = "test-support")]
                if let Some(replay) = &self.selection.read(cx).replay {
                    let data = replay
                        .series
                        .get(&id)
                        .map(|bars| Series::historical(&row.instrument, period, bars, replay.at))
                        .ok_or(Problem::Unavailable);
                    self.history.lines.insert(id, data);
                    continue;
                }
                let provider = row.instrument.provider;
                let access = self.app.shared().control.borrow().access(provider);
                if !access.enabled {
                    self.history.tasks.remove(&id);
                    self.history.lines.insert(id, Err(Problem::Disabled(provider)));
                    continue;
                }
                if self.history.tasks.contains_key(&id)
                    || (!reload && self.history.lines.get(&id).is_some_and(Result::is_ok))
                {
                    continue;
                }
                let item = row.instrument.clone();
                let request = ui::run(&self.app, series::load(item, period, now));
                let key = id.clone();
                let task = cx.spawn(async move |view, cx| {
                    let data = request.await.unwrap_or(Err(Problem::Unavailable));
                    let _ = view.update(cx, move |this, cx| {
                        if this.app.shared().control.borrow().access(provider) != access {
                            return;
                        }
                        this.history.tasks.remove(&key);
                        this.history.lines.insert(key, data);
                        this.rebuild(cx);
                    });
                });
                self.history.tasks.insert(id, task);
            }
        }
        if !self.selection.read(cx).ids.is_empty() && !self.history.disconnected() {
            self.schedule(cx);
        } else {
            self.history.wake = None;
        }
        self.rebuild(cx);
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let history = &self.history;
        let layers = self
            .selection
            .read(cx)
            .ids
            .iter()
            .filter_map(|id| {
                let row = self.watch.rows.iter().find(|row| row.id == *id)?;
                let (series, status) = if history.period == Period::Local {
                    (Series::local(&row.samples, self.watch.now), None)
                } else {
                    match history.lines.get(id) {
                        None => (Series::default(), Some(t!("study.waiting").to_owned())),
                        Some(Ok(line)) => (line.clone(), None),
                        Some(Err(error)) => (Series::default(), Some(error.label())),
                    }
                };
                let status = status.or_else(|| {
                    if series.usable() {
                        None
                    } else if series.0.is_empty() && history.period != Period::Local {
                        Some(t!("study.noData").into())
                    } else {
                        Some(t!("study.short").into())
                    }
                });
                Some(Layer { id: id.clone(), series, status })
            })
            .collect();
        self.study = Study::new(
            layers,
            history.period,
            self.selection.read(cx).basis,
            Palette::current(&self.app, cx),
        );
        self.hover = self.hover.and_then(|t| self.study.clock.nearest(t));
        cx.notify();
    }

    fn change_period(&mut self, period: Period, cx: &mut Context<Self>) {
        if period == self.history.period {
            return;
        }
        self.selection.update(cx, |plan, _| plan.period = Some(period));
        self.sync(cx);
    }

    fn spread(&mut self, open: bool, cx: &mut Context<Self>) {
        let end = f32::from(open);
        if self.shift.target == end {
            return;
        }
        self.shift.to(end, 415., cx);
        cx.notify();
    }

    fn common_only(&self) -> bool {
        self.history.period.daily() && self.dates.target > 0.
    }

    fn align(&mut self, cx: &mut Context<Self>) {
        if !self.history.period.daily() || self.study.clock.interval().is_none() {
            return;
        }
        let common = !self.common_only();
        self.selection.update(cx, |selection, _| selection.common = common);
        self.dates.to(f32::from(common), 490., cx);
        cx.notify();
    }

    fn set_basis(&mut self, base: Option<i64>, cx: &mut Context<Self>) {
        self.selection.update(cx, |selection, _| selection.basis = base);
        if self.study.basis != base {
            self.highlight = false;
            self.study.basis = base;
            self.study.project(Palette::current(&self.app, cx));
            cx.notify();
        }
    }

    pub(in crate::ui) fn commands(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("study.title"));

        if self.study.clock.interval().is_some() {
            d.add(Pair("left", "right"), t!("map.move"));
            if self.hover.is_some() {
                d.add(Tap("enter"), t!("map.use"));
            } else {
                d.add(Gesture(t!("map.click")), t!("map.use"));
            }
            d.add(Hold("space"), t!("map.align"));
            if self.history.period.daily() {
                d.add(Tap("t"), t!("map.alignSeries"));
            }
        }
        d.add(Tap(primary!("k")), t!("workspace.search"));
        d
    }

    fn hotkey(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !event.keystroke.modifiers.modified() {
            match event.keystroke.key.as_str() {
                "space" if self.study.clock.interval().is_some() => {
                    self.held = true;
                    self.spread(false, cx);
                }
                "escape" => {
                    self.hover = None;
                    self.highlight = false;
                    self.set_basis(None, cx);
                    cx.notify();
                }
                "t" if !event.is_held && self.history.period.daily() => self.align(cx),
                "enter" if self.hover.is_some() => self.set_basis(self.hover, cx),
                "left" | "right" => {
                    let times = &self.study.clock.0;
                    let index = self.hover.and_then(|x| times.binary_search(&x).ok()).unwrap_or(0);
                    let next = if event.keystroke.key == "left" {
                        index.saturating_sub(1)
                    } else {
                        (index + 1).min(times.len().saturating_sub(1))
                    };
                    self.hover = times.get(next).copied();
                    cx.notify();
                }
                _ => return,
            }
            cx.stop_propagation();
        }
    }

    fn release(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.held && event.keystroke.key == "space" {
            self.held = false;
            self.spread(self.selection.read(cx).separated, cx);
        }
    }
}

mod table;

impl MarketView {
    fn controls(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let period = self.history.period;
        let separated = self.shift.target > 0.;
        let mut strip = div().px(px(19.)).h(px(42.)).flex_shrink_0().flex().items_center().gap_1();
        for (index, option) in Period::ALL.into_iter().enumerate() {
            let available = self.available(option, cx);
            let chosen = period == option;
            strip = strip.child(
                Button::new(("period", index))
                    .ghost()
                    .small()
                    .disabled(!available)
                    .label(option.name())
                    .accessibility_label(option.name())
                    .tooltip(option.description())
                    .when(chosen, |s| s.bg(p.glow.alpha(0.115)).text_color(p.glow))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.change_period(option, cx);
                    })),
            );
        }
        if period != Period::Local {
            strip = strip.child(
                Button::new("study-refresh")
                    .small()
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .disabled(!self.history.tasks.is_empty() || self.history.disconnected())
                    .tooltip(t!("study.reload"))
                    .accessibility_label(t!("study.reload"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.fetch(true, cx);
                    })),
            );
        }
        if period.daily() {
            let common = self.common_only();
            let label = if common { t!("study.shared") } else { t!("chart.overview.calendar") };
            strip = strip.child(
                Button::new("common-days")
                    .small()
                    .ghost()
                    .label(label)
                    .disabled(self.study.clock.interval().is_none())
                    .accessibility_label(label)
                    .tooltip(t!("study.sharedHint"))
                    .when(common, |b| b.bg(p.brass.opacity(0.12)).text_color(p.brass))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.align(cx)
                    })),
            );
        }
        strip = strip
            .child(div().flex_1())
            .child(
                Button::new("restore-basis")
                    .ghost()
                    .small()
                    .icon(IconName::RotateCcw)
                    .disabled(self.study.basis.is_none())
                    .tooltip(t!("study.reset"))
                    .accessibility_label(t!("study.reset"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.set_basis(None, cx);
                    })),
            )
            .child(div().mx_1().w(px(1.)).h(px(14.)).bg(p.border));
        for (on, label, icon) in [
            (true, t!("study.raised"), IconName::Layers),
            (false, t!("study.flat"), IconName::ChartNoAxesCombined),
        ] {
            strip = strip.child(
                Button::new(if on { "study-3d" } else { "study-flat" })
                    .ghost()
                    .small()
                    .icon(icon)
                    .label(label)
                    .accessibility_label(label)
                    .disabled(self.study.clock.interval().is_none())
                    .when(separated == on, |s| s.bg(p.glow.alpha(0.115)).text_color(p.glow))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.selection.update(cx, |sel, _| sel.separated = on);
                        this.spread(on, cx);
                    })),
            );
        }
        strip
    }

    fn reading(&self) -> Option<i64> {
        self.hover.or_else(|| self.study.widest.filter(|_| self.highlight).map(|g| g.time))
    }

    fn names(&self) -> Vec<(usize, String)> {
        let rows: Vec<_> = self
            .study
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.series.usable())
            .filter_map(|(slot, layer)| {
                self.watch.rows.iter().find(|r| r.id == layer.id).map(|r| (slot, &r.instrument))
            })
            .collect();
        // The ledger already names the pair. In a same-pair comparison
        // spend the narrow space at each axis on what actually differs.
        let venues = rows.len() > 1
            && rows.iter().all(|(_, item)| {
                item.provider.is_exchange()
                    && item.base == rows[0].1.base
                    && item.quote == rows[0].1.quote
            });
        rows.iter()
            .map(|&(slot, item)| {
                let name = if venues {
                    item.source_label()
                } else if item.base.is_empty() {
                    item.short_label()
                } else if rows.iter().any(|(i, other)| *i != slot && item.base == other.base) {
                    item.compact_label(rows.iter().map(|(_, i)| *i))
                } else {
                    item.base.clone()
                };
                (slot, name)
            })
            .collect()
    }

    fn readout(&self, p: Palette, compact: bool, cx: &mut Context<Self>) -> Div {
        let period = self.history.period;
        let from = self.study.anchor();
        let end = self.reading().or_else(|| self.study.clock.interval().map(|(_, end)| end));
        let title = match from.zip(end) {
            Some((first, last)) => {
                t!("study.time", from = period.stamp(first), to = period.stamp(last))
            }
            _ => t!("study.title").into(),
        };
        let info = match from.zip(end) {
            Some(_) if self.common_only() => {
                t!("study.sharedCount", count = self.study.clock.0.len())
            }
            Some(_) if self.reading().is_some() || self.study.basis.is_some() => {
                let note =
                    if self.reading().is_some() { t!("study.reading") } else { t!("study.value") };
                format!("{}  ·  {}   /   {note}", period.description(), t!("study.pinned"))
            }
            _ => period.description().to_owned(),
        };
        let secondary = self.study.widest.map(|gap| {
            let names = self.names();
            let a = &names[gap.high].1;
            let b = &names[gap.low].1;
            let stamp = period.stamp(gap.time);
            let pair = t!("study.gapAt", a = a, b = b, time = stamp);
            let amount = format!("{:.2}", gap.amount);
            let ink = if self.highlight { p.brass } else { p.foreground };
            div()
                .id("widest-gap")
                .test_support()
                .cursor_pointer()
                .max_w(px(if self.width < 795. { 245. } else { 327. }))
                .h(px(if compact { 48. } else { 52. }))
                .px_2()
                .rounded(px(9.))
                .when(self.highlight, |s| s.bg(p.brass.alpha(0.09)))
                .hover(move |s| s.bg(p.fill))
                .flex()
                .items_center()
                .gap(px(10.))
                .tooltip(|w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(t!("study.gapHint")).build(w, cx)
                })
                .child(
                    optics::plate(move |g, _| {
                        let (x, y) = (g.w / 2., g.h / 2.);
                        g.arc((x, y), x - 2., (-2.55, 1.19), 1., color(names[gap.high].0, p));
                        g.arc((x, y), x - 2., (1.41, 3.5), 1., color(names[gap.low].0, p));
                        g.fill(x - 0.5, 4., 1., g.h - 8., p.faint);
                        for (yy, index) in [(6., gap.high), (g.h - 6., gap.low)] {
                            let hue = color(names[index].0, p);
                            g.bloom((x, yy), 5., hue.opacity(0.52));
                            g.dot((x, yy), 2.25, hue);
                        }
                    })
                    .size(px(28.)),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(p.muted)
                                        .whitespace_nowrap()
                                        .child(t!("study.divergence")),
                                )
                                .child(ui::tabular(
                                    div()
                                        .text_color(ink)
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_size(px(14.))
                                        .truncate()
                                        .child(t!("study.gapPct", amount = amount)),
                                )),
                        )
                        .child(ui::tabular(
                            div().text_size(px(11.)).text_color(p.muted).truncate().child(pair),
                        )),
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.highlight = !this.highlight;
                    this.hover = None;
                    w.focus(&this.focus, cx);
                    cx.notify();
                }))
        });
        div()
            .h(px(if compact { 62. } else { 78. }))
            .flex_shrink_0()
            .mx(px(22.))
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .gap(px(4.))
                    .child(ui::tabular(
                        div()
                            .text_size(px(if compact { 18. } else { 23. }))
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(title),
                    ))
                    .child(div().text_size(px(11.)).text_color(p.muted).truncate().child(info)),
            )
            .children(secondary)
    }

    fn legend(&self, p: Palette) -> Div {
        div()
            .h(px(37.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px(px(21.))
            .text_size(px(11.))
            .text_color(p.muted)
            .child(
                div()
                    .whitespace_nowrap()
                    .child(t!("study.chosen", count = self.study.layers.len())),
            )
            .child(div().w(px(1.)).h(px(10.)).bg(p.border))
            .child(div().flex_1().min_w_0().truncate().child(t!("study.select")))
            .when(self.width > 700. && self.study.clock.interval().is_some(), |s| {
                s.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(IconName::Crosshair).size(px(13.)))
                        .child(t!("study.help")),
                )
            })
            .child(
                div()
                    .id("study-note")
                    .test_support()
                    .cursor_default()
                    .flex()
                    .items_center()
                    .gap_1()
                    .tooltip(|w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(t!("study.note")).build(w, cx)
                    })
                    .child(Icon::new(IconName::Info).size(px(13.))),
            )
    }

    fn no_plot(&self, p: Palette) -> Div {
        let no_symbols = self.study.layers.is_empty();
        let waiting = !self.history.tasks.is_empty();
        let disconnected = self.history.disconnected();
        let failed = self.history.lines.values().any(Result::is_err);
        let local = self.history.period == Period::Local;
        let no_samples = self.study.layers.iter().all(|l| l.series.0.is_empty());
        let title = if waiting {
            t!("study.waiting")
        } else if disconnected {
            t!("study.sourcesOff")
        } else if no_symbols {
            t!("study.select")
        } else if failed {
            t!("study.incomplete")
        } else if no_samples && !local {
            t!("study.noData")
        } else if !self.study.layers.iter().any(|l| l.series.usable()) {
            t!("study.short")
        } else {
            t!("study.noMatch")
        };
        let explanation = if local {
            t!("study.localHint")
        } else if failed {
            t!("study.checkRow")
        } else {
            t!("study.noMatchHint")
        };
        let app = self.app.clone();
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .child(
                div().flex_1().max_h(px(215.)).min_h_0().w(px(290.)).child(
                    self.projection
                        .element(candlewick_prism::Glass::Mark, p, 1., (-0.31, 0.27))
                        .size_full(),
                ),
            )
            .child(
                div()
                    .id("study-issue")
                    .test_support()
                    .aria_label(title)
                    .py_2()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .when(!waiting && !no_symbols && !disconnected, |s| {
                s.child(div().text_color(p.muted).text_size(px(12.)).child(explanation))
            })
            .when(disconnected, |s| {
                let app = self.app.clone();
                s.child(
                    div().id("study-connect").test_support().child(
                        Button::new("study-source")
                            .small()
                            .ghost()
                            .text_color(p.glow)
                            .icon(if crate::app::PREVIEW {
                                IconName::Search
                            } else {
                                IconName::Settings
                            })
                            .label(ui::closes::source_action())
                            .on_click(move |_, _, _| {
                                let _ = ui::closes::open_source(&app);
                            }),
                    ),
                )
            })
            .when(no_symbols, |s| {
                s.child(
                    Button::new("find-markets")
                        .small()
                        .ghost()
                        .label(t!("workspace.search"))
                        .icon(IconName::Search)
                        .on_click(move |_, w, cx| {
                            let _ = window::Screen::at(w, cx).search(&app);
                        }),
                )
            })
    }
}

impl Render for MarketView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        if p.dark != self.study.dark {
            self.study.project(p);
        }
        let compact = w.viewport_size().height < px(690.);
        let panel = if self.study.clock.interval().is_some() {
            self.plot(p, w, cx).into_any_element()
        } else {
            self.no_plot(p).into_any_element()
        };
        div()
            .id("study")
            .test_support()
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(13.))
            .text_color(p.foreground)
            .on_key_down(cx.listener(Self::hotkey))
            .on_key_up(cx.listener(Self::release))
            .child(optics::ground(p, (0.51, 0.35)).absolute().inset_0())
            .child(self.readout(p, compact, cx))
            .child(self.controls(p, cx))
            .child(
                div()
                    .id("study-plane")
                    .flex_1()
                    .min_h_0()
                    .mx(px(16.))
                    .relative()
                    .drag_over::<DraggedRow>(move |s, _, _, _| s.bg(p.glow.alpha(0.08)))
                    .on_drop(cx.listener(|this, row: &DraggedRow, _, cx| {
                        this.selection.update(cx, |sel, cx| {
                            if sel.slot(&row.id).is_none() {
                                sel.toggle(&row.id, cx)
                            }
                        });
                    }))
                    .child(panel),
            )
            .child(self.ledger(p, compact, cx))
            .child(self.legend(p))
    }
}
