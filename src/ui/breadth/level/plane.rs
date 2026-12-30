use super::*;
use candlewick_prism::breadth::Field;
use gpui_kit::App as GpuiApp;
use ui::optics::Plate;

pub(in crate::ui::breadth) struct Plane {
    at: f32,
    active: usize,
    points: Vec<(Outcome, String)>,
    phase: f32,
    layer: Prism,
}

impl Level {
    pub(in crate::ui::breadth) fn projection(
        &self,
        desk: &Overview,
        w: &Window,
        cx: &GpuiApp,
    ) -> Plane {
        let phase = self.started.phase(310., w, cx);
        let points = desk
            .watch
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let Some(q) = self.observation(i) else {
                    return (Outcome::Unknown, "—".into());
                };
                (q.outcome, format::threshold(q.target, row.instrument.decimals))
            })
            .collect();
        Plane {
            at: (self.rate.value / desk.section.limit) as f32,
            active: desk.selected,
            points,
            phase: 1. - (1. - phase).powi(3),
            layer: self.plane.clone(),
        }
    }
}

impl Outcome {
    pub(super) fn draw(self, g: &mut Plate, pos: (f32, f32), r: f32, p: Palette, alpha: f32) {
        let (x, y) = pos;
        let ink = self.ink(p).opacity(alpha);
        let bg = p.plot.opacity(alpha);
        g.dot(pos, r + 1.4, bg);
        g.dot(pos, r, ink);
        if self != Outcome::Now {
            g.dot(pos, r * 0.71, bg);
            if self == Outcome::Earlier {
                g.dot(pos, r * 0.30, ink);
            } else if self == Outcome::Unknown {
                g.fill(x - r * 0.46, y - 0.5, r * 0.92, 1., ink);
            }
        } else {
            g.dot(pos, r * 0.33, gpui_kit::white().opacity(alpha));
        }
    }
}

impl Plane {
    pub(in crate::ui::breadth) fn draw(
        &self,
        g: &mut Plate,
        field: Arc<Field>,
        open: f32,
        p: Palette,
        cx: &mut GpuiApp,
    ) {
        let proj = field.projection;
        let k = self.phase;
        let y = proj.y(self.at);
        let left = proj.left;
        let right = g.w - left;
        let height = field.height;
        let fade = (height * 0.10).min(47.);
        let tint = p.plot.opacity(k * if p.dark { 0.52 } else { 0.37 });
        let clear = tint.alpha(0.);
        g.fill(left, y - fade, right - left, fade, optics::gradient(180., clear, tint));
        g.fill(left, y, right - left, fade, optics::gradient(180., tint, clear));
        self.layer.section(g, field, p.dark, open, self.at, k);
        let brass = p.brass.opacity(k);
        g.fill(left - 8., y - 0.45, right - left + 16., 0.9, brass.opacity(0.87));
        for (x, d) in [(left, -1.), (right, 1.)] {
            let mid = x + d * 9.;
            let ring = (mid, y);
            g.bloom(ring, 11., brass.opacity(0.74));
            g.dot(ring, 7.1, brass);
            g.dot(ring, 5.8, p.plot);
            for i in -1..=1 {
                let extent = if i == 0 { 3.6 } else { 2.4 };
                g.fill(mid - extent, y + 2.38 * i as f32 - 0.5, extent * 2., 1., brass);
            }
        }
        let w = proj.stride;
        let roomy = w >= 60.;
        let rack = (height * 0.049).clamp(10., 22.);
        let rail = rack + (height * 0.043).clamp(6., 14.);
        for (i, (state, price)) in self.points.iter().enumerate() {
            let x = proj.x(i);
            let hot = i == self.active;
            let ink = state.ink(p).opacity(k);
            let r = (w * 0.22).min(if hot { 5.8 } else { 4.2 });
            state.draw(g, (x, y), r, p, k);
            if (!hot && !roomy) || k < 0.2 {
                continue;
            }
            let span = if hot && !roomy { 115. } else { w - 5. };
            let left_bound = left.min(44.) + span * 0.5;
            let mid = x.clamp(left_bound, (g.w - left_bound).max(left_bound));
            let alpha = ((k - 0.2) / 0.8).clamp(0., 1.);
            let hue = if hot { brass } else { p.foreground.opacity(alpha) };
            let size = if hot {
                14.
            } else if w < 115. {
                11.
            } else {
                12.5
            };
            let width = g.numeral((mid, rack), price.clone(), (size, span), hue, Align::Center, cx);
            if height > 185. {
                let reach = (0.7 * width).min(w * 0.39).max(4.);
                if (mid - x).abs() > reach {
                    g.fill(mid.min(x), rail, (mid - x).abs(), 0.8, brass.opacity(0.62));
                }
                let color = if hot { brass } else { ink.opacity(0.63) };
                for (a, lo, hi) in
                    [(x - reach, color.alpha(0.), color), (x, color, color.alpha(0.))]
                {
                    g.fill(a, rail, reach, 0.85, optics::gradient(90., lo, hi));
                }
                g.fill(x - 0.45, rail, 0.9, 4., color);
                if hot && y > rail + 35. {
                    let gap = y - rail - 18.;
                    g.fill(
                        x - 0.48,
                        rail + 4.,
                        0.96,
                        gap,
                        optics::gradient(180., brass.opacity(0.33), brass.opacity(0.72)),
                    );
                }
            }
        }
    }
}

impl Overview {
    pub(in crate::ui::breadth) fn line_down(
        &mut self,
        e: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        if e.modifiers.secondary(cx) {
            if self.level.is_some() {
                if let Some((_, _, Some(i))) = self.hit_scale(e.position) {
                    self.choose(i, cx);
                    self.enter(true, cx);
                }
                return true;
            }
            return false;
        }
        let Some((near_scale, level, slot)) = self.hit_scale(e.position) else { return false };
        if self.level.is_some() && !near_scale && !self.on_plot(e.position) {
            if let Some(i) = slot {
                self.choose(i, cx);
                if e.click_count >= 2 {
                    self.enter(false, cx);
                }
            }
            return true;
        }
        if self.level.is_none() {
            if !near_scale || self.transfer.as_ref().is_some_and(|tr| tr.unsettled(cx)) {
                return false;
            }
            self.inspect(Some(level), cx);
        } else if let Some(line) = &mut self.level {
            line.hand = true;
            if let Some(i) = slot {
                self.choose(i, cx);
            }
            self.adjust(level, cx);
        }
        true
    }

    pub(in crate::ui::breadth) fn line_move(
        &mut self,
        e: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(line) = &self.level else { return false };
        if line.hand && e.pressed_button != Some(MouseButton::Left) {
            self.level.as_mut().unwrap().release();
        }
        if let Some((_, pct, slot)) = self.hit_scale(e.position) {
            if self.level.as_ref().is_some_and(|l| l.hand) {
                self.adjust(pct, cx);
            } else if let Some(i) = slot {
                self.choose(i, cx);
            }
        }
        true
    }

    pub(in crate::ui::breadth) fn line_up(
        &mut self,
        e: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(level) = &mut self.level
            && level.hand
        {
            level.release();
            if let Some((_, pct, _)) = self.hit_scale(e.position) {
                self.adjust(pct, cx);
            }
        }
    }
}
