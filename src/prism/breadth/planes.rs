//! A NAV and its predecessor (or a gold print and a reference) have two
//! known levels. No top, bottom or interpolated path. Etch the two faces
//! parallel to the zero plane. Both centre holes remain on the shared axis.

use super::*;
use crate::Form;

#[derive(Clone, Copy)]
struct Seal {
    center: V,
    radius: f32,
    depth: f32,
    phase: f32,
    light: V,
    gain: f32,
    unit: f32,
}

impl Seal {
    fn xy(&self, x: f32, z: f32) -> V {
        self.center + V(self.radius * x, self.depth * z, z)
    }
    fn metal(self, film: &mut Film) {
        // Reflections in six triangular sectors of a (111) plane. Odd
        // and even rows share the same vertices across every facet.
        let steps = (self.radius / 6.).clamp(6., 24.) as u32;
        let side = |i: u32| {
            let (s, c) = (self.phase + i as f32 * TAU / 6.).sin_cos();
            self.xy(c, s)
        };
        let orange = V(1., 0.29, 0.031);
        for i in 0..6 {
            let (a, b) = (side(i), side(i + 1));
            let g = self.gain * (0.72 + (a.2 + b.2) * 0.24);
            for j in 1..=steps {
                let t = j as f32 / steps as f32;
                let u = self.center.blend(a, t);
                let v = self.center.blend(b, t);
                let h = 0.55 + 0.45 * (t * 2.6 + a.2 * 4.2).sin();
                let color = orange.blend(self.light, h);
                let rim = j == steps || j == steps - 2;
                film.line(u, v, color * (if rim { 1.6 } else { 0.068 } * g));
                if j < steps {
                    film.line(u, a.blend(b, 1. - t), color * (0.12 * g));
                    film.line(v, a.blend(b, t), color * (0.12 * g));
                }
                for k in 0..j {
                    let f = k as f32 / j as f32;
                    let p = u.blend(v, f);
                    let e = 0.21 + (0.5 + 0.5 * (p.2 * 5.4 + t * 2.8).cos()).powi(7);
                    film.scatter(p, GOLD.blend(ICE, 0.35 * e) * (g * e * 2.8));
                }
            }
            film.line(self.center, a, GOLD * (0.45 * g));
            film.star(a, (self.radius * 0.027).min(self.unit * 2.2), GOLD * (0.9 * g));
        }
    }

    fn iris(self, film: &mut Film, cut: Cut) {
        // Each leaf is a pair of spirals with a convex etched vane. A
        // fund's signature determines the number of leaves and the seam.
        let n = 9 + (cut.sample(49) * 6.) as u32;
        let steps = (self.radius * 0.45).clamp(14., 62.) as u32;
        for i in 0..n {
            let k = self.phase + TAU * i as f32 / n as f32;
            let color = IRIS.blend(self.light, 0.53 + 0.4 * k.cos());
            for j in 0..=8 {
                let mut a = None;
                for index in 0..=steps {
                    let t = index as f32 / steps as f32;
                    let sin = (t * PI).sin();
                    let q = k + t * t * 0.42 + t * 0.82 + 0.043 * sin * j as f32;
                    let (s, c) = q.sin_cos();
                    let r = 0.185 + 0.815 * t;
                    let b = self.xy(r * c, r * s);
                    if let Some(from) = a {
                        let light = if j == 0 {
                            1.31
                        } else if j == 8 {
                            0.48
                        } else {
                            0.078
                        };
                        film.line(from, b, color * (self.gain * (0.78 + 0.43 * b.2) * light));
                    }
                    a = Some(b);
                    if index == steps && j == 0 {
                        film.star(
                            b,
                            (self.radius * 0.018).min(1.65 * self.unit),
                            color * (0.97 * self.gain),
                        );
                    }
                }
            }
        }
    }

    fn rim(self, film: &mut Film, r: f32, gain: f32, teeth: bool) {
        let n = (self.radius * 1.5).clamp(44., 264.) as u32;
        let mut a = self.xy(r, 0.);
        for i in 1..=n {
            let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
            let b = self.xy(c * r, s * r);
            let light = self.light * (gain * self.gain * (0.79 + 0.35 * s + c.powi(6)));
            film.line(a, b, light);
            if teeth && i % 2 == 0 {
                film.scatter(self.xy(c * (r + 0.044), s * (r + 0.044)), light * 2.8);
            }
            a = b;
        }
    }
}

impl Vessel {
    pub(super) fn planes(self, film: &mut Film, spread: f32, cut: Cut) {
        let metal = cut.form() == Form::Metal;
        let radius = self.radius * 0.79 * spread;
        if radius < 9. * self.unit {
            self.disc(film, spread);
            return;
        }
        let distance = (self.end.1 - self.a.1).abs();
        let height = (self.radius * 0.135).min(self.unit * 13.);
        let color = if metal { GOLD } else { ICE.blend(IRIS, 0.35) };
        let glass = Seal {
            center: self.end,
            radius,
            depth: height * spread,
            phase: self.fold + (1. - spread) * 0.95,
            light: color,
            unit: self.unit,
            gain: spread * if self.hot { 1.14 } else { 0.87 },
        };
        film.mist(self.end, radius * 1.26, height * 2.1, color * (0.186 * glass.gain));
        if metal {
            glass.metal(film);
            glass.rim(film, 1.055, 0.53, true);
        } else {
            glass.iris(film, cut);
            glass.rim(film, 0.21, 0.72, false);
            glass.rim(film, 0.986, 0.66, true);
        }
        let separation = ((distance - height * 1.32) / (height * 1.38)).clamp(0., 1.);
        if separation > 0. {
            let reference = Seal { center: self.a, gain: glass.gain * separation, ..glass };
            reference.rim(film, 0.58, 0.47, true);
            reference.rim(film, 0.64, 0.45, false);
            for i in 0..14 {
                let theta = TAU * (i as f32 + 0.5) / 14.;
                let (s, c) = theta.sin_cos();
                let start = reference.xy(c * 0.58, s * 0.58);
                let end = glass.xy(c * 0.58, s * 0.58);
                let ink = color * ((0.62 + s * 0.48) * reference.gain);
                // Dotted registration marks on the two faces, with an
                // unprinted interval between the two known prices.
                for d in [0.024, 0.049, 0.074, 0.099] {
                    film.scatter(start.blend(end, d), ink);
                    film.scatter(end.blend(start, d), ink);
                }
            }
        }
        self.beam(film, radius, glass.gain);
    }
}
