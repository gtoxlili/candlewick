//! A short strip of local receipt time. Its two capstans move over a
//! stationary chronology, uncovering the observations between them.
//! Only the glowing studs denote quotes. The narrow slit below each
//! stud carries its exact arrival time down to the clock.

use crate::{View, light::*};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Print {
    pub time: f32,
    pub level: f32,
    pub gap: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ribbon {
    pub prints: Vec<Print>,
    pub teeth: Vec<f32>,
    pub roll: f32,
}

#[derive(Clone, Copy)]
pub struct Frame {
    w: f32,
    h: f32,
    mid: f32,
    r: f32,
    run: f32,
    open: f32,
    unit: f32,
}

impl Frame {
    pub fn new(w: f32, h: f32, open: f32) -> Self {
        let r = (w * 0.043).min(h * 0.128);
        Self {
            w,
            h,
            mid: h * 0.52,
            r,
            run: w * 0.5 - 2.38 * r,
            open: open.clamp(0., 1.),
            unit: (w / 482.).clamp(0.55, 3.),
        }
    }
    pub fn x(self, t: f32) -> f32 {
        self.w * 0.5 + (2. * t - 1.) * self.run
    }
    pub fn time(self, x: f32) -> f32 {
        (0.5 + (x - self.w * 0.5) / (2. * self.run)).clamp(0., 1.)
    }
    pub fn y(self, price: f32) -> f32 {
        self.mid + (0.5 - price) * self.h * 0.478
    }
    /// Clearance between the caps for annotations as the foil opens.
    pub fn clearance(self) -> f32 {
        (self.end() - 1.18 * self.r).max(0.)
    }
    fn end(self) -> f32 {
        self.r * 1.19 + (self.run - self.r * 0.16) * self.open
    }
}

#[derive(Clone, Copy)]
struct Drum {
    axis: V,
    r: f32,
    depth: f32,
    light: f32,
    roll: f32,
    scale: f32,
}

impl Drum {
    fn point(self, d: f32, r: f32, theta: f32) -> V {
        let (s, c) = theta.sin_cos();
        let z = self.r * r * c;
        V(self.axis.0 + self.r * r * s, self.axis.1 + self.depth * d + z * 0.273, z)
    }
    fn rim(self, f: &mut Film, d: f32, r: f32, ink: V) {
        let mut last = self.point(d, r, 0.);
        for i in 1..=96 {
            let t = i as f32 * (TAU / 96.);
            let point = self.point(d, r, t);
            let light = 1.05 + 0.5 * t.cos() + (t - 0.74).cos().powi(12) * 1.2;
            f.line(last, point, ink * (light * self.light));
            last = point;
        }
    }

    /// Project the front surface of a turned part a column at a time.
    /// A few narrow soft boxes in the reflected hemisphere pick out
    /// the stepped shoulders. Stronger extinction hides the shaft in
    /// the metal parts. Only the quartz tube shows the escapement.
    fn shell(self, f: &mut Film, ends: [f32; 2], r: f32, material: V, alpha: f32, silver: f32) {
        let radius = self.r * r;
        let x0 = ((self.axis.0 - radius).ceil() as usize).min(f.width);
        let x1 = ((self.axis.0 + radius).ceil() as usize).min(f.width);
        let gold = material;
        let plane = |x: f32| (-x * x).exp();
        for x in x0..x1 {
            let s = (x as f32 - self.axis.0) / radius;
            let c = (1. - s * s).max(0.).sqrt();
            let shift = self.axis.1 + 0.273 * radius * c;
            let top = shift + ends[0] * self.depth;
            let base = shift + ends[1] * self.depth;
            let first = top as usize;
            let last = ((base + 1.) as usize).min(f.height);
            let refl = 2. * s * c;
            let spec = plane((s + 0.539) * 8.0)
                + plane((s - 0.815) * 12.) * 0.86
                + plane((s + 0.283) * 32.) * 1.64
                + plane((s - 0.49) * 22.) * 0.74;
            let wide = 0.14 + plane((s + 0.43) * 4.11) * 0.47 + plane((s - 0.77) * 5.8) * 0.26;
            let bright =
                gold.blend(ICE, 0.21) * wide + gold * spec * 0.66 + ICE * (spec.powi(2) * 0.19);
            let glint = 0.068 + 0.086 * (1. - c).powi(2) + 0.41 * s.powi(16);
            let surface = bright * (silver * self.light) + material * (glint * self.light);
            let attenuation = alpha * (0.91 + 0.09 * refl);
            for y in first..last {
                let dst = &mut f.radiance[y * f.width + x];
                let depth = (y as f32 - top).min(base - y as f32);
                let cover = (0.55 + depth).clamp(0., 1.);
                let groove = 1. + (hash(y as u32 + 121) - 0.5) * 0.093;
                let bevel = 1. + 0.41 * (1. - depth * 0.63).max(0.);
                *dst = *dst * (1. - attenuation * cover) + surface * (cover * groove * bevel);
            }
        }
    }

    fn core(self, f: &mut Film) {
        self.shell(f, [-1.06, 1.06], 0.19, ICE, 0.9, 0.52);
        for turn in [0., PI] {
            let mut last = V::default();
            for i in 0..=240 {
                let progress = i as f32 / 240.;
                let theta = progress * TAU * 2.8 + turn + self.roll;
                let c = theta.cos();
                let d = 1.5 * progress - 0.75;
                let pos = self.point(d, 0.66, theta);
                if i > 0 {
                    let light = if turn == 0. { GOLD } else { AQUA };
                    let gain = 0.47 + 0.36 * c;
                    f.line(last, pos, light * (gain * self.light));
                    let offset = V(0., self.scale * 1.6, 0.);
                    f.line(last + offset, pos + offset, ICE * (gain * 0.42 * self.light));
                    if i % 6 == 0 {
                        f.line(
                            pos,
                            self.point(d, 0.24, theta - 0.35),
                            light * (gain * 0.36 * self.light),
                        );
                    }
                }
                last = pos;
            }
        }
        self.shell(f, [-0.86, 0.86], 0.874, BLUE.blend(AQUA, 0.47), 0.19, 0.13);
        for (d, tone) in [(-0.746, GOLD), (0.746, GOLD), (0., ICE)] {
            let half = if d == 0. { 0.011 } else { 0.025 };
            self.shell(f, [d - half, d + half], 0.71, tone, 0.57, 0.52);
            for s in [-1., 1.] {
                self.rim(f, d + s * half, 0.71, tone * 0.5);
            }
        }
    }
    fn flutes(self, f: &mut Film) {
        for i in 0..60 {
            let t = i as f32 * TAU / 60. + self.roll;
            let (s, c) = t.sin_cos();
            let spec = (s * 0.81 + c * 0.59).abs().powi(19);
            let rim = s.abs().powi(25);
            let ink = if i % 5 == 0 {
                GOLD
            } else if c > 0. {
                ICE.blend(AQUA, 0.5)
            } else {
                IRIS
            };
            let energy = (0.042 + 0.11 * rim + 0.235 * spec) * if c > 0. { 1. } else { 0.36 };
            f.line(
                self.point(-0.87, 0.93, t),
                self.point(0.87, 0.93, t),
                ink * (energy * self.light),
            );
            if i % 5 == 0 {
                let tip = i % 3 == 0;
                for sign in [-1., 1.] {
                    let start = self.point(sign * 0.86, 0.94, t);
                    f.line(
                        start,
                        self.point(sign * if tip { 0.74 } else { 0.8 }, 0.94, t),
                        ink * (self.light * (0.32 + spec)),
                    );
                }
            }
        }
    }

    fn crown(self, f: &mut Film, sign: f32) {
        let brass = V(1., 0.53, 0.131);
        for (start, end, radius, tint, l) in [
            (0.793, 0.836, 0.98, ICE, 0.68),
            (0.836, 0.871, 1.026, BLUE, 0.113),
            (0.871, 0.888, 1.08, GOLD, 1.38),
            (0.888, 0.968, 1.11, brass, 0.38),
            (0.968, 1.00, 1.143, GOLD, 1.36),
            (1.00, 1.039, 1.01, ICE, 0.46),
            (1.042, 1.114, 0.324, brass, 0.71),
        ] {
            let limits = if sign < 0. { [-end, -start] } else { [start, end] };
            self.shell(f, limits, radius, tint, 0.92, l);
        }
        for (height, radius, power) in [
            (0.833, 1., 0.38),
            (0.88, 1.1, 0.35),
            (0.965, 1.14, 0.78),
            (1., 1.12, 0.54),
            (1.03, 0.99, 0.49),
            (1.045, 0.76, 0.26),
            (1.05, 0.32, 0.59),
        ] {
            let ink = if height > 0.96 { GOLD } else { ICE };
            self.rim(f, height * sign, radius, ink * power);
        }
        for i in 0..56 {
            let t = i as f32 * TAU / 56. + self.roll;
            let c = t.cos();
            let lum = (t + 1.19).sin().abs().powi(5);
            let q = self.point(0.91 * sign, 1.105, t);
            let l = (0.45 + 0.81 * lum) * (0.68 + 0.37 * c) * self.light;
            f.line(q, self.point(0.954 * sign, 1.105, t), GOLD * l);
            let long = i % 7 == 0;
            let v = self.point(1.03 * sign, 0.995, t);
            f.line(
                v,
                self.point(1.03 * sign, if long { 0.56 } else { 0.83 }, t),
                ICE * l * if long { 1.2 } else { 0.49 },
            );
            if long {
                f.mist(v, self.scale, self.scale, ICE * l);
            }
        }
        self.rim(f, 1.12 * sign, 0.28, ICE * 0.77);
        self.rim(f, 1.16 * sign, 0.19, AQUA * 0.79);
    }
    fn draw(self, f: &mut Film) {
        let k = self.light;
        f.mist(self.axis, self.r * 2.45, self.depth * 1.47, BLUE * (0.072 * k));
        for sign in [-1., 1.] {
            self.rim(f, 0.69 * sign, 0.49, ICE * 0.19);
            self.rim(f, 0.79 * sign, 0.57, BLUE * 0.7);
        }
        f.line(self.point(-1.14, 0., 0.), self.point(1.14, 0., 0.), GOLD * (0.65 * k));
        for i in 0..9 {
            let t = i as f32 * TAU / 9. + self.roll;
            f.line(self.point(-0.825, 0.58, t), self.point(0.825, 0.58, t), ICE * (0.09 * k));
        }
        self.core(f);
        self.crown(f, 1.);
        self.flutes(f);
        self.crown(f, -1.);
    }
}
fn film(f: &mut Film, frame: Frame, ribbon: &Ribbon, light: f32) {
    let r = frame.r;
    let half = frame.end();
    let mid = frame.mid;
    let w = frame.w;
    let depth = frame.h * 0.334;
    let scale = frame.unit;
    let front = 0.273 * r;
    let left = w * 0.5 - half;
    let right = w * 0.5 + half;
    let zback = mid - front;
    let wrap = |x: f32, d: f32| {
        let dx = (x - w * 0.5).abs();
        let angle = ((dx - half) / r).max(0.);
        let (s, c) = angle.sin_cos();
        let v = if dx > half { (half + r * s) * (x - w * 0.5).signum() } else { x - w * 0.5 };
        V(w * 0.5 + v, zback + front * c + depth * d, r * c)
    };
    // The reverse side narrows around each drum and loses light.
    let start = left - r * PI;
    let end = right + r * PI;
    for i in 0..15 {
        let top = if i % 2 == 0 { 1. } else { -1. };
        let j = i / 2;
        let d = if i == 14 { 0. } else { top * [1., 0.994, 0.95, 0.86, 0.826, 0.48, 0.25][j] };
        let accent = match j {
            0 => 0.79,
            1 => 0.32,
            2 => 0.34,
            3 => 0.58,
            4 => 0.21,
            7 => 0.1,
            _ => 0.056,
        };
        let tint = if j == 2 { GOLD } else { ICE };
        let mut a = wrap(start, d);
        for k in 1..=154 {
            let x = start + (end - start) * (k as f32 / 154.);
            let b = wrap(x, d);
            let l = accent * (0.62 + 0.38 * b.2 / r);
            f.line(a, b, tint * (light * l));
            a = b;
        }
    }
    // Continuous shallow refraction on the clear portion of the film.
    for x in left as usize..right as usize {
        let u = (x as f32 - w * 0.5) / half;
        let h = 0.024 + 0.055 * u.powi(16);
        let paint = BLUE.blend(IRIS, u * 0.24 + 0.44);
        for y in (mid - depth) as usize..(mid + depth) as usize {
            let v = (y as f32 - mid) / depth;
            let band = (1. - (u * 3. - v * 0.77 + 0.95).abs()).max(0.);
            let striation = (1. - ((u * 9. - v * 1.8 - 3.71) * 2.9).abs()).max(0.);
            let spec = band.powi(3) * 0.065 + striation * 0.045;
            let extra = if v.abs() > 0.834 { 0.07 } else { 0. };
            f.radiance[y * f.width + x] += (paint * (extra + h) + ICE * spec) * light;
        }
    }
    let pitch = scale * 7.9;
    let offset = ribbon.roll * r;
    let shift = offset.rem_euclid(pitch);
    let count = ((end - w * 0.5) / pitch).ceil() as i32;
    for i in -count..=count {
        let x = w * 0.5 + i as f32 * pitch - shift;
        let mut energy = light;
        if x < start || x > end {
            continue;
        }
        let i0 = wrap(x, 0.);
        energy *= 0.55 + 0.45 * i0.2 / r;
        for side in [-1., 1.] {
            let k = side * 0.906;
            let a = wrap(x - pitch * 0.24, k - 0.034);
            let b = wrap(x + pitch * 0.24, k + 0.034);
            let c = wrap(x + pitch * 0.24, k - 0.034);
            let d = wrap(x - pitch * 0.24, k + 0.034);
            for (a, b, ex) in [(a, d, 0.59), (d, b, 0.36), (b, c, 0.23), (c, a, 0.053)] {
                f.line(a, b, ICE * (energy * ex));
            }
        }
    }
    for &u in &ribbon.teeth {
        let x = frame.x(u);
        if x < left || x > right {
            continue;
        }
        f.line(wrap(x, -0.814), wrap(x, 0.814), BLUE * (0.144 * light));
        for sign in [-1., 1.] {
            f.line(wrap(x, sign * 0.806), wrap(x, sign * 0.761), GOLD * (1.26 * light));
        }
    }
    for i in 0..11 {
        let d = (i as f32 - 5.) / 7.45;
        for edge in [-1., 1.] {
            let x = w * 0.5 + edge * half;
            f.line(
                wrap(x - 0.32 * r, d),
                wrap(x + 0.32 * r, d),
                ICE * (if i % 5 == 0 { 0.58 } else { 0.23 } * light),
            );
        }
    }
}

fn engraving(f: &mut Film, frame: Frame, ribbon: &Ribbon, light: f32) {
    let left = frame.w * 0.5 - frame.end() + frame.r * 0.39;
    let right = frame.w - left;
    let mut last: Option<(V, V)> = None;
    let unit = frame.unit;
    let bottom = frame.mid + frame.h * 0.27;
    let top = frame.mid - frame.h * 0.27;
    for (index, &print) in ribbon.prints.iter().enumerate() {
        let x = frame.x(print.time);
        let y = frame.y(print.level);
        if x < left || x > right {
            last = None;
            continue;
        }
        let tip = V(x, y, 0.);
        let k = light;
        let ink = IRIS.blend(AQUA, print.time * 0.89 + 0.08);
        if let Some((a, tone)) = last.filter(|_| !print.gap) {
            let col = ink.blend(tone, 0.5);
            let range = tip - a;
            let len = (range.0 * range.0 + range.1 * range.1).sqrt();
            let steps = (len * 1.1).ceil().clamp(1., 4096.) as u32;
            let alpha = k * len / steps as f32;
            let normal = V(-range.1, range.0, 0.) * (1. / len.max(0.01));
            for j in 0..steps {
                let t = (j as f32 + 0.5) / steps as f32;
                let pos = a + range * t;
                let d = (t * (1. - t) * 4.).sqrt();
                f.scatter(pos, col * 1.83 * alpha);
                f.scatter(pos + normal * (0.28 * unit), ICE * 1.4 * alpha);
                for strand in 1..=3 {
                    let off = normal * (strand as f32 * 0.65 * unit * d);
                    f.scatter(pos + off, col * (alpha * 0.35 / strand as f32));
                    f.scatter(pos - off, col * (alpha * 0.41 / strand as f32));
                }
            }
            // The material under the trace picks up its hue in a
            // luminous fringe, without a second edge or a filled gap.
            for q in (a.0 as usize)..(tip.0 as usize) {
                let t = ((q as f32 + 0.5 - a.0) / range.0).clamp(0., 1.);
                let start = a.1 + (tip.1 - a.1) * t;
                let length = (bottom - start).max(1.);
                let u = hash(q as u32 * 31 + index as u32 * 11);
                let gain = 0.049 + 0.092 * u * u;
                for i in start as usize..bottom as usize {
                    let d = ((i as f32 - start) / length).max(0.);
                    f.radiance[i * f.width + q] += col * ((1. - d) * (1. - d) * gain * k);
                }
            }
        }
        last = Some((tip, ink));
        let density = (ribbon.prints.len() as f32 / 75.).max(1.).sqrt().recip();
        let k = k * density;
        let ray = V(x, bottom, 0.);
        f.line(tip, ray, ink * (0.41 * k));
        f.line(tip, V(x, top, 0.), ink * (0.064 * k));
        f.line(ray, ray + V(0., frame.h * 0.022, 0.), ink * (2.45 * k));
        let spread = frame.unit * 4.36;
        f.mist(ray, spread, spread * 0.51, ink * (0.37 * k));
        let seed = index as u32 * 321;
        let count = (((bottom - y) / unit) * 0.15) as u32;
        for i in 0..count {
            let depth = hash(i + seed).powi(2);
            let grain = 0.58 + hash(94537 + seed + i) * 3.21;
            let x = tip.0 + (hash(i * 43 + seed + 578) - 0.5) * unit * grain * 0.45;
            f.scatter(
                V(x, y + (bottom - y) * depth, 0.),
                ink.blend(ICE, 0.58) * ((1. - depth) * 1.34 * k),
            );
        }
        if print.gap && index > 0 {
            f.line(ray, ray - V(0., 8. * unit, 0.), GOLD * k * 1.7);
        }
        f.mist(tip, 9.1 * unit, 8.4 * unit, ink * (0.33 * k));
        f.mist(tip, 3.3 * unit, 4.8 * unit, ink * (2.42 * k));
        f.mist(tip, 2. * unit, 1.93 * unit, ICE * (3.2 * k));
        f.scatter(tip, ICE * (7.5 * k));
    }
}

pub(super) fn draw(f: &mut Film, view: View, ribbon: &Ribbon) {
    let w = view.width as f32;
    let frame = Frame::new(w, view.height as f32, view.open);
    let light = if view.dark { 1.0 } else { 0.82 };
    for sign in [-1., 1.] {
        let drum = Drum {
            axis: V(w * 0.5 + sign * frame.end(), frame.mid - frame.r * 0.273, 0.),
            depth: frame.h * 0.401,
            r: frame.r,
            light,
            roll: -ribbon.roll + sign * (1. - frame.open) * 5.2,
            scale: frame.unit * 1.08,
        };
        drum.draw(f);
    }
    film(f, frame, ribbon, light);
    engraving(f, frame, ribbon, light);
}
