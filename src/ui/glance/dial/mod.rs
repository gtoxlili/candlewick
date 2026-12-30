//! An interval carved out of the Glance timeline. Pressing one point
//! preserves the ordinary live pin. Dragging a second point out of it
//! opens an immutable, windable edition of the same watchlist.
mod record;
mod view;

use super::*;
use candlewick_prism::dial::Frame;
use record::Record;

pub(super) struct Arm {
    rows: Vec<Row>,
    active: usize,
    since: bool,
    now: u64,
    at: u64,
    origin: Point<Pixels>,
    scale: observations::Scale,
}

#[derive(Clone, Copy)]
enum Drag {
    Boundary(u64),
    Needle,
    Rim { at: f32, origin: Point<Pixels> },
}

pub(super) struct Reader {
    record: Record,
    opening: Reveal,
    scroll: ScrollHandle,
    glass: Prism,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    strip: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
    unavailable: bool,
}

impl Reader {
    fn new(record: Record, cx: &Context<Glance>) -> Self {
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(record.active);
        Self {
            record,
            opening: Reveal::start(cx),
            scroll,
            glass: Prism::default(),
            bounds: Default::default(),
            strip: Default::default(),
            drag: None,
            unavailable: false,
        }
    }
    pub(super) fn can_pin(&self) -> bool {
        self.record.read().t.is_some()
    }
    pub(super) fn busy(&self) -> bool {
        self.drag.is_some()
    }
    pub(super) fn route(&self) -> Route {
        Route::Instrument(self.record.track().row.instrument.clone(), self.record.read().bookmark())
    }
    fn x(&self, pos: Point<Pixels>) -> f32 {
        let rect = self.strip.get();
        ((f32::from(pos.x - rect.left()) - 3.) / (f32::from(rect.size.width) - 8.).max(1.))
            .clamp(0., 1.)
    }
    fn down(&mut self, pos: Point<Pixels>) {
        let u = self.x(pos);
        let r = &self.record;
        let distance =
            |at| (r.clock.fraction(at) - u).abs() * f32::from(self.strip.get().size.width);
        let a = distance(r.span.a);
        let b = distance(r.span.b);
        self.drag = Some(
            if a.min(b) >= 10. && u > r.clock.fraction(r.span.a) && u < r.clock.fraction(r.span.b) {
                Drag::Needle
            } else {
                Drag::Boundary(if a < b { r.span.b } else { r.span.a })
            },
        );
        self.slide(pos);
    }
    fn slide(&mut self, pos: Point<Pixels>) {
        let x = self.x(pos);
        let r = &mut self.record;
        let t = r.clock.at(x);
        match self.drag {
            Some(Drag::Boundary(fixed)) => {
                let point = r.track().at(t).map_or(t, |s| s.at);
                r.select(fixed, point)
            }
            Some(Drag::Needle) => r.t = t.clamp(r.span.a, r.span.b),
            Some(Drag::Rim { at, origin }) => {
                let b = self.bounds.get();
                let frame = Frame::new(f32::from(b.size.width), f32::from(b.size.height), 1.);
                r.seek(at - frame.travel(f32::from(pos.x - origin.x)));
            }
            None => {}
        }
    }
    fn select(&mut self, i: usize) {
        self.record.switch(i);
        self.scroll.scroll_to_item(self.record.active);
        self.drag = None;
        self.unavailable = false;
    }
}

impl Glance {
    pub(super) fn prepare_dial(
        &mut self,
        origin: Point<Pixels>,
        scale: observations::Scale,
        at: u64,
    ) {
        self.arm = Some(Arm {
            rows: self.watch.rows.clone(),
            active: self.active(),
            since: self.since,
            now: self.watch.now,
            at,
            origin,
            scale,
        });
    }

    fn set_dial(&mut self, reader: Reader, cx: &mut Context<Self>) {
        self.dial = Some(reader);
        self.arm = None;
        self.dragging = None;
        self.pulling = None;
        self.cursor = None;
        self.turning = false;
        self.ticker.reset();
        cx.notify();
    }

    pub(super) fn draw_interval(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.arm = None;
            return;
        }
        let Some(arm) = &self.arm else {
            return;
        };
        if f32::from(e.position.x - arm.origin.x).abs() < 6. {
            return;
        }
        let bounds = self.trace_bounds.get();
        let b = arm.scale.pick(e.position, bounds, &arm.rows[arm.active].samples);
        if arm.at == b.at {
            return;
        }
        let arm = self.arm.take().unwrap();
        let Some(mut record) = Record::freeze(arm.rows, arm.active, arm.now, arm.since) else {
            return;
        };
        record.select(arm.at, b.at);
        if let Some(pin) = &self.pinned {
            record.preserve(pin);
        }
        let mut view = Reader::new(record, cx);
        view.drag = Some(Drag::Boundary(arm.at));
        view.strip.set(bounds);
        self.set_dial(view, cx);
    }

    pub(super) fn open_dial(&mut self, cx: &mut Context<Self>) {
        let Some(mut r) =
            Record::freeze(self.watch.rows.clone(), self.active(), self.watch.now, self.since)
        else {
            return;
        };
        if let Some(at) = self.at() {
            r.select(at, r.span.b);
        }
        if let Some(pin) = &self.pinned {
            r.preserve(pin);
        }
        self.set_dial(Reader::new(r, cx), cx);
    }

    fn reset_dial(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = &mut self.dial else {
            return;
        };
        let watch = Watch::read(&self.app);
        let id = &reader.record.track().row.id;
        if let Some(i) = watch.rows.iter().position(|r| &r.id == id)
            && let Some(r) = Record::freeze(watch.rows, i, watch.now, self.since)
        {
            *reader = Reader::new(r, cx);
        } else {
            reader.unavailable = true;
        }
        cx.notify();
    }

    fn exit_dial(&mut self, pin: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(reader) = self.dial.take() else {
            return;
        };
        let r = reader.record;
        self.watch = Watch::read(&self.app);
        if pin && r.t <= self.watch.now {
            let prices =
                r.tracks.iter().filter_map(|q| q.at(r.t).map(|s| (q.row.id.clone(), s))).collect();
            let receipt = self
                .pinned
                .as_ref()
                .filter(|p| p.at == r.t && p.prices == prices)
                .and_then(|p| p.receipt);
            self.pinned = Some(trace::Capture { at: r.t, prices, precise: true, receipt });
        }
        if let Some(i) = self.watch.rows.iter().position(|row| row.id == r.track().row.id) {
            self.locate(i, cx);
        }
        self.probing = optics::Tween::fixed(if self.pinned.is_some() { 1. } else { 0. }, cx);
        self.entered = Reveal::start(cx);
        self.changed = None;
        self.account = Account::read(&self.app, None);
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn dial_access(
        &mut self,
        source: crate::market::ProviderId,
        cx: &mut Context<Self>,
    ) {
        self.arm = None;
        if self
            .dial
            .as_ref()
            .is_some_and(|d| d.record.tracks.iter().any(|t| t.row.instrument.provider == source))
        {
            self.dial = None;
            self.watch = Watch::read(&self.app);
            self.unpin(cx);
        }
    }
    pub(super) fn dial_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(d) = &mut self.dial
            && d.busy()
        {
            if e.pressed_button == Some(MouseButton::Left) {
                d.slide(e.position)
            } else {
                d.drag = None;
            }
            cx.notify();
        }
    }
    pub(super) fn dial_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.arm = None;
        if let Some(d) = &mut self.dial
            && d.drag.take().is_some()
        {
            cx.notify();
        }
    }

    fn select_track(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(d) = &mut self.dial {
            d.select(i);
            cx.notify();
        }
    }
    fn wind(&mut self, e: &gpui_kit::ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.dial.as_mut().filter(|d| !d.busy()) else {
            return;
        };
        let delta = e.delta.pixel_delta(px(15.));
        let (x, y) = (f32::from(delta.x), f32::from(delta.y));
        let amount = if x.abs() > y.abs() { x } else { y };
        let r = &mut d.record;
        if e.modifiers.control {
            r.zoom(2f64.powf(f64::from(amount.clamp(-90., 90.)) / 90.));
        } else if e.delta.precise() {
            let width = f32::from(d.bounds.get().size.width).max(1.);
            r.seek(r.span.fraction(r.t) - amount / (width * 1.4));
        } else if amount != 0. {
            r.step(amount < 0.);
        }
        cx.stop_propagation();
        cx.notify();
    }
    fn magnify(&mut self, e: &gpui_kit::PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(d) = self.dial.as_mut().filter(|d| !d.busy()) {
            d.record.zoom((1. + f64::from(e.delta)).max(0.025));
            cx.notify();
            cx.stop_propagation();
        }
    }

    pub(super) fn dial_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.secondary(cx) && matches!(key, "k" | "f") {
            self.search(w);
            cx.stop_propagation();
            return;
        }
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(d) = &mut self.dial else {
            return;
        };
        let r = &mut d.record;
        match key {
            "i" | "escape" if !event.is_held => self.exit_dial(false, w, cx),
            "enter" if !event.is_held => {
                let route = d.route();
                self.open(route, false, w)
            }
            "g" if !event.is_held && r.read().t.is_some() => self.exit_dial(true, w, cx),
            "[" | "]" => r.zoom(if key == "[" { 0.5 } else { 2. }),
            "r" if !event.is_held => self.reset_dial(cx),
            "up" | "down" => {
                let next = if key == "up" {
                    r.active.saturating_sub(1)
                } else {
                    (r.active + 1).min(r.tracks.len() - 1)
                };
                d.select(next);
            }
            "left" | "right" => r.step(key == "right"),
            "home" => r.t = r.span.a,
            "end" => r.t = r.span.b,
            "h" | "l" => r.extreme(key == "h"),
            "space" if !event.is_held => {
                if let Some((a, b)) = r.track().points.first().zip(r.track().points.last()) {
                    r.select(a.at, b.at);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}
#[cfg(feature = "test-support")]
#[derive(Debug, PartialEq)]
pub(in crate::ui) struct Reading {
    pub index: usize,
    pub a: u64,
    pub b: u64,
    pub t: u64,
    pub prices: [Option<(u64, f64)>; 2],
}
#[cfg(feature = "test-support")]
impl Glance {
    pub(in crate::ui) fn dial_state(&self) -> Option<Reading> {
        let r = &self.dial.as_ref()?.record;
        let read = r.read();
        if let Some(first) = read.a
            && first.at == r.span.a
            && let Some(pt) = r.band.path.first().filter(|s| s.x == 0.)
        {
            assert_eq!(pt.y, 0., "the exact receipt at A must sit on the reference circle");
        }
        Some(Reading {
            index: r.active,
            a: r.span.a,
            b: r.span.b,
            t: r.t,
            prices: [read.a, read.t].map(|s| s.map(|s| (s.at, s.price))),
        })
    }
}
