//! Values on the watchlist surface. The vertical axis always represents
//! a percentage in the instrument's own quote currency. Historical sections
//! refer to a frozen set of local receipts, never to an exchange clock.

use crate::{
    format::{self, Direction},
    market::AssetClass,
    model::PriceRange,
    tape::{HOUR, STEP, Sample},
    ui::{
        prism::scale_for,
        watch::{Row, Watch, sample_at},
    },
};
use candlewick_prism::breadth::{Knot, Tracks};
use std::sync::Arc;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Basis {
    #[default]
    Source,
    Since,
    Cut(u64, u64),
}

/// The period and its zero line are independent. For example, a local
/// selection may be viewed relative to its start or its observed high.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    #[default]
    Reference,
    High,
    Low,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Measure {
    pub base: f64,
    pub price: f64,
    pub change: f64,
    pub range: Option<(f64, f64)>,
    pub prices: Option<PriceRange>,
    pub observed: Option<(u64, u64)>,
}

impl Measure {
    fn from_prices(
        reference: f64,
        price: f64,
        prices: Option<PriceRange>,
        origin: Origin,
    ) -> Option<Self> {
        let base = match origin {
            Origin::Reference => reference,
            Origin::High => prices?.high,
            Origin::Low => prices?.low,
        };
        let change = format::change_pct(price, base)?;
        let range = prices.and_then(|PriceRange { low: lo, high: hi }| {
            Some((format::change_pct(lo, base)?, format::change_pct(hi, base)?))
        });
        Some(Self { base, price, change, prices, range, observed: None })
    }

    fn interval(samples: &[Sample], start: u64, end: u64, origin: Origin) -> Option<Self> {
        if end <= start {
            return None;
        }
        let a = sample_at(samples, start)?;
        let b = sample_at(samples, end)?;
        if a.at >= b.at {
            return None;
        }
        let left = samples.partition_point(|p| p.at < a.at);
        let right = samples.partition_point(|p| p.at <= b.at);
        let extremes = samples[left..right]
            .iter()
            .fold((a.price, a.price), |(lo, hi), s| (lo.min(s.price), hi.max(s.price)));
        let mut m = Self::from_prices(
            a.price,
            b.price,
            PriceRange::new(extremes.0, b.price, extremes.1),
            origin,
        )?;
        m.observed = Some((a.at, b.at));
        Some(m)
    }

    /// Move the read head, keeping the selected interval's origin and
    /// extrema fixed. A prior value outside the trace must never leak in.
    fn at(mut self, samples: &[Sample], at: u64) -> Option<Self> {
        let (from, to) = self.observed?;
        let sample = sample_at(samples, at)?;
        if !(from..=to).contains(&sample.at) {
            return None;
        }
        self.price = sample.price;
        self.change = format::change_pct(self.price, self.base)?;
        self.observed = Some((from, sample.at));
        Some(self)
    }

    fn trace(self, samples: &[Sample], start: u64, end: u64) -> Vec<Knot> {
        let (Some((from, to)), Some(PriceRange { low, high })) = (self.observed, self.prices)
        else {
            return Vec::new();
        };
        let first = samples.partition_point(|s| s.at < from);
        let last = samples.partition_point(|s| s.at <= to);
        let mut prior = from;
        samples[first..last]
            .iter()
            .map(|s| {
                let gap = s.gap || s.at.saturating_sub(prior) > 2 * STEP;
                prior = s.at;
                Knot {
                    time: fraction(start, end, s.at),
                    height: if high > low { ((s.price - low) / (high - low)) as f32 } else { 0. },
                    gap,
                }
            })
            .collect()
    }

    fn read(row: &Row, basis: Basis, origin: Origin) -> Option<Self> {
        if let Basis::Cut(a, b) = basis {
            return Self::interval(&row.samples, a, b, origin);
        }
        let q = row.quote.filter(|_| !row.stale)?;
        match basis {
            Basis::Source => Self::from_prices(q.open, q.last, q.range, origin),
            Basis::Since => {
                let mark = row.since.filter(|m| m.observed)?;
                let range = if row.class == AssetClass::Fund {
                    None
                } else {
                    PriceRange::new(mark.low.price, q.last, mark.high.price)
                };
                Self::from_prices(mark.start.price, q.last, range, origin)
            }
            Basis::Cut(..) => unreachable!(),
        }
    }
}

fn fraction(start: u64, end: u64, at: u64) -> f32 {
    (at.saturating_sub(start) as f32 / end.saturating_sub(start).max(1) as f32).min(1.)
}

pub(super) struct Sweep {
    start: u64,
    end: u64,
    pub tracks: Arc<Tracks>,
}

impl Sweep {
    fn new(watch: &Watch, quotes: &[Option<Measure>], a: u64, end: u64) -> Self {
        // The nearest receipt at or before A can predate the chosen
        // bucket boundary. Project its true time across all the tracks.
        let start = quotes
            .iter()
            .flatten()
            .filter_map(|m| m.observed.map(|s| s.0))
            .min()
            .unwrap_or(a)
            .min(a);
        let rows = watch
            .rows
            .iter()
            .zip(quotes)
            .map(|(row, m)| m.map_or_else(Vec::new, |m| m.trace(&row.samples, start, end)))
            .collect();
        Self { start, end, tracks: Arc::new(Tracks(rows)) }
    }

    pub fn time(&self, u: f32) -> u64 {
        self.start + ((self.end - self.start) as f32 * u.clamp(0., 1.)).round() as u64
    }

    pub fn fraction(&self, at: u64) -> f32 {
        fraction(self.start, self.end, at)
    }
}

pub(super) struct Section {
    pub origin: Origin,
    pub quotes: Vec<Option<Measure>>,
    pub sweep: Option<Sweep>,
    pub precise: bool,
    pub limit: f64,
    pub bounds: (f32, f32),
}

impl Section {
    pub fn new(watch: &Watch, basis: Basis, origin: Origin) -> Self {
        let mut high = 0_f64;
        let mut low = 0_f64;
        let quotes: Vec<_> = watch
            .rows
            .iter()
            .map(|row| {
                let value = Measure::read(row, basis, origin);
                if let Some(v) = value {
                    let (lo, hi) = v.range.unwrap_or((v.change, v.change));
                    high = high.max(hi).max(v.change);
                    low = low.min(lo).min(v.change);
                }
                value
            })
            .collect();
        let sweep = if let Basis::Cut(a, b) = basis {
            Some(Sweep::new(watch, &quotes, a, b))
        } else {
            None
        };
        let precise = basis != Basis::Source || origin != Origin::Reference;
        let extent = |value: f64| {
            if precise && value != 0. && value < 0.1 {
                // A single real tick can be far below a basis point.
                let k = 10_f64.powf((-value.log10()).ceil().min(300.));
                scale_for(value * k) / k
            } else {
                scale_for(value)
            }
        };
        let limit = extent(high.max(-low));
        // The same gain on both sides of zero. Leave at least a quarter
        // of the ruler clear, even on a very one-sided day.
        let top = if high >= -low { 1. } else { (extent(high) / limit).clamp(0.5, 1.) };
        let bottom = if low <= -high { -1. } else { -(extent(-low) / limit).clamp(0.5, 1.) };
        let bounds = match origin {
            Origin::High => (-1., 0.),
            Origin::Low => (0., 1.),
            Origin::Reference => (bottom as f32, top as f32),
        };
        Self { origin, quotes, precise, sweep, limit, bounds }
    }

    pub fn quote(&self, watch: &Watch, i: usize, probe: Option<u64>) -> Option<Measure> {
        let m = self.quotes.get(i).copied().flatten()?;
        match probe {
            Some(at) => m.at(&watch.rows[i].samples, at),
            None => Some(m),
        }
    }

    pub fn counts(&self, watch: &Watch, probe: Option<u64>) -> [usize; 4] {
        let mut counts = [0; 4];
        for i in 0..self.quotes.len() {
            let index = match self.quote(watch, i, probe) {
                None => 3,
                Some(m) if self.precise && m.change > 0. => 0,
                Some(m) if self.precise && m.change < 0. => 1,
                Some(m) => match format::direction(m.change) {
                    Direction::Up => 0,
                    Direction::Down => 1,
                    Direction::Flat => 2,
                },
            };
            counts[index] += 1;
        }
        counts
    }
}

pub(super) struct Timeline {
    pub from: u64,
    pub now: u64,
    pub heat: Arc<candlewick_prism::breadth::Strip>,
    pub busiest: Option<(u64, usize)>,
}

impl Timeline {
    pub fn read(watch: &Watch) -> Self {
        // Exclude the open bucket. Its close can still move under a
        // pinned pointer. The market above continues to update live.
        let now = (watch.now / STEP * STEP).saturating_sub(1);
        let first = watch.rows.iter().filter_map(|r| r.samples.first().map(|s| s.at)).min();
        // Use the same completed cells for painting, picking and cuts. In
        // particular, do not pad a new session with a minute of blank tape.
        let first = first.unwrap_or(now).min(now).max((now + 1).saturating_sub(HOUR));
        let from = first / STEP * STEP;
        let columns = ((now - from) / STEP + 1) as u16;
        let mut max = 0_f64;
        let mut arrivals = std::collections::BTreeMap::new();
        let rows: Vec<Vec<(u16, f64)>> = watch
            .rows
            .iter()
            .map(|row| {
                let mut previous = None;
                row.samples
                    .iter()
                    .take_while(|s| s.at <= now)
                    .map(|s| {
                        let change = previous
                            .filter(|a: &Sample| !s.gap && s.at.saturating_sub(a.at) <= 2 * STEP)
                            .and_then(|a| format::change_pct(s.price, a.price));
                        previous = Some(*s);
                        if let Some(v) = change {
                            max = max.max(v.abs());
                            if v != 0. {
                                let count = arrivals.entry(s.at / STEP).or_insert((0usize, 0_f64));
                                count.0 += 1;
                                count.1 += v.abs();
                            }
                        }
                        ((s.at.saturating_sub(from) / STEP) as u16, change.unwrap_or_default())
                    })
                    .collect()
            })
            .collect();
        let busiest = arrivals
            .into_iter()
            .max_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|(bucket, (n, _))| ((bucket + 1) * STEP - 1, n));
        let norm = max.max(f64::MIN_POSITIVE);
        let pulses = rows
            .into_iter()
            .map(|row| row.into_iter().map(|(x, v)| (x, (v / norm) as f32)).collect())
            .collect();
        let heat = Arc::new(candlewick_prism::breadth::Strip { columns, rows: pulses });
        Self { from, now, heat, busiest }
    }

    pub fn column(&self, at: u64) -> u16 {
        ((at.min(self.now).saturating_sub(self.from)) / STEP) as u16
    }

    pub fn at(&self, x: f32) -> u64 {
        let index = (x.clamp(0., 1.) * f32::from(self.heat.columns)) as u64;
        (self.from + (index + 1) * STEP - 1).min(self.now)
    }

    /// End on the latest completed bucket that actually contains data.
    /// Among usable start buckets choose the earliest with maximal coverage.
    /// Searching only on demand keeps active quotes off this code path.
    pub fn shared_interval(&self, watch: &Watch) -> Option<(u64, u64)> {
        let mut candidates = Vec::new();
        let mut end = 0;
        for row in &watch.rows {
            let count = row.samples.partition_point(|s| s.at <= self.now);
            if count < 2 {
                continue;
            }
            let last = row.samples[count - 1].at;
            end = end.max(last / STEP * STEP + STEP - 1);
            candidates.push(&row.samples[..count]);
        }
        let ends: Vec<_> = candidates
            .into_iter()
            .filter_map(|row| {
                let at = sample_at(row, end)?.at;
                Some((row, at))
            })
            .collect();
        let mut best = 0;
        let mut start = None;
        let mut at = self.from / STEP * STEP + STEP - 1;
        while at < end {
            let n = ends
                .iter()
                .filter(|(row, last)| sample_at(row, at).is_some_and(|v| v.at < *last))
                .count();
            if n > best {
                start = Some(at);
                best = n;
                if n == ends.len() {
                    break;
                }
            }
            at += STEP;
        }
        Some((start?, end))
    }

    pub fn active(&self) -> bool {
        self.heat.rows.iter().any(|r| r.len() > 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_time_cut_preserves_gaps_and_measures_from_the_whole_selected_range() {
        let samples = [
            (5_000, 3., false),
            (12_000, 6., false),
            (19_000, 4., true),
            (30_001, 5., false),
            (40_001, 3., false),
        ]
        .map(|(at, price, gap)| Sample { at, price, gap });
        let cut = Measure::interval(&samples, 7_000, 42_000, Origin::High).unwrap();
        let knots = cut.trace(&samples, 5_000, 42_000);
        assert_eq!(knots.len(), 5);
        assert_eq!(knots[0], Knot { time: 0., height: 0., gap: false });
        assert_eq!(knots[1].height, 1.);
        assert!(knots[2].gap && knots[3].gap && !knots[4].gap);
        assert_eq!(knots[3].time, 25_001. / 37_000.);
        let head = cut.at(&samples, 11_999).unwrap();
        assert_eq!(head.base, 6.);
        assert_eq!(head.price, 3.);
        assert_eq!(head.change, -50.);
        assert_eq!(head.observed, Some((5_000, 5_000)));
        assert!(cut.at(&samples, 4_999).is_none());
        assert_eq!(cut.at(&samples, 12_000).unwrap().price, 6.);
        assert!(cut.at(&samples, 12_001).is_none());
        assert!(cut.at(&samples, 29_001).is_none());
        assert_eq!(cut.at(&samples, 30_001).unwrap().observed, Some((5_000, 30_001)));
    }
    #[test]
    fn an_extreme_as_reference_needs_its_own_range_but_not_a_previous_close() {
        for origin in [Origin::High, Origin::Low] {
            assert!(Measure::from_prices(100., 102., None, origin).is_none());
        }
        let prices = PriceRange::new(100., 105., 110.);
        let low = Measure::from_prices(0., 105., prices, Origin::Low).unwrap();
        assert_eq!((low.change, low.range), (5., Some((0., 10.))));
        assert!(Measure::from_prices(0., 105., prices, Origin::Reference).is_none());
        let high = Measure::from_prices(82., 105., prices, Origin::High).unwrap();
        assert_eq!(high.base, 110.);
        assert_eq!(high.range.unwrap().1, 0.);
    }
    #[test]
    fn endpoints_require_two_distinct_readings_and_never_look_ahead() {
        let samples = [(100, 99.), (5_500, 100.), (10_000, 130.), (18_000, 108.)]
            .map(|(at, price)| Sample { at, price, gap: false });
        let m = Measure::interval(&samples, 6_000, 20_000, Origin::Reference).unwrap();
        assert_eq!((m.base, m.price, m.change), (100., 108., 8.));
        assert_eq!(m.observed, Some((5_500, 18_000)));
        assert_eq!(m.range, Some((0., 30.)));
        assert!(Measure::interval(&samples, 6_000, 8_000, Origin::Low).is_none());
        assert!(Measure::interval(&samples, 15_000, 30_000, Origin::High).is_none());
        let high = Measure::interval(&samples, 6_000, 20_000, Origin::High).unwrap();
        assert_eq!((high.base, high.price, high.range.unwrap().1), (130., 108., 0.));
        assert_eq!(high.change, (108. - 130.) / 130. * 100.);
        assert_eq!(m.observed, high.observed);
        let mut broken = samples;
        broken[2].gap = true;
        assert!(Measure::interval(&broken, 6_000, 20_000, Origin::Low).is_none());
    }
}
