//! All instruments share one clock. At each receipt, how far was it from
//! the last price in this snapshot? A missing or repeated endpoint does
//! not count as a flat result.
use super::*;
use crate::{tape::Sample, ui::prism::scale_for};
use candlewick_prism::rack::{Bank, Mark};
use std::sync::Arc;

pub(super) struct Record {
    pub tracks: Vec<Track>,
    pub clock: Span,
    pub bank: Arc<Bank>,
    pub limit: f64,
}

pub(super) fn latest(row: &Row) -> Option<Sample> {
    let q = row.quote.filter(|_| !row.stale)?;
    let last = *row.samples.last()?;
    (q.last == last.price && last.at == q.time.received as u64).then_some(last)
}

pub(super) fn ready(rows: &[Row]) -> bool {
    rows.len() > 1 && rows.iter().any(|r| r.has_trail() && latest(r).is_some())
}

#[derive(Clone, Copy)]
pub(super) struct Pair {
    pub a: Option<Sample>,
    pub b: Option<Sample>,
}

impl Pair {
    pub fn pct(self) -> Option<f64> {
        let (a, b) = (self.a?, self.b?);
        if b.at <= a.at {
            return None;
        }
        format::change_pct(b.price, a.price)
    }
}

fn marks(points: &[Sample], last: Sample) -> impl Iterator<Item = (u64, u64, f64)> + '_ {
    points.iter().enumerate().filter_map(move |(i, &q)| {
        let value = Pair { a: Some(q), b: Some(last) }.pct()?;
        Some((q.at, watch::through(points, i), value))
    })
}

impl Record {
    pub fn freeze(watch: Watch) -> Option<Self> {
        if !ready(&watch.rows) {
            return None;
        }
        let mut lo = watch.now;
        let mut hi = watch.now;
        let mut max = 0_f64;
        for row in &watch.rows {
            if let Some(end) = latest(row) {
                hi = hi.max(end.at);
                lo = lo.min(row.samples[0].at);
                for (_, _, v) in marks(&row.samples, end) {
                    max = max.max(v.abs());
                }
            }
        }
        let clock = Span::between(lo, hi)?;
        let limit = scale_for(max);
        let lanes = watch
            .rows
            .iter()
            .map(|row| {
                let Some(last) = latest(row) else { return Vec::new() };
                marks(&row.samples, last)
                    .map(|(at, end, gain)| Mark {
                        time: clock.fraction(at),
                        until: clock.fraction(end),
                        gain: (gain / limit) as f32,
                    })
                    .collect()
            })
            .collect();
        Some(Self {
            tracks: watch.rows.into_iter().map(|row| Track::new(row, false)).collect(),
            clock,
            bank: Arc::new(Bank { lanes }),
            limit,
        })
    }

    pub fn read(&self, lane: usize, at: u64) -> Pair {
        let r = &self.tracks[lane];
        Pair { a: r.at(at), b: latest(&r.row) }
    }

    /// Compare the first receipts of the lanes, keeping the selected
    /// history in range. Prefer wider coverage, then a longer interval.
    pub fn start(&self, lane: usize) -> u64 {
        let preferred = &self.tracks[lane].row;
        let from = if preferred.has_trail() && latest(preferred).is_some() {
            preferred.samples[0].at
        } else {
            self.clock.a
        };
        let mut best = (0, from);
        for t in self.tracks.iter().filter_map(|r| r.row.samples.first()).map(|s| s.at.max(from)) {
            if t > self.clock.b {
                continue;
            }
            let n = (0..self.tracks.len()).filter(|&i| self.read(i, t).pct().is_some()).count();
            if n > best.0 || (n == best.0 && t < best.1) {
                best = (n, t);
            }
        }
        best.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tail_and_read_head_stop_together_before_a_gap_or_a_new_receipt() {
        let s = |at, price| Sample { at, price, gap: false };
        let points = [
            s(0, 100.),
            s(7012, 90.),
            s(26_213, 77.),
            Sample { gap: true, ..s(33_441, 120.) },
            s(40_030, 125.),
        ];
        let last = points[4];
        let spans: Vec<_> = marks(&points, last).collect();
        assert_eq!(spans[0], (0, 7011, 25.));
        assert_eq!(spans[1].1, 17_012);
        assert_eq!(spans[2].1, points[2].at);
        for t in 0..=41_000 {
            let point = Pair { a: watch::sample_at(&points, t), b: Some(last) };
            let painted = spans.iter().find(|v| v.0 <= t && v.1 >= t);
            assert_eq!(point.pct(), painted.map(|v| v.2), "cursor at {t}");
        }
    }
}
