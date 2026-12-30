//! Candles bounded by visits to the quick panel, however far apart they are.
//! Receipt times are local. Compress only the path between measurements. The
//! endpoints, extremes and breaks survive even a spike inside one bucket.

use super::{STEP, Sample};
use std::sync::Arc;

const COLUMNS: usize = 128;
const MAX_SILENCE: u64 = 60_000;

/// An interval is only offered for an instrument with both a valid start
/// and at least one later observation. No timer extends the right-hand edge.
#[derive(Clone, Debug)]
pub(crate) struct Trace {
    pub points: Arc<[Sample]>,
    pub high: usize,
    pub low: usize,
    pub bucket_ms: u64,
    pub receipts: u64,
    /// When the starting price was received, possibly before the visit.
    pub origin: u64,
    pub interrupted: bool,
}

#[derive(Clone)]
pub(crate) struct Interval {
    pub from: u64,
    pub to: u64,
    pub traces: Vec<(String, Trace)>,
}

#[derive(Clone, Copy)]
struct Point {
    at: u64,
    price: f64,
    // Multiple quotes can share a millisecond. Sort by arrival, not value.
    index: u64,
    run: u64,
}

struct Bucket {
    first: Point,
    low: Point,
    high: Point,
    last: Point,
}

impl Bucket {
    fn new(point: Point) -> Self {
        Self { first: point, low: point, high: point, last: point }
    }

    fn include(&mut self, low: Point, high: Point, last: Point) {
        if self.low.price > low.price {
            self.low = low;
        }
        if self.high.price < high.price {
            self.high = high;
        }
        self.last = last;
    }
}

pub(super) struct Recorder {
    origin: u64,
    start: Point,
    width: u64,
    buckets: Vec<Bucket>,
}

impl Recorder {
    pub fn new(at: u64, price: f64, origin: u64) -> Self {
        Self {
            start: Point { at, price, index: 0, run: 0 },
            origin,
            width: STEP,
            buckets: Vec::new(),
        }
    }

    /// Adjacent buckets on a doubled grid may be folded in place. This
    /// does not age out an earlier extreme, or fill an unobserved instant.
    fn fold(&mut self) {
        self.width = self.width.saturating_mul(2);
        let column = |pt: Point| (pt.at - self.start.at) / self.width;
        self.buckets.dedup_by(|later, earlier| {
            if column(later.first) != column(earlier.first) {
                return false;
            }
            earlier.include(later.low, later.high, later.last);
            true
        });
    }

    pub fn push(&mut self, at: u64, price: f64, interrupted: bool) {
        let previous = self.buckets.last().map_or(self.start, |b| b.last);
        let previous_at =
            if previous.index == 0 { self.origin.min(previous.at) } else { previous.at };
        let gap = interrupted || at.saturating_sub(previous_at) > MAX_SILENCE;
        let next =
            Point { at, price, index: previous.index + 1, run: previous.run + u64::from(gap) };
        while (at - self.start.at) / self.width >= COLUMNS as u64 {
            self.fold();
        }
        if let Some(current) = self.buckets.last_mut()
            && (at - self.start.at) / self.width == (current.first.at - self.start.at) / self.width
        {
            current.include(next, next, next);
        } else {
            self.buckets.push(Bucket::new(next));
        }
    }

    pub fn trace(&self, to: u64, interrupted: bool) -> Option<Trace> {
        let last = self.buckets.last()?.last;
        if last.at > to || self.start.at >= to {
            return None;
        }
        let mut points = Vec::with_capacity(1 + self.buckets.len() * 4);
        points.push(Sample { at: self.start.at, price: self.start.price, gap: false });
        let mut previous = self.start;
        let (mut high, mut low) = (0, 0);
        for bucket in &self.buckets {
            let mut ordered = [bucket.first, bucket.low, bucket.high, bucket.last];
            ordered.sort_unstable_by_key(|pt| pt.index);
            for pt in ordered {
                if previous.index == pt.index {
                    continue;
                }
                if pt.price > points[high].price {
                    high = points.len();
                }
                if pt.price < points[low].price {
                    low = points.len();
                }
                points.push(Sample { at: pt.at, price: pt.price, gap: previous.run != pt.run });
                previous = pt;
            }
        }
        Some(Trace {
            points: points.into(),
            high,
            low,
            bucket_ms: self.width,
            receipts: last.index,
            origin: self.origin,
            interrupted: interrupted || last.run > 0 || to - last.at > MAX_SILENCE,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spike_then_reversal_at_a_single_millisecond_stays_in_arrival_order() {
        let mut r = Recorder::new(3000, 10., 2850);
        assert!(r.trace(3100, false).is_none());
        for (i, value) in [10., 11., 14., 8., 10.].into_iter().enumerate() {
            r.push(3035, value, i == 2);
        }
        let t = r.trace(3510, false).unwrap();
        assert_eq!(t.origin, 2850);
        assert_eq!(t.receipts, 5);
        assert_eq!(
            t.points.iter().map(|pt| pt.price).collect::<Vec<_>>(),
            [10., 10., 14., 8., 10.]
        );
        assert_eq!((t.high, t.low), (2, 3));
        assert!(t.points[t.high].gap && t.interrupted);
        assert!(!t.points[t.low].gap);
    }

    #[test]
    fn folding_cannot_join_two_runs_or_move_an_extremum() {
        let mut r = Recorder::new(2000, 5., 1000);
        for i in 0..100_000 {
            let price = match i {
                4 => 6.,
                5 => 3.,
                _ => 5.,
            };
            r.push(2000 + i * 1000, price, i == 8);
        }
        let t = r.trace(100_002_000, false).unwrap();
        assert!(r.buckets.len() <= COLUMNS);
        assert!(t.points.len() <= 1 + 4 * COLUMNS);
        assert!(t.bucket_ms > STEP);
        assert_eq!(t.points[t.high].at, 6000);
        assert_eq!(t.points[t.low].at, 7000);
        assert_eq!(t.points.last().unwrap().at, 100_001_000);
        assert_eq!(t.points.iter().filter(|pt| pt.gap).count(), 1);
        assert!(t.interrupted);
    }

    #[test]
    fn no_interpolation_across_a_quiet_edge() {
        let mut r = Recorder::new(172_000, 5., 1);
        r.push(172_500, 6., false);
        let t = r.trace(172_501, false).unwrap();
        assert!(t.points[1].gap);
        let mut r = Recorder::new(172_000, 6., 171_000);
        r.push(172_500, 6., false);
        assert!(!r.trace(172_501, false).unwrap().interrupted);
        assert!(r.trace(272_501, false).unwrap().interrupted);
        assert!(r.trace(172_499, false).is_none());
    }
}
