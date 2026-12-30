//! Two sampling clocks on one plane. A brass edge is a ticker price,
//! held until the next message. A cyan bead is an observed execution.
//! Threads terminate at the *previous* edge. Their length is the actual
//! price difference. The horizontal scale can open up tied timestamps.

use super::{View, light::*};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark {
    pub millis: u32,
    pub price: f64,
    /// None for a ticker. A print always has a positive quantity.
    pub size: Option<f64>,
    /// -1 seller, 1 buyer, 0 for no reported aggressor.
    pub side: i8,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Strip(pub Vec<Mark>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub start: f64,
    pub duration: f64,
    pub first: f64,
    pub steps: f64,
    pub low: f64,
    pub high: f64,
    pub largest: f64,
}

impl Scale {
    pub fn for_range(strip: &Strip, first: usize, last: usize) -> Self {
        let nodes = &strip.0[first..=last];
        let a = nodes[0].millis;
        let b = nodes[nodes.len() - 1].millis;
        let mut high = f64::NEG_INFINITY;
        let mut low = f64::INFINITY;
        let mut largest = 0_f64;
        for p in nodes {
            low = low.min(p.price);
            high = high.max(p.price);
            largest = largest.max(p.size.unwrap_or_default());
        }
        let tied = a == b;
        Self {
            start: a as f64 - if tied { 0.5 } else { 0. },
            duration: (b - a).max(1) as f64,
            first: first as f64 - if first == last { 0.5 } else { 0. },
            steps: (last - first).max(1) as f64,
            low,
            high,
            largest,
        }
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        if t >= 1. {
            return other;
        }
        if t <= 0. {
            return self;
        }
        let blend = |a: f64, b: f64| a + (b - a) * f64::from(t);
        Self {
            start: blend(self.start, other.start),
            duration: blend(self.duration, other.duration),
            first: blend(self.first, other.first),
            steps: blend(self.steps, other.steps),
            low: blend(self.low, other.low),
            high: blend(self.high, other.high),
            largest: blend(self.largest, other.largest),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub range: Scale,
    /// Zero is exchange time, one is report order.
    pub open: f32,
}

pub const INSET: f32 = 0.025;
pub const FLOOR: f32 = 0.77;
pub const ROOF: f32 = 0.078;
pub const BASE: f32 = 0.985;

impl Pose {
    pub fn x(self, i: usize, m: Mark) -> f32 {
        let t = (m.millis as f64 - self.range.start) / self.range.duration;
        let s = (i as f64 - self.range.first) / self.range.steps;
        INSET + (t + (s - t) * f64::from(self.open)) as f32 * (1. - 2. * INSET)
    }
    pub fn y(self, p: f64) -> f32 {
        let r = self.range;
        let v = if r.high > r.low { ((p - r.low) / (r.high - r.low)) as f32 } else { 0.5 };
        FLOOR - v * (FLOOR - ROOF)
    }
    /// In a column too narrow to separate prints visually, the peak
    /// belongs to one actual report. Do not add overlapping heights.
    pub fn sizes(self, strip: &Strip, width: f32, mut paint: impl FnMut(usize, f64, usize)) {
        let mut group: Option<(f32, usize, f64, usize)> = None;
        for (i, &m) in strip.0.iter().enumerate() {
            let Some(qty) = m.size else {
                continue;
            };
            if (i as f64) < self.range.first || i as f64 > self.range.first + self.range.steps {
                continue;
            }
            let x = self.x(i, m) * width;
            if let Some((start, largest, high, count)) = group.as_mut() {
                if x - *start < 2.2 {
                    if qty > *high {
                        *high = qty;
                        *largest = i;
                    }
                    *count += 1;
                    continue;
                }
                paint(*largest, *high, *count);
            }
            group = Some((x, i, qty, 1));
        }
        if let Some((_, largest, high, count)) = group {
            paint(largest, high, count);
        }
    }

    pub fn volume(self, amount: f64) -> f32 {
        if self.range.largest == 0. {
            return BASE;
        }
        BASE - (amount / self.range.largest).min(1.) as f32 * 0.144
    }
}

pub(super) fn draw(film: &mut Film, view: View, strip: &Strip, pose: Pose) {
    let w = film.width as f32;
    let h = film.height as f32;
    let scale = (w / 680.).clamp(0.88, 2.15);
    let marks = &strip.0;
    let range = pose.range;
    let inside =
        |i: usize| (i as f64) >= range.first - 1e-5 && i as f64 <= range.first + range.steps + 1e-5;
    let coord = |i: usize| V(pose.x(i, marks[i]) * w, pose.y(marks[i].price) * h, 0.);
    let strength = if view.dark { 1. } else { 1.32 };
    let clarity = (w / (range.steps + 1.) as f32).min(6.);
    let energy = strength * (0.38 + 0.62 * (clarity * 0.32).min(1.));
    let mut gate = None;
    let mut last_fill: Option<(usize, V)> = None;
    let mut previous: Option<(usize, V)> = None;
    for (i, m) in marks.iter().copied().enumerate() {
        if !inside(i) {
            continue;
        }
        let p = coord(i);
        if let Some(size) = m.size {
            let q = pose.volume(size);
            if let Some((j, a)) = last_fill
                && marks[j].millis + 1500 >= m.millis
            {
                film.line(a, p, ICE * (0.50 * energy));
            }
            if let Some(a) = gate {
                let anchor: V = a;
                let base = V(p.0, anchor.1, 0.);
                film.line(p, base, AQUA * (0.33 * energy));
                film.scatter(base, ICE * (2.8 * energy));
                // An engraved cross-section between two actual lengths.
                // Avoid spanning a quote edge or a long silent patch.
                if let Some((j, a)) = previous
                    && marks[j].millis + 1500 >= m.millis
                {
                    folds(film, a, p, base.1, scale, strength);
                }
                previous = Some((i, p));
            }
            last_fill = Some((i, p));
            let r = scale * (0.87 + (BASE - q) * 6.);
            film.mist(p, r * 3.6, r * 3.6, AQUA * (energy * 0.15));
            film.mist(p, r * 1.5, r * 1.5, ICE * (energy * 2.6));
            film.scatter(p, ICE * (energy * 4.8));
        } else {
            if let Some(a) = gate {
                edge(film, a, p, scale, strength);
            }
            gate = Some(p);
            previous = None;
            let r = 2.85 * scale;
            film.mist(p, r * 4., r * 4., GOLD * (0.19 * strength));
            for (u, v) in [(-1., 0.), (0., 1.), (1., 0.), (0., -1.)] {
                film.line(
                    p + V(u * r, v * r, 0.),
                    p + V(v * r, -u * r, 0.),
                    GOLD * (1.96 * strength),
                );
            }
            film.scatter(p, ICE * 11.);
        }
    }
    if let Some(gate) = gate
        && let Some((i, _)) = last_fill
        && coord(i).0 > gate.0
    {
        let to = V(coord(i).0, gate.1, 0.);
        film.line(gate, to, GOLD * 0.88);
    }
}

fn folds(film: &mut Film, a: V, b: V, y: f32, s: f32, k: f32) {
    let dx = b.0 - a.0;
    if dx < 1.25 {
        return;
    }
    let n = ((dx * 0.55) as usize).clamp(2, 180);
    // Far surface rays turn around a shared horizontal axis. The two
    // front edges remain on their measured prices, including at a cross.
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        let p = a.blend(b, t);
        let base = V(p.0, y, 0.);
        let caustic = (t * std::f32::consts::PI).sin();
        let ink = IRIS.blend(BLUE, caustic) * k;
        film.line(base, p, ink * (0.045 + 0.065 * caustic));
        if (p.1 - y).abs() > 6. {
            // Parallel refraction in the interior of this span. Every ray
            // terminates inside the envelope. No extra point glyphs.
            let span = (p.1 - y).abs();
            let focal = base.blend(p, 0.50);
            film.line(base, base.blend(p, 0.046), GOLD * (0.10 * k));
            film.line(focal.blend(p, 0.085), focal, AQUA * (0.092 * k * caustic));
            if span > 28. {
                film.line(p, p.blend(base, 0.146), AQUA * (0.114 * k));
            }
        }
    }
    let n = ((dx / s * 0.72) as i32).clamp(3, 36);
    for i in 1..n {
        let t = i as f32 / n as f32;
        let k = k * (0.16 + 0.1 * (t * 12.).cos());
        let at = |v: V| V(v.0, y + (v.1 - y) * t, 0.);
        film.line(at(a), at(b), IRIS.blend(AQUA, t) * k);
    }
}

fn edge(film: &mut Film, a: V, b: V, s: f32, k: f32) {
    let stair = V(b.0, a.1, 0.);
    film.line(a, stair, GOLD * (1.05 * k));
    let height = (a.1 - b.1).abs();
    let span = b.0 - a.0;
    if height > s * 2. {
        let n = (height / (3.2 * s)).ceil() as usize;
        for j in 0..n {
            let p = stair.blend(b, j as f32 / n as f32);
            film.scatter(p, GOLD * k * 2.);
        }
    }
    if span > 2. * s {
        let glow = GOLD * (0.077 * k);
        for j in 1..=(span / s) as usize {
            let t = j as f32 * s / span;
            let p = a.blend(stair, t);
            film.mist(p, 1.72 * s, 3.35 * s, glow);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unresolved_stems_have_a_real_peak_and_never_add_sizes() {
        let strip = Strip(
            [0.12, 1.05, 0.8, 0.05]
                .into_iter()
                .map(|q| Mark { millis: 18, price: 17., size: Some(q), side: 1 })
                .collect(),
        );
        let mut pose = Pose { range: Scale::for_range(&strip, 0, 3), open: 0. };
        let mut results = vec![];
        pose.sizes(&strip, 640., |i, qty, count| results.push((i, qty, count)));
        assert_eq!(results, [(1, 1.05, 4)]);
        pose.open = 1.;
        let mut sizes = vec![];
        pose.sizes(&strip, 640., |_, q, n| sizes.push((q, n)));
        assert_eq!(sizes, [(0.12, 1), (1.05, 1), (0.8, 1), (0.05, 1)]);
    }

    #[test]
    fn clock_opening_preserves_order_and_never_moves_prices() {
        let strip = Strip(
            [12, 14, 14, 14, 90, 136, 500]
                .into_iter()
                .enumerate()
                .map(|(i, millis)| Mark { millis, price: 7. + i as f64, size: Some(1.), side: 0 })
                .collect(),
        );
        let range = Scale::for_range(&strip, 0, strip.0.len() - 1);
        for frame in 0..=64 {
            let p = Pose { range, open: frame as f32 / 64. };
            let x = strip.0.iter().enumerate().map(|(i, &m)| p.x(i, m)).collect::<Vec<_>>();
            for (i, pair) in x.windows(2).enumerate() {
                assert!(pair[0] <= pair[1]);
                if frame > 0 || i != 1 && i != 2 {
                    assert!(pair[0] < pair[1]);
                }
            }
            assert!((p.y(7.) - FLOOR).abs() < 1e-5);
            assert!((p.y(13.) - ROOF).abs() < 1e-5);
            assert_eq!(p.volume(1.), BASE - 0.144);
        }
    }
}
