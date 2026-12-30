//! Pull the entire watchlist back through local time. The strip still
//! chooses a symbol on a quick tap or sideways drag. Crossing the upper
//! detent expands it. The same gesture selects an instrument and an
//! instant, and its release brings both back to the live panel.
mod record;
mod view;

use super::{
    local::{Span, Track},
    *,
};
use candlewick_prism::rack::Scale;
use record::Record;

const LEFT: f32 = 60.;
const RIGHT: f32 = 14.;
const TOP: f32 = 74.;

#[derive(Clone, Copy)]
pub(super) struct Grip {
    x: f32,
    origin: f32,
    index: usize,
}

impl Grip {
    pub fn new(x: Pixels, strip: Bounds<Pixels>, index: usize) -> Self {
        Self { x: f32::from(x), origin: f32::from(strip.center().y), index }
    }

    /// A vertical pull must keep the symbol first picked on the *small*
    /// strip even as the slits fan out. The two ends must stay reachable.
    fn project(self, x: f32, width: f32, scale: Scale) -> f32 {
        let home = self.x.clamp(1., width - 1.);
        let center = scale.x(self.index, 0.);
        if x < home {
            center * (x / home).clamp(0., 1.)
        } else {
            center + (width - center) * ((x - home) / (width - home)).clamp(0., 1.)
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    bottom: f32,
    width: f32,
    scale: Scale,
}

impl Layout {
    fn new(space: layout::Space, home: f32, count: usize) -> Self {
        let width = space.width - 2. - LEFT - RIGHT;
        let bottom = (home - 14.).min(space.height - 143.).max(TOP + 48.);
        Self { bottom, width, scale: Scale::new(width, bottom - TOP, count) }
    }
}

pub(super) struct Reader {
    record: Record,
    active: usize,
    at: u64,
    home: f32,
    pulling: Option<Grip>,
    touching: bool,
    pointer: Option<f32>,
    cancel: bool,
    entered: Reveal,
    lens: Prism,
    focus: Prism,
}

impl Reader {
    pub(super) fn busy(&self) -> bool {
        self.pulling.is_some() || self.touching
    }

    fn data(&self) -> &Track {
        &self.record.tracks[self.active]
    }

    fn layout(&self, space: layout::Space) -> Layout {
        Layout::new(space, self.home, self.record.tracks.len())
    }

    pub(super) fn coating(&self, space: layout::Space) -> candlewick_prism::Coating {
        candlewick_prism::Coating::Plot { top: TOP, bottom: self.layout(space).bottom }
    }

    fn pick(&mut self, space: layout::Space, at: Point<Pixels>) {
        let layout = self.layout(space);
        let x = f32::from(at.x) - 1. - LEFT;
        let y = f32::from(at.y);
        let projected = if let Some(mut grip) = self.pulling {
            grip.x -= 1. + LEFT;
            self.pointer = Some(x.clamp(0., layout.width));
            self.cancel = y >= grip.origin - 6.;
            grip.project(x, layout.width, layout.scale)
        } else {
            x
        };
        self.active = layout.scale.lane(projected);
        self.at = self.record.clock.at((y - TOP) / (layout.bottom - TOP));
    }

    fn any(&self) -> bool {
        (0..self.record.tracks.len()).any(|i| self.record.read(i, self.at).pct().is_some())
    }

    fn step(&mut self, forward: bool) {
        let curr = self.at;
        let next = |r: &Track| {
            let a = &r.points;
            let i = if forward {
                a.partition_point(|s| s.at <= curr)
            } else {
                a.partition_point(|s| s.at < curr).checked_sub(1)?
            };
            a.get(i).map(|s| s.at)
        };
        let t = next(self.data()).or_else(|| {
            self.record.tracks.iter().filter_map(next).min_by_key(|t| t.abs_diff(curr))
        });
        if let Some(t) = t {
            self.at = t.clamp(self.record.clock.a, self.record.clock.b);
        }
    }

    fn choose(&mut self, forward: bool) {
        self.active = if forward {
            (self.active + 1).min(self.record.tracks.len() - 1)
        } else {
            self.active.saturating_sub(1)
        };
    }
    pub(super) fn choose_lane(&mut self, index: usize) {
        if index < self.record.tracks.len() {
            self.active = index;
        }
    }
}

impl Glance {
    pub(super) fn can_pull(&self) -> bool {
        record::ready(&self.watch.rows)
    }

    pub(super) fn open_rack(&mut self, grip: Option<Grip>, cx: &mut Context<Self>) {
        self.grip = None;
        let Some(record) = Record::freeze(Watch::read(&self.app)) else { return };
        let active = self
            .watch
            .rows
            .get(self.active())
            .and_then(|r| record.tracks.iter().position(|t| t.row.id == r.id))
            .unwrap_or_default();
        let home = grip.map_or_else(|| f32::from(self.strip_bounds.get().center().y), |g| g.origin);
        let at = record.start(active);
        self.rack = Some(Reader {
            record,
            active,
            at,
            home,
            pulling: grip,
            touching: false,
            pointer: None,
            cancel: false,
            entered: Reveal::start(cx),
            lens: Prism::default(),
            focus: Prism::default(),
        });
        self.ticker.reset();
        self.dragging = None;
        self.pulling = None;
        self.arm = None;
        self.cursor = None;
        cx.notify();
    }

    fn leave_rack(&mut self, accept: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.rack.take() else { return };
        self.watch = Watch::read(&self.app);
        // Don't overwrite a pin if the pointer was dragged back to the
        // grip, the clock changed, or the entire cross-section is blank.
        if accept && !r.cancel && r.at <= self.watch.now && r.any() {
            let prices = r
                .record
                .tracks
                .iter()
                .filter_map(|q| q.at(r.at).map(|s| (q.row.id.clone(), s)))
                .collect();
            self.pinned = Some(trace::Capture { at: r.at, prices, precise: true, receipt: None });
            if let Some(i) = self.watch.rows.iter().position(|r0| r0.id == r.data().row.id) {
                self.locate(i, cx);
            }
        }
        self.probing = optics::Tween::fixed(if self.pinned.is_some() { 1. } else { 0. }, cx);
        self.entered = Reveal::start(cx);
        self.changed = None;
        self.account = Account::read(&self.app, None);
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn rack_access(&mut self, id: crate::market::ProviderId, cx: &mut Context<Self>) {
        self.grip = None;
        if self
            .rack
            .as_ref()
            .is_some_and(|r| r.record.tracks.iter().any(|t| t.row.instrument.provider == id))
        {
            self.rack = None;
            self.watch = Watch::read(&self.app);
            self.unpin(cx);
        }
    }

    pub(super) fn rack_move(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.grip = None;
            if let Some(r) = self.rack.as_mut() {
                r.touching = false;
                if r.pulling.is_some() {
                    self.leave_rack(false, w, cx);
                }
            }
            return;
        }
        if let Some(grip) = self.grip
            && f32::from(e.position.y) < grip.origin - 16.
        {
            self.open_rack(Some(grip), cx);
        }
        if let Some(r) = self.rack.as_mut().filter(|r| r.busy()) {
            r.pick(self.space, e.position);
            cx.notify();
        }
    }

    pub(super) fn rack_up(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.grip = None;
        if let Some(r) = self.rack.as_mut().filter(|r| r.busy()) {
            r.pick(self.space, e.position);
            r.touching = false;
            if r.pulling.is_some() {
                self.leave_rack(true, w, cx);
            }
            cx.notify();
        }
    }

    fn reset_rack(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.rack.as_mut() else { return };
        let id = r.data().row.id.clone();
        let at = r.at;
        if let Some(record) = Record::freeze(Watch::read(&self.app))
            && let Some(i) = record.tracks.iter().position(|t| t.row.id == id)
        {
            r.at = at.clamp(record.clock.a, record.clock.b);
            r.record = record;
            r.active = i;
        } else {
            self.leave_rack(false, w, cx);
        }
        cx.notify();
    }

    pub(super) fn rack_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.rack.as_mut() else { return };
        if e.keystroke.modifiers.modified() {
            return;
        }
        if r.busy() && e.keystroke.key != "escape" {
            cx.stop_propagation();
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" | "w" if !e.is_held => self.leave_rack(false, w, cx),
            "r" if !e.is_held => self.reset_rack(w, cx),
            "right" | "left" => r.choose(e.keystroke.key == "right"),
            "up" | "down" => r.step(e.keystroke.key == "down"),
            "home" => r.at = r.record.clock.a,
            "end" => r.at = r.record.clock.b,
            "enter" if !e.is_held && r.any() => self.leave_rack(true, w, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(feature = "test-support")]
#[derive(Debug, PartialEq)]
pub(in crate::ui) struct Inspection {
    pub active: usize,
    pub at: u64,
    pub points: Vec<[Option<(u64, f64)>; 2]>,
}

#[cfg(feature = "test-support")]
impl Glance {
    pub(in crate::ui) fn rack_state(&self) -> Option<Inspection> {
        let r = self.rack.as_ref()?;
        let points = (0..r.record.tracks.len())
            .map(|i| {
                let p = r.record.read(i, r.at);
                [p.a, p.b].map(|s| s.map(|q| (q.at, q.price)))
            })
            .collect();
        Some(Inspection { active: r.active, at: r.at, points })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_pull_retains_the_gripped_lane_at_every_scale() {
        for n in 2..=30 {
            for w in [280., 360.] {
                let scale = Scale::new(w, 251., n);
                for i in 0..n {
                    for start in [0.17, 0.5, 0.71] {
                        let grip = Grip { x: start * w, index: i, origin: 230. };
                        for (x, expected) in [(0., 0), (grip.x, i), (w, n - 1)] {
                            let lens = grip.project(x, w, scale);
                            assert_eq!(scale.lane(lens), expected);
                        }
                    }
                }
            }
        }
    }
}
