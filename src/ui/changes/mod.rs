//! A frozen comparison between two local valuations. Only an explicit
//! refresh or a change to the available checkpoints replaces the endpoint.

mod graph;
mod ledger;

use std::{cell::Cell, rc::Rc, sync::Arc};

use crate::{
    app::{App, Topic},
    currency::Currency,
    format, portfolio,
    ui::{
        self,
        chart::labels,
        optics::{self, Tween},
        prism::Prism,
        theme::Palette,
    },
    valuation::{Comparison, Effect, Mark, Part, Reason, Row},
};
use gpui_kit::{
    Bounds, Context, Div, FocusHandle, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, KeyUpEvent, MouseButton, ParentElement as _, Pixels, Render, ScrollStrategy,
    StatefulInteractiveElement as _, Styled, Subscription, Task, TestSupportExt as _,
    UniformListScrollHandle, Window,
    assets::IconName,
    component::{
        Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

/// Only the view settings survive navigation. The two valuations are
/// always read again and follow the user's current privacy settings.
#[derive(Clone, Copy)]
pub(in crate::ui) struct Position {
    pub at: u64,
    unit: Currency,
    effect: Option<Effect>,
    flat: bool,
}

pub struct Changes {
    app: App,
    marks: Vec<Arc<Mark>>,
    now: Arc<Mark>,
    index: usize,
    unit: Currency,
    view: Option<Comparison>,
    revision: u64,
    width: f32,
    focus: FocusHandle,
    effect: Option<Effect>,
    hover: Option<Effect>,
    row: Option<usize>,
    clear: bool,
    held: bool,
    flat: bool,
    angle: Tween,
    lens: Prism,
    area: Rc<Cell<Bounds<Pixels>>>,
    scroll: UniformListScrollHandle,
    _observers: Vec<Task<()>>,
    _activation: Subscription,
}

fn stamp(at: u64) -> String {
    labels::candle_label(at as f64 / 1000., 1, 0)
}

fn ink(p: Palette, effect: Effect) -> Hsla {
    match effect {
        Effect::Price => p.glow,
        Effect::Conversion => p.violet,
        Effect::Amount => p.mint,
        Effect::Scope => p.brass,
    }
}

fn name(effect: Effect) -> &'static str {
    match effect {
        Effect::Price => t!("changes.price"),
        Effect::Conversion => t!("changes.fx"),
        Effect::Amount => t!("changes.size"),
        Effect::Scope => t!("changes.scope"),
    }
}

impl Changes {
    pub fn new(app: App, start: Option<u64>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let activation = cx.observe_window_activation(w, |this: &mut Self, w, cx| {
            if !w.is_window_active() {
                this.hold(false, cx);
                this.clear = false;
            }
        });
        let observers = vec![
            ui::observe(&app, Topic::Locale, cx, |_, _| {}),
            ui::on_change(&app, Topic::Portfolio, cx, |this: &mut Self, cx| {
                let changed = this.app.shared().model().valuations.revision != this.revision;
                if changed || this.now.total.is_none() {
                    this.refresh(false, cx);
                }
            }),
            ui::on_change(&app, Topic::Settings, cx, |this: &mut Self, cx| this.resync(cx)),
            ui::on_change(&app, Topic::Looks, cx, |this: &mut Self, cx| this.resync(cx)),
        ];
        let (marks, now, revision, unit) = {
            let m = app.shared().model();
            (
                m.valuations.history(),
                Arc::new(Mark::read(&m, portfolio::now_ms() as u64)),
                m.valuations.revision,
                m.settings.currency,
            )
        };
        let index = start
            .and_then(|at| marks.iter().rposition(|m| m.at == at))
            .unwrap_or_else(|| marks.len().saturating_sub(1));
        let view = marks.get(index).and_then(|mark| Comparison::between(mark, &now, unit));
        Self {
            app,
            marks,
            now,
            index,
            unit,
            view,
            revision,
            width: 955.,
            focus,
            effect: None,
            hover: None,
            row: None,
            clear: false,
            held: false,
            flat: false,
            angle: Tween::new(0., 1., 590., cx),
            lens: Prism::default(),
            area: Default::default(),
            scroll: UniformListScrollHandle::new(),
            _observers: observers,
            _activation: activation,
        }
    }
    pub(in crate::ui) fn position(&self) -> Option<Position> {
        let at = self.marks.get(self.index)?.at;
        Some(Position { at, unit: self.unit, effect: self.effect, flat: self.flat })
    }

    pub(in crate::ui) fn restore(&mut self, pos: Position, cx: &mut Context<Self>) {
        if self.marks.get(self.index).is_none_or(|m| m.at != pos.at) {
            return;
        }
        self.unit = pos.unit;
        self.effect = pos.effect;
        self.flat = pos.flat;
        self.angle = Tween::fixed(f32::from(!self.flat), cx);
        self.rebuild(cx);
    }

    pub(in crate::ui) fn commands(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("changes.title"));

        d.add(Tap("r"), t!("map.updateEnd"));
        if self.marks.len() > 1 {
            d.add(Pair("[", "]"), t!("map.otherStart"));
        }
        if let Some(v) = &self.view
            && !v.rows.is_empty()
        {
            d.add(Pair("left", "right"), t!("map.factor"));
            d.add(Pair("up", "down"), t!("map.inspect"));
            d.add(Hold("space"), t!("map.flat"));
        }
        d.add(Tap(primary!("0")), t!("workspace.holdings"));
        d
    }

    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if width != self.width {
            self.width = width;
            cx.notify();
        }
    }
    fn resync(&mut self, cx: &mut Context<Self>) {
        if self.app.shared().model().valuations.revision != self.revision {
            self.refresh(false, cx);
        }
    }
    fn refresh(&mut self, latest: bool, cx: &mut Context<Self>) {
        let start = self.marks.get(self.index).map(|m| m.at).filter(|_| !latest);
        {
            let m = self.app.shared().model();
            self.marks = m.valuations.history();
            self.revision = m.valuations.revision;
            self.now = Arc::new(Mark::read(&m, portfolio::now_ms() as u64));
        }
        self.index = start
            .and_then(|at| self.marks.iter().position(|m| m.at == at))
            .unwrap_or_else(|| self.marks.len().saturating_sub(1));
        self.rebuild(cx);
    }
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.view = self
            .marks
            .get(self.index)
            .and_then(|mark| Comparison::between(mark, &self.now, self.unit));
        self.select(self.effect, cx);
    }
    fn mark(&mut self, cx: &mut Context<Self>) {
        if self.app.shared().model().mark_value(portfolio::now_ms() as u64) {
            self.app.notify(Topic::Looks);
        }
        self.refresh(true, cx);
    }
    fn discard(&mut self, cx: &mut Context<Self>) {
        if self.clear {
            self.app.shared().model().valuations.clear();
            self.app.notify(Topic::Looks);
            self.refresh(true, cx);
        } else {
            self.clear = true;
            cx.notify();
        }
    }
    fn select(&mut self, effect: Option<Effect>, cx: &mut Context<Self>) {
        self.clear = false;
        self.effect = effect;
        self.row = None;
        if let Some(view) = &mut self.view {
            view.sort(effect);
        }
        self.scroll = UniformListScrollHandle::new();
        cx.notify();
    }
    fn choose(&mut self, effect: Effect, cx: &mut Context<Self>) {
        let selected = (self.effect != Some(effect)).then_some(effect);
        self.select(selected, cx);
    }
    fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        self.held = held;
        self.angle.to(f32::from(!held && !self.flat), 350., cx);
        cx.notify();
    }
    fn keys(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" => {
                if self.clear {
                    self.clear = false;
                } else if self.row.is_some() {
                    self.row = None;
                } else {
                    self.select(None, cx);
                }
            }
            "r" if !e.is_held => self.refresh(false, cx),
            "space" if !e.is_held => self.hold(true, cx),
            "[" if self.index > 0 => {
                self.index -= 1;
                self.rebuild(cx);
            }
            "]" if self.index + 1 < self.marks.len() => {
                self.index += 1;
                self.rebuild(cx);
            }
            "left" | "right" => {
                let i = self.effect.map_or(0, |k| k as usize + 1);
                let next = (i + if e.keystroke.key == "left" { 4 } else { 1 }) % 5;
                self.select(next.checked_sub(1).map(|n| Effect::ALL[n]), cx);
            }
            "up" | "down"
                if let Some(view) = &self.view
                    && !view.rows.is_empty() =>
            {
                let last = view.rows.len() - 1;
                let next = match (self.row, e.keystroke.key == "up") {
                    (Some(i), true) => i.saturating_sub(1),
                    (Some(i), false) => (i + 1).min(last),
                    (None, true) => last,
                    (None, false) => 0,
                };
                self.row = Some(next);
                self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
            }
            _ => return,
        }
        cx.notify();
        cx.stop_propagation();
    }
    fn release(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.held && e.keystroke.key == "space" {
            self.hold(false, cx);
        }
    }
    fn tools(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().items_center().mx(px(17.)).flex_shrink_0().h(px(44.)).gap_1();
        let n = self.marks.len();
        if n > 0 {
            let arrow = |prev: bool,
                         id: &'static str,
                         icon: IconName,
                         enabled: bool,
                         label: &'static str| {
                Button::new(id)
                    .ghost()
                    .small()
                    .icon(icon)
                    .disabled(!enabled)
                    .tooltip(label)
                    .accessibility_label(label)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        if prev {
                            this.index = this.index.saturating_sub(1);
                        } else if this.index + 1 < this.marks.len() {
                            this.index += 1;
                        }
                        this.rebuild(cx);
                    }))
            };
            row = row
                .child(arrow(
                    true,
                    "changes-earlier",
                    IconName::ChevronLeft,
                    self.index > 0,
                    t!("changes.earlier"),
                ))
                .child(ui::tabular(div().text_size(px(11.)).text_color(p.muted).child(format!(
                    "{} / {}",
                    self.index + 1,
                    n
                ))))
                .child(arrow(
                    false,
                    "changes-later",
                    IconName::ChevronRight,
                    self.index + 1 < n,
                    t!("changes.later"),
                ));
        }
        row = row.child(
            Button::new("changes-keep")
                .small()
                .ghost()
                .icon(IconName::Pin)
                .label(t!("changes.start"))
                .disabled(self.now.total.is_none())
                .tooltip(t!("changes.keepHint"))
                .on_click(cx.listener(|this, _, w, cx| {
                    w.focus(&this.focus, cx);
                    this.mark(cx);
                })),
        );
        if n > 0 {
            row = row.child(
                Button::new("changes-erase")
                    .small()
                    .ghost()
                    .icon(IconName::Eraser)
                    .tooltip(t!("changes.clearHint"))
                    .accessibility_label(t!("changes.clearHint"))
                    .when(self.clear, |b| b.label(t!("changes.erase")).text_color(p.amber))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.discard(cx);
                    })),
            );
        }
        row = row.child(div().flex_1().min_w_0());
        let wide = self.width > 750.;
        for unit in Currency::ALL {
            let selected = self.view.as_ref().map_or(self.unit, |c| c.unit) == unit;
            let possible = |m: &Mark| m.rates.valuation(unit).currency == unit;
            row = row.child(
                Button::new(format!("changes-{}", unit.code()))
                    .ghost()
                    .xsmall()
                    .disabled(
                        !possible(&self.now)
                            || self.marks.get(self.index).is_some_and(|m| !possible(m)),
                    )
                    .label(unit.code())
                    .tooltip(t!("changes.units"))
                    .when(selected, |b| b.bg(p.glow.opacity(0.10)).text_color(p.glow))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.unit = unit;
                        this.rebuild(cx);
                    })),
            );
        }
        row.child(div().mx_1().h(px(16.)).w(px(1.)).bg(p.border))
            .child(
                Button::new("changes-flat")
                    .small()
                    .ghost()
                    .icon(if self.flat { IconName::Layers } else { IconName::ChartNoAxesGantt })
                    .tooltip(t!("changes.flatten"))
                    .accessibility_label(t!("changes.flatten"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.flat = !this.flat;
                        this.hold(false, cx);
                    })),
            )
            .child(
                Button::new("changes-refresh")
                    .small()
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .tooltip(t!("changes.refresh"))
                    .accessibility_label(t!("changes.refresh"))
                    .when(wide, |b| b.label(t!("changes.refresh")))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.refresh(false, cx);
                    })),
            )
    }
}

impl Changes {
    fn readout(&self, v: &Comparison, p: Palette, compact: bool) -> Div {
        let start = &self.marks[self.index];
        let decimals = v.unit.decimals();
        let change = v.steps.iter().sum::<f64>();
        let total = format::signed(change, decimals);
        let caption = if v.partial { t!("changes.partial") } else { t!("changes.valued") };
        let anchor = |which: usize, point: &Mark| {
            let value = format::price(v.values[which], decimals);
            let tick = stamp(point.at);
            let size = if self.width < 740. || value.len() > 12 { 16. } else { 20. };
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(div().text_color(p.muted).text_size(px(11.5)).truncate().child(tick))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(size))
                        .truncate()
                        .child(value),
                )
        };
        ui::tabular(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(15.))
                .mx(px(22.))
                .h(px(if compact { 59. } else { 77. }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(if v.partial { p.brass } else { p.muted })
                                .truncate()
                                .child(format!("{caption}   ·   {}", v.unit.code())),
                        )
                        .child(
                            div()
                                .text_size(px(if self.width < 740. || total.len() > 13 {
                                    19.
                                } else {
                                    26.
                                }))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.movement(Some(change)))
                                .truncate()
                                .child(total),
                        ),
                )
                .child(div().w(px(1.)).h(px(34.)).bg(p.border))
                .child(anchor(0, start))
                .child(div().text_color(p.faint).child("→"))
                .child(anchor(1, &self.now)),
        )
    }

    fn footer(&self, v: &Comparison, p: Palette) -> impl IntoElement + use<> {
        let mut notices = vec![];
        if v.unit != self.unit {
            notices.push(t!("changes.fallback"));
        }
        if v.cached_rates {
            notices.push(t!("changes.rateCache"));
        }
        if v.contracts {
            notices.push(t!("changes.margin"));
        }
        notices.push(t!("changes.net"));
        let text = notices.join("   ·   ");
        let mut tip = format!("{}  {}", text, t!("changes.rounding"));
        for (m, rate) in [(&self.marks[self.index], v.rates[0]), (&self.now, v.rates[1])] {
            if let Some(s) = m.rates.snapshot.as_ref() {
                tip.push_str(&format!(
                    "   /   {}    1 USD = {} {}",
                    s.date,
                    format::amount(rate),
                    v.unit.code()
                ));
            }
        }
        div()
            .id("changes-note")
            .mx(px(20.))
            .flex()
            .items_center()
            .gap_3()
            .h(px(34.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(p.border)
            .text_size(px(11.))
            .text_color(p.muted)
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            .child(div().flex_1().min_w_0().truncate().child(text))
            .child(div().flex_shrink_0().text_color(p.faint).child(t!("changes.local")))
    }
}

impl Render for Changes {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let compact = w.viewport_size().height < px(650.);
        let root = div()
            .id("valuation-changes")
            .test_support()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .text_size(px(13.))
            .text_color(p.foreground)
            .on_key_down(cx.listener(Self::keys))
            .on_key_up(cx.listener(Self::release))
            .child(optics::ground(p, (0.42, 0.32)).absolute().inset_0())
            .child(self.tools(p, cx));
        if let Some(v) = &self.view {
            return root
                .child(self.readout(v, p, compact))
                .child(self.graph(v, p, w, cx))
                .child(self.ledger(v, p, compact, cx))
                .child(self.footer(v, p));
        }
        let available = self.now.total.is_some();
        root.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_3()
                .px_6()
                .pb_6()
                .child(
                    div().flex_1().min_h_0().max_h(px(235.)).w(px(360.)).child(
                        self.lens
                            .element(candlewick_prism::Glass::Mark, p, 1., (-0.27, 0.26))
                            .size_full(),
                    ),
                )
                .child(
                    div().font_weight(FontWeight::MEDIUM).text_size(px(20.)).child(if available {
                        t!("changes.empty")
                    } else {
                        t!("changes.noValue")
                    }),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .text_center()
                        .whitespace_normal()
                        .max_w(px(450.))
                        .child(if self.app.shared().model().settings.cover_balances {
                            t!("changes.protected")
                        } else {
                            t!("changes.source")
                        }),
                )
                .when(available, |s| {
                    s.child(
                        Button::new("changes-begin")
                            .icon(IconName::Pin)
                            .label(t!("changes.start"))
                            .primary()
                            .on_click(cx.listener(|this, _, w, cx| {
                                w.focus(&this.focus, cx);
                                this.mark(cx);
                            })),
                    )
                }),
        )
    }
}
