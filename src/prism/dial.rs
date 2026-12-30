//! A tape wound on an open drum. Its rim moves in elapsed receipt time.
//! The hairline stays still, so a horizontal drag can move time smoothly
//! without moving the scale or implying an interpolated market price.

mod train;

use crate::{View, light::*, relief::Sample};
use std::f32::consts::{PI, TAU};

const ARC: f32 = 5. * PI / 3.;

#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub path: Vec<Sample>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    /// Requested instant in the selected interval.
    pub time: f32,
    /// Actual observation, which may be a little earlier or unavailable.
    pub sample: Option<Sample>,
}

#[derive(Clone, Copy)]
pub struct Frame {
    center: V,
    radius: f32,
    incline: f32,
    gain: f32,
    open: f32,
}

impl Frame {
    pub fn new(w: f32, h: f32, open: f32) -> Self {
        let radius = (w * 0.341).min(h * 0.464);
        let open = open * open * (3. - 2. * open);
        Self {
            center: V(w * 0.421, h * 0.454, 0.),
            radius,
            incline: 0.183 + 0.235 * open,
            gain: h * 0.235,
            open,
        }
    }
    pub fn at(self, level: f32) -> (f32, f32) {
        let pt = self.point(0., 1., level);
        (pt.0, pt.1)
    }
    pub fn travel(self, pixels: f32) -> f32 {
        // A little gearing allows a full revolution inside the panel.
        pixels / (1.78 * self.radius).max(1.)
    }
    fn point(self, angle: f32, radius: f32, level: f32) -> V {
        let (s, c) = angle.sin_cos();
        let r = self.radius * radius;
        self.center + V(s * r, c * r * self.incline - level * self.gain, c * radius)
    }
}

struct Drum {
    m: Frame,
    hand: Hand,
    power: f32,
}

impl Drum {
    #[inline]
    fn turn(&self, time: f32) -> f32 {
        (time - self.hand.time) * ARC
    }
    fn tone(&self, pt: V) -> f32 {
        self.power * (0.64 + 0.38 * pt.2)
    }
    /// The two fixed bevels frame a 300-degree continuously graduated
    /// arc. Its open sixth prevents a visual jump from B back to A.
    fn case(&self, f: &mut Film) {
        let m = self.m;
        let r = m.radius;
        for i in 0..720 {
            let a = TAU * i as f32 / 720.;
            let b = TAU * (i + 1) as f32 / 720.;
            let outer = m.point(a, 1.16, 0.);
            let shade = self.tone(outer) * (0.24 + 0.76 * m.open);
            let spec = (a * 3. - 0.42).sin().abs().powi(18);
            let edge = GOLD.blend(ICE, (a.sin() * 0.49 + 0.42).clamp(0., 1.));
            for (rad, y, ink, k) in [
                (1.145, 0.015, edge, 0.38 + spec),
                (1.180, -0.035, ICE, 0.73 + spec * 1.71),
                (1.169, -0.096, BLUE, 0.65),
                (1.155, -0.166, GOLD, 0.5 + spec),
                (0.876, -0.075, BLUE, 0.47),
                (0.877, 0.018, edge, 0.41),
            ] {
                f.line(m.point(a, rad, y), m.point(b, rad, y), ink * (shade * k));
            }
            let tooth = if i % 5 == 0 { 0.170 } else { 0.136 };
            f.line(
                m.point(a, 1.177, -0.036),
                m.point(a, 1.162, -tooth),
                edge * (shade * (0.11 + spec * 0.37)),
            );
            let bevel = |v: f32| m.point(a, 1.14 + 0.038 * v, 0.016 - 0.048 * v * v);
            f.line(bevel(0.), bevel(1.), edge * (shade * (0.058 + spec * 0.67)));
            if i % 3 == 0 {
                let grain = hash(281 * i + 1001);
                let frost = ICE.blend(AQUA, grain);
                f.scatter(
                    m.point(a, 1.13 + grain * 0.052, -0.045 - 0.091 * hash(i + 137)),
                    frost * (shade * 3.9 * grain.powi(2)),
                );
            }
            if i % 120 == 68 {
                f.star(bevel(0.6), r * 0.041, edge * (shade * 2.18));
            }
            if i % 180 == 0 {
                f.star(m.point(a, 1.17, -0.035), r * 0.035, ICE * shade);
            }
        }
        for i in 0..=240 {
            let u = i as f32 / 240.;
            let a = self.turn(u);
            let pt = m.point(a, 1.0, 0.);
            let energy = self.tone(pt);
            let major = i % 20 == 0;
            let ink = if i == 0 || i == 240 {
                GOLD
            } else if major {
                ICE
            } else {
                AQUA
            };
            let (out, strength) = if major {
                (1.148, 1.51)
            } else if i % 5 == 0 {
                (1.105, 0.87)
            } else {
                (1.065, 0.46)
            };
            f.line(m.point(a, 1.009, 0.), m.point(a, out, 0.), ink * (energy * strength));
            if major {
                let pt = m.point(a, 0.915, 0.);
                f.line(pt, m.point(a, 1., 0.), ICE * (energy * 0.64));
                f.star(pt, r * 0.012, GOLD * energy);
            }
            if i > 0 {
                f.line(m.point(self.turn(u - 1. / 240.), 1., 0.), pt, ICE * (energy * 0.74));
            }
        }
    }

    fn path(&self, f: &mut Film, path: &[Sample]) {
        let m = self.m;
        let r = m.radius;
        let ribbon = |x: f32| IRIS.blend(BLUE, (x * 1.9).min(1.)).blend(AQUA, x).blend(ICE, 0.25);
        for (i, b) in path.iter().enumerate() {
            let end = m.point(self.turn(b.x), 1., b.y);
            let zero = m.point(self.turn(b.x), 1., 0.);
            let color = ribbon(b.x);
            let power = self.tone(end);
            if i != 0 && !b.gap {
                let a = path[i - 1];
                let steps = ((b.x - a.x) * ARC * r).ceil().clamp(1., 2048.) as u32;
                let mut prev = m.point(self.turn(a.x), 1., a.y);
                for j in 1..=steps {
                    let q = j as f32 / steps as f32;
                    let angle = self.turn(a.x + (b.x - a.x) * q);
                    let y = a.y + (b.y - a.y) * q;
                    let next = m.point(angle, 1., y);
                    let light = self.tone(next);
                    f.line(prev, next, color.blend(ICE, 0.55) * (light * 4.28));
                    if i % 5 == 0 && j == 1 {
                        f.mist(next, r * 0.076, r * 0.091, color * (0.075 * light));
                    }
                    let length = (next.0 - prev.0).hypot(next.1 - prev.1);
                    if length > 0.002 {
                        let strip = m.point(angle, 1., 0.);
                        let seed = (i as u32) * 1527 + j * 78;
                        let glow = light * ((b.x - a.x) * ARC * r / steps as f32).min(1.);
                        f.line(strip, next, color * (glow * (0.135 + hash(seed).powi(4) * 0.25)));
                        for k in 0..11 {
                            let v = hash(seed + 31 * k + 1);
                            f.scatter(
                                strip.blend(next, v),
                                color * (glow * (hash(seed + 71 * k + 27).powi(6) * 2.16)),
                            );
                        }
                    }
                    prev = next;
                }
            }
            if b.gap || i == 0 || path.get(i + 1).is_none_or(|x| x.gap) {
                f.star(end, r * 0.026, color * (power * 1.83));
                f.line(zero, end, color * (power * 0.72));
            } else {
                f.scatter(end, ICE * (power * 4.61));
            }
        }
        for t in [0., 1.] {
            let a = self.turn(t);
            let ink = if t < 0.5 { GOLD } else { AQUA };
            let zero = m.point(a, 1., 0.);
            let energy = self.tone(zero);
            for j in -20..=20 {
                let y = j as f32 / 20.;
                if j % 5 == 0 {
                    f.line(m.point(a, 1., y), m.point(a, 1.048, y), ink * (0.94 * energy));
                } else {
                    f.scatter(m.point(a, 1., y), ink * (1.02 * energy));
                }
            }
            f.star(zero, r * 0.028, ink * (1.7 * energy));
        }
    }

    fn hand(&self, f: &mut Film) {
        let m = self.m;
        let r = m.radius;
        let zero = m.point(0., 1., 0.);
        let front = m.point(0., 1.16, 0.);
        let energy = self.power;
        f.bore(zero, r * 0.098, m.gain * 1.39, 0.86);
        f.line(m.point(0., 1., -1.), m.point(0., 1., 1.), ICE * (0.74 * energy));
        f.line(zero, front, GOLD * (1.69 * energy));
        for side in [-1., 1.] {
            let foot = m.point(0.081 * side, 1.217, -0.064);
            f.line(front, foot, GOLD * (energy * 1.74));
            f.line(foot, m.point(0.032 * side, 1.216, -0.158), ICE * (energy * 0.72));
        }
        f.star(zero, r * 0.021, GOLD * energy);
        if let Some(pt) = self.hand.sample {
            let actual = m.point(self.turn(pt.x), 1., pt.y);
            let at = m.point(0., 1., pt.y);
            let light = if pt.x < self.hand.time { GOLD } else { AQUA };
            f.star(actual, r * 0.051, light * (energy * 2.57));
            f.line(actual, at, light * energy);
            for j in -7i32..=7 {
                let x = j as f32 / 225.;
                f.line(
                    m.point(x, 1., pt.y),
                    m.point(x, 1., 0.),
                    light * (energy * if j.abs() == 7 { 1.06 } else { 0.19 }),
                );
            }
            f.line(at, m.point(0., 1., pt.y) + V(r * 1.21, 0., 0.), light * (energy * 0.64));
            f.star(at, r * 0.028, ICE * (energy * 2.54));
        }
    }
}

pub(crate) fn draw(f: &mut Film, v: View, band: &Band, hand: Hand) {
    let m = Frame::new(v.width as f32, v.height as f32, v.open);
    let power = (m.radius / 168.).clamp(0.64, 1.45) * (0.38 + 0.62 * m.open);
    let drum = Drum { m, hand, power };
    drum.train(f);
    drum.case(f);
    drum.path(f, &band.path);
    drum.hand(f);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_index_never_slips_when_the_face_turns() {
        for (w, h) in [(200., 128.), (268., 210.), (534., 420.)] {
            for t in 0..=20 {
                let frame = Frame::new(w, h, t as f32 / 20.);
                for step in 0..=100 {
                    let a = frame.point(step as f32 * 0.059, 1., 0.);
                    let b = frame.point(step as f32 * 0.059, 1., 1.);
                    assert!((a.1 - b.1 - h * 0.235).abs() < 0.001);
                    assert!(
                        b.0 > 0.
                            && b.0 < w
                            && b.1 > 0.
                            && frame.point(step as f32 * 0.059, 1., -1.).1 < h
                    );
                }
            }
        }
    }
}
