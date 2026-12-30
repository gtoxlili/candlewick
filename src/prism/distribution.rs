//! Sorting a time series into horizontal price bands. Each strand begins
//! at a real close and ends at that close's bin. Horizontal length encodes
//! frequency. Rings on the bars are the individual observations.

use super::{
    View,
    light::{AQUA, BLUE, Film, GOLD, ICE, IRIS, V, hash},
};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Print {
    /// Point in the original plot, as fractions of the canvas bounds.
    pub origin: (f32, f32),
    pub time: f32,
    /// Height in bin units above the lower edge of bin zero.
    pub price: f32,
    pub bin: usize,
    pub gap: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Distribution {
    pub prints: Vec<Print>,
    pub counts: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    pub width: f32,
    pub height: f32,
    pub left: f32,
    pub top: f32,
    pub bottom: f32,
    pub zero: f32,
    pub right: f32,
    pub timeline: f32,
    pub bands: usize,
    pub max: usize,
}
impl Projection {
    pub fn new(width: f32, height: f32, label: f32, data: &Distribution) -> Self {
        let bands = data.counts.len().max(1);
        let max = data.counts.iter().copied().max().unwrap_or(1).max(1);
        let left = (label + 20.).min(width * 0.35);
        let top = (height * 0.2).min(74.);
        let bottom = (height - 44.).max(top + 1.);
        let zero = width * 0.668;
        let right = (width - 42.).max(zero + 2.);
        let timeline = width * 0.526;
        Self { width, height, left, top, bottom, zero, right, timeline, bands, max }
    }
    pub fn pitch(self) -> f32 {
        (self.bottom - self.top) / self.bands as f32
    }
    pub fn y(self, price: f32) -> f32 {
        self.bottom - price * self.pitch()
    }
    pub fn band(self, index: usize) -> f32 {
        self.y(index as f32 + 0.5)
    }
    pub fn x(self, count: usize) -> f32 {
        self.zero + (self.right - self.zero) * count as f32 / self.max as f32
    }
    pub fn at(self, p: &Print) -> (f32, f32) {
        (self.left + p.time * (self.timeline - self.left), self.y(p.price))
    }
    pub fn pick(self, y: f32) -> Option<usize> {
        if !(self.top..self.bottom).contains(&y) {
            return None;
        }
        Some(((self.bottom - y) / self.pitch()).floor() as usize).filter(|&i| i < self.bands)
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn hue(f: f32) -> V {
    IRIS.blend(BLUE, smooth(f * 2.))
        .blend(AQUA, smooth(f * 2. - 0.64))
        .blend(ICE, smooth(f * 3.8 - 2.8) * 0.57)
}

struct Optic {
    sx: f32,
    sy: f32,
    k: f32,
    gain: f32,
}
impl Optic {
    fn at(&self, x: f32, y: f32) -> V {
        V(x * self.sx, y * self.sy, 0.)
    }

    fn cylinder(&self, film: &mut Film, p: Projection, row: usize, count: usize, ink: V) {
        let y = p.band(row);
        let length = (p.x(count) - p.zero) * self.k;
        let r = (p.pitch() * 0.31).min(12.5) * self.k;
        let face = (r * 0.48).min(length * 0.22);
        let pos = |x: f32, angle: f32| {
            let (s, c) = angle.sin_cos();
            self.at(p.zero + length * x + face * c, y + r * s)
        };
        let gain = self.gain * self.k;
        if r < 0.05 {
            return;
        }
        let base = self.at(p.zero + length * 0.51, y);
        film.mist(base, length * self.sx * 0.71, r * self.sy * 3.45, ink * (gain * 0.20));
        // Axial glass filaments. A curved highlight underneath the rim
        // catches light at grazing angles, independently of bar length.
        for j in 0..92 {
            let t = j as f32 / 92.;
            let theta = t * TAU;
            let glint = 0.115
                + 0.19 * (theta + 0.6).sin().powi(6)
                + 0.82 * ((theta - 4.1) * 5.3).cos().max(0.).powi(18);
            let shade = ink.blend(ICE, glint * 0.6);
            film.line(pos(0., theta), pos(1., theta), shade * (gain * glint * 1.19));
        }
        let bright = ink.blend(ICE, 0.37);
        let ring = |film: &mut Film, t: f32, a: f32| {
            let mut v = pos(t, 0.);
            for i in 1..=40 {
                let angle = TAU * i as f32 / 40.;
                let b = pos(t, angle);
                film.line(v, b, bright * (gain * a * (0.67 + angle.sin().abs() * 0.5)));
                v = b;
            }
        };
        ring(film, 0., 1.35);
        ring(film, 1., 2.62);
        for j in 0..=24 {
            let a = TAU * j as f32 / 24.;
            film.line(self.at(p.zero + length, y), pos(1., a), ink * (gain * 0.12));
        }
        if length / count as f32 > 2. {
            for i in 1..count {
                ring(film, i as f32 / count as f32, 0.48);
            }
        }
        for k in 0..(length * r * 0.24) as u32 {
            let j = k + row as u32 * 729;
            let at = pos(hash(j + 2921), TAU * hash(j + 142));
            film.scatter(at, ink * (gain * (0.35 + hash(j) * 2.2)));
        }
        for angle in [PI * 0.53, PI * 1.42] {
            film.star(pos(1., angle), self.sx * 1.45, bright * (gain * 0.68));
        }
    }
}

pub(crate) fn draw(
    f: &mut Film,
    view: View,
    data: &Distribution,
    p: Projection,
    selected: Option<usize>,
) {
    let phase = view.open;
    let k = smooth((phase - 0.21) / 0.79);
    let turn = smooth((phase - 0.11) * 1.45);
    let mut o = Optic {
        sx: view.width as f32 / p.width,
        sy: view.height as f32 / p.height,
        k,
        gain: if view.dark { 1. } else { 0.78 },
    };
    let at = |point: &Print| {
        let (x, y) = p.at(point);
        o.at(point.origin.0 * p.width, point.origin.1 * p.height).blend(o.at(x, y), turn)
    };
    let energy = if view.dark { 1. } else { 0.82 };
    let count = data.prints.len();
    let weight = (120. / count.max(1) as f32).clamp(0.065, 1.);
    let mut previous: Option<V> = None;
    if view.dark {
        f.mist(
            o.at(p.zero, p.height * 0.42),
            view.width as f32 * 0.36,
            view.height as f32 * 0.55,
            BLUE * (0.062 * k),
        );
        f.mist(
            o.at(p.zero * 0.98, p.bottom),
            view.width as f32 * 0.37,
            view.height as f32 * 0.56,
            IRIS * (0.058 * k),
        );
    }
    let mut ordinal = vec![0usize; p.bands];
    let stride = count.div_ceil(340).max(1);
    let bloom = (p.pitch() * 0.068).clamp(1.2, 2.4) * o.sx;
    for (i, t) in data.prints.iter().enumerate() {
        let a = at(t);
        let focus = selected == Some(t.bin);
        let brightness = if focus {
            1.28
        } else if selected.is_some() {
            0.21
        } else {
            1.
        };
        let ink = if focus { GOLD } else { hue(t.price / p.bands as f32) };
        let emission = ink * (energy * brightness * (phase * 6.).min(1.));
        if let Some(prev) = previous
            && !t.gap
        {
            let power = energy
                * weight.sqrt()
                * if selected.is_none() { 1. } else { 0.52 }
                * (phase * 6.).min(1.);
            let core = ink.blend(ICE, 0.76);
            let diff = prev - a;
            let mag = (diff.0 * diff.0 + diff.1 * diff.1).sqrt().max(1.);
            let normal = V(-diff.1 / mag, diff.0 / mag, 0.) * o.sx;
            for d in [-1., -0.56, 0., 0.56, 1.] {
                let offset = normal * d;
                f.line(
                    prev + offset,
                    a + offset,
                    core * (power
                        * if d == 0. {
                            2.35
                        } else if d.abs() < 0.7 {
                            0.53
                        } else {
                            0.12
                        }),
                );
            }
        }
        previous = Some(a);
        let rank = ordinal[t.bin];
        ordinal[t.bin] += 1;
        let n = data.counts[t.bin].max(1);
        let dim = brightness * energy;
        if i % stride == 0 || focus && n < 400 {
            let fraction = (rank as f32 + 0.5) / n as f32;
            let port = p.band(t.bin) + (fraction - 0.5) * p.pitch().min(34.) * 0.54;
            let b = o.at(p.zero, port);
            let progress = smooth((phase - 0.11 - t.time * 0.18) / 0.66);
            let angle = hash(i as u32 * 28 + 911) * TAU;
            let path = |t: f32| {
                let w = (t * PI).sin();
                let focus = (p.pitch() * 0.26).min(8.);
                let offset = ((angle + t * 4.4).sin() + 0.7 * (t * 2.8 + angle).cos()) * focus;
                V(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * smooth(t) + w * offset * o.sy, 0.)
            };
            let signal = if focus { 1.25 } else { 0.67 } * weight.sqrt() * dim;
            let mut old = a;
            for j in 1..=42 {
                let q = j as f32 * progress / 42.;
                let station = path(q);
                f.line(old, station, ink * (signal * (0.26 + 0.86 * q)));
                old = station;
            }
            if progress > 0. && progress < 1. {
                f.star(old, 1.4 * o.sx, ink * (dim * 0.84));
            }
            if progress > 0.01 {
                let samples = ((b.0 - a.0).abs() * 0.54 * progress) as u32;
                for j in 0..samples {
                    let seed = (i as u32).wrapping_mul(7039) + j;
                    let mut packet = path(hash(seed + 7) * progress);
                    packet.1 += (hash(seed + 4096) - 0.5) * o.sy * 4.;
                    f.scatter(packet, ink * (signal * (0.35 + hash(seed + 579) * 1.75)));
                }
            }
        }
        if focus || count < 220 {
            f.star(a, bloom * if focus { 1.51 } else { 1.03 }, emission * weight.sqrt());
        } else {
            f.scatter(a, emission * 2.);
        }
    }
    if k < 0.005 {
        return;
    }
    f.line(o.at(p.zero, p.top), o.at(p.zero, p.bottom), ICE * (0.66 * k));
    for (i, &n) in data.counts.iter().enumerate() {
        if n == 0 {
            continue;
        }
        let focus = selected == Some(i);
        let color = if focus { GOLD } else { hue((i as f32 + 0.5) / p.bands as f32) };
        o.gain = energy
            * if focus {
                1.35
            } else if selected.is_some() {
                0.31
            } else {
                1.
            };
        o.cylinder(f, p, i, n, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equal_count_increments_have_equal_length_and_every_band_is_pickable() {
        let d = Distribution { prints: Vec::new(), counts: vec![14, 0, 2, 1, 5, 7] };
        for w in [370., 660., 1300.] {
            let p = Projection::new(w, 375., 78., &d);
            assert!((p.x(14) - p.x(7) - (p.x(7) - p.x(0))).abs() < 0.001);
            for i in 0..6 {
                assert_eq!(p.pick(p.band(i)), Some(i));
            }
            assert_eq!(p.pick(0.), None);
        }
    }
}
