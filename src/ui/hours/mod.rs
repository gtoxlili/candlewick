//! A single minute seen simultaneously in four markets. The same
//! instrument is used by the transient panel and by the full workspace.
mod instrument;
mod timetable;
mod view;

use crate::{
    app::{App, Topic},
    calendar::{self, Civil},
    format,
    market::hours::{Axis, Band, DAY, Day, MINUTE, Phase, Reading, State, Sun, Venue, Zone},
    ui::{
        self,
        optics::{self, Align, Reveal},
        prism::Prism,
        theme::Palette,
    },
};
use gpui_kit::{
    Bounds, ClickEvent, Context, Div, EventEmitter, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render,
    StatefulInteractiveElement as _, Styled, Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{cell::Cell, rc::Rc, time::Duration};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub venue: Option<Venue>,
    pub at: Option<i64>,
    pub zone: Zone,
}

impl Target {
    pub fn item(item: &crate::model::Instrument) -> Self {
        Self { venue: Venue::for_item(item), ..Self::default() }
    }
}

pub enum Event {
    Return,
    Expand(Target, bool),
}

#[derive(Clone, Copy)]
enum Drag {
    Building(Point<Pixels>, (f32, f32)),
    Dial(Pixels, i64),
    Time(Option<Venue>),
}

const PITCH: f32 = 0.295;

pub struct Hours {
    app: App,
    small: bool,
    width: f32,
    venue: Venue,
    previous: Option<Venue>,
    shown: i64,
    axis: Axis,
    now: i64,
    live: bool,
    sky: Prism,
    pose: (f32, f32),
    turn: Reveal,
    drag: Option<Drag>,
    model: Rc<Cell<Bounds<Pixels>>>,
    lines: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    tick: Option<Task<()>>,
    _events: Vec<Task<()>>,
    _active: Subscription,
    _visibility: Subscription,
}
impl EventEmitter<Event> for Hours {}

fn now() -> i64 {
    crate::portfolio::now_ms() as i64 / 60_000 * MINUTE
}

fn hm(t: Civil) -> String {
    format!("{:02}:{:02}", t.hour, t.minute)
}
fn relative(t: Civil, reference: Civil) -> String {
    if t.same_date(reference) { hm(t) } else { format!("{}/{} {}", t.month, t.day, hm(t)) }
}
fn offset(n: i64) -> String {
    if n == 0 {
        return "UTC".into();
    }
    let sign = if n < 0 { "−" } else { "+" };
    let mins = n.abs() / 60;
    if mins % 60 == 0 {
        format!("UTC{sign}{}", mins / 60)
    } else {
        format!("UTC{sign}{}:{:02}", mins / 60, mins % 60)
    }
}
fn date(t: Civil) -> String {
    format!("{}/{:02}/{:02}", t.year, t.month, t.day)
}
fn weekday(time: Civil) -> &'static str {
    let i = (calendar::days_from_civil(time.year, time.month, time.day) + 3).rem_euclid(7);
    [
        t!("hours.mon"),
        t!("hours.tue"),
        t!("hours.wed"),
        t!("hours.thu"),
        t!("hours.fri"),
        t!("hours.sat"),
        t!("hours.sunday"),
    ][i as usize]
}
fn span(left: i64) -> String {
    let mins = left.max(0) / 60;
    let hours = mins / 60;
    if hours >= 24 {
        t!("hours.duration", days = hours / 24, hours = hours % 24, minutes = mins % 60)
    } else if hours > 0 {
        t!("hours.soon", hours = hours, minutes = mins % 60)
    } else {
        t!("hours.minutes", minutes = mins)
    }
}
fn color(p: Palette, phase: Phase) -> Hsla {
    match phase {
        Phase::Opening | Phase::Closing => p.brass,
        Phase::Fixed => p.amber,
        Phase::GoldNight => p.violet,
        _ => p.glow,
    }
}
fn tone(p: Palette, state: State, utc: i64) -> Hsla {
    match state {
        State::Session(b) if b.uncertain(utc) => p.amber,
        State::Session(b) => color(p, b.phase),
        State::Unknown => p.amber,
        _ => p.muted,
    }
}

impl Hours {
    pub fn new(
        app: App,
        target: Target,
        small: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let now = now();
        let shown = target.at.unwrap_or(now).div_euclid(MINUTE) * MINUTE;
        let venue = target.venue.unwrap_or_else(|| Venue::next(shown));
        let events = vec![
            ui::observe(&app, Topic::Locale, cx, |_, _| {}),
            ui::observe(&app, Topic::Settings, cx, |_, _| {}),
        ];
        let active = cx.observe_window_activation(w, |this: &mut Self, w, cx| {
            this.drag = None;
            if w.is_window_active() && w.is_visible() {
                this.resync(cx);
            }
        });
        let visibility = cx.observe_window_visibility(w, |this: &mut Self, state, _, cx| {
            if state.is_visible() {
                this.resync(cx);
            } else {
                this.tick = None;
                this.drag = None;
            }
        });
        let mut view = Self {
            app,
            small,
            width: f32::from(w.viewport_size().width),
            venue,
            previous: None,
            shown,
            axis: Axis::containing(target.zone, shown),
            now,
            live: target.at.is_none(),
            sky: Prism::default(),
            pose: (-0.36, PITCH),
            turn: Reveal::start(cx),
            drag: None,
            model: Rc::default(),
            lines: Rc::default(),
            focus,
            tick: None,
            _events: events,
            _active: active,
            _visibility: visibility,
        };
        if w.is_visible() {
            view.schedule(cx);
        }
        view
    }

    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            cx.notify();
        }
    }

    pub(in crate::ui) fn target(&self) -> Target {
        Target {
            venue: Some(self.venue),
            at: (!self.live).then_some(self.shown),
            zone: self.axis.zone,
        }
    }

    /// No per-second animation. This timer belongs only to a visible view.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        let wait = 60_010 - crate::portfolio::now_ms() as u64 % 60_000;
        let timer = cx.background_executor().timer(Duration::from_millis(wait));
        self.tick = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |this, cx| this.resync(cx));
        }));
    }
    fn resync(&mut self, cx: &mut Context<Self>) {
        self.now = now();
        if self.live {
            self.shown = self.now;
        }
        self.axis = Axis::containing(self.axis.zone, self.shown);
        self.schedule(cx);
        cx.notify();
    }

    fn choose(&mut self, v: Venue, cx: &mut Context<Self>) {
        if self.venue == v {
            return;
        }
        self.previous = Some(self.venue);
        self.venue = v;
        if matches!(self.axis.zone, Zone::Market(_)) {
            self.axis = Axis::containing(Zone::Market(v), self.shown);
        }
        self.turn = Reveal::start(cx);
        cx.notify();
    }
    fn cycle(&mut self, step: i32, cx: &mut Context<Self>) {
        let i = Venue::ALL.iter().position(|v| *v == self.venue).unwrap();
        self.choose(Venue::ALL[(i as i32 + step).rem_euclid(Venue::ALL.len() as i32) as usize], cx);
    }
    fn set(&mut self, utc: i64, cx: &mut Context<Self>) {
        let utc = utc.div_euclid(MINUTE) * MINUTE;
        if !self.live && self.shown == utc {
            return;
        }
        self.live = false;
        self.shown = utc;
        if utc < self.axis.from || utc >= self.axis.to {
            self.axis = Axis::containing(self.axis.zone, utc);
        }
        cx.notify();
    }
    fn today(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.live = true;
        self.resync(cx);
    }
    fn page(&mut self, d: i64, cx: &mut Context<Self>) {
        self.set(self.axis.step(self.shown, d), cx);
    }
    fn zone(&mut self, cx: &mut Context<Self>) {
        let next = match self.axis.zone {
            Zone::Local => Zone::Market(self.venue),
            Zone::Market(_) => Zone::Utc,
            Zone::Utc => Zone::Local,
        };
        self.axis = Axis::containing(next, self.shown);
        cx.notify();
    }
    fn next(&mut self, cx: &mut Context<Self>) {
        let reading = self.venue.at(self.shown);
        if let Some(t) = reading.change() {
            self.set(t, cx);
        }
    }

    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &e.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            return;
        }
        self.drag = None;
        let step = if ks.modifiers.shift { MINUTE } else { 15 * MINUTE };
        match ks.key.as_str() {
            "t" => cx.emit(Event::Return),
            "escape" if !self.live => self.today(cx),
            "escape" => cx.emit(Event::Return),
            "space" if !e.is_held => self.today(cx),
            "left" => self.set(self.shown - step, cx),
            "right" => self.set(self.shown + step, cx),
            "up" => self.cycle(-1, cx),
            "down" => self.cycle(1, cx),
            "[" => self.page(-1, cx),
            "]" => self.page(1, cx),
            "n" => self.next(cx),
            "h" => {
                if let Some((_, at)) = self.venue.special(self.shown, ks.modifiers.shift) {
                    self.set(at, cx);
                }
            }
            "z" if !e.is_held => self.zone(cx),
            "enter" if self.small => cx.emit(Event::Expand(self.target(), false)),
            "enter" => self.next(cx),
            "0" => {
                self.pose = (-0.36, PITCH);
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
