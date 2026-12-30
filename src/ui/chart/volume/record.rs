//! Completed candles only. Accumulation starts at a particular timestamp,
//! never an index that could shift when older history arrives.

use crate::market::Candle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Basis {
    #[default]
    Amount,
    Quantity,
}

impl Basis {
    pub(super) fn value(self, row: Candle) -> Option<f64> {
        match self {
            Self::Amount => row.turnover.amount(),
            Self::Quantity => row.quantity(),
        }
    }

    pub(super) fn bought(self, row: Candle) -> Option<f64> {
        let taker = row.taker()?;
        match self {
            Self::Amount => Some(taker.amount),
            Self::Quantity => Some(taker.volume),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Total {
    pub amount: f64,
    pub quantity: Option<f64>,
    pub buy_amount: Option<f64>,
    pub buy_quantity: Option<f64>,
}

impl Total {
    pub fn new(bar: Candle) -> Option<Self> {
        let buy = bar.taker();
        Some(Self {
            amount: bar.turnover.amount()?,
            quantity: bar.quantity(),
            buy_amount: buy.map(|p| p.amount),
            buy_quantity: buy.map(|p| p.volume),
        })
    }

    fn extend(self, next: Self) -> Option<Self> {
        let add = |a: Option<f64>, b: Option<f64>| {
            let v = a? + b?;
            v.is_finite().then_some(v)
        };
        let amount = self.amount + next.amount;
        amount.is_finite().then_some(Self {
            amount,
            quantity: add(self.quantity, next.quantity),
            buy_amount: add(self.buy_amount, next.buy_amount),
            buy_quantity: add(self.buy_quantity, next.buy_quantity),
        })
    }
    pub fn mean(self) -> Option<f64> {
        let price = self.amount / self.quantity?;
        (price.is_finite() && price > 0.).then_some(price)
    }
    pub fn buy_share(self, basis: Basis) -> Option<f64> {
        let ratio = match basis {
            Basis::Amount => self.buy_amount? / self.amount,
            Basis::Quantity => self.buy_quantity? / self.quantity?,
        };
        ratio.is_finite().then(|| ratio.clamp(0., 1.))
    }
}

#[derive(Debug)]
pub(super) struct Anchor {
    pub start: f64,
    pub first: usize,
    pub sums: Vec<Total>,
    pub interrupted: bool,
}

impl Anchor {
    pub fn read(bars: &[Candle], start: f64, step: Option<u32>) -> Option<Self> {
        let first = bars.binary_search_by(|c| c.time.total_cmp(&start)).ok()?;
        let mut sums = Vec::with_capacity(bars.len() - first);
        let initial = bars[first];
        sums.push(Total::new(initial)?);
        let mut last = start;
        for &bar in &bars[first + 1..] {
            // A market with sessions need not print a bar on weekends.
            // A missing UTC bucket in a 24/7 feed is a real break.
            if step.is_some_and(|n| bar.time - last != f64::from(n))
                || bar.origin != initial.origin
                || bar.time <= last
            {
                break;
            }
            let Some(next) = Total::new(bar).and_then(|v| sums.last()?.extend(v)) else { break };
            sums.push(next);
            last = bar.time;
        }
        Some(Self { start, first, interrupted: first + sums.len() < bars.len(), sums })
    }

    pub fn through(&self, index: usize) -> Option<Total> {
        self.sums.get(index.checked_sub(self.first)?).copied()
    }
    pub fn end(&self) -> usize {
        self.first + self.sums.len() - 1
    }
}

/// Metadata for the chart. The actual bars stay in its series. There is
/// no new stream or copy of the history for an unpinned chart.
#[derive(Default)]
pub(in crate::ui::chart) struct Lane {
    basis: Basis,
    folded: bool,
    pub(super) quantity: bool,
    pub(super) anchor: Option<Anchor>,
    pub(super) step: Option<u32>,
    pub(super) pending: usize,
    enabled: bool,
    key: Option<(u64, u32)>,
}

impl Lane {
    pub(in crate::ui::chart) fn update(
        &mut self,
        bars: &[Candle],
        generation: u64,
        interval: u32,
        spec: Option<&crate::market::ChartSpec>,
    ) {
        use crate::market::{Presentation, ProviderId};
        let key = (generation, interval);
        if self.key != Some(key) {
            self.anchor = None;
            self.key = Some(key);
        }
        let last = bars.iter().rposition(|c| c.turnover.amount().is_some());
        self.enabled =
            spec.is_some_and(|s| s.presentation != Presentation::NetAssetValue) && last.is_some();
        self.quantity = self.enabled
            && spec.is_some_and(|s| s.volume_unit.is_some())
            && bars.iter().rev().any(|c| c.quantity().is_some());
        self.step = spec
            .filter(|s| s.source.is_exchange() || s.source == ProviderId::DexScreener)
            .map(|_| interval);
        // Only a live, aligned series can have an unconfirmed price-only
        // tail awaiting the provider's totals. A hole *inside* history is
        // never a pending confirmation.
        self.pending = spec
            .filter(|s| s.intervals.iter().any(|i| i.secs == interval && i.aligned))
            .and(last)
            .map_or(bars.len(), |i| i + 1);
        self.anchor = self
            .anchor
            .as_ref()
            .filter(|_| self.enabled)
            .and_then(|a| Anchor::read(bars, a.start, self.step));
    }

    pub(in crate::ui::chart) fn shown(&self) -> bool {
        self.enabled && !self.folded
    }
    pub(in crate::ui::chart) fn available(&self) -> bool {
        self.enabled
    }
    pub(in crate::ui::chart) fn pinned(&self) -> bool {
        self.anchor.is_some()
    }
    pub(in crate::ui::chart) fn clear(&mut self) -> bool {
        self.anchor.take().is_some()
    }
    pub(super) fn metric(&self) -> Basis {
        if self.basis == Basis::Quantity && !self.quantity { Basis::Amount } else { self.basis }
    }

    pub(super) fn cycle(&mut self) {
        if self.folded {
            self.basis = Basis::Amount;
            self.folded = false;
        } else if self.quantity && self.basis == Basis::Amount {
            self.basis = Basis::Quantity;
        } else {
            // Retain the unit as the bars fold into the axis.
            self.folded = true;
            self.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{HistorySource, Turnover};
    fn bar(t: u32, n: f64, price: f64, buy: f64) -> Candle {
        Candle {
            time: f64::from(t) * 60.,
            open: price,
            close: price,
            high: price,
            low: price,
            turnover: Turnover::spot(Some(n), Some(price * n), Some((buy, buy * price))),
            origin: HistorySource::Provider,
        }
    }

    #[test]
    fn anchoring_uses_sums_in_both_units_and_preserves_real_zeroes() {
        let bars = [bar(2, 4., 10., 1.), bar(3, 1., 15., 1.), bar(4, 0., 12., 0.)];
        let p = Anchor::read(&bars, 120., Some(60)).unwrap();
        let total = p.through(2).unwrap();
        assert_eq!(p.through(0).unwrap().mean(), Some(10.));
        assert_eq!(total.mean(), Some(11.));
        assert_eq!(total.buy_share(Basis::Quantity), Some(0.4));
        assert_eq!(total.buy_share(Basis::Amount), Some(25. / 55.));
        assert_eq!(Anchor::read(&bars, 240., None).unwrap().through(2).unwrap().mean(), None);
        let mut revised = vec![bar(1, 1., 80., 0.)];
        revised.extend(bars);
        assert_eq!(Anchor::read(&revised, p.start, None).unwrap().through(3), Some(total));
    }

    #[test]
    fn a_missing_interval_or_an_incompatible_source_stops_the_line() {
        let mut bars = [bar(1, 1., 1., 1.), bar(2, 2., 3., 1.), bar(4, 4., 6., 4.)];
        let p = Anchor::read(&bars, 60., Some(60)).unwrap();
        assert!(p.interrupted);
        assert_eq!(p.end(), 1);
        assert_eq!(p.through(2), None);
        assert_eq!(Anchor::read(&bars, 60., None).unwrap().end(), 2);
        bars[1].turnover = Turnover::Amount(5.);
        let amount = Anchor::read(&bars, 60., None).unwrap().through(2).unwrap();
        assert_eq!(amount.amount, 30.);
        assert!(amount.mean().is_none() && amount.buy_amount.is_none());
        bars[1].origin = HistorySource::ShanghaiGold;
        assert_eq!(Anchor::read(&bars, 60., None).unwrap().end(), 0);
        bars[1].origin = HistorySource::Provider;
        bars[1].turnover = Turnover::Unknown;
        assert_eq!(Anchor::read(&bars, 60., None).unwrap().end(), 0);
        assert!(Anchor::read(&bars, 120., None).is_none());
    }
}
