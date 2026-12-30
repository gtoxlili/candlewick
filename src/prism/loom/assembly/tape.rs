//! A helical stock ticker. The lettering follows the surface in three dimensions.

use super::*;

impl Lathe<'_> {
    fn engrave(&mut self, code: &[u8], place: impl Fn(f32, f32) -> V, ink: V) {
        if code.is_empty() {
            return;
        }
        // Work in projected device pixels: even a wide tape can turn
        // edge-on at the first glyph. Fade the entire engraving before
        // a letter becomes illegible or passes behind the wick.
        let width = (code.len() * 6 - 2) as f32;
        let mut gain = 1_f32;
        let mut left = f32::MAX;
        let mut right = f32::MIN;
        for i in 0..code.len() {
            let edge = |u: f32, v| self.point(place((6. * i as f32 + u) / width, v));
            let a = edge(0., 0.);
            let b = edge(4., 0.);
            let c = edge(0., 1.);
            let d = edge(4., 1.);
            let w = (b.0 - a.0).min(d.0 - c.0);
            let h = (c.1 - a.1).min(d.1 - b.1);
            let facing = a.2.min(b.2).min(c.2).min(d.2);
            left = left.min(a.0.min(c.0));
            right = right.max(b.0.max(d.0));
            gain = gain
                .min((w - 3.15) / 1.65)
                .min((h - 4.65) / 1.4)
                .min((w / h.max(1.) - 0.32) * 6.)
                .min((facing - 0.04) * 8.);
            if gain <= 0. {
                return;
            }
        }
        let margin = (self.lens.center.0 - right).max(left - self.lens.center.0) / self.lens.scale;
        gain = gain.min((margin - 0.047) / 0.014);
        if gain <= 0. {
            return;
        }
        for col in 0..=code.len() * 5 {
            let t = col as f32 / (code.len() * 5) as f32;
            let a = self.point(place(t, 0.));
            let b = self.point(place(t, 1.));
            let h = (b.1 - a.1).abs() * 0.5;
            if h > 1. {
                self.film.bore((a + b) * 0.5, h * 0.76, h * 1.34, gain * 0.76 * self.amount);
            }
        }
        for (index, &letter) in code.iter().enumerate() {
            let mut last = None;
            for &mark in typebar::path(letter).unwrap_or_default() {
                if mark == typebar::LIFT {
                    last = None;
                    continue;
                }
                let u = ((index * 6) as f32 + f32::from(mark >> 4)) / width;
                let v = f32::from(mark & 15) / 6.;
                let pt = self.point(place(u, v));
                if let Some(from) = last {
                    self.film.line(from, pt, ink * (gain * self.intensity * 3.2));
                }
                last = Some(pt);
            }
        }
    }
}

pub(super) fn tape(j: &mut Lathe, cut: Cut) {
    let code = &cut.code[..cut.code.iter().position(|b| *b == 0).unwrap_or(cut.code.len())];
    let mint = V(0.12, 1., 0.65);
    let ink = AQUA.blend(IRIS, cut.sample(316) * 0.62);
    let gild = V(1., 0.62, 0.2);
    let entry = 2.376;
    let turns = 2.62;
    let width = (code.len() as f32 * 0.131).min(0.796);
    let tilt = (cut.sample(1105) - 0.5) * 0.14;
    let t = |theta: f32, v: f32| {
        let c = theta / TAU / turns;
        let curl = (theta * 1.17 + 0.86).cos();
        let wind = tilt * (c * PI).sin() * theta.cos();
        let r = 0.357 + (theta * 1.47).sin() * 0.083 + 0.036 * curl - 0.066 * (c * PI).sin()
            + v * (theta * 0.58 - 0.22).sin() * 0.045;
        let y = -0.297
            + c * 0.55
            + v * 0.124
            + 0.092 * (theta - 1.).sin()
            + 0.036 * (theta * 2.1).cos()
            + wind;
        let d = (y * y + r * r).sqrt();
        round(entry - theta, r, y) * (0.516 / d).min(1.)
    };
    for k in 0..=20 {
        let v = k as f32 / 20. - 0.5;
        let mut last = t(0., v);
        let n = 658;
        for i in 1..=n {
            let u = i as f32 / n as f32;
            let theta = u * TAU * turns;
            let p = t(theta, v);
            let heat = (0.4 + 0.41 * (theta * 1.42).cos() + v * 0.72).clamp(0., 1.);
            let hue = mint.blend(ink, u);
            let glint = (theta * 2.71 - v * 3.1).sin().powi(12);
            let tone = hue.blend(ICE, heat).blend(gild, glint * 0.39);
            let level = if k == 0 || k == 20 {
                1.19
            } else if k == 2 || k == 18 {
                0.48
            } else {
                0.046 + glint * 0.24
            };
            j.wire(last, p, tone * level);
            if i % 4 == 0 && k == 1 {
                j.wire(p, t(theta, -0.39), if i % 16 == 0 { gild * 1.65 } else { ICE * 0.81 });
            }
            if i % 32 == 0 && k == 20 {
                j.dot(p, 0.007, ICE * 0.62);
            }
            if k == 0 || k == 20 {
                let q = 1.026;
                j.wire(last * q, p * q, tone * (0.41 + glint));
                if i % 4 == 0 {
                    j.fleck(p * 1.045, gild * 1.72);
                }
                if i % 2 == 0 {
                    j.wire(p, p * q, ink * (0.47 + glint * 0.61));
                }
            }
            let seed = i * 193 + k;
            if hash(seed) < 0.32 {
                let d = 0.027 * hash(seed + 72).powi(2) + 0.005;
                let drift =
                    V(hash(seed + 13) - 0.5, hash(seed + 99) - 0.5, hash(seed + 43) - 0.5) * d;
                j.fleck(p + drift, tone * (1.12 * hash(seed + 5)));
            }
            if theta > width + 0.7 && k % 5 == 2 && i % 13 == 3 {
                let n = 2. + (cut.sample(seed) * 6.).floor();
                let a = t(theta + 0.024 * n, v);
                j.wire(p, a, tone * 0.43);
                j.wire(a, t(theta + 0.024 * n + 0.013, v + 0.061), tone * 0.61);
                if glint > 0.3 {
                    j.dot(p, 0.006, ICE * 0.66);
                }
            }
            last = p;
        }
    }
    let place = |u: f32, v: f32| {
        let advance = u + 0.26 * u * (1. - u);
        t(0.843 + width * (advance - 0.5), (v - 0.5) * 0.372)
    };
    j.engrave(code, place, ICE.blend(mint, 0.39));
}
