//! The workspace at first sight: the entire watchlist, on the existing
//! subscriptions. Scrubbing a time range freezes the observations for this
//! desk only. Neither selection nor hover needs an extra provider request.

mod board;
mod data;
mod field;
mod level;
mod position;
pub(in crate::ui) use position::Position;
mod timeline;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use candlewick_prism::breadth::Projection;
use gpui_kit::{
    Bounds, Context, Div, EventEmitter, FocusHandle, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Render, StatefulInteractiveElement as _, Styled,
    Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use self::data::{Basis, Measure, Origin, Section, Timeline};
use crate::{
    app::{App, Topic},
    format,
    ui::{
        self,
        optics::{self, Align, Tween},
        prism::Prism,
        theme::Palette,
        watch::{Row, Watch},
    },
    window::{self, Route},
};

type FieldBounds = Rc<RefCell<Option<field::Layout>>>;

/// A provider may publish the first price before sending the baseline.
/// Keep the uncalibrated form suspended until we can place it honestly.
fn calibrating(row: &Row) -> bool {
    row.quote.is_none() || (!row.stale && row.movement(false).is_none())
}

pub struct Overview {
    app: App,
    watch: Watch,
    section: Section,
    board: Option<board::Board>,
    level: Option<level::Level>,
    align: Origin,
    pressed: Vec<Origin>,
    transfer: Option<field::Transfer>,
    arrivals: Vec<(String, optics::Reveal)>,
    basis: Basis,
    timeline: Rc<Timeline>,
    selected: usize,
    locked: bool,
    dragging: Option<u64>,
    cursor: Option<u64>,
    probe: Option<u64>,
    glass: Prism,
    strip: Prism,
    open: Tween,
    strip_open: Tween,
    bars: bool,
    held: bool,
    field: FieldBounds,
    over: Option<(usize, Origin)>,
    track: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    width: f32,
    _subscriptions: Vec<Task<()>>,
    _activation: Subscription,
    _quotes: Subscription,
}

impl EventEmitter<Route> for Overview {}

fn clock(at: u64) -> String {
    format::clock(at as f64)
}

impl Overview {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let quotes = ui::while_visible(&app, Topic::Quotes, window, cx, |this, cx| {
            if this.live() {
                this.sync(cx);
            }
        });
        let subscriptions = vec![
            ui::observe_in(&app, Topic::Settings, window, cx, |this: &mut Self, w, cx| {
                if this.board.take().is_some() {
                    w.focus(&this.focus, cx);
                }
                this.level = None;
                this.dragging = None;
                this.cursor = None;
                this.probe = None;
                this.basis = Basis::Source;
                this.realign(cx);
                this.transfer = None;
                this.sync(cx);
            }),
            ui::on_change(&app, Topic::Looks, cx, |this: &mut Self, cx| {
                if this.live() {
                    this.sync(cx);
                }
            }),
            ui::observe_in(&app, Topic::Locale, window, cx, |this: &mut Self, w, cx| {
                if let Some(b) = &this.board {
                    b.locale(w, cx);
                }
                if this.live() {
                    this.sync(cx);
                }
            }),
        ];
        let activation = cx.observe_window_activation(window, |this: &mut Self, w, cx| {
            if !w.is_window_active() {
                if let Some(level) = &mut this.level {
                    level.release();
                }
                this.dragging = None;
                this.cursor = None;
                if !this.locked {
                    this.probe = None;
                }
                this.hold(false, cx);
                this.pressed.clear();
                this.realign(cx);
                cx.notify();
            }
        });
        let watch = Watch::read(&app);
        let timeline = Rc::new(Timeline::read(&watch));
        let selected = watch.rows.iter().position(|r| r.pinned).unwrap_or_default();
        Self {
            board: None,
            level: None,
            align: Origin::Reference,
            pressed: Vec::new(),
            transfer: None,
            arrivals: Vec::new(),
            section: Section::new(&watch, Basis::Source, Origin::Reference),
            basis: Basis::Source,
            strip_open: Tween::fixed(f32::from(timeline.active()), cx),
            timeline,
            watch,
            app,
            focus,
            selected,
            locked: false,
            dragging: None,
            cursor: None,
            probe: None,
            glass: Prism::default(),
            strip: Prism::default(),
            open: Tween::new(0., 1., 680., cx),
            bars: false,
            held: false,
            field: Default::default(),
            over: None,
            track: Default::default(),
            width: 950.,
            _subscriptions: subscriptions,
            _activation: activation,
            _quotes: quotes,
        }
    }

    fn live(&self) -> bool {
        self.board.is_none() && self.level.is_none() && !matches!(self.basis, Basis::Cut(..))
    }

    pub(in crate::ui) fn commands(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        if self.board.is_some() {
            return self.board_commands();
        }
        if self.level.is_some() {
            return self.level_commands();
        }
        let mut d = Deck::new(t!("watch.market"));

        if !self.watch.rows.is_empty() {
            if self.watch.rows.len() > 1 {
                d.add(Pair("left", "right"), t!("map.choose"));
            }
            d.add(Tap("enter"), t!("map.openChart"));
            d.add(Tap("x"), t!("board.title"));
            if self.section.quotes.iter().any(Option::is_some) {
                d.add(Tap("y"), t!("scan.title"));
            }
            if self.can_keep() {
                d.add(Tap("f"), t!("map.keep"));
            }
            if !self.bars {
                d.add(Hold("space"), t!("map.facet"));
            }
            d.add(Hold("h"), t!("map.onPeak"));
            d.add(Hold("l"), t!("map.onFloor"));
            if self.watch.last_look.is_some() {
                d.add(Tap("v"), t!("map.since"));
            }
            if self.timeline.busiest.is_some() {
                d.add(Tap("b"), t!("map.busy"));
            }
            if self.timeline.active() {
                d.add(Gesture(t!("guide.drag")), t!("map.interval"));
                d.add(Tap("z"), t!("breadth.shared"));
                if self.section.sweep.is_some() {
                    d.add(Pair("[", "]"), t!("breadth.step"));
                }
            }
        }
        d.add(Tap("t"), t!("hours.title"));
        d.add(Tap("c"), t!("study.title"));
        d.add(Tap("r"), t!("recap.title"));
        d
    }

    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if width != self.width {
            self.width = width;
            cx.notify();
        }
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let watch = Watch::read(&self.app);
        let slot = self
            .watch
            .rows
            .get(self.selected)
            .and_then(|row| watch.rows.iter().position(|r| r.id == row.id));
        self.selected = slot.unwrap_or_default();
        self.locked &= slot.is_some();
        if self.basis == Basis::Since && watch.last_look.is_none() {
            self.basis = Basis::Source;
        }
        if watch.now / crate::tape::STEP != (self.timeline.now + 1) / crate::tape::STEP
            || self.watch.rows.len() != watch.rows.len()
            || self
                .watch
                .rows
                .iter()
                .zip(&watch.rows)
                .any(|(a, b)| a.id != b.id || a.samples.len() != b.samples.len())
        {
            self.timeline = Rc::new(Timeline::read(&watch));
            self.strip_open.to(f32::from(self.timeline.active()), 348., cx);
        }
        self.arrivals.retain(|(id, started)| {
            started.sample(field::ARRIVAL, cx) < 1.
                && watch.rows.iter().any(|r| r.id == *id && !calibrating(r))
        });
        for row in &watch.rows {
            if !row.stale
                && !calibrating(row)
                && self.watch.rows.iter().any(|r| r.id == row.id && calibrating(r))
            {
                self.arrivals.push((row.id.clone(), optics::Reveal::start(cx)));
            }
        }
        self.section = Section::new(&watch, self.basis, self.section.origin);
        self.watch = watch;
        cx.notify();
    }

    fn show(&mut self, basis: Basis, cx: &mut Context<Self>) {
        self.cursor = None;
        self.dragging = None;
        self.basis = basis;
        self.probe = None;
        self.transfer = None;
        self.sync(cx);
    }

    fn choose(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.selected != i && i < self.watch.rows.len() {
            self.selected = i;
            cx.notify();
        }
    }

    pub(in crate::ui) fn clock(&self) -> Route {
        Route::Hours(
            self.watch
                .rows
                .get(self.selected)
                .map(|row| ui::hours::Target::item(&row.instrument))
                .unwrap_or_default(),
        )
    }

    fn bookmark(&self, row: &Row) -> Option<ui::chart::Bookmark> {
        use ui::chart::Bookmark;
        let m = self.measure(self.selected)?;
        match self.basis {
            // The provider does not tell us when a rolling high occurred.
            Basis::Source => Bookmark::reported(row),
            Basis::Since => {
                let since = row.since?;
                let start = match self.section.origin {
                    Origin::Reference => since.start,
                    Origin::High => since.high,
                    Origin::Low => since.low,
                };
                Bookmark::since(row, start)
            }
            Basis::Cut(..) => {
                // A held high or low is relative to the entire selection.
                // The reference may be later than the current read head.
                let (a, b) = self.section.quotes[self.selected]?.observed?;
                let from = row.samples.partition_point(|s| s.at < a);
                let to = row.samples.partition_point(|s| s.at <= b);
                let start = row.samples[from..to].iter().find(|s| s.price == m.base)?;
                let end = ui::watch::sample_at(&row.samples, m.observed?.1)?;
                Bookmark::receipts(*start, end)
            }
        }
    }

    fn enter(&self, new: bool, cx: &mut Context<Self>) {
        if let Some(row) = self.watch.rows.get(self.selected) {
            let route = Route::Instrument(row.instrument.clone(), self.bookmark(row));
            if new {
                let _ = window::show_new(&self.app, route);
            } else {
                cx.emit(route);
            }
        }
    }

    fn measure(&self, index: usize) -> Option<Measure> {
        self.section.quote(&self.watch, index, self.probe)
    }

    fn can_keep(&self) -> bool {
        self.watch.rows.get(self.selected).is_some_and(|row| {
            !row.stale
                && row.quote.is_some()
                && (!matches!(self.basis, Basis::Cut(..)) || self.measure(self.selected).is_some())
        })
    }

    fn keep(&self, w: &Window, cx: &gpui_kit::App) {
        if !self.can_keep() {
            return;
        }
        let row = &self.watch.rows[self.selected];
        // Pass the actual observation under the read head, never the
        // pointer time or an interpolated price from the drawing.
        let anchor = self.measure(self.selected).and_then(|m| {
            Some(crate::tape::Sample { at: m.observed?.1, price: m.price, gap: false })
        });
        if let Some(start) = ui::desktop::Start::from_row(row, anchor) {
            start.show(&self.app, w, cx);
        }
    }

    fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        self.held = held;
        self.open.to(f32::from(!held && !self.bars), 355., cx);
        cx.notify();
    }

    fn toggle_origin(&mut self, target: Origin, cx: &mut Context<Self>) {
        self.align = if self.align == target { Origin::Reference } else { target };
        self.realign(cx);
    }

    fn realign(&mut self, cx: &mut Context<Self>) {
        let target = self.pressed.last().copied().unwrap_or(self.align);
        if self.board.is_some() || self.level.is_some() || self.section.origin == target {
            return;
        }
        self.over = None;
        self.transfer = Some(self.transfer_from_current(cx));
        self.section = Section::new(&self.watch, self.basis, target);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.board.is_some() {
            self.board_key(event, w, cx);
            return;
        }
        if self.level.is_some() {
            self.level_key(event, w, cx);
            return;
        }
        if event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "space" if !self.held => self.hold(true, cx),
            "enter" => self.enter(false, cx),
            "h" | "l" if !event.is_held => {
                let key = if event.keystroke.key == "h" { Origin::High } else { Origin::Low };
                self.pressed.retain(|&v| v != key);
                self.pressed.push(key);
                self.realign(cx);
            }
            "left" | "up" => {
                self.locked = self.probe.is_some();
                self.choose(self.selected.saturating_sub(1), cx);
            }
            "right" | "down" => {
                self.locked = self.probe.is_some();
                self.choose(self.selected + 1, cx);
            }
            "escape" if self.section.origin != Origin::Reference => {
                self.align = Origin::Reference;
                self.pressed.clear();
                self.realign(cx);
            }
            "escape" if self.probe.is_some() && self.locked => {
                self.probe = None;
                self.locked = false;
                cx.notify();
            }
            "escape" => {
                self.locked = false;
                self.show(Basis::Source, cx);
            }
            "y" if !event.is_held => self.inspect(None, cx),
            "x" if !event.is_held => self.open_board(w, cx),
            "f" if !event.is_held => self.keep(w, cx),
            "t" if !event.is_held => cx.emit(self.clock()),
            "b" => self.burst(cx),
            "z" if !event.is_held && self.timeline.active() => self.sweep(cx),
            "[" | "]" if self.section.sweep.is_some() => self.step(event.keystroke.key == "]", cx),
            "r" => cx.emit(Route::Recap(None)),
            "c" => cx.emit(Route::Comparison),
            "v" if self.watch.last_look.is_some() => {
                self.show(if self.basis == Basis::Since { Basis::Source } else { Basis::Since }, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn lift(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(event.keystroke.key.as_str(), "h" | "l") {
            let released = if event.keystroke.key == "h" { Origin::High } else { Origin::Low };
            self.pressed.retain(|&v| v != released);
            self.realign(cx);
        }
        if self.held && event.keystroke.key == "space" {
            self.hold(false, cx);
        }
    }

    fn header(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let compact = self.width < 720.;
        let selected = |text: &'static str, id: &'static str, basis: Basis| {
            Button::new(id)
                .small()
                .ghost()
                .label(text)
                .accessibility_label(text)
                .when(self.basis == basis, |b| b.text_color(p.glow).bg(p.glow.opacity(0.115)))
                .disabled(basis == Basis::Since && self.watch.last_look.is_none())
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.focus(&this.focus, cx);
                    this.show(basis, cx)
                }))
        };
        let mut strip = div().flex().items_center().h(px(43.)).px(px(19.)).flex_none().gap_1();
        if let Basis::Cut(from, to) = self.basis {
            strip = strip
                .child(
                    Button::new("cut-release")
                        .small()
                        .ghost()
                        .icon(IconName::Close)
                        .label(t!("breadth.pin"))
                        .tooltip(t!("breadth.reset"))
                        .text_color(p.brass)
                        .bg(p.brass.opacity(0.12))
                        .on_click(cx.listener(|this, _, _, cx| this.show(Basis::Source, cx))),
                )
                .child(ui::tabular(div().pl_1().text_size(px(12.)).text_color(p.brass).child(t!(
                    "study.time",
                    from = clock(from),
                    to = clock(to)
                ))));
        } else {
            strip = strip
                .child(selected(t!("watch.marketChange"), "breadth-source", Basis::Source))
                .child(selected(t!("watch.since"), "breadth-since", Basis::Since));
        }
        let cut = matches!(self.basis, Basis::Cut(..));
        let hint = match self.basis {
            Basis::Cut(..) => t!("breadth.notes"),
            Basis::Since => t!("breadth.lookGuide"),
            Basis::Source => t!("breadth.guide"),
        };
        let aligned = self.section.origin != Origin::Reference;
        let switch =
            |id, target: Origin, text: &'static str, key: &'static str, tip: &'static str| {
                Button::new(id)
                    .small()
                    .ghost()
                    .label(if compact { key } else { text })
                    .accessibility_label(text)
                    .tooltip(tip)
                    .when(self.section.origin == target, |s| {
                        s.text_color(p.brass).bg(p.brass.opacity(0.14))
                    })
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.toggle_origin(target, cx);
                    }))
            };
        let tally = self.section.counts(&self.watch, self.probe);
        let waiting = self.watch.rows.iter().all(|r| r.quote.is_none()) && !cut;
        let mut counts = div().flex().items_center().gap(px(if compact { 8. } else { 14. }));
        for (i, (ink, title)) in [
            (p.up, t!("breadth.rising")),
            (p.down, t!("breadth.falling")),
            (p.muted, t!("breadth.flat")),
            (p.faint, t!("breadth.missing")),
        ]
        .into_iter()
        .enumerate()
        {
            let n = tally[i];
            if aligned || waiting || i >= 2 && (n == 0 || self.width < 920.) {
                continue;
            }
            counts = counts.child(
                div()
                    .text_size(px(11.5))
                    .text_color(ink)
                    .whitespace_nowrap()
                    .child(format!("{title}  {n}")),
            );
        }
        if waiting && !compact {
            let text = if self.watch.caption.is_empty() {
                t!("breadth.late").to_owned()
            } else {
                self.watch.caption.clone()
            };
            counts = counts.child(
                div()
                    .text_color(p.muted)
                    .text_size(px(11.5))
                    .max_w(px(192.))
                    .truncate()
                    .child(text),
            );
        } else if aligned {
            let total = self.watch.rows.len();
            let n = total - tally[3];
            let title = if self.section.origin == Origin::High {
                t!("breadth.high")
            } else {
                t!("breadth.low")
            };
            counts = counts.child(
                div().text_size(px(11.5)).text_color(p.brass).whitespace_nowrap().child(
                    if compact {
                        format!("{title}  {n}/{total}")
                    } else if self.probe.is_some() {
                        t!("breadth.available", n = n, total = total)
                    } else {
                        t!("breadth.coverage", n = n, total = total)
                    },
                ),
            );
        }
        let counts = counts
            .id(match self.section.origin {
                Origin::High => "breadth-at-high",
                Origin::Low => "breadth-at-low",
                Origin::Reference => "breadth-at-reference",
            })
            .test_support();
        let flat = self.bars || self.held;
        let label = if cut { t!("desk.here") } else { t!("desk.keep") };
        strip
            .child(div().w(px(2.)))
            .child(
                div()
                    .id("breadth-info")
                    .flex()
                    .items_center()
                    .text_color(p.muted)
                    .tooltip(move |w, cx| {
                        Tooltip::new(format!("{hint}\n{}", t!("breadth.axisHelp"))).build(w, cx)
                    })
                    .child(Icon::new(IconName::Info).size(px(13.))),
            )
            .child(div().mx_1().w(px(1.)).h(px(12.)).bg(p.border))
            .child(switch(
                "breadth-high",
                Origin::High,
                t!("breadth.high"),
                "H",
                t!("breadth.holdHigh"),
            ))
            .child(switch(
                "breadth-low",
                Origin::Low,
                t!("breadth.low"),
                "L",
                t!("breadth.holdLow"),
            ))
            .child(div().flex_1())
            .child(ui::tabular(counts))
            .child(div().mx_2().w(px(1.)).h(px(12.)).bg(p.border))
            .child(self.level_button(p, cx))
            .child(
                div()
                    .id("board-show")
                    .role(gpui_kit::Role::Button)
                    .aria_label(t!("board.title"))
                    .aria_keyshortcuts("X")
                    .test_support()
                    .cursor_pointer()
                    .w(px(25.))
                    .h(px(24.))
                    .rounded(px(6.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(move |s| s.bg(p.fill_strong))
                    .tooltip(|w, cx| {
                        Tooltip::new(format!("{}    X", t!("board.title"))).build(w, cx)
                    })
                    .on_click(cx.listener(|this, _, w, cx| this.open_board(w, cx)))
                    .child(ui::grid::icon(p)),
            )
            .child(
                Button::new("breadth-keep")
                    .small()
                    .ghost()
                    .icon(IconName::PictureInPicture2)
                    .tooltip(label)
                    .accessibility_label(label)
                    .disabled(!self.can_keep())
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.keep(w, cx);
                    })),
            )
            .child(
                Button::new("breadth-fold")
                    .small()
                    .ghost()
                    .tooltip(t!("breadth.axisHelp"))
                    .icon(if flat { IconName::Layers } else { IconName::ChartCandlestick })
                    .when(!compact, |s| {
                        s.label(if !flat {
                            t!("breadth.bars")
                        } else if cut {
                            t!("breadth.traces")
                        } else {
                            t!("breadth.surface")
                        })
                    })
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.bars = !this.bars;
                        this.hold(false, cx)
                    })),
            )
    }

    fn detail_height(&self) -> f32 {
        63. + ((self.width - 700.) * 0.275).clamp(0., 11.)
    }

    fn detail(
        &self,
        row: &Row,
        m: Option<Measure>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let cut = matches!(self.basis, Basis::Cut(..));
        let price = if let Some(v) = m {
            format::quote(v.price, row.instrument.decimals)
        } else if cut {
            "—".into()
        } else {
            row.price.clone()
        };
        let change = m.map(|v| self.section.change(v));
        let observed = m.is_some() || !cut && row.quote.is_some();
        let base = m.map(|v| format::quote(v.base, row.instrument.decimals));
        let caption = match self.section.origin {
            Origin::High => t!("breadth.highPrice").to_owned(),
            Origin::Low => t!("breadth.lowPrice").to_owned(),
            Origin::Reference => match self.basis {
                Basis::Source
                    if self.width >= 850.
                        && row.instrument.provider.is_exchange()
                        && m.is_some_and(|v| v.prices.is_some()) =>
                {
                    t!("breadth.basis").to_owned()
                }
                Basis::Source => format!("{}  ·  {}", t!("breadth.basis"), row.basis()),
                Basis::Since => t!("breadth.look").to_owned(),
                Basis::Cut(..) => t!("study.pinned").to_owned(),
            },
        };
        let time = if !cut
            && m.is_none()
            && self.section.origin != Origin::Reference
            && !row.stale
            && row.quote.is_some()
        {
            t!("breadth.unreported").to_owned()
        } else if cut {
            m.and_then(|v| v.observed).map_or_else(
                || {
                    if row.class == crate::market::AssetClass::Fund {
                        row.stamp()
                    } else {
                        t!("watch.noSample").to_owned()
                    }
                },
                |(a, b)| {
                    if self.probe.is_some() {
                        format::clock_ms(b)
                    } else {
                        t!("study.time", from = clock(a), to = clock(b))
                    }
                },
            )
        } else if row.stale {
            format!("{}   {}", t!("watch.old"), row.stamp())
        } else if self.basis == Basis::Since && m.is_none() {
            if row.class == crate::market::AssetClass::Fund {
                t!("watch.awaitNav")
            } else {
                t!("watch.awaitNext")
            }
            .to_owned()
        } else if row.quote.is_none() {
            t!("watch.waiting").to_owned()
        } else {
            row.stamp()
        };
        let delta = self.section.ink(m, p);
        let title = row.instrument.pair_label();
        let short = self.width < 740.;
        let venue = if let Some(session) = row.session.filter(|_| !cut) {
            format!("{} · {session}", row.instrument.provider.name())
        } else {
            row.instrument.provider.name().to_owned()
        };
        let info = |caption: String, value: String, ink: Hsla| {
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap_1()
                .child(div().text_color(p.muted).text_size(px(11.)).truncate().child(caption))
                .child(div().text_color(ink).text_size(px(13.)).truncate().child(value))
        };
        let price_size = if price.len() > 13 {
            18.
        } else if short {
            23.
        } else {
            30.
        };
        ui::tabular(
            div()
                .id("breadth-current")
                .role(gpui_kit::Role::Button)
                .aria_label(format!("{title}, {venue}"))
                .aria_value(format!(
                    "{price} {}, {}",
                    row.instrument.quote,
                    change.as_deref().unwrap_or("—")
                ))
                .aria_description(format!("{caption} {}, {time}", base.as_deref().unwrap_or("—")))
                .aria_keyshortcuts("Enter")
                .aria_active_descendant()
                .test_support()
                .flex()
                .h(px(self.detail_height()))
                .items_center()
                .gap(px(if short { 11. } else { 22. }))
                .px(px(22.))
                .flex_none()
                .cursor_pointer()
                .hover(|s| s.bg(p.fill))
                .tooltip(move |w, cx| Tooltip::new(t!("study.view", name = title)).build(w, cx))
                .on_click(cx.listener(|this, e: &gpui_kit::ClickEvent, _, cx| {
                    this.enter(e.modifiers().secondary(cx), cx)
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .max_w(px(if short { 128. } else { 183. }))
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(15.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .truncate()
                                        .child(row.name.clone()),
                                )
                                .child(
                                    Icon::new(IconName::ArrowUpRight)
                                        .size(px(13.))
                                        .text_color(p.muted),
                                ),
                        )
                        .child(
                            div().text_size(px(11.)).text_color(p.muted).truncate().child(venue),
                        ),
                )
                .when(observed, |s| {
                    s.child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_1()
                            .flex_none()
                            .child(
                                div()
                                    .text_size(px(price_size))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if row.stale && !cut {
                                        p.muted
                                    } else {
                                        p.foreground
                                    })
                                    .child(price),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .child(row.instrument.quote.clone()),
                            ),
                    )
                })
                .when_some(change, |s, change| {
                    s.child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(delta)
                            .flex_none()
                            .child(change),
                    )
                })
                .child(div().flex_1())
                .when(self.width >= 850., |s| {
                    let measure = m.and_then(|v| {
                        ui::watch::caliper(
                            row,
                            v.prices?,
                            v.price,
                            v.base,
                            self.basis != Basis::Source,
                            p,
                        )
                    });
                    s.when_some(measure, |s, ruler| {
                        s.child(ruler.w(px(172.)).h(px(34.)).flex_shrink_0())
                    })
                })
                .when_some(base.filter(|_| !short), |s, base| {
                    s.child(info(caption, base, p.foreground))
                })
                .child(info(
                    if self.probe.is_some() && m.is_some() {
                        t!("breadth.received").into()
                    } else if cut {
                        t!("breadth.map").into()
                    } else if row.instrument.provider.is_exchange() {
                        row.instrument.symbol.clone()
                    } else {
                        row.detail.clone()
                    },
                    time,
                    if row.stale && !cut { p.brass } else { p.muted },
                )),
        )
    }
}

impl Render for Overview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let body = div()
            .id("breadth-view")
            .role(gpui_kit::Role::Group)
            .aria_label(t!("watch.market"))
            .test_support()
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .text_color(p.foreground)
            .text_size(px(13.))
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::lift))
            .child(optics::ground(p, (0.47, 0.41)).absolute().inset_0());
        if let Some(board) = &self.board {
            return body.child(self.board_view(board, p, w, cx));
        }
        let open = self.open.frame(w, cx);
        let Some(row) = self.watch.rows.get(self.selected) else {
            let app = self.app.clone();
            return body
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    self.glass
                        .element(candlewick_prism::Glass::Mark, p, open, (0., 0.))
                        .w(px(315.))
                        .h(px(230.)),
                )
                .child(div().text_color(p.muted).child(t!("breadth.empty")))
                .child(
                    Button::new("breadth-find")
                        .small()
                        .ghost()
                        .label(t!("workspace.search"))
                        .icon(IconName::Search)
                        .on_click(move |_, w, cx| {
                            let _ = window::Screen::at(w, cx).search(&app);
                        }),
                );
        };
        if let Some(level) = &self.level {
            return body
                .child(self.level_header(level, p, cx))
                .child(self.surface(p, open, w, cx))
                .child(self.read_level(level, row, p, w, cx));
        }
        body.child(self.header(p, cx))
            .child(self.surface(p, open, w, cx))
            .child(self.detail(row, self.measure(self.selected), p, cx))
            .child(self.history(p, w, cx))
    }
}
