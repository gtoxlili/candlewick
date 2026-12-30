//! The same parametric body starts free and is then stretched between
//! two reported prices. A meridian never leaves its half of the range.
//! The equator collapses onto the exact last-price slit.

use super::*;

pub(crate) struct Calibration {
    pub target: V,
    pub radius: f32,
    pub high: f32,
    pub low: f32,
    pub phase: f32,
    pub unit: f32,
    pub hot: bool,
}

impl Calibration {
    fn contact(&self, p: V, u: f32, bend: f32, spread: f32, cut: Cut) -> V {
        let v = u.abs();
        let side = if u >= 0. { self.low } else { self.high };
        let d = side - self.target.1;
        let r = self.radius * spread;
        let x = p.0 * 1.94 / (1. - p.2 * 0.36);
        // No displaced latitude can cross the central price or either
        // end of its measured interval, even in a very thin market.
        let (incline, tip) = match (cut.form, cut.profile) {
            (Form::Exchange, Profile::Hourglass) => (
                (p.2 * 0.39 + p.0 * 0.112 + 0.6 * (p.1 - u * 0.337)) * u.signum() + bend * 0.046,
                0.24,
            ),
            (Form::Exchange, Profile::Doublet) => ((0.26 * p.2 + 0.16 * p.0) * u.signum(), 0.038),
            (Form::Exchange, Profile::Fins) => {
                ((0.22 * p.2 + 0.137 * p.0 + 0.79 * (p.1 - u * 0.349)) * u.signum(), 0.081)
            }
            (Form::Metal, _) => ((0.38 * p.2 + 0.076 * p.0) * u.signum(), 0.12),
            (Form::Basket, _) => ((0.185 * p.2 + 0.056 * p.0) * u.signum(), 0.068),
            _ => ((0.29 * p.2 + 0.09 * p.0) * u.signum(), 0.14),
        };
        let y = (v - tip * v.powi(5) + incline * (1. - (1. - v).powi(3))).clamp(0., 1.);
        self.target + V(x.clamp(-1., 1.) * r, d * y, p.2)
    }

    fn resolution(&self) -> (usize, usize) {
        let width = self.radius / self.unit;
        let k = self.phase;
        let n = if width > 81. || k < 1. {
            144
        } else if width > 43. {
            96
        } else if width > 21. {
            60
        } else {
            36
        };
        (n, if n >= 96 { 60 } else { 40 })
    }

    fn yaw(&self, cut: Cut, v: View) -> (f32, f32) {
        (-0.52 + cut.sample(7) * 0.38 + v.yaw - 0.45 * self.phase).sin_cos()
    }

    fn rings(cut: Cut, rows: usize) -> [Latitude; 61] {
        let mut lat = [Latitude::at(cut, 0., 1.); 61];
        for (j, l) in lat.iter_mut().enumerate().take(rows + 1) {
            *l = Latitude::at(cut, j as f32 / rows as f32, 1.);
        }
        lat
    }

    /// Slice the same calibrated vertices as the visible film. Each quad
    /// is split along a fixed diagonal so folded sides retain both branches.
    pub(crate) fn section(&self, at: f32, cut: Cut, v: View, mut segment: impl FnMut(V, V)) {
        if !(self.high..=self.low).contains(&at) || self.phase < 1. {
            return;
        }
        let (n, rows) = self.resolution();
        let lat = Self::rings(cut, rows);
        let yaw = self.yaw(cut, v);
        let mut across = [V::default(); 61];
        let mut face = |a: V, b: V, c: V| {
            let mut first = None;
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if (p.1 < at) != (q.1 < at) {
                    let hit = p.blend(q, (at - p.1) / (q.1 - p.1));
                    if let Some(start) = first {
                        segment(start, hit);
                        break;
                    }
                    first = Some(hit);
                }
            }
        };
        for i in 0..=n {
            let rib = Rib::at(cut, i as f32 / n as f32, (i * 288 / n) as u32);
            let mut prev = V::default();
            let mut diag = V::default();
            for (j, &l) in lat.iter().enumerate().take(rows + 1) {
                let u = 2. * (j as f32 / rows as f32) - 1.;
                let pos = self.contact(surface(cut, rib, l).yaw(yaw), u, rib.fold, v.open, cut);
                let other = across[j];
                if i > 0 && j > 0 {
                    face(pos, prev, diag);
                    face(pos, diag, other);
                }
                across[j] = pos;
                diag = other;
                prev = pos;
            }
        }
    }

    pub(crate) fn draw(&self, film: &mut Film, lens: Lens, v: View, cut: Cut) {
        let spread = v.open;
        let width = self.radius / self.unit;
        let k = self.phase;
        let (n, rows) = self.resolution();
        let active = if self.hot { 1.16 } else { 0.97 };
        let energy = spread * active * (0.36 + 0.64 * (width / 71.).min(1.));
        let yaw = self.yaw(cut, v);
        let origin = lens.center.blend(self.target, k);
        let depth_space = (lens.scale * (1. - k) + 2. * self.radius * k).max(4.);
        let ice = match cut.form {
            Form::Metal => V(1., 0.74, 0.34),
            Form::Equity => V(0.52, 1., 0.92),
            _ => ICE,
        };
        let hue = match cut.form {
            Form::Metal => V(1., 0.41, 0.09),
            Form::Equity => V(0.035, 0.53, 0.92),
            Form::Basket => V(0.32, 0.35, 1.),
            _ if cut.profile == Profile::Fins => V(0.47, 0.24, 1.),
            _ => IRIS,
        };
        let height = (self.low - self.high).abs();
        film.mist(origin, self.radius * 1.4, (height * 0.6).max(3.), hue * (0.061 * energy));
        let lat = Self::rings(cut, rows);
        let mut across = [V::default(); 61];
        let grid = match cut.form {
            Form::Metal => 6,
            Form::Basket => 8,
            Form::Exchange if cut.profile == Profile::Doublet => 6,
            _ => 4,
        };
        for i in 0..=n {
            let rib = Rib::at(cut, i as f32 / n as f32, (i * 288 / n) as u32);
            let seed = hash(i as u32 * 491 + 7);
            let frame = (i * grid) % n == 0;
            let engraved = frame || i % 6 == 1;
            let mut last = None;
            for (j, &l) in lat.iter().enumerate().take(rows + 1) {
                let t = j as f32 / rows as f32;
                let u = t * 2. - 1.;
                let body = surface(cut, rib, l);
                let calibrated = self.contact(body.yaw(yaw), u, rib.fold, spread, cut);
                let pos =
                    if k >= 1. { calibrated } else { lens.project(body).blend(calibrated, k) };
                let half = if u < 0. { self.high } else { self.low };
                let gain =
                    ((half - self.target.1).abs() / (self.radius * 0.47).max(1.)).min(1.).sqrt();
                let strength = energy * (1. - k + k * gain);
                let front = (0.52 + pos.2).clamp(0.07, 1.);
                let edge = j == 0 || j == rows;
                let detent = match (cut.form, cut.profile) {
                    (Form::Exchange, Profile::Fins) => {
                        (j * 6) % rows == 0 && (j * 6 / rows) % 2 == 1
                    }
                    (Form::Exchange, Profile::Doublet) => j * 5 == 2 * rows || j * 5 == 3 * rows,
                    (Form::Metal, _) => j * 4 == rows || j * 4 == 3 * rows,
                    (Form::Basket, _) => j * 10 % rows == 0 && (j * 10 / rows) % 2 == 1,
                    _ => edge,
                };
                {
                    let prev = last.unwrap_or(pos);
                    let surface = if i > 0 {
                        Reflection::of(pos - across[j], pos - prev, depth_space, 1., cut.form)
                    } else {
                        Reflection::default()
                    };
                    let ink = surface.shade(rib.shade.blend(hue, t * t * 0.86), front);
                    let shine =
                        (0.4 + front) * (0.66 + surface.grazed * 0.35 + surface.sheen * 0.79);
                    let coated = strength * shine;
                    if i < n && j > 0 {
                        let wire = if frame {
                            1.32
                        } else if engraved {
                            0.52
                        } else {
                            0.052 + seed.powi(5) * 0.5
                        };
                        film.line(prev, pos, ink * (coated * wire));
                        if surface.sheen > 0.31 && (i + j) % 7 == 3 {
                            let s = (self.radius * 0.053).max(0.5);
                            film.mist(pos, s, s, ink * (coated * surface.sheen * 0.086));
                        }
                        if frame || surface.sheen > 0.5 && i % 4 == 0 {
                            let d = (pos - origin) * (0.018 + 0.025 * front);
                            film.line(prev - d, pos - d, ice * (0.22 * coated));
                        }
                    }
                    if i > 0 && (edge || detent || j % 5 == 0) {
                        let power = if edge || detent { 0.92 } else { 0.094 };
                        film.line(across[j], pos, ice.blend(ink, 0.45) * (coated * power));
                        if edge || detent {
                            let shift = (pos - origin) * 0.039;
                            let highlight = if cut.form == Form::Exchange
                                && cut.profile == Profile::Hourglass
                            {
                                GOLD
                            } else {
                                ink
                            };
                            let glow = if cut.profile == Profile::Hourglass
                                && cut.form == Form::Exchange
                            {
                                1.28
                            } else {
                                0.82
                            };
                            film.line(across[j] + shift, pos + shift, highlight * (coated * glow));
                            film.line(
                                across[j] - shift * 2.04,
                                pos - shift * 2.04,
                                ice.blend(hue, 0.35) * (coated * 0.45),
                            );
                            film.line(pos - shift * 2.04, pos, highlight * (0.093 * coated));
                            if i % 2 == 0 {
                                film.line(pos, pos + shift * 0.72, ice * (coated * 0.47));
                            }
                            if engraved {
                                film.line(
                                    pos,
                                    pos + shift * if frame { 1.67 } else { 1. },
                                    ice * (coated * 0.94),
                                );
                                film.scatter(pos, ice * (4.5 * coated));
                            }
                        }
                    }
                    if hash((i * 71 + j) as u32) < 0.042 {
                        film.scatter(pos, ice * (strength * 2.5));
                    }
                }
                across[j] = pos;
                last = Some(pos);
            }
        }
        if k < 0.19 {
            assembly::etch(film, &lens, cut, 1., (1. - k / 0.19).powi(3) * energy);
        }
    }
}
