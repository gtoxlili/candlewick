//! A waterfall of changes in valuation. Each spindle starts at the last
//! one's exit. The centre line is always the exact signed step, including
//! when the glass is being flattened to an ordinary floating column.
//! The ellipses and filaments reveal the joins, never a second measure.

use super::{View, light::*};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waterfall {
    /// Cumulative changes projected into a shared zero-based range.
    pub levels: [f32; 5],
    pub colors: [[f32; 3]; 4],
    pub selected: Option<usize>,
}

impl Waterfall {
    pub fn new(values: [f64; 4], colors: [[f32; 3]; 4], selected: Option<usize>) -> Self {
        let mut totals = [0.; 5];
        for (i, d) in values.iter().enumerate() {
            totals[i + 1] = totals[i] + *d;
        }
        let min = totals.into_iter().fold(0., f64::min);
        let max = totals.into_iter().fold(0., f64::max);
        let range = max - min;
        let levels = if range > 0. && range.is_finite() {
            totals.map(|t| ((t - min) / range) as f32)
        } else {
            [0.5; 5]
        };
        Self { levels, colors, selected }
    }

    pub fn at(&self, i: usize, w: f32, h: f32) -> (f32, f32, f32) {
        let y = |v| h * (0.84 - 0.68 * v);
        (w * (i as f32 + 0.5) * 0.25, y(self.levels[i]), y(self.levels[i + 1]))
    }
    pub fn pick(x: f32, w: f32) -> Option<usize> {
        (w > 0. && x >= 0. && x < w).then(|| ((x * 4. / w) as usize).min(3))
    }
}

pub(crate) fn draw(f: &mut Film, v: View, flow: &Waterfall) {
    let (w, h) = (v.width as f32, v.height as f32);
    let step = w * 0.25;
    let open = v.open.clamp(0., 1.);
    let r = (step * 0.335).min(h * 0.395);
    let d = r * 0.226 * open;
    let energy = (w / 1250.).clamp(0.78, 1.4) * if v.dark { 1. } else { 0.69 };
    let mut last = None;
    for i in 0..4 {
        let (x, start, end) = flow.at(i, w, h);
        let [red, green, blue] = flow.colors[i];
        let hue = V(red, green, blue);
        let selected = flow.selected == Some(i);
        let k = energy
            * if selected {
                1.25
            } else if flow.selected.is_some() {
                0.42
            } else {
                1.
            };
        let shaft = hue * k;
        let ink = hue.blend(ICE, 0.31) * k;
        let height = end - start;
        let mid = (start + end) * 0.5;
        let length = height.abs();
        let coil = (length / h * 1.9).min(1.);
        let ring = |u: f32, a: f32, band: f32| {
            let bend = (u * PI).sin();
            let rad = r * (1. - 0.34 * bend * coil * open) * band;
            let (z, c) = a.sin_cos();
            V(x + c * rad, start + height * u + z * d * rad / r, z)
        };
        if let Some(V(prev, _, _)) = last {
            let l = prev + r * 0.30;
            let b = x - r * 0.3;
            for j in -3_i32..=3 {
                let z = j as f32 / 3.;
                f.line(
                    V(l, start + z * d * 0.26, z),
                    V(b, start + z * d * 0.26, z),
                    hue.blend(ICE, 0.56) * (k * if j == 0 { 0.72 } else { 0.05 * open }),
                );
            }
        }
        last = Some(V(x, end, 0.));
        f.mist(V(x, mid, 0.), r * 2., r * 1.1 + length * 0.75, shaft * (open * 0.075));
        // A ruled sheet follows a bundle of helical optical fibres. The
        // sheet collapses along the depth axis at the same time as the rims.
        if length > 0.05 {
            let n = (r * 1.8).ceil().clamp(24., 220.) as u32;
            let cuts = (4. + open * length / 5.).clamp(4., 84.) as u32;
            for thread in 0..n {
                let phase = thread as f32 / n as f32;
                let alpha = TAU * phase;
                let mut a = ring(0., alpha, 1.);
                let tint = shaft.blend(ink, phase);
                for j in 1..=cuts {
                    let u = j as f32 / cuts as f32;
                    let twist = 1.95 * u * open * coil * height.signum();
                    let b = ring(u, alpha + twist, 1.);
                    let face = (0.5 + b.2 * 0.5).clamp(0., 1.);
                    let glint = ((alpha + twist * 1.51 + u * 0.51).cos() * 0.5 + 0.5).powi(23);
                    let light = (0.042 + 0.136 * face * face + 0.3 * glint)
                        * if thread % 7 == 0 { 1.9 } else { 1. };
                    f.line(a, b, tint * light);
                    a = b;
                }
            }
            for j in 1..=10 {
                let u = j as f32 / 11.;
                let mut a = ring(u, 0., 1.);
                for s in 1..=80 {
                    let b = ring(u, s as f32 * TAU / 80., 1.);
                    f.line(a, b, ink * (open * if j % 2 == 0 { 0.070 } else { 0.029 }));
                    a = b;
                }
            }
            let count = (length * r * 0.24).min(11600.) as u32;
            for j in 0..count {
                let t = hash(j + 17);
                let a = TAU * hash(j + 341);
                let refraction = hash(j + 55).sqrt();
                let strength = 0.3 + 2. * hash(j + 377).powi(14);
                f.scatter(ring(t, a, refraction), ink * (open * strength));
            }
        }
        for u in [0., 1.] {
            if u == 0. && length < 0.5 {
                continue;
            }
            let center = V(x, start + u * height, 0.);
            f.mist(center, r * 1.61, d * 2.2 + 13., shaft * (0.15 * open));
            for (rho, weight) in
                [(1., 1.06), (0.96, 0.26), (0.78, 0.27), (0.64, 0.13), (0.26, 0.37)]
            {
                let mut a = ring(u, 0., rho);
                let rays = (r * 2.6).ceil().max(45.) as u32;
                for j in 1..=rays {
                    let b = ring(u, j as f32 * TAU / rays as f32, rho);
                    let brightness = 0.74 + b.2 * 0.35;
                    f.line(a, b, ink * (brightness * weight * open));
                    a = b;
                }
            }
            for j in 0..64 {
                let a = j as f32 / 64. * TAU;
                let major = j % 8 == 0;
                f.line(
                    ring(u, a, 1.02),
                    ring(u, a, if major { 1.12 } else { 1.06 }),
                    ink * ((if major { 0.85 } else { 0.24 }) * open),
                );
            }
            f.line(center - V(r, 0., 0.), center + V(r, 0., 0.), ink * (0.61 + 0.43 * (1. - open)));
            f.star(
                center,
                (if selected { 6.5 } else { 4.5 }) * energy,
                ink * (if u == 1. { 2.42 } else { 0.85 }),
            );
        }
        f.line(V(x, start, 0.), V(x, end, 0.), ink * 1.66);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_are_exact_and_each_column_can_be_picked_by_its_readout() {
        let w = 731.;
        let h = 197.;
        for diffs in
            [[-4., 1., 1., 8.], [0.; 4], [1e-16, -1e-16, 0., 0.], [2.3e14, 0., 3e12, -1.2e15]]
        {
            let model = Waterfall::new(diffs, [[0.; 3]; 4], None);
            let mut last = None;
            for (i, step) in diffs.into_iter().enumerate() {
                let (x, start, end) = model.at(i, w, h);
                assert_eq!(Waterfall::pick(x, w), Some(i));
                assert!((0. ..=h).contains(&start));
                assert!((0. ..=h).contains(&end));
                assert_eq!(step.total_cmp(&0.), start.total_cmp(&end));
                if let Some(exit) = last {
                    assert_eq!(start, exit);
                }
                last = Some(end);
            }
        }
        assert_eq!(Waterfall::pick(w, w), None);
        assert_eq!(Waterfall::pick(0., 0.), None);
    }
}
