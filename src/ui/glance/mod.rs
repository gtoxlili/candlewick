//! Transient panel at the system bar. All readings belong to the existing
//! subscriptions. Only explicit historical inspection requests more data.

mod account;
mod aim;
mod arrival;
mod controls;
mod dial;
mod field;
mod focus;
mod keys;
mod layout;
mod local;
mod minute;
mod observations;
mod rack;
mod reading;
mod receipt;
pub(in crate::ui) mod rewind;
mod solo;
mod strip;
mod trace;
mod wallet;

use account::{Account, Peek};
use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    AnyElement, AppContext as _, Bounds, ClickEvent, Context, CursorStyle, Div, FocusHandle,
    FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, ScrollHandle,
    ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled, Subscription, Task,
    TestSupportExt as _, UniformListScrollHandle, Window,
    assets::IconName,
    component::{
        Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    app::{App, Topic},
    bar, format,
    market::AssetClass,
    ui::{
        self,
        optics::{self, Reveal},
        prism::{Gauge, Pose, Prism, Shutter},
        theme::Palette,
        ticker,
        watch::{self, Row, Watch},
    },
    window::{self, Route},
};

pub const WIDTH: f32 = 440.;
const ROW: f32 = 46.;
const HEIGHT: f32 = 210.;
const INSET: f32 = 18.;

pub fn height(app: &App) -> f32 {
    let model = app.shared().model();
    let count = model.settings.watchlist.len();
    layout::height(
        count,
        model.has_holdings(),
        model.has_holdings() || model.manual.error.is_some(),
    )
}

struct Drag {
    origin: Point<Pixels>,
    moved: bool,
    angles: (f32, f32),
}

pub struct Glance {
    app: App,
    screen: window::Screen,
    watch: Watch,
    space: layout::Space,
    ticker: ticker::Ticker,
    keymap: ui::keymap::State,
    account: Account,
    wallet: wallet::Wallet,
    rewind: Option<rewind::Viewer>,
    minute: Option<minute::Reader>,
    arm: Option<dial::Arm>,
    dial: Option<dial::Reader>,
    grip: Option<rack::Grip>,
    rack: Option<rack::Reader>,
    aim: Option<aim::Dial>,
    acknowledged: Option<(String, Task<()>)>,
    pulling: Option<Point<Pixels>>,
    #[cfg(feature = "test-support")]
    replay: Option<rewind::Replay>,
    hours: Option<(gpui_kit::Entity<ui::hours::Hours>, Subscription)>,
    selected: Option<String>,
    since: bool,
    /// An instant on the shared local clock, never an interpolated price.
    cursor: Option<observations::Cursor>,
    probing: optics::Tween,
    pinned: Option<trace::Capture>,
    trace_bounds: Rc<Cell<Bounds<Pixels>>>,
    gauge_bounds: Rc<Cell<Bounds<Pixels>>>,
    strip_bounds: Rc<Cell<Bounds<Pixels>>>,
    fan: Prism,
    dragging: Option<Drag>,
    angles: (f32, f32),
    lens: Prism,
    coating: Prism,
    entered: Reveal,
    changed: Option<Shutter>,
    turning: bool,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    _observers: Vec<Task<()>>,
    _activation: Subscription,
}

use super::access::Measure as _;
use candlewick_prism::sweep::REST;
use gpui_kit::Role;

impl Glance {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut observers = ui::setup(&app, window, cx);
        observers.extend([Topic::Quotes, Topic::Settings, Topic::Locale, Topic::Alerts].map(
            |topic| {
                ui::on_change(&app, topic, cx, move |this: &mut Self, _cx| {
                    if (this.hours.is_some()
                        || this.minute.is_some()
                        || this.dial.is_some()
                        || this.rack.is_some())
                        && matches!(topic, Topic::Quotes | Topic::Alerts)
                    {
                        return;
                    }
                    _cx.notify();
                    let empty = this.awaiting();
                    this.watch = Watch::read(&this.app);
                    if empty && !this.awaiting() {
                        this.changed = None;
                        this.entered = Reveal::start(_cx);
                    }
                    if this.watch.last_look.is_none() {
                        this.since = false;
                    }
                    if matches!(topic, Topic::Settings)
                        && let Some(active) = &this.rewind
                        && this.watch.rows.get(this.active()).is_none_or(|r| r.id != active.id)
                    {
                        this.rewind = None;
                    }
                    if matches!(topic, Topic::Settings) {
                        this.grip = None;
                        this.rack = None;
                        this.minute = None;
                        this.arm = None;
                        this.dial = None;
                        if this.aim.as_ref().is_some_and(|dial| {
                            this.watch.rows.get(this.active()).is_none_or(|r| r.id != dial.id)
                        }) {
                            this.aim = None;
                        }
                        this.pulling = None;
                    }
                    if matches!(topic, Topic::Settings | Topic::Locale) {
                        this.ticker.reset();
                        this.account = Account::read(&this.app, None);
                    }
                })
            },
        ));
        observers.push(ui::closes::on_source(&app, cx, |this, source, cx| {
            this.history_access(source, cx);
            this.minute_access(source, cx);
            this.dial_access(source, cx);
            this.rack_access(source, cx);
        }));
        observers.push(ui::on_change(&app, Topic::Portfolio, cx, |this, cx| {
            if this.hours.is_some() {
                return;
            }
            cx.notify();
            this.account = Account::read(&this.app, this.account.peek());
        }));
        let activation = cx.observe_window_activation(window, |_, window, _| {
            if !window.is_window_active() {
                window.remove_window();
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let watch = Watch::read(&app);
        let account = Account::read(&app, None);
        let since = watch.last_look.is_some();
        let scroll = UniformListScrollHandle::new();
        if let Some(i) = watch.rows.iter().position(|r| r.pinned) {
            scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        let pinned = account.shown().is_some()
            && (watch.rows.is_empty() || app.shared().model().settings.holdings_in_bar);
        Self {
            screen: window::Screen::at(window, cx),
            app,
            watch,
            space: layout::Space::fit(
                f32::from(window.viewport_size().width),
                f32::from(window.viewport_size().height),
                0,
                false,
            ),
            ticker: Default::default(),
            keymap: Default::default(),
            account,
            wallet: wallet::Wallet::new(pinned, cx),
            rewind: None,
            minute: None,
            dial: None,
            grip: None,
            rack: None,
            arm: None,
            aim: None,
            acknowledged: None,
            pulling: None,
            #[cfg(feature = "test-support")]
            replay: None,
            hours: None,
            selected: None,
            since,
            cursor: None,
            probing: optics::Tween::fixed(0., cx),
            pinned: None,
            trace_bounds: Default::default(),
            gauge_bounds: Default::default(),
            strip_bounds: Default::default(),
            fan: Prism::default(),
            dragging: None,
            angles: REST,
            lens: Prism::default(),
            coating: Prism::default(),
            entered: Reveal::start(cx),
            changed: None,
            turning: false,
            focus,
            scroll,
            _observers: observers,
            _activation: activation,
        }
    }

    /// A press on a specific bar candle takes precedence over the pinned
    /// total. Resolve by id in case the user just reordered the watchlist.
    pub(crate) fn at_watch(mut self, id: Option<String>) -> Self {
        if let Some(id) = id
            && let Some(i) = self.watch.rows.iter().position(|row| row.id == id)
        {
            self.wallet.visible = false;
            self.selected = Some(id);
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        self
    }

    pub(in crate::ui) fn active(&self) -> usize {
        let items = &self.watch.rows;
        self.selected
            .as_ref()
            .and_then(|id| items.iter().position(|item| &item.id == id))
            .or_else(|| items.iter().position(|item| item.pinned))
            .unwrap_or(0)
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if index == self.active() {
            return;
        }
        let previous = self.watch.rows.get(self.active()).map(|row| row.cut);
        if let Some(row) = self.watch.rows.get(index) {
            self.cursor = None;
            if self.pinned.is_none() {
                self.probing.to(0., 345., cx);
            }
            self.selected = Some(row.id.clone());
            self.changed = previous.map(|cut| Shutter::select(self.changed, cut, cx));
            cx.notify();
        }
    }

    fn show_hours(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use ui::hours::{Event, Hours, Target};
        let target = self
            .watch
            .rows
            .get(self.active())
            .map(|r| Target::item(&r.instrument))
            .unwrap_or_default();
        let hours = cx.new(|cx| Hours::new(self.app.clone(), target, true, window, cx));
        let nav = cx.subscribe_in(&hours, window, |this, _, event: &Event, w, cx| match event {
            Event::Return => {
                this.hours = None;
                this.watch = Watch::read(&this.app);
                this.ticker.reset();
                this.account = Account::read(&this.app, None);
                w.focus(&this.focus, cx);
                this.entered = Reveal::start(cx);
                this.changed = None;
                cx.notify();
            }
            Event::Expand(target, new) => this.open(Route::Hours(*target), *new, w),
        });
        self.hours = Some((hours, nav));
        self.dragging = None;
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.rack.is_some() {
            self.rack_key(event, window, cx);
            return;
        }
        self.grip = None;
        let primary = event.keystroke.modifiers.secondary(cx);
        let active = self.active();
        if self.account.covered()
            && !event.keystroke.modifiers.modified()
            && event.keystroke.key == "v"
        {
            if !event.is_held {
                self.reveal(Peek::Keyboard, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.account.peek().is_some() && event.keystroke.key != "escape" {
            cx.stop_propagation();
            return;
        }
        if !event.keystroke.modifiers.modified() && event.keystroke.key == "t" {
            if !event.is_held {
                self.show_hours(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.account.shown().is_some()
            && !event.keystroke.modifiers.modified()
            && event.keystroke.key == "p"
        {
            if !event.is_held {
                self.toggle_wallet(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.wallet.visible && self.wallet_input(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        match event.keystroke.key.as_str() {
            "w" if !event.keystroke.modifiers.modified()
                && !event.is_held
                && !self.wallet.visible
                && self.can_pull() =>
            {
                self.open_rack(None, cx)
            }
            "i" if !event.keystroke.modifiers.modified()
                && !event.is_held
                && !self.wallet.visible =>
            {
                self.open_dial(cx)
            }
            "a" if !event.keystroke.modifiers.modified()
                && !event.is_held
                && !self.wallet.visible =>
            {
                self.start_aim(None, window, cx)
            }
            "z" if !event.keystroke.modifiers.modified() && !event.is_held => {
                self.begin_minute(window, cx)
            }
            "d" if !event.keystroke.modifiers.modified() && !event.is_held => {
                self.inspect_history(window, cx)
            }
            "escape" if self.pinned.is_some() => self.unpin(cx),
            "escape" => window.remove_window(),
            "k" | "f" if primary => self.search(window),
            "r" if !event.keystroke.modifiers.modified() => self.recap(false, window),
            "f" if !event.keystroke.modifiers.modified() && !event.is_held => {
                self.detach(window, cx)
            }
            "0" if primary => self.open(Route::Portfolio, false, window),
            "b" if !primary
                && !event.keystroke.modifiers.modified()
                && !event.is_held
                && !self.wallet.visible
                && self.watch.rows.len() > 1 =>
            {
                self.jump(cx)
            }
            "up" | "down" => {
                let next = if event.keystroke.key == "up" {
                    active.saturating_sub(1)
                } else {
                    (active + 1).min(self.watch.rows.len().saturating_sub(1))
                };
                if !self.watch.rows.is_empty() {
                    self.locate(next, cx);
                }
            }
            "left" | "right" if self.pinned.is_some() => {
                self.step(event.keystroke.key == "right", cx)
            }
            "space" if self.pinned.is_some() => self.unpin(cx),
            "left" | "right" | "space" if !event.is_held && self.watch.last_look.is_some() => {
                self.since = !self.since;
                self.unpin(cx);
            }
            "enter" => {
                if let Some(route) = self.selected_chart() {
                    self.open(route, primary, window);
                } else {
                    self.search(window);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(in crate::ui) fn selected_chart(&self) -> Option<Route> {
        if let Some(d) = &self.dial {
            return Some(d.route());
        }
        self.watch.rows.get(self.active()).map(|row| self.chart_route(row))
    }

    fn chart_route(&self, row: &Row) -> Route {
        let bookmark = if let Some(history) = &self.rewind {
            history.bookmark(row)
        } else if self.since && self.at().is_none() {
            row.since.and_then(|s| ui::chart::Bookmark::since(row, s.start))
        } else if self.at().is_none() {
            ui::chart::Bookmark::reported(row)
        } else {
            self.anchor(row).and_then(|from| {
                let end = row.quote.filter(|_| !row.stale).map_or(from, |q| crate::tape::Sample {
                    price: q.last,
                    at: q.time.received as u64,
                    gap: false,
                });
                ui::chart::Bookmark::receipts(from, end)
            })
        };
        Route::Instrument(row.instrument.clone(), bookmark)
    }

    fn target(&self) -> Option<(&Row, Option<crate::tape::Sample>)> {
        if self.wallet.visible || self.account.peek().is_some() {
            return None;
        }
        let row = self.watch.rows.get(self.active())?;
        let anchor = if self.pinned.is_some() { Some(self.anchor(row)?) } else { None };
        (row.quote.is_some() && !row.stale).then_some((row, anchor))
    }

    fn detach(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((row, anchor)) = self.target()
            && let Some(start) = ui::desktop::Start::from_row(row, anchor)
            && start.show(&self.app, w, cx)
        {
            w.remove_window();
        }
    }

    fn recap(&self, new: bool, window: &mut Window) {
        if self.wallet.visible {
            let at = self
                .account
                .shown()
                .and_then(|b| b.difference.map(|d| d.0))
                .or_else(|| self.app.shared().model().valuations.latest());
            self.open(Route::Changes(at), new, window);
            return;
        }
        self.open(Route::Recap(self.visit()), new, window);
    }

    pub(in crate::ui) fn visit(&self) -> Option<ui::recap::Target> {
        let row = self.watch.rows.get(self.active())?;
        let from = self.watch.last_look?;
        let receipt = self.anchor(row).filter(|s| s.at >= from).map(|s| (s.at, s.price));
        Some(ui::recap::Target { from, id: row.id.clone(), receipt })
    }

    fn open(&self, route: Route, new: bool, window: &mut Window) {
        let result = self.screen.show(&self.app, route, new);
        if result.is_ok() {
            window.remove_window();
        }
    }

    fn search(&self, window: &mut Window) {
        if self.screen.search(&self.app).is_ok() {
            window.remove_window();
        }
    }
}

impl Render for Glance {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let body = self.body(w, cx, p);
        ui::keymap::attach(self, body, p, w, cx)
    }
}

impl Glance {
    fn body(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        p: Palette,
    ) -> impl gpui_kit::InteractiveElement + gpui_kit::ParentElement + IntoElement + use<> {
        if self.account.shown().is_none() {
            self.wallet.visible = false;
        }
        let h = f32::from(w.viewport_size().height);
        if self.space.height != h && !self.watch.rows.is_empty() {
            self.scroll.scroll_to_item(self.active(), ScrollStrategy::Nearest);
        }
        self.space = layout::Space::fit(
            f32::from(w.viewport_size().width),
            h,
            self.watch.rows.len(),
            self.account.present(),
        );
        use candlewick_prism::Coating;
        let kind = if self.hours.is_some() {
            Coating::Hours
        } else if let Some(reader) = &self.rack {
            reader.coating(self.space)
        } else if self.dial.is_some() {
            Coating::Dial { height: self.space.lens }
        } else if let Some(reader) = &self.minute {
            reader.coating(self.space)
        } else if let Some(reader) = &self.rewind {
            reader.coating(self.space)
        } else if self.wallet.visible || self.account.peek().is_some() {
            Coating::Wallet
        } else if self.awaiting() || self.watch.rows.is_empty() {
            Coating::Mark
        } else {
            Coating::Quote { height: self.space.lens }
        };
        let mut root = div()
            .id("glance")
            .role(Role::Group)
            .aria_label(t!("watch.panel"))
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .overflow_hidden()
            .rounded(px(16.))
            .border_1()
            .border_color(p.rim)
            .bg(p.background.alpha(if p.dark { 0.06 } else { 0.085 }))
            .text_size(px(13.))
            .text_color(p.foreground)
            .flex()
            .flex_col()
            .child(field::glass(p, self.coating.clone(), kind).absolute().inset_0());
        if self.hours.is_some()
            || self.account.peek().is_some()
            || self.wallet.visible
            || self.awaiting()
        {
            self.ticker.reset();
        }
        if let Some((hours, _)) = &self.hours {
            return root.child(hours.clone());
        }
        root = root
            .on_mouse_move(cx.listener(Self::rack_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::rack_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::rack_up));
        if let Some(reader) = &self.rack {
            return root
                .on_key_down(cx.listener(Self::rack_key))
                .child(reader.draw(self.space, p, w, cx));
        }
        if let Some(reader) = &self.dial {
            return root
                .on_key_down(cx.listener(Self::dial_key))
                .on_mouse_move(cx.listener(Self::dial_move))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::dial_up))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::dial_up))
                .child(reader.draw(self.space, p, w, cx));
        }
        if let Some(aim) = &self.aim {
            return root
                .on_key_down(cx.listener(Self::aim_key))
                .on_mouse_move(cx.listener(Self::aim_moved))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::aim_up))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::aim_up))
                .child(self.aim_face(aim, p, w, cx));
        }
        if let Some(reader) = &self.minute {
            return root
                .on_key_down(cx.listener(Self::minute_key))
                .on_mouse_move(cx.listener(Self::slide_price))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::release_price))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_price))
                .child(reader.draw(self.space, p, w, cx));
        }
        if self.rewind.is_some() {
            return root
                .on_key_down(cx.listener(Self::rewind_key))
                .on_key_up(cx.listener(Self::rewind_up))
                .child(self.view_history(p, w, cx));
        }
        root = root
            .on_mouse_move(cx.listener(Self::draw_interval))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::dial_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::dial_up))
            .on_mouse_move(cx.listener(Self::slide_price))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_price))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_price))
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::wallet_release))
            // Listen before the peek has even painted. A very fast
            // mouse-up may still be dispatched to the previous tree.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.cover(Peek::Mouse, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.cover(Peek::Mouse, cx)),
            );
        if let Some(by) = self.account.peek() {
            // A shield keeps the temporary view read-only. There is no
            // click-through when the user's finger lifts over a position.
            return root
                .child(by.header(p))
                .child(self.wallet_view(p, w, cx))
                .child(
                    div()
                        .id("reveal-hint")
                        .role(Role::Label)
                        .aria_value(t!("watch.veil"))
                        .h(px(layout::VEIL))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(p.glow)
                        .text_size(px(12.))
                        .child(t!("watch.veil")),
                )
                .child(div().id("peek-cover").test_support().absolute().inset_0().occlude());
        }
        root = root.child(self.header(p, cx));
        if self.wallet.visible {
            return root.child(self.wallet_view(p, w, cx)).child(self.footer(p, cx));
        }
        if self.awaiting() {
            root = root.child(self.arrival(self.entered.phase(720., w, cx), p, cx));
        } else if !self.watch.rows.is_empty() {
            let print = self.print(p, w, cx);
            let row = &self.watch.rows[self.active()];
            let pose = self.changed.map_or_else(
                || Pose::arrive(row.cut, self.entered.phase(720., w, cx)),
                |mechanism| mechanism.frame(row.cut, w, cx),
            );
            let spread = self.probing.frame(w, cx);
            root = root
                .child(self.focus_reading(row, print, p, pose, spread, cx))
                .child(self.trace(row, p, cx));
        } else {
            let book = self.account.present();
            let phase = self.entered.phase(720., w, cx);
            let (shape, _) = self.space.empty(book);
            root = root.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        self.lens
                            .element(candlewick_prism::Glass::Mark, p, phase, (-0.38, 0.22))
                            .w_full()
                            .h(px(shape)),
                    )
                    .child(
                        Button::new("quick-add")
                            .ghost()
                            .icon(IconName::Search)
                            .label(t!("watch.empty"))
                            .on_click(cx.listener(|this, _, w, _| this.search(w))),
                    ),
            );
        }
        root.when(self.account.covered(), |root| root.child(self.shield(p, cx)))
            .children(self.account.shown().map(|b| self.balance_row(b, p, cx)))
            .when(!self.watch.rows.is_empty(), |s| {
                if let [row] = self.watch.rows.as_slice()
                    && row.quote.is_some()
                {
                    let solo = solo::Solo::read(row);
                    return s
                        .child(self.selector(Some(&solo), p, cx))
                        .child(solo.strip(self, p, cx));
                }
                let view = cx.entity();
                let rows = ui::widgets::Ledger::new("quick-slice", 42., ROW).list(
                    self.watch.rows.len(),
                    &self.scroll,
                    move |range, height, _, cx| {
                        view.update(cx, |this, cx| {
                            range
                                .filter_map(|index| {
                                    let row = this.watch.rows.get(index)?;
                                    Some(this.row(row, index, height, p, cx))
                                })
                                .collect()
                        })
                    },
                );
                let list = div()
                    .id("quick-items")
                    .role(Role::List)
                    .aria_label(t!("workspace.watchlist"))
                    .test_support()
                    .mx_2()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(rows);
                s.child(self.selector(None, p, cx)).child(list)
            })
            .child(self.footer(p, cx))
    }
}
