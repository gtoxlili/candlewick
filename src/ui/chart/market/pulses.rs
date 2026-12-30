//! The two clocks of a spot chart. Only messages delivered to this
//! chart during the current connection are eligible. Backfilled REST
//! trades and the slower watchlist feed never enter this strip.
use std::collections::VecDeque;

use crate::market::{Stats, Trade};

const MAX_AGE: u64 = 30_000;
pub const CAPACITY: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Ticker,
    Print(Trade),
}

#[derive(Clone, Copy, Debug)]
pub struct Pulse {
    pub at: u64,
    pub price: f64,
    pub kind: Kind,
}

impl Pulse {
    fn new(time: f64, price: f64, kind: Kind) -> Option<Self> {
        (time > 0.
            && time < (1u64 << 53) as f64
            && time.fract() == 0.
            && crate::alerts::valid_price(price))
        .then_some(Self { at: time as u64, price, kind })
    }
    pub fn trade(self) -> Option<Trade> {
        match self.kind {
            Kind::Print(t) => Some(t),
            Kind::Ticker => None,
        }
    }
}

#[derive(Default)]
pub struct Pulses {
    items: VecDeque<Pulse>,
    cut: Option<u64>,
}

impl Pulses {
    pub fn items(&self) -> impl DoubleEndedIterator<Item = Pulse> + ExactSizeIterator + '_ {
        self.items.iter().copied()
    }

    pub fn limited(&self) -> bool {
        self.cut.zip(self.items.back()).is_some_and(|(cut, end)| end.at <= cut + MAX_AGE)
    }

    pub fn ticker(&mut self, s: Stats) {
        if let Some(t) = s.source_time.and_then(|time| Pulse::new(time, s.last, Kind::Ticker)) {
            self.push(t);
        }
    }

    pub fn prints(&mut self, rows: &[Trade]) {
        for &trade in rows {
            if !trade.extended
                && trade.qty > 0.
                && trade.qty.is_finite()
                && let Some(t) = Pulse::new(trade.time, trade.price, Kind::Print(trade))
            {
                self.push(t);
            }
        }
    }

    // Compare a print only with a *strictly* earlier ticker. Equal-time
    // prints retain wire order and precede the ticker at that millisecond.
    fn push(&mut self, item: Pulse) {
        let at = item.at;
        let end = self.items.back().map_or(at, |r| r.at.max(at));
        if at + MAX_AGE < end {
            return;
        }
        while self.items.front().is_some_and(|r| r.at + MAX_AGE < end) {
            self.items.pop_front();
        }
        let mut slot = self.items.len();
        if self.items.back().is_some_and(|r| r.at >= at) {
            slot = self.items.partition_point(|r| r.at <= at);
            if slot > 0 && self.items[slot - 1].at == at && self.items[slot - 1].trade().is_none() {
                slot -= 1;
                if item.trade().is_none() {
                    self.items[slot] = item;
                    return;
                }
            }
            if let Some(t) = item.trade()
                && self
                    .items
                    .range(..slot)
                    .rev()
                    .take_while(|v| v.at == at)
                    .any(|v| v.trade().is_some_and(|o| o.id == t.id))
            {
                return;
            }
        }
        if self.items.len() == CAPACITY {
            if slot == 0 {
                self.cut = Some(at);
                return;
            }
            self.cut = self.items.pop_front().map(|p| p.at);
            slot -= 1;
        }
        if slot == self.items.len() {
            self.items.push_back(item);
        } else {
            self.items.insert(slot, item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fill(time: u64, id: u64) -> Trade {
        Trade {
            price: 2.,
            time: time as f64,
            qty: 1.,
            direction: crate::market::TradeDirection::Sell,
            extended: false,
            id,
        }
    }

    #[test]
    fn ticker_at_a_tie_is_never_used_for_that_print() {
        let mut tape = Pulses::default();
        tape.push(Pulse::new(105., 3., Kind::Ticker).unwrap());
        tape.prints(&[fill(105, 7), fill(116, 8), fill(105, 1), fill(105, 7), fill(91, 23)]);
        tape.push(Pulse::new(105., 4., Kind::Ticker).unwrap());
        assert_eq!(
            tape.items().map(|v| v.trade().map(|t| t.id)).collect::<Vec<_>>(),
            [Some(23), Some(7), Some(1), None, Some(8)]
        );
        assert_eq!(tape.items().nth(3).unwrap().price, 4.);
        tape.prints(&[fill(30_106, 2), fill(80, 5), fill(0, 0)]);
        assert_eq!(tape.items().map(|v| v.at).collect::<Vec<_>>(), [116, 30_106]);
        assert!(!tape.limited());
    }

    #[test]
    fn memory_is_bounded_and_overflow_is_disclosed_only_in_its_time_window() {
        let mut tape = Pulses::default();
        for t in 1..(CAPACITY as u64 + 120) {
            tape.prints(&[fill(t, t)]);
        }
        assert_eq!(tape.items().len(), CAPACITY);
        assert!(tape.limited());
        tape.prints(&[fill(57_000, 17)]);
        assert_eq!(tape.items().len(), 1);
        assert!(!tape.limited());
    }
}
