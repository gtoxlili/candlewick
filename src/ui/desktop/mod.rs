//! A quote detached from the watchlist. A real observation remains the
//! reference until the user explicitly takes another one. There is no
//! separate stream, background animation, polling timer or persistence.

mod link;
mod plot;

use gpui_kit::{
    Bounds, Context, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Render,
    StatefulInteractiveElement as _, Styled, Task, TestSupportExt as _, Window, WindowControlArea,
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
use std::{cell::Cell, rc::Rc};

use crate::{
    app::{App, Topic},
    format,
    market::AssetClass,
    model::{Instrument, Model, Quote, Session},
    tape::{STEP, Sample, Ticket, Trace},
    ui::{
        self,
        chart::labels,
        optics,
        theme::Palette,
        watch::{self, Row},
    },
    window::{self, Route},
};

pub const WIDTH: f32 = 318.;
pub const HEIGHT: f32 = 148.;

#[derive(Clone)]
pub(crate) struct Start {
    pub item: Instrument,
    anchor: Sample,
    nav_date: Option<f64>,
    earlier: bool,
}
impl Start {
    pub fn from_row(row: &Row, point: Option<Sample>) -> Option<Self> {
        if row.stale {
            return None;
        }
        let mut start = Self::current(&row.instrument, row.quote?)?;
        if let Some(earlier) = point {
            start.anchor = earlier;
            start.earlier = true;
        }
        Some(start)
    }

    pub fn current(item: &Instrument, q: Quote) -> Option<Self> {
        let at = q.time.received as u64;
        if at == 0 || !crate::alerts::valid_price(q.last) {
            return None;
        }
        let nav = item.metadata().asset_class == AssetClass::Fund;
        Some(Self {
            item: item.clone(),
            anchor: Sample { at, price: q.last, gap: false },
            nav_date: if nav { q.time.source } else { None },
            earlier: false,
        })
    }
    pub fn show(self, app: &App, w: &Window, cx: &gpui_kit::App) -> bool {
        window::keep(app, self, w.display(cx).map(|d| d.id())).is_ok()
    }
}

/// Coalesced quote notifications cover every feed. An unrelated symbol
/// must not clone the trace or redraw a passive desktop window.
#[derive(Clone, Copy, PartialEq)]
struct State {
    price: Option<f64>,
    slot: u64,
    source: Option<f64>,
    session: Option<Session>,
    stale: bool,
    lost: bool,
    revision: Option<u64>,
}
impl State {
    fn read(m: &Model, item: &Instrument, id: &str, ticket: Option<Ticket>) -> Self {
        let q = m.quotes.get(id);
        let revision = ticket.and_then(|t| m.tape.strip_revision(id, t));
        Self {
            price: q.map(|q| q.last),
            slot: q.map_or(0, |q| q.time.received as u64 / STEP),
            source: q.filter(|_| !item.provider.is_exchange()).and_then(|q| q.time.source),
            session: q.and_then(|q| q.session),
            stale: m.current_quote(item, id).is_none(),
            lost: ticket.is_some() && revision.is_none(),
            revision,
        }
    }
}

pub(crate) struct Desk {
    app: App,
    id: String,
    start: Start,
    ticket: Option<Ticket>,
    nav: bool,
    state: State,
    quote: Option<Quote>,
    trace: Option<Trace>,
    // Hovered readings are copied, not subscripts into a live buffer.
    hover: Option<Sample>,
    held: Option<Sample>,
    link: Option<link::Link>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    armed: bool,
    reveal: optics::Reveal,
    _events: Vec<Task<()>>,
    _quotes: gpui_kit::Subscription,
}

impl Drop for Desk {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket {
            self.app.shared().model().tape.release(&self.id, ticket);
        }
    }
}

impl Desk {
    #[cfg(test)]
    pub(crate) fn has_trail(&self) -> bool {
        self.trace.is_some()
    }

    pub fn new(app: App, start: Start, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let mut events = ui::setup(&app, w, cx);
        Self::subscribe(cx);
        let quotes =
            ui::while_visible(&app, Topic::Quotes, w, cx, |this, cx| this.refresh(false, cx));
        events.push(ui::observe_in(&app, Topic::Settings, w, cx, |this: &mut Self, w, cx| {
            let next = this.app.shared().model().settings.instrument(&this.id).cloned();
            if let Some(item) = next {
                this.start.item = item;
                this.refresh(true, cx);
            } else {
                w.remove_window();
            }
        }));
        events.push(ui::observe(&app, Topic::Locale, cx, |_, _| {}));
        let id = start.item.id();
        let nav = start.item.metadata().asset_class == AssetClass::Fund;
        let (ticket, state, quote, trace) = {
            let mut m = app.shared().model();
            let ticket = m.tape.keep(&id, start.anchor);
            let state = State::read(&m, &start.item, &id, ticket);
            let trace = ticket.and_then(|ticket| m.tape.retained(&id, ticket));
            (ticket, state, m.quotes.get(&id).copied(), trace)
        };
        Self {
            app,
            id,
            start,
            ticket,
            state,
            nav,
            quote,
            trace,
            hover: None,
            held: None,
            link: None,
            bounds: Default::default(),
            focus,
            armed: false,
            reveal: optics::Reveal::start(cx),
            _events: events,
            _quotes: quotes,
        }
    }

    pub fn restart(&mut self, start: Start, cx: &mut Context<Self>) {
        debug_assert_eq!(self.id, start.item.id());
        self.ticket = self.app.shared().model().tape.keep(&self.id, start.anchor);
        self.start = start;
        self.relay(false, cx);
        self.link = None;
        self.hover = None;
        self.held = None;
        self.reveal = optics::Reveal::start(cx);
        self.refresh(true, cx);
    }

    fn refresh(&mut self, force: bool, cx: &mut Context<Self>) {
        let m = self.app.shared().model();
        let state = State::read(&m, &self.start.item, &self.id, self.ticket);
        if !force && self.state == state {
            return;
        }
        self.trace = self.ticket.and_then(|t| m.tape.retained(&self.id, t));
        self.quote = m.quotes.get(&self.id).copied();
        self.state = state;
        if state.lost {
            self.relay(false, cx);
            self.link = None;
            self.held = None;
            self.hover = None;
        }
        drop(m);
        cx.notify();
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        let q = self.app.shared().model().current_quote(&self.start.item, &self.id);
        if let Some(start) = q.and_then(|q| Start::current(&self.start.item, q)) {
            self.restart(start, cx);
        }
    }

    pub(in crate::ui) fn bookmark(&self) -> Option<ui::chart::Bookmark> {
        use ui::chart::Bookmark;
        if self.state.lost {
            return None;
        }
        let start = self.start.anchor;
        if self.nav {
            let quote = self.quote.filter(|_| !self.state.stale)?;
            return Bookmark::publications(
                &self.start.item,
                self.start.nav_date,
                start.price,
                quote,
            );
        }
        let newest = || self.trace.as_ref()?.points.last().copied();
        if let Some(link) = self.link {
            // Shift temporarily makes the shared observation the baseline.
            // A missing peer has no observation to hand to the chart.
            return Bookmark::receipts(link.point?, newest()?);
        }
        let last = self.held.or(self.hover).or_else(newest).unwrap_or(start);
        Bookmark::receipts(start, last)
    }

    fn open(&self, new: bool, w: &Window, cx: &gpui_kit::App) {
        let route = Route::Instrument(self.start.item.clone(), self.bookmark());
        let _ = window::Screen::at(w, cx).show(&self.app, route, new);
    }

    fn step(&mut self, forward: bool, _: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = &self.trace else { return };
        let last = data.points.len() - 1;
        let idx = match self.held.or(self.hover) {
            Some(pt) if forward => data.points.partition_point(|s| s.at <= pt.at).min(last),
            Some(pt) => data.points.partition_point(|s| s.at < pt.at).saturating_sub(1),
            None if forward => 0,
            None => last,
        };
        self.held = Some(data.points[idx]);
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" if self.held.is_some() => {
                self.held = None;
                self.hover = None;
            }
            "escape" => w.remove_window(),
            "enter" if !e.is_held => self.open(false, w, cx),
            "r" if !e.is_held => self.reset(cx),
            "h" | "l" if let Some(data) = &self.trace => {
                let index = if e.keystroke.key == "h" { data.high } else { data.low };
                self.held = Some(data.points[index]);
            }
            "left" | "right" if self.trace.is_some() => {
                self.step(e.keystroke.key == "right", w, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn handle(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let item = &self.start.item;
        let name = if item.provider.is_exchange() { item.pair_label() } else { item.short_label() };
        let mut source = item.provider.name().to_string();
        if let Some(session) = self.state.session {
            source.push_str(" · ");
            source.push_str(session.label());
        }
        let grip = div()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(6.))
            .items_center()
            .window_control_area(WindowControlArea::Drag)
            .cursor(if self.armed {
                gpui_kit::CursorStyle::ClosedHand
            } else {
                gpui_kit::CursorStyle::OpenHand
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, _| this.armed = true),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.armed = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.armed = false))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, _| {
                if std::mem::take(&mut this.armed)
                    && e.pressed_button == Some(MouseButton::Left)
                    && !cfg!(windows)
                {
                    w.start_window_move();
                }
            }))
            .child(
                optics::plate(move |g, _| {
                    for x in [1., 4.] {
                        for y in [2., 5., 8.] {
                            g.dot((x, y), 0.75, p.faint);
                        }
                    }
                })
                .w(px(6.))
                .h(px(10.))
                .flex_shrink_0(),
            )
            .child(
                div()
                    .min_w_0()
                    .max_w(px(130.))
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(
                div().min_w_0().text_color(p.faint).text_size(px(10.5)).truncate().child(source),
            );
        let icon = |id, which, hint: &'static str| {
            Button::new(id).xsmall().ghost().icon(which).tooltip(hint).accessibility_label(hint)
        };
        div()
            .flex()
            .h(px(29.))
            .items_center()
            .gap(px(3.))
            .child(grip)
            .child(
                icon("desk-reset", IconName::Crosshair, t!("desk.restart"))
                    .disabled(self.state.stale)
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.reset(cx);
                    })),
            )
            .child(icon("desk-open", IconName::ArrowUpRight, t!("desk.chart")).on_click(
                cx.listener(|this, e: &gpui_kit::ClickEvent, w, cx| {
                    this.open(e.modifiers().secondary(cx), w, cx)
                }),
            ))
            .child(
                icon("desk-close", IconName::Close, t!("desk.close"))
                    .on_click(|_, w, _| w.remove_window()),
            )
    }
}

fn stamp(at: u64) -> String {
    labels::candle_label(at as f64 / 1000., 1, 0)
}

impl Desk {
    fn price(&self, price: f64) -> String {
        let places = format::decimals(price, self.start.item.decimals);
        format::price(price, places)
    }
    fn awaiting_nav(&self) -> bool {
        self.quote.is_none_or(|q| {
            q.time.source == self.start.nav_date && q.last == self.start.anchor.price
        })
    }

    fn published(&self, at: Option<f64>) -> String {
        if let crate::market::PriceKind::Nav { utc_offset } = self.start.item.metadata().price_kind
            && let Some(ms) = at.filter(|n| *n > 0.)
        {
            labels::candle_label(ms / 1000., 86400, utc_offset)
        } else {
            "—".into()
        }
    }

    fn details(&self) -> String {
        let mut text =
            vec![self.start.item.pair_label(), self.start.item.provider.name().to_owned()];
        if let Some(q) = self.quote {
            text.push(watch::quote_stamp(&self.start.item, q));
        }
        text.push(if self.nav { t!("desk.nav") } else { t!("desk.local") }.to_owned());
        if !self.nav {
            text.push(t!("desk.sync").to_owned());
        }
        if self.start.earlier {
            text.push(t!("desk.earlier").to_owned());
        }
        if let Some(trace) = &self.trace {
            for (idx, high) in [(trace.high, true), (trace.low, false)] {
                let pt = trace.points[idx];
                let label = if high { t!("watch.rangeHigh") } else { t!("watch.rangeLow") };
                text.push(format!("{label}   {}   {}", self.price(pt.price), stamp(pt.at)));
            }
            if trace.interrupted {
                text.push(t!("desk.gap").to_owned());
            }
        }
        text.join("\n")
    }
}

impl Render for Desk {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let mark = self.link.and_then(|link| link.point).unwrap_or(self.start.anchor);
        let current = self.link.map_or(self.held.or(self.hover), |link| link.point);
        let missing = self.link.is_some() && current.is_none();
        let chosen = self.link.is_none() && current.is_some();
        let stale = self.state.stale;
        let value =
            current.filter(|_| chosen).map(|p| p.price).or(self.state.price).filter(|_| !missing);
        let waiting = self.nav && self.awaiting_nav();
        let pct = value
            .filter(|_| {
                chosen
                    || (!(stale || self.state.lost || waiting)
                        && (self.nav || self.trace.is_some()))
            })
            .and_then(|last| format::change_pct(last, mark.price));
        let ink = pct.map_or(p.faint, |v| p.measured(v));
        let price = value.map_or_else(|| "—".to_owned(), |q| self.price(q));
        let font = if price.len() <= 13 {
            24.
        } else if price.len() <= 17 {
            18.
        } else {
            14.
        };
        let delta = if missing {
            t!("watch.noSample").to_owned()
        } else if stale && !chosen {
            t!("watch.old").to_owned()
        } else if waiting {
            t!("watch.awaitNav").to_owned()
        } else if self.state.lost {
            t!("desk.reset").to_owned()
        } else {
            pct.map_or_else(|| "—".into(), format::measured_pct)
        };
        let origin = if self.state.lost {
            String::new()
        } else if missing {
            "—".into()
        } else {
            self.price(mark.price)
        };
        let begin = if self.state.lost {
            t!("desk.clock").to_owned()
        } else if let Some(link) = self.link.filter(|_| missing) {
            stamp(link.at)
        } else if self.nav {
            self.published(self.start.nav_date)
        } else {
            stamp(mark.at)
        };
        let end = if let Some(pt) = current.filter(|_| chosen) {
            stamp(pt.at)
        } else if missing || waiting {
            "—".into()
        } else if self.nav {
            self.published(self.quote.and_then(|q| q.time.source))
        } else {
            self.quote.map(|q| stamp(q.time.received as u64)).unwrap_or_else(|| "—".into())
        };
        let detail = self.details();
        let phase = self.reveal.phase(465., w, cx);
        ui::tabular(
            div()
                .id("desk")
                .role(gpui_kit::Role::Group)
                .aria_label(format!(
                    "{}  {}",
                    self.start.item.pair_label(),
                    self.start.item.provider.name()
                ))
                .test_support()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::key))
                .on_modifiers_changed(cx.listener(Self::modifiers))
                .size_full()
                .relative()
                .overflow_hidden()
                .rounded(px(15.))
                .border_1()
                .border_color(if self.link.is_some() { p.brass.opacity(0.84) } else { p.rim })
                .bg(p.background.alpha(if p.dark { 0.76 } else { 0.85 }))
                .child(optics::ground(p, (0.84, 0.62)).absolute().inset_0())
                .flex()
                .flex_col()
                .text_size(px(12.))
                .text_color(p.foreground)
                .px(px(12.))
                .pt(px(3.))
                .pb(px(6.))
                .child(self.handle(p, cx))
                .child(
                    div()
                        .id("desk-price")
                        .role(gpui_kit::Role::Label)
                        .aria_value(format!(
                            "{price} {}  {delta}   {begin} {origin}  →  {end}",
                            self.start.item.quote
                        ))
                        .aria_description(detail.clone())
                        .test_support()
                        .h(px(31.))
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(font))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if chosen {
                                    p.brass
                                } else if stale {
                                    p.muted
                                } else {
                                    p.foreground
                                })
                                .child(price),
                        )
                        .child(
                            div()
                                .max_w(px(129.))
                                .text_size(px(if delta.len() > 10 { 11.5 } else { 16. }))
                                .truncate()
                                .text_color(if stale && !chosen || self.state.lost {
                                    p.amber
                                } else {
                                    ink
                                })
                                .child(delta),
                        ),
                )
                .child(self.plot(p, current, phase, cx))
                .child(
                    div()
                        .h(px(19.))
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .text_size(px(10.5))
                        .child(div().text_color(p.brass).child(begin))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(if self.link.is_some() { p.brass } else { p.muted })
                                .child(origin),
                        )
                        .when(self.trace.as_ref().is_some_and(|t| t.interrupted), |b| {
                            b.child(
                                div()
                                    .id("desk-gap")
                                    .test_support()
                                    .text_color(p.amber)
                                    .text_size(px(10.))
                                    .child(t!("desk.break")),
                            )
                        })
                        .when(self.link.is_some(), |b| {
                            b.child(
                                div()
                                    .id(if missing { "desk-sync-missing" } else { "desk-sync" })
                                    .test_support()
                                    .flex()
                                    .items_center()
                                    .child(
                                        gpui_kit::component::Icon::new(IconName::Crosshair)
                                            .size(px(12.))
                                            .text_color(p.brass),
                                    ),
                            )
                        })
                        .when(self.held.is_some() && self.link.is_none(), |b| {
                            b.child(
                                gpui_kit::component::Icon::new(IconName::Pin)
                                    .size(px(11.))
                                    .text_color(p.brass),
                            )
                        })
                        .child(
                            div()
                                .text_color(if chosen {
                                    p.brass
                                } else if stale {
                                    p.amber
                                } else {
                                    p.muted
                                })
                                .child(end),
                        ),
                ),
        )
    }
}
