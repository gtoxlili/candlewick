//! The thin inscription and the opened cylinder use exactly the same
//! samples, clock and price scale. A local tail can widen the scale but
//! cannot manufacture an exchange high, a NAV, or a missing reference.
use super::*;
use crate::tape;
use candlewick_prism::{Glass, relief::Sample, sweep::Sweep};

pub(super) struct Measurement {
    pub gauge: Gauge,
    pub range: Option<(f64, f64)>,
    pub sweep: Option<Sweep>,
}

impl Glance {
    pub(super) fn measure(&self, row: &Row, pct: Option<f64>, p: Palette) -> Measurement {
        let pct = pct.filter(|_| !row.stale);
        let observed = self.since && self.at().is_none() && row.class != AssetClass::Fund;
        let from = self.anchor(row);
        let range = if !self.since && self.at().is_none() {
            row.reported_range()
        } else {
            observed.then(|| row.since_range()).flatten()
        };
        let trail = pct.and_then(|_| {
            let q = row.quote?;
            let (base, start) = if let Some(point) = from {
                (point.price, point.at)
            } else if observed {
                (row.since?.start.price, self.watch.last_look?)
            } else {
                (q.open, 0)
            };
            Trail::new(&row.samples, q.last, base, start, from.is_some())
        });
        let Some(trail) = trail else {
            return Measurement { gauge: Gauge::quote(row.cut, pct, range, p), range, sweep: None };
        };
        let range = if from.is_some() { Some((trail.low, trail.high)) } else { range };
        let extent = trail.low.abs().max(trail.high.abs());
        let gauge = Gauge::sized(row.cut, pct, range, extent, p);
        let sweep = match (gauge.glass, gauge.extent) {
            (Glass::Quote(cut, Some(reading)), Some(limit)) => Some(Sweep {
                path: trail.samples(limit),
                reading,
                cut,
                spread: 0.,
                spin: None,
                anchored: from.is_some(),
            }),
            _ => None,
        };
        Measurement { gauge, range, sweep }
    }
}

struct Trail<'a> {
    points: &'a [tape::Sample],
    pinned: bool,
    origin: u64,
    span: f32,
    base: f64,
    low: f64,
    high: f64,
}

impl<'a> Trail<'a> {
    /// A pinned reading survives replacement of its 5s bucket. A passive
    /// preview never backfills a visit with points from before it.
    fn new(
        points: &'a [tape::Sample],
        last: f64,
        base: f64,
        start: u64,
        pinned: bool,
    ) -> Option<Self> {
        let end = points.last()?;
        if end.price != last || (pinned && points[0].at > start) {
            return None;
        }
        let index = points.partition_point(|s| s.at < start || (pinned && s.at == start));
        let points = &points[index..];
        let origin = if pinned { start } else { points.first()?.at };
        let span = end.at.checked_sub(origin)?;
        if span == 0 || points.len() < 2 || (!pinned && span < 20_000) {
            return None;
        }
        let mut low = 0_f64;
        let mut high = 0_f64;
        for point in points {
            let pct = format::change_pct(point.price, base)?;
            low = low.min(pct);
            high = high.max(pct);
        }
        Some(Self { points, pinned, origin, span: span as f32, base, low, high })
    }

    fn samples(self, limit: f64) -> Vec<Sample> {
        let mut path = Vec::with_capacity(self.points.len() + usize::from(self.pinned));
        if self.pinned {
            path.push(Sample { x: 0., y: 0., gap: false });
        }
        path.extend(self.points.iter().map(|point| Sample {
            x: (point.at - self.origin) as f32 / self.span,
            y: (((point.price - self.base) / self.base * 100.) / limit) as f32,
            gap: point.gap,
        }));
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn trace() -> [tape::Sample; 5] {
        [85., 98., 102., 99., 104.]
            .into_iter()
            .enumerate()
            .map(|(i, price)| tape::Sample { at: i as u64 * 10_000, price, gap: i == 3 })
            .collect::<Vec<_>>()
            .try_into()
            .unwrap()
    }
    #[test]
    fn one_exposure_respects_the_opening_quote_and_the_gap() {
        let data = trace();
        let strip = Trail::new(&data, 104., 100., 5_000, false).unwrap();
        assert_eq!((strip.low, strip.high), (-2., 4.));
        let points = strip.samples(4.);
        assert_eq!(points.len(), 4);
        assert_eq!((points[0].x, points[0].y), (0., -0.5));
        assert!(points[2].gap);
        assert_eq!((points[3].x, points[3].y), (1., 1.));
        assert!(Trail::new(&data, 110., 100., 0, false).is_none());
        assert!(Trail::new(&data, 104., 100., 20_001, false).is_none());
        assert!(Trail::new(&data, 104., 0., 0, false).is_none());
    }
    #[test]
    fn the_pinned_price_does_not_move_after_same_bucket_replacement() {
        let data = trace();
        let points = Trail::new(&data, 104., 100., 9_995, true).unwrap().samples(4.);
        assert_eq!(points[0].y, 0.);
        assert_eq!(points[1].y, -0.5);
        assert!(points[3].gap);
    }
}
