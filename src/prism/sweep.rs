//! A signed price profile on an open cylinder. Time travels clockwise
//! through a fixed arc. Height is measured vertically from the section
//! through the selected price, with exactly the same gain as the wick.

use crate::{
    Cut, Lens, Reading, View,
    light::{AQUA, BLUE, Film, GOLD, ICE, IRIS, V, hash},
    relief::Sample,
};
use std::f32::consts::PI;

/// The front view is shared by the quick panel and the time projection.
pub const REST: (f32, f32) = (-0.59, -0.30);

#[derive(Debug, Clone, PartialEq)]
pub struct Sweep {
    pub path: Vec<Sample>,
    pub reading: Reading,
    pub cut: Cut,
    pub spin: Option<f32>,
    pub spread: f32,
    pub anchored: bool,
}

#[derive(Debug, Copy, Clone)]
struct Space {
    center: V,
    gain: f32,
    radius: f32,
    yaw: f32,
    tilt: f32,
    arc: f32,
}

impl Space {
    fn new(l: &Lens, v: View, spread: f32) -> Self {
        // At rest the engraving is a flat, readable graph facing the
        // viewer. Orbiting and unfolding reveal the curved base plane.
        let pitch = (v.pitch - REST.1 - 0.54 * spread).clamp(-0.78, 0.78);
        let arc = (0.835 + 0.585 * spread) * PI;
        Self {
            center: l.center,
            gain: l.scale * 0.9 * 0.306,
            radius: l.scale * 0.403 * (1. + 0.071 * (1. - spread)),
            yaw: v.yaw - REST.0 + 0.5 * (arc - PI),
            tilt: pitch.sin() * 0.53,
            arc,
        }
    }

    fn rail(self, time: f32, value: f32, radial: f32) -> V {
        let t = self.yaw + (time - 1.) * self.arc;
        let (s, c) = t.sin_cos();
        let r = self.radius * radial;
        self.center + V(c * r, -s * r * self.tilt - value * self.gain, s)
    }
}

fn ink(t: f32) -> V {
    let edge = (t * PI * 0.81).sin();
    IRIS.blend(BLUE, (t * 2.7).min(1.)).blend(AQUA, t.powi(2)).blend(ICE, edge * 0.39)
}

/// When the timeline is inspected, the decorative fibres unfold on to
/// the time cylinder. The measured line is already in place at each frame.
#[derive(Clone, Copy)]
pub(super) struct Peel<'a> {
    space: Space,
    pub amount: f32,
    path: &'a [Sample],
}

impl Peel<'_> {
    pub fn at(self, u: f32) -> (V, V) {
        if self.path.is_empty() {
            return (self.space.center, self.space.center);
        }
        let index = self.path.partition_point(|pt| pt.x < u).min(self.path.len() - 1);
        let sample = self.path[index];
        let at = |height| self.space.rail(sample.x, height, 1.);
        (at(0.), at(sample.y))
    }
}

pub(crate) fn draw(f: &mut Film, engraving: &mut crate::loom::Engraving, v: View, data: &Sweep) {
    let l = &Lens::new(v);
    let spread = data.spread.clamp(0., 1.);
    let s = Space::new(l, v, spread);
    if spread < 1. {
        let roll = Some(Peel { space: s, amount: spread, path: &data.path });
        engraving.draw(f, v, data.spin, data.cut, Some(data.reading), roll);
    }
    let amount = if data.spin.is_none() { v.open * 0.81 + 0.19 } else { 1. };
    let size = l.scale;
    let weight = (size / 310.).clamp(0.68, 1.72) * amount;
    let energy = if v.dark { 1. } else { 0.73 } * weight;
    let light = energy * spread;
    let edge = energy * (0.31 + 0.69 * spread);
    let at = |t, y| s.rail(t, y, 1.);
    let hidden = |z: f32| (0.94 + z * 0.40).max(0.20);
    // The transparent dial is divided in time, independently of the
    // sampling rate. It remains visible through a break in observations.
    if light > 0. {
        for i in 0..384u32 {
            let u = i as f32 / 384.;
            let next = (i + 1) as f32 / 384.;
            let color = ink(u).blend(ICE, 0.34);
            let tone = hidden(at(u, 0.).2) * light;
            for (r, density) in
                [(0.25, 0.20), (0.51, 0.20), (0.77, 0.17), (0.92, 0.30), (1., 0.89), (1.1, 0.61)]
            {
                f.line(s.rail(u, 0., r), s.rail(next, 0., r), color * (density * tone));
            }
            let rt = if i % 32 == 0 {
                1.19
            } else if i % 8 == 0 {
                1.12
            } else {
                1.055
            };
            f.line(
                at(u, 0.),
                s.rail(u, 0., rt),
                if i % 32 == 0 { GOLD * (1.85 * tone) } else { ICE * 0.49 * tone },
            );
            if i % 32 == 0 {
                f.line(s.rail(u, 0., 0.), at(u, 0.), color * (0.28 * tone));
                f.star(s.rail(u, 0., 1.1), size * 0.012, ICE * (0.73 * tone));
                for i in -10..=10 {
                    let y = i as f32 / 10.;
                    f.scatter(at(u, y), color * (1.68 * tone));
                }
            }
        }
        for &u in &[0., 1.] {
            f.line(at(u, -1.), at(u, 1.), ICE * (0.34 * light));
            for j in -10..=10 {
                let a = j as f32 * 0.1;
                let r = if j % 5 == 0 { 1.080 } else { 1.05 };
                f.line(at(u, a), s.rail(u, a, r), ICE * (0.45 * light));
            }
        }
    }
    f.bore(s.center, size * (0.158 - 0.044 * spread), size * 0.379, 0.99 - 0.23 * spread);
    for (i, pair) in data.path.windows(2).enumerate() {
        let [a, b] = [pair[0], pair[1]];
        if b.gap {
            continue;
        }
        let length = (b.x - a.x) * s.radius * s.arc;
        let steps = length.ceil().max(1.) as u32;
        let mut prev = at(a.x, a.y);
        let mut base = at(a.x, 0.);
        for j in 1..=steps {
            let t = j as f32 / steps as f32;
            let u = a.x + (b.x - a.x) * t;
            let y = a.y + (b.y - a.y) * t;
            let spot = at(u, y);
            let zero = at(u, 0.);
            let motion = hidden(spot.2);
            let power = light * motion;
            let color = ink(u);
            let coat = (power + 0.09 * (1. - spread) * energy) * (length / steps as f32).min(1.);
            let seed = 1709 * i as u32 + j;
            let grain = hash(seed);
            f.line(prev, spot, color.blend(ICE, 0.55) * (edge * motion * 3.62));
            f.line(zero, spot, color * (coat * (0.07 + grain.powi(5) * 0.34)));
            if spread > 0.0 {
                for k in 1..=10 {
                    let layer = k as f32 / 11.;
                    let tone = 0.043 + 0.51 * (1. - layer).powi(7);
                    f.line(prev.blend(base, layer), spot.blend(zero, layer), color * (coat * tone));
                }
            }
            for k in 0..14 {
                let v = hash(seed + 41 * k);
                let strength = hash(seed + 331 * k + 525).powi(6);
                f.scatter(spot.blend(zero, v), color * (coat * strength * 2.7));
            }
            if i % 4 == 0 {
                f.mist(spot, size * 0.046, size * 0.043, color * (0.051 * coat));
            }
            base = zero;
            prev = spot;
        }
    }

    for (i, pt) in data.path.iter().enumerate() {
        let pos = at(pt.x, pt.y);
        let col = ink(pt.x).blend(ICE, 0.66);
        if pt.gap || i == 0 || i + 1 == data.path.len() || data.path[i + 1].gap {
            f.star(pos, size * 0.017, col * (light * 2.13));
        } else {
            f.scatter(pos, col * (4.5 * light * hidden(pos.2)));
        }
    }
    if let Some(anchor) = data.path.first() {
        let pos = at(anchor.x, anchor.y);
        if data.anchored {
            f.line(s.center, pos, GOLD * (1.13 * light));
        }
        f.star(pos, size * 0.024, GOLD * (2.13 * edge));
    }
    if let Some(end) = data.path.last() {
        let pos = at(end.x, end.y);
        let tip = s.center + V(0., -s.gain * data.reading.last, 0.);
        let [r, g, b] = data.reading.color;
        let color = V(r, g, b);
        f.line(pos, tip, color * (1.05 * light));
        f.star(pos, size * 0.016, color * (3. * edge));
    }
    super::loom::spindle(f, &Lens { scale: l.scale * 0.90, ..*l }, data.reading);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_price_scale_is_constant_at_every_time_and_orientation() {
        let v = View { width: 572, height: 420, dark: true, yaw: -0.59, pitch: -0.30, open: 1. };
        let l = Lens::new(v);
        let unit = Reading::axis(v.width as f32, v.height as f32);
        for i in 0..32 {
            for spread in [0., 0.25, 0.5, 0.75, 1.] {
                let space = Space::new(
                    &l,
                    View { yaw: i as f32 / 5., pitch: i as f32 / 22. - 0.72, ..v },
                    spread,
                );
                for time in 0..=100 {
                    let point = |y| space.rail(time as f32 / 100., y, 1.);
                    for height in -10..=10 {
                        let y = height as f32 / 10.;
                        let a = point(y);
                        assert!((a.1 - point(0.).1 + unit * y).abs() < 0.0001);
                        assert!(
                            a.0 > 0. && a.0 < v.width as f32 && a.1 > 0. && a.1 < v.height as f32
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_flat_quote_is_a_flat_engraving_at_rest_and_time_moves_to_the_right() {
        let v = View { width: 572, height: 420, dark: true, yaw: REST.0, pitch: REST.1, open: 1. };
        let s = Space::new(&Lens::new(v), v, 0.);
        let left = s.rail(0., 0.12, 1.);
        let mut last = left.0;
        for i in 1..=720 {
            let sample = s.rail(i as f32 / 720., 0.12, 1.);
            assert_eq!(sample.1, left.1);
            assert!(sample.0 > last);
            last = sample.0;
        }
    }
}
