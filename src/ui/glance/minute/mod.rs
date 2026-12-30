//! Pull on a price to open the last minute, independent of the provider's
//! candlesticks. The time rail, peer comparison and the live reference
//! returned by Enter all refer to the same immutable edition.

mod plot;
mod record;
mod view;
use super::*;
use candlewick_prism::minute::Frame;
use record::Roll;

pub(super) struct Reader {
    roll: Roll,
    opening: Reveal,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    glass: Prism,
    scroll: ScrollHandle,
    hand: Option<Grip>,
    missing: bool,
}

struct Grip {
    y: f32,
    magnification: f64,
}

impl Reader {
    fn new(roll: Roll, cx: &Context<Glance>) -> Self {
        Self {
            roll,
            opening: Reveal::start(cx),
            bounds: Default::default(),
            glass: Prism::default(),
            scroll: ScrollHandle::new(),
            hand: None,
            missing: false,
        }
    }
    fn slide(&mut self, position: Point<Pixels>) {
        let Some(grip) = &self.hand else { return };
        let b = self.bounds.get();
        if b.size.width <= px(1.) {
            return;
        }
        let x = f32::from(position.x - b.left());
        let y = f32::from(position.y);
        let u = Frame::new(b.size.width.into(), b.size.height.into(), 1.).time(x);
        let dy = (y - grip.y) as f64;
        let zoom = grip.magnification * ((dy.abs() - 6.).max(0.) * dy.signum() / 37.).exp2();
        self.roll.seek(u, zoom.clamp(1., 64.));
    }
    fn switch(&mut self, i: usize) {
        if i == self.roll.active {
            return;
        }
        let at = self.roll.selected().at;
        self.roll.load(i, Some(at));
        self.hand = None;
        self.missing = false;
        self.scroll.scroll_to_item(i);
    }
    pub(super) fn has_common(&self) -> bool {
        self.roll.common.is_some()
    }
    pub(super) fn busy(&self) -> bool {
        self.hand.is_some()
    }
}

impl Glance {
    pub(super) fn begin_minute(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.wallet.visible || self.account.peek().is_some() {
            return;
        }
        let Some(row) = self.watch.rows.get(self.active()) else { return };
        if row.class == AssetClass::Fund {
            return;
        }
        let instant = self
            .pinned
            .as_ref()
            .and_then(|pin| pin.receipt)
            .or_else(|| self.at().map(crate::tape::Stamp::through));
        let Some(roll) = Roll::read(&self.app, &row.id, instant) else { return };
        self.pulling = None;
        self.dragging = None;
        self.turning = false;
        self.cursor = None;
        self.changed = None;
        self.ticker.reset();
        self.minute = Some(Reader::new(roll, cx));
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn refresh_minute(&mut self, cx: &mut Context<Self>) {
        let Some(view) = &mut self.minute else { return };
        if let Some(roll) = Roll::read(&self.app, &view.roll.track().id, None) {
            *view = Reader::new(roll, cx);
        } else {
            view.missing = true;
        }
        cx.notify();
    }
    fn end_minute(&mut self, pin: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.minute.take() else { return };
        self.pulling = None;
        self.watch = Watch::read(&self.app);
        if pin && view.roll.selected().at.ms <= self.watch.now {
            let r = view.roll;
            let at = r.selected().at;
            let prices = r
                .tracks
                .iter()
                .filter_map(|track| {
                    let index = track.values.as_of(at)?;
                    Some((track.id.clone(), track.values.items[index].sample()))
                })
                .collect();
            self.pinned =
                Some(trace::Capture { at: at.ms, prices, precise: true, receipt: Some(at) });
            self.probing = optics::Tween::fixed(1., cx);
            if let Some(i) = self.watch.rows.iter().position(|q| q.id == r.track().id) {
                self.locate(i, cx);
            }
        }
        self.entered = Reveal::start(cx);
        self.changed = None;
        self.ticker.reset();
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn pull_price(&mut self, e: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {
        self.pulling = Some(e.position);
    }

    pub(super) fn slide_price(
        &mut self,
        e: &MouseMoveEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.pulling = None;
            if let Some(view) = &mut self.minute {
                view.hand = None;
            }
            return;
        }
        if let Some(view) = &mut self.minute {
            if view.hand.is_some() {
                view.slide(e.position);
                cx.notify();
            }
        } else if let Some(p) = self.pulling
            && e.position.y - p.y > px(6.)
        {
            self.begin_minute(w, cx);
            if let Some(view) = &mut self.minute {
                view.hand = Some(Grip { y: f32::from(e.position.y), magnification: 1. });
                let x = f32::from(e.position.x);
                let width = f32::from(w.viewport_size().width);
                view.roll.seek(Frame::new(width, view.height(self.space), 1.).time(x), 1.);
            }
        }
    }

    pub(super) fn release_price(
        &mut self,
        _: &MouseUpEvent,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
        self.pulling = None;
        if let Some(view) = &mut self.minute {
            view.hand = None;
        }
    }
    fn move_minute(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(view) = &mut self.minute {
            view.switch(i);
            cx.notify();
        }
    }
    fn zoom_minute(&mut self, inward: bool, cx: &mut Context<Self>) {
        if let Some(view) = &mut self.minute {
            let current = view.roll.range.magnification;
            view.roll.zoom(current * if inward { 2. } else { 0.5 });
            cx.notify();
        }
    }

    pub(super) fn minute_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        if e.keystroke.modifiers.secondary(cx) && matches!(key, "k" | "f") {
            self.search(w);
            cx.stop_propagation();
            return;
        }
        if e.keystroke.modifiers.modified() {
            return;
        }
        let Some(reader) = &mut self.minute else { return };
        let r = &mut reader.roll;
        match key {
            "z" | "escape" if !e.is_held => self.end_minute(false, w, cx),
            "enter" | "g" if !e.is_held => self.end_minute(true, w, cx),
            "r" if !e.is_held => self.refresh_minute(cx),
            "up" | "down" => {
                let i = if key == "up" {
                    r.active.saturating_sub(1)
                } else {
                    (r.active + 1).min(r.tracks.len() - 1)
                };
                self.move_minute(i, cx);
            }
            "[" | "]" => self.zoom_minute(key == "]", cx),
            "space" if !e.is_held => r.zoom(1.),
            "c" => r.align(),
            "h" => r.move_to(r.max),
            "l" => r.move_to(r.min),
            "left" => r.move_to(r.index.saturating_sub(1)),
            "right" => r.move_to(r.index + 1),
            "home" => r.move_to(0),
            "end" => r.move_to(r.items().len() - 1),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}
impl Glance {
    pub(super) fn minute_access(
        &mut self,
        source: crate::market::ProviderId,
        cx: &mut Context<Self>,
    ) {
        if self
            .minute
            .as_ref()
            .is_some_and(|r| r.roll.tracks.iter().any(|q| q.instrument.provider == source))
        {
            self.minute = None;
            self.watch = Watch::read(&self.app);
            self.pulling = None;
            cx.notify();
        }
    }
}
#[cfg(feature = "test-support")]
impl Glance {
    pub(in crate::ui) fn minute_state(&self) -> Option<(usize, usize, u64, f64, f64)> {
        let roll = &self.minute.as_ref()?.roll;
        let point = roll.selected();
        Some((roll.active, roll.index, point.at.ms, point.price, roll.range.magnification))
    }
    pub(in crate::ui) fn live_anchor(&self, index: usize) -> Option<(u64, f64)> {
        let row = self.watch.rows.get(index)?;
        let s = self.anchor(row)?;
        Some((s.at, s.price))
    }
}
