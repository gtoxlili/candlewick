//! The unbucketed edge of the local tape. Times answer "what had reached
//! this machine by then?", not what traded on the venue. Even two
//! corrections in the same millisecond retain their arrival order.
//!
//! No window wakes up on behalf of this queue. An inspection takes a
//! frozen copy and a new one is made only on an explicit refresh.

use super::{Sample, Tape};
use std::collections::VecDeque;

pub(crate) const MINUTE: u64 = 60_000;
const LIMIT: usize = 512;
const MAX_AGE: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Stamp {
    pub ms: u64,
    order: u64,
}

impl Stamp {
    pub fn through(ms: u64) -> Self {
        Self { ms, order: u64::MAX }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Receipt {
    pub at: Stamp,
    pub price: f64,
    pub gap: bool,
}

impl Receipt {
    pub fn sample(self) -> Sample {
        Sample { at: self.at.ms, price: self.price, gap: self.gap }
    }
}

#[derive(Default)]
pub(super) struct Ring {
    quotes: VecDeque<Receipt>,
    omitted: Option<u64>,
}

impl Ring {
    pub(super) fn push(&mut self, ms: u64, order: u64, price: f64, gap: bool) {
        let start = ms.saturating_sub(MINUTE);
        while self.quotes.front().is_some_and(|q| q.at.ms < start) {
            self.quotes.pop_front();
        }
        if self.quotes.len() == LIMIT {
            self.omitted = self.quotes.pop_front().map(|q| q.at.ms);
        }
        self.quotes.push_back(Receipt { at: Stamp { ms, order }, price, gap });
    }

    fn read(&self, now: u64) -> Receipts {
        let first = now.saturating_sub(MINUTE);
        let lo = self.quotes.partition_point(|q| q.at.ms < first);
        let hi = self.quotes.partition_point(|q| q.at.ms <= now);
        Receipts {
            items: self.quotes.range(lo..hi).copied().collect(),
            limited: self.omitted.is_some_and(|at| at >= first),
        }
    }
}

#[derive(Default)]
pub(crate) struct Receipts {
    pub items: Vec<Receipt>,
    pub limited: bool,
}

impl Receipts {
    /// At most two short tape slots back. The last quote before a known
    /// interruption cannot be carried into the break.
    pub fn as_of(&self, stamp: Stamp) -> Option<usize> {
        let i = self.items.partition_point(|q| q.at <= stamp).checked_sub(1)?;
        let last = self.items[i];
        if stamp.ms - last.at.ms > MAX_AGE
            || (last.at != stamp && self.items.get(i + 1).is_some_and(|q| q.gap))
        {
            return None;
        }
        Some(i)
    }
}

impl Tape {
    pub fn has_minute(&self, id: &str, now: u64) -> bool {
        self.tracks.get(id).is_some_and(|t| {
            let q = &t.recent.quotes;
            q.len() >= 2
                && q[q.len() - 2].at.ms >= now.saturating_sub(MINUTE)
                && q.back().is_some_and(|last| last.at.ms <= now)
        })
    }

    pub fn receipts(&self, id: &str, now: u64) -> Receipts {
        self.tracks.get(id).map(|track| track.recent.read(now)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Quote, QuoteTime, Settings};
    fn q(ms: u64, last: f64) -> Quote {
        Quote {
            last,
            open: 1.,
            range: None,
            session: None,
            time: QuoteTime { received: ms as f64, ..Default::default() },
        }
    }

    #[test]
    fn concurrent_corrections_and_short_interruptions_do_not_leak_forward() {
        let settings = Settings::default();
        let mut t = Tape::new(&settings);
        let key = |i: usize| settings.watchlist[i].id();
        t.record(&key(0), q(12000, 1.));
        t.record(&key(1), q(12000, 5.));
        t.record(&key(0), q(12000, 2.));
        t.record(&key(1), q(12000, 6.));
        let a = t.receipts(&key(0), 12001);
        let b = t.receipts(&key(1), 12001);
        assert_eq!(a.items.len(), 2);
        assert_eq!(b.as_of(a.items[0].at), None);
        assert_eq!(b.as_of(a.items[1].at), Some(0));
        assert_eq!(a.as_of(b.items[1].at), Some(1));
        t.interrupt_one(&key(0));
        t.record(&key(1), q(12005, 6.));
        t.record(&key(0), q(12012, 1.));
        t.record(&key(1), q(23000, 7.));
        let a2 = t.receipts(&key(0), 24000);
        let b2 = t.receipts(&key(1), 24000);
        assert_eq!(a2.as_of(b2.items[2].at), None);
        assert_eq!(a2.as_of(a2.items[2].at), Some(2));
        assert_eq!(a2.as_of(b2.items[3].at), None);
        assert!(a2.items[2].gap);
        assert_eq!(a.items.len(), 2);
        assert_eq!(t.samples(&key(0), 0).len(), 1);
    }
    #[test]
    fn retention_and_rollback_are_bounded_together_with_the_hour() {
        let mut settings = Settings::default();
        let key = settings.watchlist[0].id();
        let mut t = Tape::new(&settings);
        for i in 0..780 {
            t.record(&key, q(80000 + i, i as f64 + 1.));
        }
        let r = t.receipts(&key, 81000);
        assert!(r.limited);
        assert_eq!(r.items.len(), LIMIT);
        assert_eq!(r.items.last().unwrap().price, 780.);
        let r = t.receipts(&key, 140779);
        assert!(!r.limited);
        assert_eq!(r.items.len(), 1);
        assert!(t.receipts(&key, 140780).items.is_empty());
        t.record(&key, q(60, 100.));
        assert_eq!(t.receipts(&key, 100).items.len(), 1);
        let old = settings.watchlist.remove(0);
        t.follow(&settings);
        settings.watchlist.push(old);
        t.follow(&settings);
        assert!(t.receipts(&key, 100).items.is_empty());
    }
}
