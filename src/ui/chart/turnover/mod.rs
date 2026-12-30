//! Read one fixed segment of the chart by notional traded. Moving
//! between axes changes only widths; rates and quantities stay literal.
mod plot;
mod record;
mod view;

use super::{ChartView, StudyEvent, labels, model_state::ChartModel};
use crate::{
    app::{App, Topic},
    format,
    market::{Candle, Presentation, ProviderId},
    model::Instrument,
    ui::{
        self,
        optics::{self, Align, Plate, Tween},
        prism::Prism,
        theme::Palette,
    },
};
use gpui_kit::{
    AppContext as _, Bounds, Context, Div, EventEmitter, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, Render, StatefulInteractiveElement as _, Styled,
    Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use record::{Record, Span};
use std::{cell::Cell, rc::Rc};

impl ChartView {
    pub(super) fn turnover_button(
        &self,
        full: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let title = t!("chart.turnover.title");
        div()
            .id("turnover-open")
            .test_support()
            .cursor_pointer()
            .h(px(24.))
            .px(px(7.))
            .flex_none()
            .rounded(px(6.))
            .flex()
            .items_center()
            .gap(px(5.))
            .text_color(p.muted)
            .text_size(px(11.5))
            .whitespace_nowrap()
            .hover(|s| s.bg(p.fill))
            .tooltip(move |w, cx| Tooltip::new(format!("{title}   V")).build(w, cx))
            .on_click(cx.listener(|this, _, w, cx| this.open_turnover(w, cx)))
            .child(
                optics::plate(move |g, _| {
                    for (i, r) in [3., 8., 6., 13., 4.].into_iter().enumerate() {
                        g.fill(
                            0.4 + 3. * i as f32,
                            13. - r,
                            1.76,
                            r,
                            if r > 7. { p.brass } else { p.glow },
                        );
                    }
                })
                .w(px(15.))
                .h(px(14.)),
            )
            .when(full, |s| s.child(title))
    }
    pub(super) fn open_turnover(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = Source::read(self.model.read(cx)) else {
            return;
        };
        let panel = cx.new(|cx| Panel::new(self.app.clone(), data, w, cx));
        self.present(panel, super::Study::Turnover, w, cx);
    }
}

struct Source {
    instrument: Instrument,
    unit: String,
    interval: u32,
    offset: i64,
    exchange: bool,
    book: Rc<Record>,
    #[cfg(feature = "test-support")]
    sample: bool,
}

impl Source {
    fn read(m: &ChartModel) -> Option<Self> {
        let spec = m.spec()?;
        let market = m.market()?;
        let interval = market.interval();
        let continuous = spec.source.is_exchange() || spec.source == ProviderId::DexScreener;
        let rows = m.visible_observations(true);
        if spec.presentation == Presentation::NetAssetValue || !market.current().ready() {
            return None;
        }
        let exchange = rows.iter().any(|r| r.origin == crate::market::HistorySource::ShanghaiGold);
        let mut rows = rows.to_vec();
        if exchange {
            for r in &mut rows {
                r.turnover = Default::default();
            }
        }
        let book = Rc::new(Record::new(rows, continuous.then_some(interval))?);
        Some(Self {
            instrument: m.instrument()?.clone(),
            unit: spec.turnover_unit.clone(),
            interval,
            offset: spec.date_offset(),
            exchange,
            book,
            #[cfg(feature = "test-support")]
            sample: m.sample_time.is_some(),
        })
    }
    fn clock(&self, bar: &Candle) -> String {
        labels::candle_label(bar.time, self.interval, self.offset)
    }
    fn price(&self, price: f64) -> String {
        format::quote(price, self.instrument.decimals)
    }
}

type Geometry = Rc<Cell<Option<(Bounds<Pixels>, plot::Scale)>>>;

pub(super) struct Panel {
    app: App,
    source: Source,
    record: Rc<Record>,
    from: Option<usize>,
    to: Option<usize>,
    hover: Option<usize>,
    pressed: bool,
    target: Option<u8>,
    held: bool,
    equal: bool,
    fold: Tween,
    bridge: Prism,
    pose: Geometry,
    focus: FocusHandle,
    request: Option<Task<()>>,
    _activation: Subscription,
    _events: Vec<Task<()>>,
}
impl EventEmitter<StudyEvent> for Panel {}

impl Panel {
    fn new(app: App, source: Source, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let activation = cx.observe_window_activation(w, |this: &mut Self, w, cx| {
            if !w.is_window_active() {
                this.held = false;
                this.pressed = false;
                this.angle(cx);
            }
        });
        let events = vec![
            ui::observe(&app, Topic::Locale, cx, |_, _| {}),
            ui::observe(&app, Topic::Settings, cx, |_, _| {}),
        ];
        let mut panel = Self {
            app,
            record: source.book.clone(),
            fold: Tween::new(0., f32::from(source.book.axis.is_some()), 620., cx),
            source,
            from: None,
            to: None,
            hover: None,
            pressed: false,
            target: None,
            held: false,
            equal: false,
            bridge: Prism::default(),
            pose: Default::default(),
            focus,
            request: None,
            _activation: activation,
            _events: events,
        };
        panel.resolve(cx);
        panel
    }

    /// A chart that's been open for an hour may have bars built locally
    /// from prices only. Request one page when *entering* this study.
    /// Do not poll the feed or silently shift either end of the selection.
    fn resolve(&mut self, cx: &mut Context<Self>) {
        let book = &self.source.book;
        if book.whole.absent == 0
            || (!self.source.exchange && book.step.is_none())
            || self.request.is_some()
        {
            return;
        }
        #[cfg(feature = "test-support")]
        if self.source.sample {
            return;
        }
        let request = if self.source.exchange {
            let rows = book.rows.clone();
            ui::run(&self.app, async move { crate::api::gold_reports(&rows).await })
        } else {
            let after = book.rows.last().unwrap().time + 2. * f64::from(self.source.interval);
            ui::run(
                &self.app,
                crate::api::chart_history(
                    self.source.instrument.clone(),
                    self.source.interval,
                    Some(after),
                    book.rows.len() + 1,
                ),
            )
        };
        self.request = Some(cx.spawn(async move |weak, cx| {
            let reply = request.await;
            let _ = weak.update(cx, |this, cx| {
                this.request = None;
                if let Ok(Ok(rows)) = reply
                    && let Some(book) = (if this.source.exchange {
                        this.source.book.settled(&rows)
                    } else {
                        this.source.book.completed(&rows)
                    })
                {
                    let full = Rc::ptr_eq(&this.record, &this.source.book);
                    let fixed = this.record.rows.first().unwrap().time;
                    this.source.book = Rc::new(book);
                    this.record = if full {
                        this.source.book.clone()
                    } else {
                        let rows = &this.source.book.rows;
                        let a = rows.partition_point(|v| v.time < fixed);
                        let b = a + this.record.rows.len();
                        Rc::new(Record::new(rows[a..b].to_vec(), this.record.step).unwrap())
                    };
                    this.angle(cx);
                }
                cx.notify();
            });
        }));
    }
    fn angle(&mut self, cx: &mut Context<Self>) {
        self.fold.to(f32::from(!self.held && !self.equal && self.record.axis.is_some()), 375., cx);
        cx.notify();
    }
    fn selection(&self) -> Option<Span> {
        self.from.zip(self.to).map(|(a, b)| Span::new(a, b))
    }
    fn current(&self) -> Option<Span> {
        self.selection().or_else(|| self.hover.map(|i| Span::new(i, i)))
    }
    fn clear(&mut self, cx: &mut Context<Self>) {
        self.from = None;
        self.to = None;
        self.hover = None;
        self.target = None;
        self.pressed = false;
        cx.notify();
    }
    fn pin(&mut self, a: usize, b: usize, cx: &mut Context<Self>) {
        self.from = Some(a);
        self.to = Some(b);
        self.hover = None;
        self.target = None;
        cx.notify();
    }
    fn busiest(&mut self, part: u8, cx: &mut Context<Self>) {
        if let Some(span) = self.record.shortest(part) {
            self.pin(span.first, span.last, cx);
            self.target = Some(part);
        }
    }
    fn largest(&mut self, cx: &mut Context<Self>) {
        if let Some(i) = self.record.top {
            self.pin(i, i, cx);
        }
    }
    fn nested(&self) -> bool {
        !Rc::ptr_eq(&self.record, &self.source.book)
    }
    fn zoom(&mut self, cx: &mut Context<Self>) {
        if let Some(s) =
            self.current().filter(|s| s.count() >= 2 && s.count() < self.record.rows.len())
        {
            let rows = self.record.rows[s.first..=s.last].to_vec();
            if let Some(book) = Record::new(rows, self.record.step) {
                self.record = Rc::new(book);
            }
        } else if self.nested() {
            self.record = self.source.book.clone();
        } else {
            return;
        }
        self.clear(cx);
        self.pose.set(None);
        self.fold = Tween::fixed(0., cx);
        self.angle(cx);
    }
    fn locate(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.current().or_else(|| self.nested().then(|| self.record.all())) {
            let bars = &self.record.rows;
            cx.emit(StudyEvent::Locate(bars[s.first].time, bars[s.last].time));
        }
    }
    fn step(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let n = self.record.rows.len();
        let origin = self.to.or(self.hover).unwrap_or_else(|| if delta < 0 { n - 1 } else { 0 });
        let dest = if self.current().is_some() {
            origin.saturating_add_signed(delta).min(n - 1)
        } else {
            origin
        };
        let first = if extend { self.from.unwrap_or(origin) } else { dest };
        self.pin(first, dest, cx);
    }
    pub(super) fn commands(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("chart.turnover.title"));
        d.add(Tap("v"), t!("map.backChart"));
        d.add(Pair("left", "right"), t!("map.move"));
        d.add(Pair("shift-left", "shift-right"), t!("map.extend"));
        if self.record.axis.is_some() {
            d.add(Tap("h"), t!("map.half"));
            d.add(Pair("[", "]"), t!("map.quarters"));
            d.add(Tap("m"), t!("map.largest"));
            if !self.equal {
                d.add(Hold("space"), t!("chart.turnover.equal"));
            }
        }
        let zoom =
            self.current().is_some_and(|s| s.count() >= 2 && s.count() < self.record.rows.len());
        if self.nested() || zoom {
            d.add(
                Tap("enter"),
                if zoom { t!("chart.turnover.zoom") } else { t!("chart.turnover.full") },
            );
        }
        if self.current().is_some() || self.nested() {
            d.add(Tap("g"), t!("map.locate"));
        }
        if self.source.book.whole.absent > 0
            && (self.source.exchange || self.source.book.step.is_some())
            && self.request.is_none()
        {
            d.add(Tap("r"), t!("map.retry"));
        }
        d
    }
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let mods = e.keystroke.modifiers;
        if mods.control || mods.platform || mods.alt {
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" if self.selection().is_some() => self.clear(cx),
            "escape" if self.nested() => self.zoom(cx),
            "escape" | "v" if !e.is_held => cx.emit(StudyEvent::Back),
            "space" if !e.is_held => {
                self.held = true;
                self.angle(cx);
            }
            "h" => self.busiest(50, cx),
            "[" => self.busiest(25, cx),
            "]" => self.busiest(75, cx),
            "m" => self.largest(cx),
            "g" => self.locate(cx),
            "enter" if !e.is_held => self.zoom(cx),
            "left" => self.step(-1, mods.shift, cx),
            "right" => self.step(1, mods.shift, cx),
            "r" if !e.is_held => self.resolve(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
    fn lift(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "space" {
            self.held = false;
            self.angle(cx);
        }
    }
}
