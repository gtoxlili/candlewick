//! Three one-dimensional cross sections through the same pair. Record
//! data, ranking, pointer projection and the small chart all use this
//! iterator, so switching axes never changes the point under inspection.
use super::Pair;
use std::ops::Range;

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub(super) enum Axis {
    From,
    #[default]
    Span,
    To,
}

/// The fixed coordinate of a line in the time triangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    From(usize),
    Span(usize),
    To(usize),
}

impl Axis {
    pub fn through(self, p: Pair) -> Line {
        match self {
            Self::From => Line::From(p.from),
            Self::Span => Line::Span(p.span()),
            Self::To => Line::To(p.to),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::From => t!("chart.horizon.commonStart"),
            Self::Span => t!("chart.horizon.commonSpan"),
            Self::To => t!("chart.horizon.commonEnd"),
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::From => t!("chart.horizon.after"),
            Self::Span => t!("chart.horizon.along"),
            Self::To => t!("chart.horizon.before"),
        }
    }
}

impl Line {
    fn range(self, n: usize) -> Range<usize> {
        match self {
            Self::From(a) => a + 1..n,
            Self::Span(d) => 0..n.saturating_sub(d),
            Self::To(b) => 0..b,
        }
    }
    fn pair(self, q: usize) -> Pair {
        match self {
            Self::From(from) => Pair { from, to: q },
            Self::Span(d) => Pair { from: q, to: q + d },
            Self::To(to) => Pair { from: q, to },
        }
    }
    pub fn index(self, p: Pair) -> usize {
        match self {
            Self::From(_) => p.to,
            Self::Span(_) | Self::To(_) => p.from,
        }
    }
    pub fn pairs(self, n: usize) -> impl DoubleEndedIterator<Item = Pair> {
        self.range(n).map(move |q| self.pair(q))
    }
    pub fn limits(self, n: usize) -> [Pair; 2] {
        let range = self.range(n);
        [self.pair(range.start), self.pair(range.end - 1)]
    }
    /// The horizontal projection is affine and strictly increasing on
    /// every axis. Invert it for scrubbing, even when vertical peaks hide
    /// a distant point. The caller validates the resulting span for gaps.
    pub fn nearest(self, n: usize, x: f32, coord: impl Fn(Pair) -> f32) -> Pair {
        let [a, b] = self.limits(n);
        let start = coord(a);
        let length = coord(b) - start;
        if length <= 0. {
            return a;
        }
        let phase = ((x - start) / length).clamp(0., 1.);
        let i = (phase * (self.index(b) - self.index(a)) as f32).round() as usize;
        self.pair(self.index(a) + i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_point_has_three_distinct_axes_meeting_only_there() {
        for n in 2..=50 {
            for from in 0..n {
                for to in from + 1..n {
                    let p = Pair { from, to };
                    let [a, d, b] = [Axis::From, Axis::Span, Axis::To].map(|axis| axis.through(p));
                    assert_eq!(a.pairs(n).count(), n - from - 1);
                    assert_eq!(d.pairs(n).count(), n - (to - from));
                    assert_eq!(b.pairs(n).count(), to);
                    for line in [a, d, b] {
                        let x = |k: Pair| 3. + k.from as f32 * 3.2 + k.to as f32 * 0.84;
                        assert_eq!(line.nearest(n, x(p), x), p);
                        for q in line.pairs(n) {
                            assert!(q.from < q.to && q.to < n);
                            let hits = u8::from(q.from == from)
                                + u8::from(q.to == to)
                                + u8::from(q.span() == p.span());
                            assert_eq!(hits, if p == q { 3 } else { 1 });
                        }
                    }
                }
            }
        }
    }
}
