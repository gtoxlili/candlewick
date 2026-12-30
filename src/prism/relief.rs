//! The time axis is a rail. Separating the planes is a shear and a
//! translation, never a perspective distortion of a price or time interval.
//! The same projection owns the texture, the vector overlay and picking.

use super::{
    View,
    light::{Film, ICE, V, hash},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// Time in [0,1] and signed return divided by the common axis limit.
    pub x: f32,
    pub y: f32,
    pub gap: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub color: [f32; 3],
    pub points: Vec<Sample>,
    /// Only present during a date-axis transition. Brightness of each
    /// vertex and its incoming edge in the two drawings of the same data.
    pub light: Vec<Light>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub point: f32,
    pub edge: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Relief {
    pub lines: Vec<Line>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    width: f32,
    height: f32,
    spread: f32,
    layers: usize,
}

impl Projection {
    pub fn new(width: f32, height: f32, spread: f32, layers: usize) -> Self {
        Self { width, height, spread: spread.clamp(0., 1.), layers }
    }

    pub fn lane(self, i: usize) -> f32 {
        if self.layers < 2 { 0.5 } else { i as f32 / (self.layers - 1) as f32 }
    }

    fn depth(self) -> f32 {
        if self.layers < 2 { 0. } else { self.spread }
    }

    fn x_axis(self) -> (f32, f32, f32) {
        let left = 68_f32.min(self.width * 0.125);
        let right = 84_f32.min(self.width * 0.18);
        let shear = self.width * 0.135 * self.depth();
        (left, self.width - left - right - shear, shear)
    }

    fn y_axis(self) -> (f32, f32, f32) {
        let h = (self.height - 34.).max(2.);
        let shear = 0.425 * self.depth();
        (h * 0.5 + 7., h * (0.43 - 0.405 * shear), h * shear)
    }

    pub fn at(self, x: f32, y: f32, lane: f32) -> (f32, f32) {
        let (left, width, dx) = self.x_axis();
        let (center, gain, dy) = self.y_axis();
        (left + width * x + dx * lane, center + dy * (lane - 0.5) - gain * y)
    }

    /// Project continuously onto the zero plane, with a separate inverse
    /// for a known rail when the user touches a trace.
    pub fn lane_at(self, y: f32) -> f32 {
        let (center, _, height) = self.y_axis();
        if height <= 0. { 0.5 } else { (0.5 + (y - center) / height).clamp(0., 1.) }
    }

    pub fn time(self, x: f32, lane: f32) -> f32 {
        let (left, width, shear) = self.x_axis();
        ((x - left - shear * lane) / width).clamp(0., 1.)
    }
}

pub(crate) fn draw(f: &mut Film, v: View, relief: &Relief, space: Projection) {
    let spread = v.open;
    let (w, h) = (v.width as f32, v.height as f32);
    let scale = (w / space.width, h / space.height);
    let uniform = if v.dark { 1. } else { 0.68 };
    let pos = |x, y, lane| {
        let (x, y) = space.at(x, y, lane);
        V(x * scale.0, y * scale.1, 0.)
    };
    let intensity = (w / 1170.).clamp(0.7, 1.3) * uniform;
    if relief.lines.len() > 1 && spread > 0.001 {
        let ink = ICE * (intensity * spread);
        // Fine ground glass and the ruled cuts along the time dimension.
        for k in 0..=36 {
            let x = k as f32 / 36.;
            let alpha = if k % 6 == 0 { 0.35 } else { 0.069 };
            f.line(pos(x, 0., 0.), pos(x, 0., 1.), ink * alpha);
        }
        for z in 0..=46 {
            let lane = z as f32 / 46.;
            let tilt = if z % 4 == 0 { 0.024 } else { 0.012 };
            f.line(pos(0., 0., lane), pos(1., 0., lane), ink * tilt);
        }
    }

    for (i, row) in relief.lines.iter().enumerate() {
        let [r, g, b] = row.color;
        let ink = V(r, g, b);
        let lane = space.lane(i);
        let bright = ink.blend(ICE, 0.25);
        let zero = |x| pos(x, 0., lane);
        let amplitude = 0.55 + 0.9 * spread;
        if spread > 0.001 {
            f.mist(pos(0.44, 0., lane), w * 0.43, h * 0.195, ink * (spread * intensity * 0.086));
            f.mist(pos(0.84, 0., lane), w * 0.17, h * 0.13, ink * (intensity * spread * 0.10));
        }
        f.line(zero(0.), zero(1.), ink * (0.49 * spread * intensity));
        let thick = 0.027 * spread;
        for (index, pair) in row.points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let intensity = intensity * row.light.get(index + 1).map_or(1., |v| v.edge);
            if b.gap || intensity <= 0. {
                continue;
            }
            let at = |pt: Sample, z| pos(pt.x, pt.y, z);
            let p = at(a, lane);
            let q = at(b, lane);
            f.line(p, q, bright * (intensity * 2.3));
            let shade = (a.y - b.y).abs().sqrt().min(1.);
            let depth = if spread > 0.02 { 8 } else { 0 };
            // Lithographic lines on the sliver of glass behind the trace.
            for z in 1..=depth {
                let slice = z as f32 / depth as f32;
                let offset = lane - slice * thick;
                let value = if z == depth { 0.37 } else { 0.07 + shade * 0.27 };
                f.line(at(a, offset), at(b, offset), ink * (value * spread * intensity));
            }
            let width = (q.0 - p.0).max(0.);
            let count = width.ceil().max(1.) as usize;
            let spacing = (width / count as f32).min(1.);
            let column = (ink * (amplitude * intensity)) * spacing;
            // Samples of light stay inside the curtain between each trace
            // and its own zero line. No decorative oscillation is added.
            for n in 0..count {
                let t = (n as f32 + 0.5) / count as f32;
                let seed = (index * 4096 + n) as u32;
                let here = p.blend(q, t);
                let base = zero(a.x + (b.x - a.x) * t);
                let height = (base.1 - here.1).abs();
                let sign = (base.1 - here.1).signum();
                let random = hash(seed);
                let weight = 0.064 + 0.30 * random.powi(10);
                let layers = (height * 0.5).ceil() as usize;
                for j in 0..layers {
                    let ordinate = 2. * j as f32 + hash(seed + 71) * 1.7;
                    let top = (1. - ordinate / height).max(0.);
                    let energy = weight * top * top
                        + hash(seed + j as u32 * 4096 + 497).powi(12) * 0.39 * top;
                    f.scatter(here + V(0., sign * ordinate, 0.), column * (energy * 1.68));
                }
                if n % 4 == 0 {
                    f.mist(here, 10., 12., column * 0.065);
                    if spread > 0. && random > 0.96 {
                        f.star(here, 3., bright * (intensity * 0.63 * spread));
                    }
                }
            }
        }
        for (k, &obs) in row.points.iter().enumerate() {
            let intensity = intensity * row.light.get(k).map_or(1., |v| v.point);
            let pt = pos(obs.x, obs.y, lane);
            if obs.gap || k == 0 || k + 1 == row.points.len() {
                f.mist(pt, 18., 18., ink * (intensity * 0.32));
            }
            if k + 1 == row.points.len() {
                f.star(pt, 7.2, bright * (intensity * 2.5));
            }
            if spread > 0. {
                f.line(zero(obs.x), pt, ink * (0.13 * spread * intensity));
            }
        }
    }
}
