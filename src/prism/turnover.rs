//! Map equal bar widths to equal amounts of traded quote currency.
//! The same monotone projection draws, lights and picks each strip.

use super::{View, light::*};

#[derive(Clone, PartialEq, Debug)]
pub struct Axis {
    edges: Vec<f64>,
    ratios: Vec<f64>,
}

fn ease(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

impl Axis {
    pub fn new(weights: impl IntoIterator<Item = f64>) -> Option<Self> {
        let mut edges = vec![0.];
        let mut ratios = Vec::new();
        let mut sum = 0.;
        for x in weights {
            if !x.is_finite() || x < 0. {
                return None;
            }
            sum += x;
            ratios.push(x);
            edges.push(sum);
        }
        if sum <= 0. || !sum.is_finite() {
            return None;
        }
        for x in &mut edges {
            *x /= sum;
        }
        let mean = sum / ratios.len() as f64;
        for r in &mut ratios {
            *r /= mean;
        }
        Some(Self { edges, ratios })
    }
    pub fn bars(&self) -> usize {
        self.ratios.len()
    }
    pub fn above_mean(&self, i: usize) -> bool {
        self.ratios[i] > 1.
    }

    /// y=0 at the price chart, y=1 at the histogram. At mix=0
    /// the two charts use exactly the same horizontal scale.
    pub fn edge(&self, i: usize, mix: f32, y: f32) -> f32 {
        let amount = f64::from(mix.clamp(0., 1.) * ease(1. - y));
        let time = i as f64 / self.bars() as f64;
        (time + (self.edges[i] - time) * amount) as f32
    }
    pub fn pick(&self, x: f32, y: f32, mix: f32) -> usize {
        // At a shared boundary choose the interval on the right.
        // At the far end choose the last interval with visible width.
        let x = x.clamp(0., 1. - 0.5 * f32::EPSILON);
        let mut l = 0;
        let mut h = self.bars();
        while l + 1 < h {
            let i = (l + h) / 2;
            if self.edge(i, mix, y) <= x {
                l = i;
            } else {
                h = i;
            }
        }
        l
    }
}

struct Strand {
    start: f32,
    end: f32,
    color: V,
    light: f32,
    phase: f32,
}

pub(super) fn draw(f: &mut Film, v: View, axis: &Axis) {
    let w = (v.width - 1) as f32;
    let h = (v.height - 1) as f32;
    let mix = v.open;
    let equal = w / axis.bars() as f32;
    let weight = if v.dark { 1.67 } else { 0.96 };
    let strands: Vec<_> = (0..axis.bars())
        .map(|i| {
            let start = axis.edge(i, mix, 0.) * w;
            let end = axis.edge(i + 1, mix, 0.) * w;
            let density = axis.ratios[i] as f32;
            let z = (density - 1.) / (density + 1.);
            let top = if axis.above_mean(i) {
                V(0.99, 0.72, 0.41).blend(GOLD, (z * 1.7).min(1.))
            } else {
                AQUA.blend(IRIS, (-z * 1.25).min(1.))
            };
            Strand {
                start,
                end,
                color: top,
                light: (1. + z * 0.60) * weight,
                phase: hash(i as u32 * 7341),
            }
        })
        .collect();
    // One analytic cross-section per device row. The sheet's boundary
    // rays have zero horizontal slope where they meet either ruler.
    let film = &mut f.radiance;
    for y in 0..v.height {
        let t = y as f32 / h;
        let curve = ease(1. - t);
        let slope = (t * (1. - t)) * 6.;
        let rim = (1. - t).powi(17) + t.powi(17);
        let row = &mut film[y * v.width..(y + 1) * v.width];
        for (i, s) in strands.iter().enumerate() {
            let offset = equal * i as f32;
            let a = offset + (s.start - offset) * curve;
            let span = equal + (s.end - s.start - equal) * curve;
            if span < 0.1 {
                continue;
            }
            let inv = 1. / span;
            let twist = ((s.start + s.end) * 0.5 - offset - equal * 0.5) / h;
            let tangent = slope * twist;
            let shift = tangent / (1. + tangent * tangent).sqrt();
            let tilt = (shift * 0.28 - 0.6 * (t - 0.5)) * 0.64;
            let lens = (0.4 - s.phase) * 0.19 + tilt;
            let light = s.light * equal.min(2.) * 0.5;
            let shade = s.color.blend(BLUE, (1. - s.phase) * 0.29);
            let first = (a + 0.5) as usize;
            let stop = ((a + span + 0.5) as usize).min(v.width);
            if first >= stop {
                continue;
            }
            let edge_fade = (span * 0.2).min(1.);
            let stability = ((span - 1.5) * 0.17).clamp(0., 1.);
            for (j, r) in row[first..stop].iter_mut().enumerate() {
                let u = ((first + j) as f32 - a) * inv;
                let pos = u * 2. - 1.;
                let edge = pos.abs().powi(7);
                let glint = (1. - (u - 0.29 - lens).abs() * 5.5).max(0.).powi(5) * stability;
                let echo = (1. - (u - 0.54 + 0.4 * lens).abs() * 2.31).max(0.).powi(3);
                let core = (1. - (u - 0.87 - tilt).abs() * 3.84).max(0.).powi(4);
                let line = (1. - (u - 0.29 - lens).abs() * 18.).max(0.).powi(2) * stability;
                let gap = (1. - (t - s.phase + 0.043 + tilt * 0.06).abs() * 13.).max(0.).powi(4);
                let sheen = 0.41 * glint + line * 0.54 + 0.24 * core + gap * 0.58;
                let body = 0.017 + 0.017 * echo + 0.075 * edge + 0.06 * rim + sheen * 0.27;
                let shine = shade.blend(ICE, (0.27 * sheen + 0.31 * rim).min(1.));
                *r = shine * (light * body * edge_fade);
            }
        }
    }
    let brightest =
        axis.ratios.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i);
    for (i, s) in strands.iter().enumerate() {
        let base = i as f32 * equal;
        let ray = |t: f32| V(base + (s.start - base) * ease(1. - t), t * h, 0.);
        let mut point = ray(0.);
        let count = 43;
        let bright = s.light * (equal * 0.28).min(1.);
        for step in 1..=count {
            let u = step as f32 / count as f32;
            let to = ray(u);
            let shine = (1. - (u - s.phase).abs() * 4.).max(0.).powi(8);
            let tint = s.color.blend(ICE, 0.64 * shine);
            f.line(point, to, tint * ((0.122 + 0.52 * shine) * bright));
            point = to;
        }
        if equal > 3. {
            f.scatter(ray(s.phase), ICE * (1.47 * bright));
            for c in 1..((equal * 0.5).ceil() as u32).clamp(2, 18) {
                let x = hash(i as u32 * 9923 + c * 43);
                let t = hash(i as u32 * 563 + c * 587);
                let p = ray(t) + V(x * (equal + (s.end - s.start - equal) * ease(1. - t)), 0., 0.);
                f.scatter(p, s.color * (bright * x * 1.43));
            }
        }
        if brightest == Some(i) && axis.above_mean(i) && equal > 2. {
            let point = V(base + 0.5 * equal, 0.96 * h, 0.);
            f.star(point, 1.7 + (h * 0.022).min(4.), s.color * (0.57 * bright));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_positive_strip_picks_back_to_its_bar_and_keeps_its_share() {
        let weights = [0., 9., 1., 3., 0., 4., 1., 1., 1., 0.];
        let axis = Axis::new(weights).unwrap();
        for tick in 0..=24 {
            let t = tick as f32 / 24.;
            assert_eq!(axis.edge(0, t, 0.), 0.);
            assert_eq!(axis.edge(weights.len(), t, 0.), 1.);
            for (i, &w) in weights.iter().enumerate() {
                assert_eq!(axis.above_mean(i), w > 2.);
                let width = axis.edge(i + 1, 1., 0.) - axis.edge(i, 1., 0.);
                assert!((width - (w / 20.) as f32).abs() < 1e-6);
                for layer in 0..=24 {
                    let y = layer as f32 / 24.;
                    let a = axis.edge(i, t, y);
                    let b = axis.edge(i + 1, t, y);
                    assert!(b >= a);
                    if b - a > 0.0001 {
                        assert_eq!(axis.pick((a + b) * 0.5, y, t), i);
                    }
                }
            }
        }
        assert_eq!(axis.pick(0., 0., 1.), 1);
        assert_eq!(axis.pick(1., 0., 1.), 8);
        assert_eq!(axis.pick(1., 1., 1.), 9);
        for invalid in [[0., 0.], [1., -0.1], [f64::NAN, 1.], [f64::MAX, f64::MAX]] {
            assert!(Axis::new(invalid).is_none());
        }
    }
}
