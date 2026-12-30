//! A pair of measured sessions per sweep of the instrument. Each foil
//! starts at an actual minute close. Blank minutes have no foil, not even
//! at zero. The reflected length is proportional to sqrt(CNY turnover).
use super::{View, light::*};

pub const END: u16 = 390;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub day: bool,
    pub minute: u16,
    /// Position in the common linear price range.
    pub level: f32,
    /// Same price on this pair’s own scale when opened.
    pub detail: f32,
    /// Square root of the fraction of the largest minute amount.
    pub mass: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub points: Vec<Point>,
    /// Rightmost minute received, separately for night and day.
    pub ends: [Option<u16>; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub layers: Vec<Layer>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Subdue the non-matching session and minutes beyond the cursor.
    pub compare: Option<(bool, u16, f32)>,
    pub selected: usize,
    /// 0 — from above (turnover), 1 — oblique (price).
    pub elevation: f32,
    /// 1 — front elevation of the selected pair.
    pub isolate: f32,
}

#[derive(Clone, Copy)]
pub struct Plane {
    pub center: f32,
    pub width: f32,
    pub floor: f32,
    isolate: f32,
    pub rise: f32,
    pub depth: f32,
    pub alpha: f32,
}

const DIVIDE: f32 = 0.036;
const HALF: f32 = (1. - DIVIDE) * 0.5;

impl Plane {
    pub fn new((w, h): (f32, f32), count: usize, i: usize, pose: Pose) -> Self {
        let k = if count < 2 { 0.5 } else { i as f32 / (count - 1) as f32 };
        let z = pose.isolate.clamp(0., 1.);
        let a = pose.elevation.clamp(0., 1.);
        let turn = a * (1. - z);
        let spread = (count.max(1) as f32).recip();
        let flat = (i as f32 + 0.5) * spread;
        let tilt = 0.232 + 0.697 * k;
        let baseline = flat + a * (tilt - flat);
        let centered = 0.5 + 0.203 * a;
        let base = baseline + z * (centered - baseline);
        let depth = spread * (0.43 - 0.167 * a);
        Self {
            width: w * (0.815 - 0.13 * (1. - k) * turn),
            center: w * 0.5,
            floor: h * base,
            isolate: if i == pose.selected { z } else { 0. },
            rise: h * a * ((0.199 + 0.029 * k) * (1. - z) + 0.63 * z),
            depth: h * (depth + z * (0.412 - 0.22 * a - depth)),
            alpha: if i == pose.selected { 1. } else { (1. - z).powi(3) },
        }
    }
    pub fn x(self, day: bool, minute: u16) -> f32 {
        let u = minute.min(END) as f32 / END as f32;
        self.center + self.width * if day { DIVIDE * 0.5 + u * HALF } else { -0.5 + u * HALF }
    }
    pub fn tip(self, p: Point) -> (f32, f32) {
        let x = self.x(p.day, p.minute);
        let level = p.level + (p.detail - p.level) * self.isolate;
        (x, self.floor - level * self.rise)
    }
    pub fn pick(self, x: f32) -> Option<(bool, u16)> {
        let day = x >= self.center;
        let t = (x - self.x(day, 0)) / (self.width * HALF).max(0.001);
        (-0.001..=1.001).contains(&t).then(|| (day, (t * END as f32).round() as u16))
    }
    fn front(self, p: Point) -> V {
        let (x, y) = self.tip(p);
        V(x, y, 0.)
    }
}

pub(crate) fn draw(f: &mut Film, v: View, book: &Book, pose: Pose) {
    let wh = (v.width as f32, v.height as f32);
    let a = pose.elevation.clamp(0., 1.);
    let e = (wh.0 / 1220.).clamp(0.6, 1.39);
    for (i, layer) in book.layers.iter().enumerate() {
        let p = Plane::new(wh, book.layers.len(), i, pose);
        if p.alpha < 0.001 {
            continue;
        }
        let hot = i == pose.selected;
        let e = e * p.alpha * if hot { 1.17 } else { 0.70 };
        for (j, end) in layer.ends.iter().enumerate() {
            let day = j == 1;
            let tint = if day { V(1., 0.61, 0.18) } else { V(0.32, 0.55, 1.) };
            let ink = tint.blend(ICE, 0.36);
            let at = |m| {
                let x = p.x(day, m);
                V(x, p.floor, 0.)
            };
            let step = |m| {
                at(m) + V((at(m).0 - p.center) * 0.017, wh.1 * 0.024, 0.) * a * (1. - pose.isolate)
            };
            let dose = e * 0.54;
            // Edge and laminated fibres, physically behind the minute scale.
            if a > 0.01 {
                for index in 1..8 {
                    let v = index as f32 / 8.;
                    let near = at(0).blend(step(0), v);
                    let far = at(END).blend(step(END), v);
                    f.line(
                        near,
                        far,
                        ink * (dose * (0.048 + 0.135 * (v * 5.).cos().abs().powi(8)) * a),
                    );
                }
                for index in (0..=END).step_by(30) {
                    let x = at(index);
                    f.scatter(x, ink * e * 1.74 * a);
                }
            }
            f.line(at(0), at(END), tint * dose);
            f.line(step(0), step(END), ink * (dose * 0.52));
            for k in (0..=END).step_by(5) {
                let weight = if k % 30 == 0 { 0.59 } else { 0.16 };
                f.line(at(k), step(k), ink * (dose * weight));
            }
            if let Some(end) = end {
                f.line(at(0), at(*end), ink * dose);
                for r in 0..=4 {
                    let lift = V(0., -p.rise * r as f32 / 4., 0.);
                    f.line(at(0) + lift, at(END) + lift, ink * (e * 0.059 * a));
                }
                for k in (0..=END).step_by(30) {
                    f.line(at(k), at(k) - V(0., p.rise, 0.), tint * (e * a * 0.048));
                }
            }
        }
        let mut prev = None::<Point>;
        for &point in &layer.points {
            let e = match pose.compare {
                Some((day, minute, amount)) if point.day != day || point.minute > minute => {
                    e * (1. - amount * 0.844)
                }
                _ => e,
            };
            let top = p.front(point);
            let base = V(top.0, p.floor, 0.);
            let size = point.mass;
            let seed = (point.minute as u32) + i as u32 * 713 + if point.day { 12771 } else { 0 };
            let tint = if point.day { V(1., 0.52, 0.059) } else { V(0.15, 0.44, 1.) };
            let gold = V(1., 0.795, 0.36);
            let light = if point.day { V(1., 0.88, 0.51) } else { V(0.68, 0.88, 1.) };
            let spec = (top.0 / wh.0 * 20. + a * 3.7 + top.1 / wh.1 * 10.).sin().abs().powi(14);
            let shine = 0.43 + hash(seed) * 0.64 + spec * 0.71;
            let amp = e * (0.49 + size * 1.82) * (if point.day { 0.94 } else { 1.32 });
            let beam = tint.blend(light, 0.57 * spec);
            let gleam = beam.blend(gold, if point.day { 0.31 } else { 0.06 });
            let cap = top - V(0., (1. - a) * size * p.depth, 0.);
            let glow = amp * (1.48 - 0.72 * a);
            f.line(base, cap, beam * (glow * shine * (1. - 0.84 * a)));
            f.line(base, base + V(0., size * p.depth, 0.), gleam * (glow * 0.74));
            if a > 0.0001 {
                let mid = base.blend(top, 0.935);
                let depth = (base.1 - top.1).max(0.1);
                let angle = (0.5 + top.0 / wh.0) * 6.63 + 3.7 * a + i as f32;
                let z = base.0 / wh.0;
                let fade = amp * a * shine;
                let twist = (wh.1 * 0.062).min(p.width * 0.038) * a * (1. - pose.isolate);
                let split = tint
                    .blend(gold, (angle.cos() * 0.39 + 0.48) * if point.day { 0.74 } else { 0.15 });
                let sheen = f32::from(v.dark);
                let n = depth as usize;
                let beam_dir = (0.35 + z).sin();
                let edge = twist * (0.38 + 0.50 * beam_dir) * 0.47;
                // Thin polished bevel on the same tooth. It never reaches
                // across the central break between the two sessions.
                let far = top + V(-edge * 0.41, edge * 0.73, 0.);
                f.line(top, far, split * (fade * 0.43));
                let change = 6.0 / depth;
                let (mut si, mut co) = (angle * 2.7 + z * 7.3).sin_cos();
                let (ss, cc) = change.sin_cos();
                for j in 0..n {
                    let t = (j as f32) / depth;
                    let bend = si * si;
                    let band = bend.powi(12) * (1. - t);
                    let ray = V(top.0, top.1 + j as f32, 0.);
                    f.scatter(ray, light * (fade * (0.49 * band + 0.049 * bend)));
                    let grain = ray + V(-twist * (0.47 + 0.12 * bend) * (1. - t), 0., 0.);
                    f.scatter(grain, split * (fade * (0.024 + 0.135 * bend * (1. - t))));
                    (si, co) = (si * cc + co * ss, co * cc - si * ss);
                }
                if (point.minute % 5) == 0 || (!point.day && size > 0.1) {
                    f.mist(base, 13. * e, 4. * e, beam * (0.091 * fade));
                    f.mist(top, 24. * e, 11. * e, split * (0.147 * amp * sheen * a));
                }
                f.line(mid, top, gleam * (shine * amp * 0.21 * a));
                f.scatter(top, light * (amp * 7.2 * a));
                if let Some(prior) =
                    prev.filter(|q| q.day == point.day && q.minute + 1 == point.minute)
                {
                    f.line(p.front(prior), top, light * (1.53 * e * a));
                }
                if point.minute % 5 == 0 || size > 0.48 {
                    f.mist(top, 12. * e + 1., 6. * e + 1., tint * (glow * a * 0.097));
                }
                if size > 0.76 || (!point.day && size > 0.415) {
                    f.star(top, e * (2. + 3.25 * size), light * ((0.11 + size) * e * a));
                }
                let count = (a * e * (8. + size * 40.)) as u32;
                for k in 0..count {
                    let b = seed * 731 + (k + 7) * 33;
                    let t = hash(b).sqrt();
                    let dy = (1. - t) * 0.071 * wh.1;
                    let flake = base.blend(top, t) + V(-dy * hash(b + 4), dy * hash(b + 2), 0.);
                    f.scatter(flake, gleam * (e * (0.09 + hash(b + 8).powi(9) * 1.7)));
                }
            }
            prev = Some(point);
        }
    }
}
