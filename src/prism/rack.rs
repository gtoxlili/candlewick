//! A bank of parallel return scales, sharing a receipt clock.
//!
//! The glass is fixed while the user moves the read head. Only its outer
//! edges catch reflections. The inner light is reserved for observations.
mod focus;
pub use focus::{Focus, Ray};

use super::{
    Renderer, View,
    light::{AQUA, BLUE, Film, GOLD, ICE, IRIS, V, hash},
};
use std::f32::consts::TAU;

/// Time increases down the page. Each mark stands for a receipt, not a
/// trade. The short tail ends as soon as the receipt is no longer eligible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub time: f32,
    pub until: f32,
    pub gain: f32,
}

#[derive(Clone, PartialEq)]
pub struct Bank {
    pub lanes: Vec<Vec<Mark>>,
}

/// Keep this definition shared with the interactive vector overlay.
/// Zero is the middle of each lane; the outer facets are outside the scale.
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    pitch: f32,
    height: f32,
    count: usize,
}

impl Scale {
    pub fn new(width: f32, height: f32, count: usize) -> Self {
        Self { pitch: width / count.max(1) as f32, height, count }
    }

    pub fn x(self, lane: usize, gain: f32) -> f32 {
        self.pitch * (lane as f32 + 0.5 + 0.392 * gain)
    }

    pub fn y(self, at: f32) -> f32 {
        self.height * at
    }

    pub fn lane(self, x: f32) -> usize {
        ((x / self.pitch) as usize).min(self.count.saturating_sub(1))
    }
}

fn tone([r, g, b]: [f32; 3]) -> V {
    let max = r.max(g).max(b).max(0.1);
    let hue = V(r, g, b) * (1. / max);
    V(hue.0.powi(3), hue.1.powi(3), hue.2.powi(3))
}

impl Renderer {
    pub fn rack(&mut self, v: View, data: &Bank, colors: [[f32; 3]; 2]) -> &[u8] {
        let f = &mut self.film;
        f.start(v.width.max(2), v.height.max(2));
        let scale = Scale::new(f.width as f32, f.height as f32, data.lanes.len());
        let colors = colors.map(tone);
        let t = 1. - (1. - v.open.clamp(0., 1.)).powi(3);
        for (index, lane) in data.lanes.iter().enumerate() {
            let shell = Tube { scale, index, gain: if lane.is_empty() { 0.24 } else { 1. } };
            shell.draw(f, t);
            shell.trace(f, lane, colors, t);
        }
        f.resolve(v.dark)
    }
}

struct Tube {
    scale: Scale,
    index: usize,
    gain: f32,
}

impl Tube {
    fn draw(&self, f: &mut Film, phase: f32) {
        let pitch = self.scale.pitch;
        let radius = pitch * 0.451;
        let full = self.scale.height;
        let mid = self.scale.x(self.index, 0.);
        let h = full * phase;
        let from = full - h;
        let intensity = self.gain * phase;
        let front = |x, y| V(mid + x * radius, y, 0.);
        let shine = ICE.blend(AQUA, 0.4);
        let flank = BLUE.blend(IRIS, 0.36);

        // The glancing edges of a faceted cylinder, with two sharp
        // caustics and a row of fine divisions along the central thread.
        let rays = (radius * 0.74).clamp(6., 44.) as usize;
        for k in 0..=rays {
            let theta = k as f32 / rays as f32 * TAU * 0.5;
            let a = theta.cos();
            let edge = a.abs().powi(8);
            let beam = flank.blend(shine, edge * 0.8);
            let power = 0.018 + edge * 0.023;
            f.line(front(a, from), front(a, full), beam * (power * intensity));
        }
        for (x, power) in [(-0.986, 0.39), (-0.912, 0.18), (0., 0.23), (0.965, 0.24)] {
            f.line(front(x, from), front(x, full), shine * (power * intensity));
        }
        let rim = (radius * 0.126).min(full * 0.02);
        let n = (radius * 6.7).clamp(32., 356.) as u32;
        for i in 0..=n {
            let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
            let shine = shine.blend(GOLD, (0.52 * c + 0.39).clamp(0., 1.));
            let power = (0.42 + 0.33 * s + 0.24 * c.powi(6)) * intensity;
            let ray = shine * power;
            for (end, side) in [(from, 1.), (full, -1.)] {
                let y = end + side * rim * 1.16 + s * rim;
                let pt = front(c, y);
                f.scatter(pt, ray);
                f.scatter(front(c * 0.93, y + side * rim * 0.48), ray * 0.46);
                f.scatter(front(c, y + side * rim * 1.68), ray * 0.92);
                if i % 3 == 0 {
                    f.line(pt, front(c, y + side * rim * 1.68), ray * (0.063 + 0.22 * c.powi(8)));
                }
                if i % 9 == 0 {
                    f.line(pt, front(0.84 * c, y + side * rim * 0.19), ray * 0.37);
                }
            }
        }
        for i in 0..=80 {
            let y = full - full * i as f32 / 80.;
            if y < from {
                continue;
            }
            let d = if i % 10 == 0 {
                0.16
            } else if i % 2 == 0 {
                0.092
            } else {
                0.049
            };
            f.line(front(-0.992, y), front(-0.992 + d, y), ICE * (intensity * 0.41));
            if i % 2 == 0 {
                f.line(front(0.982, y), front(0.982 - d, y), shine * (intensity * 0.29));
            }
        }
        // A few hard reflections on the wall outside the two scale ends.
        for side in [-1., 1.] {
            let x = side * 0.954;
            let k = hash(self.index as u32 * 3 + u32::from(side > 0.));
            let y = full - (0.28 + 0.48 * k) * h;
            let size = (radius * 0.046).clamp(0.6, 2.9);
            f.mist(front(x, y), size * 2.2, h * 0.6, flank * (intensity * 0.32));
            f.mist(front(x, y), size * 0.68, h * 0.23, shine * (intensity * 1.12));
            if phase > 0.06 {
                f.star(front(x, y), size * 1.53, shine * (0.48 * intensity));
            }
        }
    }

    fn trace(&self, f: &mut Film, lane: &[Mark], colors: [V; 2], phase: f32) {
        let center = self.scale.x(self.index, 0.);
        let h = self.scale.height;
        let pitch = self.scale.pitch;
        let start = 1. - phase;
        let dot = (pitch / 30.).clamp(1., 2.2);
        let dense = (h / lane.len().max(1) as f32).clamp(0.16, 1.6).sqrt();
        for mark in lane {
            if mark.until < start {
                continue;
            }
            let x = self.scale.x(self.index, mark.gain);
            let y = self.scale.y(mark.time.max(start));
            let tip = V(x, y, 0.);
            let hue = if mark.gain == 0. { ICE } else { colors[usize::from(mark.gain > 0.)] };
            let size = (x - center).abs();
            let end = self.scale.y(mark.until);
            let edge = hue.blend(ICE, 0.12);
            // One etched transverse fibre per receipt. No interpolation
            // between two prices or across a hole in the source.
            f.line(V(center, y, 0.), tip, hue * (0.19 * dense));
            f.line(tip, V(x, end, 0.), edge * (0.93 * dot));
            f.scatter(tip, hue * (2.04 * dense));
            f.mist(tip, 2.4 * dot, 1.9 * dot, hue * (0.29 * dense));
            if size > 0.25 {
                f.mist(tip, 4.7 * dot, 2.2 * dot, hue * (0.039 * dense));
            }
            if size > 6. {
                f.scatter(V(center, y, 0.), hue * (0.156 * dense));
                let crest = center + (x - center) * 0.92;
                f.line(V(crest, y, 0.), tip, edge * (0.197 * dense));
                f.scatter(V(center + (x - center) * 0.74, y, 0.), edge * (0.49 * dense));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_return_fits_its_own_channel_at_every_density() {
        for n in 2..=30 {
            let scale = Scale::new(287., 204., n);
            for i in 0..n {
                for g in [-1., -0.55, 0., 0.34, 1.] {
                    assert_eq!(scale.lane(scale.x(i, g)), i);
                }
            }
        }
    }
}
