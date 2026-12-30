//! Between looks. Each visit to the quick panel leaves a checkpoint.
//! The previous one and this one bound a candle on the user's own clock.
mod data;
mod dial;
mod ledger;

use std::{cell::Cell, rc::Rc, sync::Arc};

use candlewick_prism::orbit::{Orbit, Projection};
use gpui_kit::{
    Bounds, ClickEvent, Context, Div, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, StatefulInteractiveElement as _,
    Styled, Subscription, Task, TestSupportExt as _, Window,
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

use crate::{
    app::{App, Topic},
    format,
    ui::{
        self,
        chart::labels,
        optics::{self, Align, Tween},
        prism::{self, Prism},
        theme::Palette,
    },
    window::{self, Route},
};
use data::{Cursor, Line, Pointer, Visits};
use format::measured_pct as pct;

type DialGeometry = Rc<Cell<Option<(Bounds<Pixels>, Projection)>>>;

/// The five-second trail and the visit trace have different reductions.
/// Transfer a pointer only if the same receipt survives on both sides.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub from: u64,
    pub id: String,
    pub receipt: Option<(u64, f64)>,
}

impl Target {
    fn resolve(&self, lines: &[Line]) -> Option<Cursor> {
        let (at, price) = self.receipt?;
        let line = lines.iter().find(|l| l.item.id() == self.id && l.from == self.from)?;
        let i = line.trace.points.iter().position(|s| s.at == at && s.price == price)?;
        Some(Cursor::Pinned(line.at(i)))
    }
}

pub struct Recap {
    app: App,
    visits: Visits,
    index: usize,
    lines: Vec<Line>,
    active: usize,
    cursor: Cursor,
    drawing: Option<Arc<Orbit>>,
    area: DialGeometry,
    prism: Prism,
    flat: bool,
    held: bool,
    unfold: Tween,
    width: f32,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _observers: Vec<Task<()>>,
    _activation: Subscription,
}

fn clock(at: u64) -> String {
    labels::candle_label(at as f64 / 1000., 1, 0)
}

fn precise(at: u64) -> String {
    format!("{}.{:03}", clock(at), at % 1000)
}

impl Recap {
    pub(in crate::ui) fn position(&self) -> Option<Target> {
        let line = self.lines.get(self.active)?;
        let receipt = self
            .cursor
            .reading()
            .and_then(|p| line.trace.points.get(p.index?))
            .map(|s| (s.at, s.price));
        Some(Target { from: line.from, id: line.item.id(), receipt })
    }

    fn chart_route(&self, line: &Line) -> Route {
        let from = crate::tape::Sample { at: line.trace.origin, ..line.trace.points[0] };
        let to = match self.cursor.reading().map(|p| p.index) {
            Some(None) => None,
            Some(Some(0)) => Some(from),
            Some(Some(i)) => line.trace.points.get(i).copied(),
            None => line.trace.points.last().copied(),
        };
        let bookmark = to.and_then(|to| ui::chart::Bookmark::receipts(from, to));
        Route::Instrument(line.item.clone(), bookmark)
    }
    pub fn new(app: App, target: Option<&Target>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let activation = cx.observe_window_activation(w, |this: &mut Self, w, cx| {
            if !w.is_window_active() {
                this.hold(false, cx);
                if !this.cursor.pinned() {
                    this.point(Cursor::Free, cx);
                }
            }
        });
        let observers = vec![
            ui::observe(&app, Topic::Settings, cx, |this: &mut Self, cx| this.reload(true, cx)),
            ui::observe(&app, Topic::Looks, cx, |this: &mut Self, cx| this.reload(true, cx)),
            ui::on_change(&app, Topic::Quotes, cx, |this: &mut Self, cx| {
                if this.lines.is_empty() {
                    this.reload(false, cx);
                }
            }),
            ui::observe(&app, Topic::Locale, cx, |_, _| {}),
        ];
        let visits = Visits::read(&app);
        let index = visits.find(target.map(|t| t.from));
        let lines = visits.lines(index);
        let active = target
            .and_then(|t| lines.iter().position(|line| line.item.id() == t.id))
            .unwrap_or_default();
        let cursor = target.and_then(|t| t.resolve(&lines)).unwrap_or(Cursor::Free);
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(active);
        Self {
            app,
            focus,
            visits,
            lines,
            index,
            active,
            cursor,
            drawing: None,
            area: Default::default(),
            prism: Prism::default(),
            flat: false,
            held: false,
            unfold: Tween::fixed(0., cx),
            width: 900.,
            scroll,
            _observers: observers,
            _activation: activation,
        }
    }

    pub(in crate::ui) fn commands(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("recap.title"));

        if !self.lines.is_empty() {
            if self.lines.len() > 1 {
                d.add(Pair("up", "down"), t!("map.choose"));
            }
            if self.visits.intervals.len() > 1 {
                d.add(Pair("[", "]"), t!("map.interval"));
            }
            d.add(Tap("enter"), t!("map.openChart"));
            d.add(Pair("left", "right"), t!("map.move"));
            d.add(Pair("h", "l"), t!("map.highLow"));
            if !self.flat {
                d.add(Hold("space"), t!("map.unroll"));
            }
        }
        d
    }

    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            cx.notify();
        }
    }

    fn reload(&mut self, preserve: bool, cx: &mut Context<Self>) {
        let from = self.visits.intervals.get(self.index).filter(|_| preserve).map(|i| i.from);
        let old = self.visits.ready;
        self.visits = Visits::read(&self.app);
        let next = self.visits.find(from);
        if self.visits.intervals.is_empty() && self.lines.is_empty() && self.visits.ready == old {
            return;
        }
        // Opening from the panel is followed by its close notification,
        // which seals the visit and may change its compression.
        let locked = self.locked();
        self.interval(next, cx);
        if let Some(point) = locked.and_then(|t| t.resolve(&self.lines)) {
            self.cursor = point;
        }
    }

    fn locked(&self) -> Option<Target> {
        let Cursor::Pinned(pt) = self.cursor else {
            return None;
        };
        let line = self.lines.get(self.active)?;
        let sample = line.trace.points.get(pt.index?)?;
        if sample.at != pt.time {
            return None;
        }
        Some(Target {
            from: line.from,
            id: line.item.id(),
            receipt: Some((sample.at, sample.price)),
        })
    }

    fn interval(&mut self, index: usize, cx: &mut Context<Self>) {
        self.index = index;
        let lines = self.visits.lines(index);
        let active = self
            .lines
            .get(self.active)
            .and_then(|old| lines.iter().position(|line| line.item.id() == old.item.id()))
            .unwrap_or_default();
        self.lines = lines;
        self.cursor = Cursor::Free;
        self.select(active, cx);
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.active = i;
        self.scroll.scroll_to_item(i);
        self.drawing = None;
        self.cursor = match (self.cursor, self.lines.get(i)) {
            (Cursor::Pinned(at), Some(line)) => Cursor::Pinned(line.as_of(at.time)),
            _ => Cursor::Free,
        };
        cx.notify();
    }

    fn point(&mut self, next: Cursor, cx: &mut Context<Self>) {
        if self.cursor != next {
            self.cursor = next;
            cx.notify();
        }
    }

    fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        self.held = held;
        self.unfold.to(f32::from(self.flat || self.held), 510., cx);
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.flat = !self.flat;
        self.hold(self.held, cx);
    }

    fn keys(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() || self.lines.is_empty() {
            return;
        }
        let line = &self.lines[self.active];
        let last = self.visits.intervals.len() - 1;
        match e.keystroke.key.as_str() {
            "space" if !e.is_held => self.hold(true, cx),
            "escape" => self.point(Cursor::Free, cx),
            "left" | "right" => {
                let at = line.step(self.cursor, e.keystroke.key == "right");
                self.point(Cursor::Pinned(at), cx);
            }
            "up" | "down" => {
                let next = if e.keystroke.key == "up" {
                    self.active.saturating_sub(1)
                } else {
                    (self.active + 1).min(self.lines.len() - 1)
                };
                if self.active != next {
                    self.select(next, cx);
                }
            }
            "[" if self.index > 0 => self.interval(self.index - 1, cx),
            "]" if self.index < last => self.interval(self.index + 1, cx),
            "h" => self.point(Cursor::Pinned(line.at(line.trace.high)), cx),
            "l" => self.point(Cursor::Pinned(line.at(line.trace.low)), cx),
            "enter" if !e.is_held => {
                let _ = window::show(&self.app, self.chart_route(line));
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn release(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "space" && self.held {
            self.hold(false, cx);
            cx.stop_propagation();
        }
    }

    fn header(&self, p: Palette, compact: bool, cx: &mut Context<Self>) -> Div {
        let span = &self.visits.intervals[self.index];
        let time = |t| if span.to - span.from < 10_000 { precise(t) } else { clock(t) };
        let interval = t!("study.time", from = time(span.from), to = time(span.to));
        let length = self.visits.intervals.len();
        let segmented = |id: &'static str, icon, label: &'static str, flat: bool| {
            let selected = (self.flat || self.held) == flat;
            Button::new(id)
                .small()
                .ghost()
                .icon(icon)
                .accessibility_label(label)
                .tooltip(label)
                .when(!compact, |s| s.label(label))
                .when(selected, |s| s.bg(p.glow.alpha(0.11)).text_color(p.glow))
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.focus(&this.focus, cx);
                    this.flat = flat;
                    this.hold(false, cx);
                }))
        };
        div()
            .px(px(if compact { 12. } else { 22. }))
            .h(px(if compact { 64. } else { 79. }))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(ui::tabular(
                        div()
                            .text_size(px(if compact { 16. } else { 21. }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .overflow_hidden()
                            .child(interval),
                    ))
                    .child(div().text_size(px(12.)).text_color(p.muted).child(t!(
                        "recap.scope",
                        count = self.lines.len(),
                        total = self.visits.intraday
                    ))),
            )
            .when(length > 1 && self.width > if compact { 690. } else { 893. }, |s| {
                s.child(self.history(p, compact, cx))
            })
            .child(
                Button::new("recap-earlier")
                    .ghost()
                    .small()
                    .icon(IconName::ChevronLeft)
                    .disabled(self.index == 0)
                    .accessibility_label(t!("recap.earlier"))
                    .tooltip(t!("recap.earlier"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.interval(this.index.saturating_sub(1), cx);
                    })),
            )
            .child(ui::tabular(
                div()
                    .whitespace_nowrap()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(format!("{} / {length}", self.index + 1)),
            ))
            .child(
                Button::new("recap-later")
                    .ghost()
                    .small()
                    .icon(IconName::ChevronRight)
                    .disabled(self.index + 1 == length)
                    .accessibility_label(t!("recap.later"))
                    .tooltip(t!("recap.later"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.interval((this.index + 1).min(this.visits.intervals.len() - 1), cx);
                    })),
            )
            .child(
                Button::new("recap-refresh")
                    .ghost()
                    .small()
                    .icon(IconName::RefreshCw)
                    .accessibility_label(t!("recap.refresh"))
                    .tooltip(t!("recap.refresh"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.reload(false, cx);
                    })),
            )
            .child(div().bg(p.border).w(px(1.)).h(px(14.)).mx(px(3.)))
            .child(segmented("recap-fold", IconName::Orbit, t!("recap.clock"), false))
            .child(segmented("recap-unfold", IconName::UnfoldHorizontal, t!("recap.line"), true))
    }

    fn empty(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let waiting = self.visits.checkpoint.is_some();
        let can_start = self.visits.ready && !waiting;
        let title = if waiting { t!("recap.waiting") } else { t!("recap.first") };
        let hint = if let Some(time) = self.visits.checkpoint {
            t!("recap.waitingDetail", time = clock(time))
        } else if self.visits.intraday == 0 {
            t!("recap.intraday").to_owned()
        } else {
            t!("recap.intro").to_owned()
        };
        let hold = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                self.prism
                    .element(candlewick_prism::Glass::Mark, p, 1., (-0.32, -0.1))
                    .w(px(252.))
                    .h(px(157.)),
            )
            .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(19.)).child(title))
            .child(
                div()
                    .w(px(414.))
                    .text_center()
                    .line_height(px(21.))
                    .text_color(p.muted)
                    .child(hint),
            );
        hold.when(can_start, |d| {
            d.child(Button::new("recap-start").primary().label(t!("recap.start")).on_click(
                cx.listener(|this, _, _, cx| {
                    if this.app.mark_look() {
                        this.reload(false, cx);
                    }
                }),
            ))
        })
        .when(self.visits.intraday == 0, |d| {
            d.child(
                Button::new("recap-find").primary().label(t!("workspace.addInstrument")).on_click(
                    cx.listener(|this, _, w, cx| {
                        let _ = window::Screen::at(w, cx).search(&this.app);
                    }),
                ),
            )
        })
    }
}

impl Render for Recap {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let compact = self.width < 803. || w.viewport_size().height < px(675.);
        let mut root = div()
            .id("recap")
            .test_support()
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(13.))
            .text_color(p.foreground)
            .on_key_down(cx.listener(Self::keys))
            .on_key_up(cx.listener(Self::release))
            .child(optics::ground(p, (0.35, 0.43)).absolute().inset_0());
        if self.lines.is_empty() {
            return root.child(self.empty(p, cx));
        }
        if self.drawing.as_ref().is_none_or(|drawing| {
            drawing.up != prism::rgb(p.up) || drawing.down != prism::rgb(p.down)
        }) {
            self.drawing =
                Some(self.lines[self.active].project(self.visits.intervals[self.index].to, p));
        }
        let open = self.unfold.frame(w, cx);
        let chart = self.dial(p, open, cx);
        root = root
            .child(self.header(p, compact, cx))
            .child(div().flex_1().min_h_0().flex().child(chart).child(self.ledger(p, compact, cx)))
            .child(self.footer(p, compact, cx));
        root
    }
}
