//! A single observed price interval, bent around its candle. Changing
//! curvature preserves arc length per unit of time along the reference
//! circle. The measured distance from that circle is always linear.

use super::{
    View,
    light::{AQUA, BLUE, Film, GOLD, ICE, IRIS, V, hash},
    relief::Sample,
};
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Clone, Debug, PartialEq)]
pub struct Orbit {
    pub path: Vec<Sample>,
    pub high: usize,
    pub low: usize,
    pub up: [f32; 3],
    pub down: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    w: f32,
    h: f32,
    /// Angle, length and amplitude of one half of the unfolded strip.
    angle: f32,
    length: f32,
    gain: f32,
    y0: f32,
    open: f32,
    core: (f32, f32, f32),
}

impl Projection {
    pub fn new(w: f32, h: f32, open: f32) -> Self {
        let open = open.clamp(0., 1.);
        let x = (w * 0.5 - 46.).max(1.);
        let y = (h * 0.5 - 33.).max(1.);
        let r = x.min(y);
        let start = PI * 0.8125;
        let angle = start * (1. - open);
        let reach = angle.min(FRAC_PI_2).sin();
        let rise = 2. * (0.5 * angle).sin().powi(2);
        let margin = 1.23;
        let mut gain = 0.235 * r + (0.713 * y - 0.235 * r) * open.powi(3);
        let mut length = (0.70 * r * start) * (1. - open) + x * open;
        if angle > 0.00001 {
            // Keep the inward normal from folding across the centre even
            // on a tall window while the dial is opening.
            gain = gain.min(x * 0.31 / reach).min(length * 0.54 / angle);
            let across = (x / reach - gain * margin) * angle;
            let vertical = (2. * y - margin * gain * (1. + angle.cos().abs())) / rise * angle;
            length = length.min(across).min(vertical).max(0.5);
            gain = gain.min(length * 0.6 / angle);
        }
        let top = -margin * gain;
        let bottom =
            if angle > 0. { length * rise / angle } else { 0. } + margin * gain * angle.cos().abs();
        let y0 = (h - top - bottom) * 0.5;
        let core = (
            w * 0.5 + (w * 0.5 - 18.) * open,
            (h * 0.5 + 0.08 * r) * (1. - open) + y0 * open,
            r * 0.298 * (1. - open) + gain * open,
        );
        Self { w, h, angle, length, gain, y0, open, core }
    }

    pub fn at(self, time: f32, level: f32) -> (f32, f32) {
        let t = time * 2. - 1.;
        let theta = t * self.angle;
        let (s, c) = theta.sin_cos();
        let along =
            if theta.abs() < 0.0001 { t * self.length } else { s * self.length / self.angle };
        // 1 - cos(theta) has poor conditioning as curvature goes to zero.
        let rise = if self.angle == 0. {
            0.
        } else {
            2. * (0.5 * theta).sin().powi(2) * self.length / self.angle
        };
        let offset = level * self.gain;
        (self.w * 0.5 + along + offset * s, self.y0 + rise - offset * c)
    }

    pub fn core(self, level: f32) -> (f32, f32) {
        (self.core.0, self.core.1 - self.core.2 * level)
    }

    /// Invert the same circle on which prices are drawn. Do not turn
    /// movement in the negative space inside the dial into a time.
    pub fn pick(self, x: f32, y: f32) -> Option<f32> {
        let x = x - self.w * 0.5;
        let y = y - self.y0;
        let t = if self.angle < 1e-5 {
            x / self.length
        } else {
            (x * self.angle).atan2(self.length - y * self.angle) / self.angle
        };
        if t.abs() > 1. + (11. / self.length).min(0.06) {
            return None;
        }
        let t = (t * 0.5 + 0.5).clamp(0., 1.);
        let (px, py) = self.at(t, 0.);
        ((x + self.w * 0.5 - px).hypot(y + self.y0 - py) <= 1.32 * self.gain + 17.).then_some(t)
    }
}

fn color([r, g, b]: [f32; 3]) -> V {
    V(r, g, b)
}

impl Orbit {
    fn ink(&self, value: f32) -> V {
        if value == 0. {
            ICE
        } else if value > 0. {
            color(self.up)
        } else {
            color(self.down)
        }
    }
}

/// Draw in logical units. The material uses device samples so a hairline
/// keeps a sharp core and the surrounding light has the same angular size.
struct Lens {
    space: Projection,
    scale: V,
    weight: f32,
    dark: bool,
}

impl Lens {
    fn pos(&self, (x, y): (f32, f32)) -> V {
        V(x * self.scale.0, y * self.scale.1, 0.)
    }
    fn at(&self, x: f32, y: f32) -> V {
        self.pos(self.space.at(x, y))
    }
}

pub(crate) fn draw(f: &mut Film, v: View, orbit: &Orbit, space: Projection) {
    let scale = V(v.width as f32 / space.w, v.height as f32 / space.h, 0.);
    let lens = Lens {
        space,
        scale,
        dark: v.dark,
        weight: (scale.0 * scale.1).sqrt().clamp(0.73, 2.3) * if v.dark { 1. } else { 0.78 },
    };
    dial(f, &lens);
    if orbit.path.is_empty() {
        return;
    }
    path(f, &lens, orbit);
    wick(f, &lens, orbit);
}

/// The engraving is confined to the edges. The clear area between them
/// carries just the zero circle, its divisions and the measurements.
fn dial(f: &mut Film, l: &Lens) {
    let flat = l.space.open;
    let weight = l.weight;
    let rays = ((l.space.length * l.scale.0 * 2.).round() as usize).clamp(480, 2160);
    let at = |x, y| l.at(x, y);
    for i in 0..rays {
        let t = i as f32 / rays as f32;
        let next = (i + 1) as f32 / rays as f32;
        let incidence = (t * 5.2 - 0.23 + flat * 1.2).cos().powi(12);
        let iridescence = (2. * PI * t + 0.47).cos();
        let glass = BLUE.blend(AQUA, iridescence.max(0.)).blend(IRIS, (-iridescence).max(0.));
        let light = glass.blend(ICE, 0.20 + 0.58 * incidence);
        let fine = (62. * t + 0.91 + flat * 2.2).sin().powi(6);
        let glint = (t * 8.15 + 0.37 + flat * 2.13).cos().powi(28);
        let leaf = light.blend(GOLD, (t * 3.07 - 1.75).cos().powi(12));
        let fading = 1. - flat * 0.74;
        let energy = weight * (0.51 + incidence * 0.78) * fading;
        for (r, power) in [
            (-1.2, 0.13),
            (-1.08, 0.24),
            (-1., 0.21),
            (0., 0.50),
            (1., 0.19),
            (1.06, 0.37),
            (1.19, 0.10),
            (1.21, 0.42),
        ] {
            let ink = if r == 0. { ICE * (weight * 0.56) } else { light * (power * energy) };
            f.line(at(t, r), at(next, r), ink);
        }
        let seed = i as u32;
        // A fine comb of optical cuts, entirely outside the data range.
        for side in [1., -1.] {
            let edge = side * (1.017 + hash(seed) * 0.190);
            let a = at(t, edge);
            let count = if side > 0. { 1. } else { 0.62 };
            let edge_light = if side > 0. { leaf } else { light };
            let strength = count * energy;
            let stretch = (0.018 + 0.014 * fine) * (1.0 - flat) * (1. - t);
            let b = at(t + stretch, side * 1.069);
            f.line(a, b, edge_light * (0.036 * strength * (0.5 + hash(seed + 45))));
            f.scatter(a, edge_light * (hash(seed + 413).powi(5) * 3.6 * strength));
            if i % 9 == 0 {
                let blur = (l.space.gain * l.scale.0 * 0.29).clamp(8., 31.);
                f.mist(a, blur, blur, glass * (strength * (0.019 + 0.064 * glint)));
            }
            // Reflections off a bevel cut in opposite directions. The
            // engraving stays inside its own thin cylindrical wall.
            let edge = |t: f32, d: f32| {
                let twist = (PI * (t * 8.0 + d * 0.48) + flat).sin();
                at(t, side * (1.128 + twist * 0.083))
            };
            for k in 0..7 {
                let fraction = k as f32 / 6.;
                let tint = glass.blend(edge_light, fraction);
                let energy = if k == 6 || k == 0 { 0.30 } else { 0.052 };
                let value = (0.26 + 0.75 * fine + glint * 2.1) * energy;
                f.line(edge(t, fraction), edge(next, fraction), tint * (value * strength));
            }
            if i % 4 == 0 {
                f.line(
                    at(t, side * 1.048),
                    at(t, side * 1.188),
                    ICE * (strength * (0.023 + 0.139 * glint)),
                );
            }
            if i % 29 == 0 {
                let point = at(t, side * (1.023 + hash(seed + 2) * 0.16));
                f.star(point, 2.7 * l.scale.0, edge_light * (0.48 * strength * glint));
            }
        }
    }
    for index in 0..=240 {
        let t = index as f32 / 240.;
        let major = index % 30 == 0;
        let mid = index % 6 == 0;
        let (n, ink) = if major {
            (0.28, GOLD.blend(ICE, 0.24) * 1.8)
        } else if mid {
            (0.13, ICE * 0.68)
        } else {
            (0.052, ICE * 0.21)
        };
        f.line(at(t, 1.05), at(t, 1.05 + n), ink * weight * (1. - 0.46 * flat));
        if mid {
            f.line(at(t, -1.04), at(t, -1.04 - n * 0.4), ink * (weight * 0.58));
            f.line(at(t, -0.047), at(t, 0.047), ICE * (weight * 0.54));
        }
        if major {
            for j in -9..=9 {
                let y = j as f32 * 0.1;
                f.line(at(t, y), at(t, y + 0.045), ICE * (weight * 0.105));
            }
        }
    }
    for t in [0., 1.] {
        for i in -10i32..=10 {
            let y = i as f32 / 10.;
            let len = if i % 5 == 0 { 0.018 } else { 0.006 };
            let offset = if t == 0. { -len } else { len };
            f.line(at(t, y), at(t + offset, y), ICE * (0.68 * weight));
        }
        f.line(at(t, -1.12), at(t, 1.13), ICE * (weight * 0.28));
    }
}

fn path(f: &mut Film, l: &Lens, orbit: &Orbit) {
    let at = |x, y| l.at(x, y);
    for (i, pair) in orbit.path.windows(2).enumerate() {
        let [a, b] = [pair[0], pair[1]];
        if b.gap {
            continue;
        }
        let length = l.space.length * 2. * (b.x - a.x).max(0.) * l.scale.0;
        let steps = length.ceil().clamp(1., 4096.) as u32;
        let (mut prev, mut base) = (at(a.x, a.y), at(a.x, 0.));
        for j in 1..=steps {
            let t = j as f32 / steps as f32;
            let x = a.x + t * (b.x - a.x);
            let y = a.y + t * (b.y - a.y);
            let pos = at(x, y);
            let zero = at(x, 0.);
            let ink = if l.dark {
                orbit.ink(y)
            } else {
                let c = orbit.ink(y);
                V(c.0.powi(2), c.1.powi(2), c.2.powi(2)) * 2.15
            };
            let power = l.weight * (length / steps as f32).min(1.);
            let seed = (i * 5009 + j as usize) as u32;
            let amount = hash(seed).powi(6);
            f.line(
                prev,
                pos,
                ink.blend(ICE, if l.dark { 0.13 } else { 0.015 }) * (2.45 * l.weight),
            );
            f.line(zero, pos, ink * (power * (0.059 + 0.29 * amount)));
            let bands = 6;
            for k in 1..=bands {
                let offset = k as f32 / bands as f32;
                let light = 0.021 + 0.41 * (1. - offset).powi(4);
                f.line(prev.blend(base, offset), pos.blend(zero, offset), ink * (power * light));
            }
            for k in 0..6 {
                let depth = hash(seed + k * 97);
                let pt = pos.blend(zero, depth);
                f.scatter(pt, ink * (hash(seed + k * 37 + 3239).powi(6) * power * 1.84));
            }
            if j % 5 == 0 {
                let radius = 10. * l.scale.0;
                f.mist(pos, radius, radius, ink * (0.06 * power));
            }
            prev = pos;
            base = zero;
        }
    }
    for (i, pt) in orbit.path.iter().enumerate() {
        let ink = orbit.ink(pt.y);
        let pos = at(pt.x, pt.y);
        if i == orbit.high || i == orbit.low || i + 1 == orbit.path.len() || i == 0 {
            f.star(pos, l.scale.0 * 7.3, ink * 2.47);
        } else if pt.gap || orbit.path[i + 1].gap {
            f.star(pos, l.scale.0 * 2.78, ink * 1.7);
        } else {
            f.scatter(pos, ink * 3.6);
        }
    }
}

fn wick(f: &mut Film, l: &Lens, orbit: &Orbit) {
    let high = orbit.path[orbit.high];
    let low = orbit.path[orbit.low];
    let Some(end) = orbit.path.last() else { return };
    let hub = |n| l.pos(l.space.core(n));
    let center = hub(0.);
    let width = (l.space.core.2 * 0.162).clamp(5., 12.) * l.scale.0;
    let size = l.space.core.2 * l.scale.1;
    let ink = orbit.ink(end.y);
    let (a, b) = (hub(high.y), hub(low.y));
    let power = 1. - l.space.open;
    // Join the wick to its two true extremal observations. The loom is
    // withdrawn as the curved time axis straightens.
    for (reading, tip, sign) in [(high, a, -1.), (low, b, 1.)] {
        if reading.y == 0. {
            continue;
        }
        let color = orbit.ink(reading.y);
        let aperture = l.at(reading.x, -1.23);
        let axis = l.at(reading.x, reading.y);
        let last = tip + V(0., sign * 4., 0.);
        let bend = tip.blend(aperture, 0.60);
        f.line(aperture, axis, color * (0.29 * power));
        for k in 0..39 {
            let seed = (k * 739) as u32;
            let ct = (hash(seed) - 0.5) * 1.32;
            let yaw = (reading.x + ct * 0.085).clamp(0., 1.);
            let source = l.at(yaw, -1.21);
            let middle = bend + V(ct * size * 0.61, sign * size * 0.3, 0.);
            let mut prev = source;
            let tone = color.blend(ICE, hash(seed + 67)) * (0.032 * l.weight * power.powi(2));
            for n in 1..=30 {
                let t = n as f32 / 30.;
                let p = source.blend(middle, t).blend(middle.blend(last, t), t);
                f.line(prev, p, tone);
                if hash(seed + n) > 0.84 {
                    f.scatter(p, tone * 12.);
                }
                prev = p;
            }
        }
    }
    // Two open crystal caps and a prismatic body. All four ordinates are
    // shared with the calibrated overlay.
    for i in -10i32..=10 {
        let y = i as f32 * 0.1;
        let gain = if i % 5 == 0 { 0.36 } else { 0.115 };
        let delta = V(width * (1.82 + gain), 0., 0.);
        f.line(hub(y) - delta, hub(y) + delta, ICE * (l.weight * gain * power));
    }
    let arm = V(width, 0., 0.);
    // Engraved collars. Viewed down the side, the back and front edges
    // have different intensity, while their centres share the price axis.
    for level in [-1., 0., 1.] {
        let middle = hub(level);
        let rx = width * (if level == 0. { 2.55 } else { 2.10 });
        for i in 0..100 {
            let at = |i: i32| {
                let (s, c) = (i as f32 * PI * 0.02).sin_cos();
                middle + V(c * rx, s * width * 0.31, 0.)
            };
            let shade = if i < 50 { 0.60 } else { 0.16 };
            let light = if level == 0. { GOLD.blend(ICE, 0.38) } else { ICE };
            f.line(at(i), at(i + 1), light * (l.weight * shade * power));
        }
    }
    f.mist(center, width * 3.9, size * 1.31, ink * 0.12);
    f.line(a, b, ICE * (2. * l.weight));
    for p in [a, b] {
        f.line(p - arm * 0.5, p + arm * 0.5, ICE * (1.2 * l.weight));
    }
    let close = hub(end.y);
    let n = (width * 2.).ceil().max(2.) as u32;
    for j in 0..=n {
        let u = j as f32 / n as f32 * 2. - 1.;
        let strength = 0.30 + 1.46 * u.abs().powi(10) + 0.54 * (u * 2. - 0.4).cos().powi(6);
        f.line(center + arm * u, close + arm * u, ink * strength);
    }
    for i in 0..400 {
        let z = hash(i);
        let x = hash(i + 45) * 2. - 1.;
        let spot = center.blend(close, z) + arm * x;
        f.scatter(spot, ICE * (0.8 * ink.1 * hash(i + 171).powi(2)));
    }
    f.line(center - arm, center + arm, ICE * l.weight);
    f.line(close - arm, close + arm, ink * (2.6 * l.weight));
    f.star(close, 6.5 * l.scale.0, ink * 2.);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_inverts_the_dial_through_the_entire_unfold() {
        for (w, h) in [(375., 350.), (610., 520.), (1040., 630.), (370., 1160.), (1430., 320.)] {
            for i in 0..=119 {
                let p = Projection::new(w, h, i as f32 / 119.);
                for j in 0..=100 {
                    let t = j as f32 * 0.01;
                    for y in [-1., 0., 1.] {
                        let (x, y) = p.at(t, y);
                        assert!(x >= 0. && x < w && y >= 0. && y < h, "{w} {h} {p:?} {x} {y}");
                        let picked = p.pick(x, y).unwrap();
                        assert!((picked - t).abs() < 0.00001, "{picked} {t}");
                    }
                }
            }
        }
    }
}
