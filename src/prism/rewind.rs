//! Two readings of one chronology. The leading edge is always the
//! measured polygon. Each fibre runs back towards the chosen endpoint's
//! horizontal level. The sheet can turn in space while the clock stays put.

use super::{View, light::*};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knot {
    /// Clock positions in ascending order. A missing bucket has no knot.
    pub time: f32,
    /// Close and (terminal close / close - 1) on their respective scales.
    pub level: f32,
    pub turned: f32,
    pub gap: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub knots: Vec<Knot>,
    pub end: usize,
    /// Width of one complete time bucket as a fraction of the record.
    pub step: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub flip: f32,
    pub focus: f32,
    pub width: f32,
    /// The user's rise and fall colours, used only on the reverse.
    pub ink: [[f32; 3]; 2],
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn time_x(t: f32) -> f32 {
    0.052 + t * 0.896
}

pub fn price_y(value: f32) -> f32 {
    0.82 - value * 0.64
}

impl Page {
    /// Inverse of the front edge, in normalized window coordinates.
    /// An intraday hole is a hole in hit testing as well.
    pub fn pick(&self, x: f32) -> Option<usize> {
        let t = ((x - 0.052) / 0.896).clamp(0., 1.);
        let i = self.knots.partition_point(|p| p.time < t);
        let nearest = match i {
            0 => 0,
            i if i == self.knots.len() => i - 1,
            _ if t - self.knots[i - 1].time < self.knots[i].time - t => i - 1,
            _ => i,
        };
        let distance = (self.knots.get(nearest)?.time - t).abs();
        (distance <= self.step * 0.5 + 1e-6).then_some(nearest)
    }
}

struct Fold {
    flip: f32,
    pivot: f32,
    roll: f32,
    clock: f32,
    open: f32,
}

impl Fold {
    fn new(pose: Pose, end: Knot, open: f32) -> Self {
        let roll = (pose.flip * PI).sin().max(0.);
        let flip = 0.5 - 0.5 * (pose.flip * PI).cos();
        Self { flip, pivot: mix(end.level, end.turned, flip), roll, clock: pose.focus, open }
    }
    /// Turn around the same reading in both systems. The near side of
    /// the page lifts first. At rest even the outermost points have zero
    /// parallax. During opening there are no temporary price labels.
    fn height(&self, k: Knot, end: Knot) -> f32 {
        let d = k.time - self.clock;
        let delay = 0.37 * d * self.roll;
        let turn = (self.flip - delay).clamp(0., 1.);
        let offset = mix(k.level - end.level, k.turned - end.turned, turn);
        let lift = (self.open * 1.28 - 0.28 * d.abs()).clamp(0., 1.);
        self.pivot + offset * (1. - (1. - lift).powi(3))
    }
}

fn rgb([r, g, b]: [f32; 3]) -> V {
    V(r, g, b)
}

pub(super) fn draw(film: &mut Film, view: View, page: &Page, pose: Pose) {
    let w = view.width as f32;
    let h = view.height as f32;
    let unit = w / pose.width.max(1.);
    let Some(&end) = page.knots.get(page.end) else {
        return;
    };
    let fold = Fold::new(pose, end, view.open);
    let x = |u: f32| w * time_x(u);
    let y = |v: f32| h * price_y(v);
    let base = V(x(end.time), y(fold.pivot), 0.);
    let plot = &page.knots[..=page.end];
    let n = plot.len();
    let front: Vec<_> = plot.iter().map(|k| V(x(k.time), y(fold.height(*k, end)), 0.)).collect();
    film.mist(base, w * 0.47, h * 0.38, BLUE * 0.07);
    let layer = (h * 0.184).clamp(36., 99.) as usize;
    let mut prev = vec![V::default(); n];
    // Constrain the curved interior to the *same* connected components
    // as the front. A missing interval cuts all the way through the sheet.
    let mut spans = vec![(0., 0.); n];
    let mut start = 0;
    for i in 0..n {
        if i + 1 == n || plot[i + 1].gap {
            spans[start..=i].fill((front[start].0, front[i].0));
            start = i + 1;
        }
    }
    let mut smooth: Vec<_> = front.iter().map(|p| p.1 - base.1).collect();
    let mut next = smooth.clone();
    let angle = pose.focus * PI;
    let dir = |i: usize| {
        let k = plot[i];
        if k.turned == end.turned {
            return ICE;
        }
        rgb(pose.ink[usize::from(k.turned < end.turned)])
    };
    // The front is fixed. Relax only the interior of each free span.
    // Neither a gap nor the reference plane may transfer tension.
    for j in 0..=layer {
        let t = j as f32 / layer as f32;
        let (s, c) = (t * PI * 0.5).sin_cos();
        let bend = (t * PI).sin();
        let (rs, rc) = (angle - 3.4 * t).sin_cos();
        let mut last = base;
        let tension = s.powf(0.36);
        for (i, k) in plot.iter().enumerate() {
            let p = smooth[i];
            let pull = |other: f32| if other * p > 0. { (other - p) * 0.23 } else { 0. };
            let l = if i > 0 && !k.gap { pull(smooth[i - 1]) } else { 0. };
            let r = if i + 1 < n && !plot[i + 1].gap { pull(smooth[i + 1]) } else { 0. };
            next[i] = p + l + r;
            let a = front[i];
            let q = mix(a.1 - base.1, p, tension);
            let (sr, cr) = (k.time * TAU * 1.52).sin_cos();
            let skew = cr * rc - sr * rs;
            let focus = (1. - (k.time - pose.focus).abs() * 7.).clamp(0., 1.).powi(3);
            let torque = q * (0.29 + 0.22 * skew);
            let (left, right) = spans[i];
            let pull = (a.0 - right) * s * 0.23;
            let twist = torque * bend * 0.54;
            let rest = a.0 - pull;
            let room = if twist < 0. { rest - left } else { right - rest };
            let px = rest + twist * room / (room + twist.abs()).max(0.001);
            let spindle = (t * TAU - 1.3 * skew + angle).cos();
            let reach =
                (c * c + 0.23 * skew * bend + 0.14 * spindle * bend + fold.roll * 0.13 * bend)
                    .clamp(0., 1.08);
            let at = V(px, base.1 + q * reach, 0.);
            if i > 0 && !k.gap && j > 0 {
                let height = (a.1 - base.1).abs() / h;
                let seed = (i * 547 + j) as u32;
                let sheen = (t * 9.5 - k.time * 5.79 + skew * 2.74).cos().powi(14);
                let hue = if k.turned >= end.turned {
                    AQUA.blend(BLUE, s * 0.91)
                } else {
                    IRIS.blend(BLUE, c)
                };
                let key = hue
                    .blend(dir(i), fold.flip * 0.79)
                    .blend(ICE, (0.12 + 0.11 * skew + focus * 0.29 + sheen * 0.46).min(1.));
                let tint = key.blend(GOLD, focus * 0.52);
                let delta = at - last;
                let edge = at - prev[i];
                let shift = (delta.0 * edge.1 - delta.1 * edge.0).abs() / unit;
                let rim = (1. - shift * 0.12).max(0.).powi(2);
                let gain = (height * 2.6).min(1.) * (1. - 0.32 * s);
                let etch = if j % 12 == 3 { 0.23 } else { 0. };
                let q = 0.058 + 0.062 * bend + rim * 0.46 + focus * 0.22 + sheen * 0.55 + etch;
                let fade = (0.22 + 0.78 * c).powi(2);
                film.line(last, at, tint * (q * gain * fade));
                film.line(prev[i], at, key * (0.132 + focus * 0.88 + sheen * 0.28));
                if sheen > 0.93 && j % 2 == 0 {
                    film.mist(at, unit * 5.7, unit * 7.4, tint * (0.042 * gain));
                }
                if hash(seed + 456) > 0.998 {
                    film.star(at, unit * 2.3, key * (0.61 * gain));
                }
                if hash(seed) < 0.26 {
                    let loose = at + (prev[i] - at) * hash(seed + 7);
                    film.scatter(loose, ICE * (1.22 * gain));
                    let dust = V(hash(seed + 38) - 0.5, hash(seed + 21) - 0.5, 0.)
                        * (0.44 * h * height * hash(seed + 77));
                    let pt = loose + dust;
                    if (left..=right).contains(&pt.0) {
                        film.scatter(pt, key * (1.26 * gain));
                    }
                }
            }
            prev[i] = at;
            last = at;
        }
        std::mem::swap(&mut next, &mut smooth);
    }
    film.line(V(x(plot[0].time), base.1, 0.), base, GOLD * 0.55);
    for (i, &at) in front.iter().enumerate() {
        let key = ICE.blend(AQUA, 0.26).blend(dir(i), fold.flip * 0.79);
        film.mist(
            at,
            unit * 9.,
            unit * 13.,
            BLUE.blend(key, 0.56) * (0.066 + 0.012 * hash(i as u32)),
        );
        if i > 0 && !plot[i].gap {
            let d = V(0., unit * 0.52, 0.);
            film.line(front[i - 1] + d, at + d, BLUE.blend(key, fold.flip) * 0.56);
            film.line(front[i - 1], at, key * 2.32);
            film.line(front[i - 1] - d, at - d, key * 0.48);
        }
        film.scatter(at, ICE * 2.5);
        if i > 0 && i + 1 < n && !plot[i].gap && !plot[i + 1].gap {
            let slope = (front[i + 1].1 - at.1) * (at.1 - front[i - 1].1);
            if slope < -0.012 * h * h {
                film.star(at, 3.6 * unit, key * 1.19);
            }
        }
    }
    film.star(base, 6.5 * unit, ICE * 2.4);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_same_clock_point_is_selected_on_both_faces_and_a_gap_stays_empty() {
        let count = 169;
        let step = 1. / (count - 1) as f32;
        let knots: Vec<_> = (0..count)
            .filter(|i| !matches!(i, 0 | 6 | 101..=114 | 168))
            .map(|i| {
                let t = i as f32 * step;
                Knot { time: t, level: t * t, turned: 1. - t, gap: i == 7 || i == 115 }
            })
            .collect();
        let page = Page { end: knots.len() - 1, knots, step };
        let end = page.knots[page.end];
        for flip in [0., 1.] {
            let pose = Pose { flip, focus: 0.64, width: 440., ink: [[0.; 3]; 2] };
            let fold = Fold::new(pose, end, 1.);
            for (i, &pt) in page.knots.iter().enumerate() {
                assert_eq!(page.pick(time_x(pt.time)), Some(i));
                let y = fold.height(pt, end);
                let exact = if flip == 0. { pt.level } else { pt.turned };
                assert!((price_y(y) - price_y(exact)).abs() < 1e-6);
            }
        }
        for i in [0, 6, 101, 107, 114, 168] {
            assert_eq!(page.pick(time_x(i as f32 * step)), None);
        }
    }
}
