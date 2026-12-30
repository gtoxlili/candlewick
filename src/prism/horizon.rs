//! Intervals of the same length share a row in a triangular grid. In a
//! raised view only a recorded rate displaces a point from that grid.
//! Orthographic projection keeps every fibre's two time indices readable.
use crate::{View, light::*};
pub(crate) mod bands;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    size: usize,
    points: Vec<Option<f32>>,
    lo: f32,
    hi: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub from: usize,
    pub to: usize,
}

impl Pair {
    pub fn span(self) -> usize {
        self.to.saturating_sub(self.from)
    }
}

impl Field {
    pub fn new(size: usize, mut position: impl FnMut(Pair) -> Option<f32>) -> Self {
        let mut points = Vec::with_capacity(size * size.saturating_sub(1) / 2);
        let mut lo = 0_f32;
        let mut hi = 0_f32;
        for to in 1..size {
            for from in 0..to {
                let value = position(Pair { from, to }).filter(|v| v.is_finite() && v.abs() <= 1.);
                if let Some(v) = value {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                points.push(value);
            }
        }
        Self { size, points, lo, hi }
    }
    pub fn count(&self) -> usize {
        self.size
    }
    pub fn height(&self, pair: Pair) -> Option<f32> {
        let Pair { from, to } = pair;
        if from >= to || to >= self.size {
            return None;
        }
        self.points[to * (to - 1) / 2 + from]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub tilt: f32,
    pub turn: f32,
    pub up: [f32; 3],
    pub down: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    zero: V,
    time: V,
    length: V,
    lift: f32,
    count: usize,
}

impl Projection {
    pub fn new(width: f32, height: f32, data: &Field, tilt: f32, turn: f32) -> Self {
        let n = data.size.max(1) as f32;
        let tilt = tilt.clamp(0., 1.);
        let skew = tilt * turn.clamp(-1., 1.);
        let baseline = 0.13 * skew;
        let range = 0.53 * tilt;
        let depth = 1. - 0.31 * tilt;
        let shift = skew * 0.284;
        let y0 = baseline.max(0.) - range * data.lo;
        let y1 = baseline * 0.5 - depth - range * data.hi;
        let scale = (height * (0.907 - 0.031 * tilt)) / (y0 - y1);
        let left = width * 0.04;
        let w = width - 2. * left;
        let origin = V(left, height * (0.953 - 0.031 * tilt) - scale * y0, 0.);
        let time = V(w, scale * baseline, 0.) * (1. / n);
        let length = V(w * shift, -scale * depth, -1.) * (1. / n);
        Self { zero: origin, time, length, lift: scale * range, count: data.size }
    }

    fn node(&self, a: f32, b: f32, h: f32) -> V {
        let mut point = self.zero + self.time * ((a + b + 1.) * 0.5) + self.length * (b - a);
        point.1 -= h * self.lift;
        point
    }

    pub fn at(&self, pair: Pair, h: f32) -> (f32, f32) {
        let pt = self.node(pair.from as f32, pair.to as f32, h);
        (pt.0, pt.1)
    }
}

fn dye(pose: Pose, height: f32) -> V {
    let [r, g, b] = if height > 0. { pose.up } else { pose.down };
    let level = height.abs().sqrt();
    let primary = V(r * r, g * g, b * b) * (1. / r.max(g).max(b).max(0.1).powi(2));
    let shade = primary.blend(if primary.0 > primary.1 { V(1., 0.24, 0.44) } else { BLUE }, 0.43);
    V(0.22, 0.41, 0.82).blend(shade, (level * 2.91).min(1.) * 0.96).blend(ICE, level.powi(8) * 0.54)
}

struct Gem {
    xx: f32,
    xy: f32,
    yx: f32,
    yy: f32,
    edge: f32,
    w: f32,
    h: f32,
}

impl Gem {
    fn new(space: Projection) -> Self {
        let a = space.time * 0.5;
        let b = space.length;
        let det = a.0 * b.1 - a.1 * b.0;
        let edge = det.abs() / (a.0.abs() + a.1.abs() + b.0.abs() + b.1.abs()).max(0.2);
        Self {
            xx: b.1 / det,
            xy: -b.0 / det,
            yx: -a.1 / det,
            yy: a.0 / det,
            edge,
            w: a.0.abs().max(b.0.abs()) + 1.,
            h: a.1.abs().max(b.1.abs()) + 1.,
        }
    }
    fn strike(&self, f: &mut Film, center: V, ink: V, light: f32) {
        let top = ((center.1 - self.h) as usize).min(f.height);
        let bottom = ((center.1 + self.h + 1.) as usize).min(f.height);
        let left = f.column((center.0 - self.w) as usize);
        let right = f.column((center.0 + self.w + 1.) as usize);
        let rim = (self.edge * 0.3).min(1.);
        let gap = (self.edge * 0.16).min(0.54);
        for y in top..bottom {
            let dy = y as f32 - center.1;
            for (i, pixel) in
                f.radiance[y * f.width + left..y * f.width + right].iter_mut().enumerate()
            {
                let dx = (i + left + f.left) as f32 - center.0;
                let u = self.xx * dx + self.xy * dy;
                let t = self.yx * dx + self.yy * dy;
                let edge = (1. - u.abs() - t.abs()) * self.edge;
                let a = (edge + 0.5 - gap).clamp(0., 1.);
                if a <= 0. {
                    continue;
                }
                let edge_lit = (1. - (1.04 - edge).abs()).max(0.);
                let face = 0.59 + (t * 0.28 + u * 0.09) * rim;
                let gleam = edge_lit * (0.35 + t * 0.17 + u * 0.12) * rim;
                let ray = (ink * face + ICE * gleam) * light;
                *pixel = *pixel * (1. - a * 0.76) + ray * a;
            }
        }
    }
}

/// Orthographic facets connect adjacent observations. The visible studs
/// are the measured points, and are the only places the cursor may land.
fn face(f: &mut Film, a: V, b: V, c: V, color: V, power: f32) {
    // a and b are neighbours on one row and c lies between them
    // horizontally (|shear| < 1/2). These are often very tall, very thin
    // facets. Intersect the two edges once per column, then walk only
    // covered samples, with a half-open convention on shared edges.
    let x0 = f.column((a.0 - 0.5).ceil() as usize);
    let x1 = f.column((b.0 - 0.5).ceil() as usize);
    if x1 <= x0 || a.0 >= c.0 || c.0 >= b.0 {
        return;
    }
    let u = b - a;
    let v = c - a;
    let det = u.0 * v.1 - u.1 * v.0;
    if det.abs() < 0.22 {
        return;
    }
    let ab = u.1 / u.0;
    let ac = v.1 / v.0;
    let cb = (b.1 - c.1) / (b.0 - c.0);
    let axis = f.height as f32 * 0.74;
    let nx = (u.1 * v.2 - v.1 * u.2) * axis;
    let ny = (u.2 * v.0 - v.2 * u.0) * axis;
    let norm = (nx * nx + ny * ny + det * det).sqrt().recip();
    let x = nx * norm;
    let y = ny * norm;
    let z = det * norm;
    let spec = (0.41 * x - 0.46 * y + 0.781 * z).abs().min(1.).powi(22);
    let edge = (1. - z.abs()).powi(3);
    let gloss = (0.79 * x + 0.55 * y - 0.23 * z).abs().min(1.).powi(18);
    let shading = (0.32 + 0.56 * (x * 0.34 + y * 0.88 - z * 0.42).abs() + 0.71 * edge).min(1.3);
    let light =
        (color * (0.47 * shading.powi(2) + 0.17) + ICE * (spec * 1.43 + gloss * 1.32)) * power;
    let alpha = (0.29 + 0.30 * shading).min(0.85);
    for x in x0..x1 {
        let px = (x + f.left) as f32 + 0.5;
        let base = a.1 + (px - a.0) * ab;
        let side = if px < c.0 { a.1 + (px - a.0) * ac } else { c.1 + (px - c.0) * cb };
        let top = ((base.min(side) - 0.5).ceil() as usize).min(f.height);
        let bottom = ((base.max(side) - 0.5).ceil() as usize).min(f.height);
        let mut offset = top * f.width + x;
        for _ in top..bottom {
            let pixel = &mut f.radiance[offset];
            *pixel = *pixel * (1. - alpha) + light;
            offset += f.width;
        }
    }
}

pub(super) fn draw(f: &mut Film, v: View, data: &Field, pose: Pose) {
    let w = v.width as f32;
    let h = v.height as f32;
    let n = data.size;
    let pitch = pose.tilt;
    let space = Projection::new(w, h, data, pitch, pose.turn);
    let gem = Gem::new(space);
    let power = if v.dark { 1. } else { 0.79 };
    let unit = space.time.0;
    let gaze = |a: f32, b: f32| space.node(a, b, 0.);
    let last = n as f32 - 0.5;
    for i in 0..=10 {
        let t = n as f32 * i as f32 / 10. - 0.5;
        let col = ICE * (if i == 0 || i == 10 { 0.43 } else { 0.095 } * power);
        f.line(gaze(-0.5, t), gaze(t, t), col);
        f.line(gaze(t, t), gaze(t, last), col);
        f.line(gaze(-0.5, t), gaze(last - t - 0.5, last), col * 0.48);
    }
    let depth = (w.min(h * 1.6) * 0.024).max(4.5) * pitch;
    for k in 0..3 {
        let a = gaze(-0.5, -0.5);
        let b = gaze(last, last);
        let c = gaze(-0.5, last);
        let (from, to) = [(a, b), (a, c), (b, c)][k];
        let edge = to - from;
        let kf = if k == 0 { 1. } else { 0.6 };
        let glow = ICE * (kf * 0.94 * power);
        for (h, l) in [(0., 0.91), (0.17, 0.31), (0.72, 0.52), (1., 0.68)] {
            let base = V(0., depth * h, 0.);
            f.line(from + base, to + base, glow * l);
        }
        let count = if k == 0 { 160 } else { 80 };
        for q in 0..=count {
            let t = q as f32 / count as f32;
            let m = from + edge * t;
            let long = q % 10 == 0;
            let d = if long {
                1.33
            } else if q % 5 == 0 {
                0.94
            } else {
                0.39
            };
            f.line(m, m + V(0., depth * d, 0.), if long { GOLD * 1.39 } else { glow * 0.34 });
            if q % 20 == 0 {
                f.star(m, depth * 0.23, ICE * kf);
            }
        }
    }
    let size = (unit / 10.).clamp(0.09, 1.34);
    let at =
        |i, j| data.height(Pair { from: i, to: j }).map(|z| (space.node(i as f32, j as f32, z), z));
    let every = n.div_ceil(102);
    for d in (1..n).rev() {
        // Only visit pairs whose facet, glint or neighbour can reach this lane.
        let x = gaze(0., d as f32).0;
        let reach = unit + 12.;
        let low = ((f.left as f32 - x - reach) / unit) as usize;
        let high = ((((f.left + f.width) as f32 - x + reach) / unit).ceil() as usize).min(n - d);
        for i in low..high {
            let j = i + d;
            let Some((a, z)) = at(i, j) else {
                continue;
            };
            let ordinal = (j * n + i) as u32;
            let tint = dye(pose, z);
            let level = z.abs().sqrt();
            let amount = power * (0.21 + level * 0.98);
            let color = tint * amount;
            let base = gaze(i as f32, j as f32);
            let left = i == 0 || at(i - 1, j).is_none();
            let right = j + 1 == n || at(i, j + 1).is_none();
            if left || right || i % 8 == 0 && j % 9 == 0 {
                f.line(base, a, color * if left || right { 0.27 } else { 0.046 });
                f.scatter(base, color * 1.7);
            }
            let layer = pitch.clamp(0., 1.);
            let raised = layer * power;
            let tile = (1. - layer).powi(2);
            let lower = at(i + 1, j);
            let next = at(i + 1, j + 1);
            let upper = at(i, j + 1);
            if let Some((b, u)) = next
                && layer > 0.
            {
                for (c, v) in [lower, upper].into_iter().flatten() {
                    let col = dye(pose, (z + u + v) / 3.);
                    face(f, a, b, c, col, amount * layer * 0.45);
                }
            }
            if tile > 0.001 || n < 14 {
                gem.strike(f, a, tint, amount * if n < 14 { 1. } else { tile });
            }
            if (i % every == 0 || left)
                && let Some((b, v)) = upper
            {
                let ink = tint.blend(dye(pose, v), 0.5);
                f.line(a, b, ink * (amount * if left { 1.63 } else { 0.77 * size } * layer));
            }
            if (j % every == 0 || right)
                && let Some((b, v)) = lower
            {
                let ink = tint.blend(dye(pose, v), 0.5);
                f.line(a, b, ink * (amount * if right { 1.63 } else { 0.57 * size } * layer));
            }
            if let Some((b, _)) = next
                && (d == 1 || d.is_multiple_of(4 * every))
            {
                let c = ICE.blend(tint, 0.75);
                f.line(a, b, c * (raised * if d == 1 { 1.8 } else { 0.23 }));
            }
            let dot = tint.blend(ICE, 0.49);
            f.scatter(a, dot * (size * (1.58 + level) * power));
            if unit > 6. {
                f.mist(a, 1.29 + unit * 0.027, 1.29 + unit * 0.027, dot * amount);
            }
            if (left || right) && d.is_multiple_of(every * 2) {
                let focus = if left { AQUA } else { V(1., 0.6, 0.28) };
                f.star(a, 2.2 + size, ICE * size * amount);
                f.line(a + V(0., 2., 0.), a - V(0., 2., 0.), focus);
            }
            if unit > 7. {
                for sample in 0..4 {
                    let t = hash(ordinal * 21 + sample + 91);
                    f.scatter(a.blend(base, t), color * (0.51 + 0.8 * t));
                }
            }
        }
    }
}
impl Projection {
    /// X on a row is affine in the starting index, even when raised.
    pub fn start(self, x: f32, span: usize) -> usize {
        let n = self.count.saturating_sub(span.saturating_add(1));
        let a = (x - self.zero.0 - self.length.0 * span as f32) / self.time.0;
        (a - span as f32 * 0.5).floor().clamp(0., n as f32) as usize
    }

    pub fn base(self, i: usize) -> (f32, f32) {
        let p = self.node(i as f32, i as f32, 0.);
        (p.0, p.1)
    }

    pub fn pick(self, data: &Field, x: f32, y: f32) -> Option<Pair> {
        if data.size != self.count || !x.is_finite() || !y.is_finite() || self.time.0 <= 0. {
            return None;
        }
        if self.lift == 0. {
            // Invert the two index coordinates directly. A hole is a hole.
            let k = (x - self.zero.0) / self.time.0;
            let d = (y - self.zero.1) / self.length.1;
            let a = k - d * 0.5;
            let b = k + d * 0.5;
            if a < 0. || b < 0. || !(a.is_finite() && b.is_finite()) {
                return None;
            }
            let pair = Pair { from: a.floor() as usize, to: b.floor() as usize };
            return data.height(pair).map(|_| pair);
        }
        // In relief a price may hide behind a nearer point. Prefer the
        // nearer (shorter) row on a tie. Only real observations qualify.
        let radius = (self.time.0 * 0.65).clamp(8., 21.);
        let reach = (radius / self.time.0).ceil().min(self.count as f32) as usize;
        let mut best = radius * radius;
        let mut hit = None;
        for span in 1..self.count {
            let guess = self.start(x, span);
            let end = (guess + reach + 1).min(self.count - span);
            for i in guess.saturating_sub(reach)..end {
                let pair = Pair { from: i, to: i + span };
                let Some(h) = data.height(pair) else {
                    continue;
                };
                let (a, b) = self.at(pair, h);
                let d = (a - x) * (a - x) + (b - y) * (b - y);
                if d < best {
                    best = d;
                    hit = Some(pair);
                }
            }
        }
        hit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inverse_chooses_a_real_observation_and_respects_holes() {
        for n in [2, 7, 63, 361] {
            let field = Field::new(n, |p| {
                if p.from < n / 3 && p.to >= n / 3 {
                    return None;
                }
                Some(((p.from as f32 * 9.1).cos() - (p.to as f32 * 14.07).cos()) * 0.5)
            });
            for (w, h) in [(384., 215.), (1374., 766.)] {
                for (tilt, turn) in [(0., -1.), (0.73, 0.), (1., 1.), (1., -1.)] {
                    let projection = Projection::new(w, h, &field, tilt, turn);
                    for to in 1..n {
                        for from in 0..to {
                            let p = Pair { from, to };
                            let z = field.height(p);
                            let (x, y) = projection.at(p, z.unwrap_or(0.));
                            assert!(x > 0. && x < w && y > 0. && y < h);
                            assert_eq!(projection.start(x, p.span()), from);
                            if tilt == 0. || (z.is_some() && (to * 41 + from * 29) % 157 == 0) {
                                assert_eq!(projection.pick(&field, x, y), z.map(|_| p));
                            }
                        }
                    }
                }
            }
        }
    }
}
