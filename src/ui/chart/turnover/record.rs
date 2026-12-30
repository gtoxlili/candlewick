//! An immutable view of the completed bars. Missing amounts, skipped
//! expected buckets and real empty intervals have three different meanings.

use std::sync::Arc;

use crate::market::Candle;
use candlewick_prism::turnover::Axis;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Span {
    pub first: usize,
    pub last: usize,
}
impl Span {
    pub fn new(a: usize, b: usize) -> Self {
        Self { first: a.min(b), last: a.max(b) }
    }
    pub fn count(self) -> usize {
        self.last - self.first + 1
    }
    pub fn has(self, i: usize) -> bool {
        self.first <= i && i <= self.last
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Reading {
    pub open: f64,
    pub close: f64,
    pub high: f64,
    pub low: f64,
    pub gaps: usize,
    pub absent: usize,
    pub amount: Option<f64>,
    pub volume: Option<f64>,
    pub buy: Option<f64>,
}
impl Reading {
    pub fn vwap(self) -> Option<f64> {
        let v = self.amount? / self.volume?;
        (v.is_finite() && v > 0.).then_some(v)
    }
    pub fn buy_share(self) -> Option<f64> {
        let q = self.buy? / self.amount?;
        q.is_finite().then(|| q.clamp(0., 1.))
    }
}

pub(super) struct Record {
    pub rows: Vec<Candle>,
    /// Only continuously traded instruments have expected clock slots.
    pub step: Option<u32>,
    pub whole: Reading,
    pub top: Option<usize>,
    pub axis: Option<Arc<Axis>>,
}

fn gap(a: &Candle, b: &Candle, step: Option<u32>) -> bool {
    step.is_some_and(|width| b.time - a.time != f64::from(width))
}

fn scan(bars: &[Candle], step: Option<u32>) -> Reading {
    let gaps = bars.windows(2).filter(|w| gap(&w[0], &w[1], step)).count();
    let mut high = 0_f64;
    let mut low = f64::MAX;
    let mut absent = 0;
    let mut amount = 0.;
    let mut volume = Some(0.);
    let mut buy = Some(0.);
    for c in bars {
        high = high.max(c.high);
        low = low.min(c.low);
        if let Some(value) = c.turnover.amount() {
            amount += value;
        } else {
            absent += 1;
        }
        volume = volume.zip(c.quantity()).map(|(v, qty)| v + qty);
        buy = buy.zip(c.taker()).map(|(v, taker)| v + taker.amount);
    }
    let complete = absent == 0 && gaps == 0 && amount.is_finite();
    Reading {
        open: bars[0].open,
        close: bars[bars.len() - 1].close,
        high,
        low,
        gaps,
        absent,
        amount: complete.then_some(amount),
        volume: volume.filter(|v| complete && v.is_finite()),
        buy: buy.filter(|v| complete && v.is_finite()),
    }
}

impl Record {
    pub fn new(rows: Vec<Candle>, step: Option<u32>) -> Option<Self> {
        if rows.is_empty()
            || rows.windows(2).any(|w| w[0].time >= w[1].time)
            || rows.iter().any(|c| {
                !c.time.is_finite()
                    || [c.open, c.close, c.low, c.high]
                        .into_iter()
                        .any(|p| !p.is_finite() || p <= 0.)
                    || c.high < c.open.max(c.close)
                    || c.low > c.open.min(c.close)
            })
        {
            return None;
        }
        let whole = scan(&rows, step);
        let top = rows
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.turnover.amount().filter(|v| *v > 0.).map(|v| (i, v)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|v| v.0);
        let axis = whole
            .amount
            .and_then(|_| Axis::new(rows.iter().filter_map(|c| c.turnover.amount())))
            .map(Arc::new);
        Some(Self { rows, step, whole, top, axis })
    }
    /// For a gold interval containing any exchange archive rows use
    /// the exchange table for the entire interval, or show the gaps.
    pub fn settled(&self, reports: &[Candle]) -> Option<Self> {
        let mut rows = self.rows.clone();
        let mut changed = false;
        for row in &mut rows {
            if row.turnover.amount().is_none()
                && let Some(b) = crate::market::archive::matching(*row, reports)
            {
                *row = b;
                changed = true;
            }
        }
        if changed { Self::new(rows, self.step) } else { None }
    }

    /// Update only bars whose full amounts were missing, at exactly the
    /// requested bar starts. The final response row might still be open.
    pub fn completed(&self, response: &[Candle]) -> Option<Self> {
        let (_, closed) = response.split_last()?;
        if response.windows(2).any(|w| w[0].time >= w[1].time) {
            return None;
        }
        let mut rows = self.rows.clone();
        let mut filled = false;
        for c in &mut rows {
            if c.turnover.amount().is_none()
                && let Ok(i) = closed.binary_search_by(|r| r.time.total_cmp(&c.time))
                && closed[i].turnover.amount().is_some()
            {
                *c = closed[i];
                filled = true;
            }
        }
        if !filled {
            return None;
        }
        Self::new(rows, self.step)
    }
    pub fn all(&self) -> Span {
        Span::new(0, self.rows.len() - 1)
    }
    pub fn reading(&self, s: Span) -> Reading {
        if s == self.all() { self.whole } else { scan(&self.rows[s.first..=s.last], self.step) }
    }
    pub fn gap_at(&self, i: usize) -> bool {
        i > 0 && gap(&self.rows[i - 1], &self.rows[i], self.step)
    }

    /// Fewest consecutive bars to reach a given share. If several windows
    /// are equally short use the greatest sum, then the earliest occurrence.
    pub fn shortest(&self, part: u8) -> Option<Span> {
        let total = self.whole.amount?;
        if !(1..=100).contains(&part) || total <= 0. {
            return None;
        }
        let target = total * (f64::from(part) / 100.);
        let tolerance = total * (f64::EPSILON * 4.);
        let mut best: Option<(Span, f64)> = None;
        let mut start = 0;
        let mut running = 0.;
        for (end, c) in self.rows.iter().enumerate() {
            running += c.turnover.amount()?;
            while start <= end && running + tolerance >= target {
                let s = Span::new(start, end);
                if best.is_none_or(|(prior, max)| {
                    s.count() < prior.count()
                        || (s.count() == prior.count() && running > max + tolerance)
                }) {
                    best = Some((s, running));
                }
                running -= self.rows[start].turnover.amount()?;
                start += 1;
            }
        }
        best.map(|v| v.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::Turnover;

    fn bar(i: usize, v: Option<f64>) -> Candle {
        Candle {
            time: i as f64 * 60.,
            open: 10.,
            close: 11.,
            low: 9.,
            high: 12.,
            turnover: Turnover::reported(v),
            origin: Default::default(),
        }
    }
    fn sample(amounts: &[u32]) -> Record {
        Record::new(
            amounts.iter().enumerate().map(|(i, &v)| bar(i, Some(f64::from(v)))).collect(),
            Some(60),
        )
        .unwrap()
    }
    #[test]
    fn the_shortest_concentration_matches_exhaustive_enumeration() {
        // Check all small patterns, including tied peaks, plateaux and zero bars.
        for mut code in 0..4u32.pow(6) {
            let weights: [u32; 6] = std::array::from_fn(|_| {
                let v = code % 4;
                code /= 4;
                v
            });
            let s = sample(&weights);
            for part in [25, 50, 75, 100] {
                let total: u32 = weights.iter().sum();
                let mut expected = None;
                for width in 1..=6 {
                    let mut largest = 0;
                    for (i, group) in weights.windows(width).enumerate() {
                        let sum: u32 = group.iter().sum();
                        if sum > largest && sum * 100 >= total * part as u32 {
                            largest = sum;
                            expected = Some(Span::new(i, i + width - 1));
                        }
                    }
                    if expected.is_some() {
                        break;
                    }
                }
                assert_eq!(s.shortest(part), expected, "{part}%, {weights:?}");
            }
        }
    }
    #[test]
    fn known_zero_missing_amount_and_missing_time_do_not_collapse() {
        let r =
            Record::new(vec![bar(2, Some(0.)), bar(3, None), bar(5, Some(80.))], Some(60)).unwrap();
        assert_eq!(r.whole.amount, None);
        assert_eq!((r.whole.gaps, r.whole.absent), (1, 1));
        assert!(r.axis.is_none());
        assert!(r.shortest(50).is_none());
        assert_eq!(r.reading(Span::new(0, 0)).amount, Some(0.));
        assert_eq!(r.reading(Span::new(1, 1)).amount, None);
        let settled = r
            .completed(&[bar(2, Some(0.)), bar(3, Some(34.)), bar(4, Some(79.)), bar(5, Some(99.))])
            .unwrap();
        assert_eq!(settled.rows.len(), 3);
        assert_eq!(settled.whole.gaps, 1);
        assert_eq!(settled.whole.absent, 0);
        assert_eq!(settled.rows[2].turnover.amount(), Some(80.));
        assert!(r.completed(&[bar(2, Some(1.)), bar(3, Some(300.))]).is_none());
        let shares = Record::new(settled.rows, None).unwrap();
        assert_eq!(shares.whole.amount, Some(114.));
        assert_eq!(shares.whole.vwap(), None);
        assert_eq!(shares.whole.buy_share(), None);
    }
    #[test]
    fn volume_weighted_means_and_buy_shares_come_from_sums_in_each_unit() {
        let bars = vec![
            Candle {
                turnover: Turnover::spot(Some(4.), Some(40.), Some((2., 20.))),
                ..bar(1, None)
            },
            Candle {
                turnover: Turnover::spot(Some(1.), Some(12.), Some((1., 12.))),
                ..bar(2, None)
            },
            Candle { turnover: Turnover::spot(Some(0.), Some(0.), Some((0., 0.))), ..bar(3, None) },
        ];
        let s = Record::new(bars, Some(60)).unwrap();
        assert_eq!(s.whole.amount, Some(52.));
        assert_eq!(s.whole.vwap(), Some(52. / 5.));
        assert_eq!(s.whole.buy_share(), Some(32. / 52.));
        let quiet = s.reading(Span::new(2, 2));
        assert_eq!(quiet.vwap(), None);
        assert_eq!(quiet.buy_share(), None);
        let misaligned =
            Candle { turnover: Turnover::spot(Some(2.), Some(790.), None), ..bar(4, None) };
        assert_eq!(scan(&[misaligned], None).vwap(), None);
    }
}
