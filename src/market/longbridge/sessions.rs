//! One owner for the four Longbridge session clocks. A push is a patch,
//! not a new reference price. Snapshots fill references without letting
//! an older last trade replace a newer one.

use super::{
    decimal,
    proto::{self, trade_session},
};
use crate::{
    market::{Stats, clock::Market},
    model::{Quote, Session},
    portfolio,
};

/// Entries are indexed by the wire trade_session. None is regular trading.
const SLOTS: [Option<Session>; 4] =
    [None, Some(Session::Pre), Some(Session::Post), Some(Session::Overnight)];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Point {
    time: i64,
    last: f64,
    reference: f64,
    high: f64,
    low: f64,
    volume: f64,
    turnover: f64,
}

impl Point {
    fn valid(self) -> bool {
        crate::alerts::valid_price(self.last) && (0..4_102_444_800).contains(&self.time)
    }

    fn time_ms(self) -> Option<f64> {
        (self.time > 0).then_some(self.time as f64 * 1000.)
    }

    fn stats(self) -> Stats {
        let change_pct = portfolio::pct(self.last, self.reference);
        Stats {
            last: self.last,
            high: positive(self.high),
            low: positive(self.low),
            volume: positive(self.volume),
            turnover: positive(self.turnover),
            source_time: self.time_ms(),
            change: change_pct.map(|_| self.last - self.reference),
            change_pct,
            intraday: false,
            onchain: None,
        }
    }

    fn day(self, market: Market, slot: usize) -> i64 {
        // Both sides of midnight belong to one overnight session. Move
        // the boundary to local noon, far from either end of that session.
        let offset = if slot == trade_session::OVERNIGHT as usize { 43_200 } else { 0 };
        (self.time + market.utc_offset(self.time) + offset).div_euclid(86_400)
    }

    fn patch(&mut self, newer: Self) {
        self.time = newer.time;
        for (field, value) in [
            (&mut self.last, newer.last),
            (&mut self.reference, newer.reference),
            (&mut self.high, newer.high),
            (&mut self.low, newer.low),
            (&mut self.volume, newer.volume),
            (&mut self.turnover, newer.turnover),
        ] {
            if let Some(value) = positive(value) {
                *field = value;
            }
        }
    }
}

fn positive(v: f64) -> Option<f64> {
    (v.is_finite() && v > 0.).then_some(v)
}

#[derive(Debug, Clone)]
pub struct Sessions {
    market: Market,
    slots: [Point; 4],
    active: usize,
    pub received: f64,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Update {
    /// Publish a chart update even if only a range or a reference changed.
    pub publish: bool,
    /// Only an actual current observation can trigger an alert.
    pub observed: bool,
    pub reference_changed: bool,
    pub refresh: bool,
}

impl Sessions {
    pub(super) fn new(market: Market) -> Self {
        Self { market, slots: Default::default(), active: 0, received: 0. }
    }

    pub fn session(&self) -> Option<Session> {
        SLOTS[self.active]
    }

    pub fn latest(&self) -> Option<Stats> {
        self.get(self.session())
    }

    pub fn get(&self, session: Option<Session>) -> Option<Stats> {
        let slot = SLOTS.iter().position(|item| *item == session)?;
        let p = self.slots[slot];
        p.valid().then(|| p.stats())
    }

    pub fn exchange_time(&self, session: Option<Session>) -> Option<crate::calendar::Civil> {
        Some(self.market.local((self.get(session)?.source_time? / 1000.) as i64))
    }

    pub fn extended(&self) -> bool {
        self.slots[1..].iter().any(|p| p.valid())
    }

    /// Preserve the local API's regular-session range, volume and turnover.
    /// Chart users can inspect each session independently.
    pub fn api_stats(&self) -> Option<Stats> {
        let regular = self.get(None);
        Some(Stats {
            high: regular.and_then(|s| s.high),
            low: regular.and_then(|s| s.low),
            volume: regular.and_then(|s| s.volume),
            turnover: regular.and_then(|s| s.turnover),
            ..self.latest()?
        })
    }

    pub(super) fn quote(&self) -> (Quote, Option<f64>) {
        let p = self.slots[self.active];
        (
            Quote {
                last: p.last,
                open: p.reference,
                range: crate::model::PriceRange::new(p.low, p.last, p.high),
                session: self.session(),
                ..Default::default()
            },
            p.time_ms(),
        )
    }

    pub(super) fn snapshot(&mut self, q: &proto::SecurityQuote) -> Update {
        let mut entries = [Point::default(); 4];
        entries[0] = Point {
            time: q.timestamp,
            last: decimal(&q.last_done),
            reference: decimal(&q.prev_close),
            high: decimal(&q.high),
            low: decimal(&q.low),
            volume: q.volume as f64,
            turnover: decimal(&q.turnover),
        };
        for (slot, ext) in [
            (trade_session::PRE, q.pre_market_quote.as_ref()),
            (trade_session::POST, q.post_market_quote.as_ref()),
            (trade_session::OVERNIGHT, q.over_night_quote.as_ref()),
        ] {
            if let Some(ext) = ext.filter(|v| v.timestamp > 0) {
                entries[slot as usize] = Point {
                    time: ext.timestamp,
                    last: decimal(&ext.last_done),
                    reference: decimal(&ext.prev_close),
                    high: decimal(&ext.high),
                    low: decimal(&ext.low),
                    volume: ext.volume as f64,
                    turnover: decimal(&ext.turnover),
                };
            }
        }
        let previous = self.slots[self.active];
        let mut publish = false;
        for (i, value) in entries.iter().copied().enumerate() {
            if !value.valid() {
                continue;
            }
            let slot = &mut self.slots[i];
            let before = *slot;
            if !slot.valid() || value.time > slot.time {
                *slot = value;
            } else if slot.day(self.market, i) == value.day(self.market, i) {
                // Same-second pushes have the finer ordering. A delayed
                // snapshot can supply their reference and missing fields.
                let mut merged = value;
                merged.patch(*slot);
                if value.reference > 0. {
                    merged.reference = value.reference;
                }
                *slot = merged;
            }
            publish |= *slot != before;
            let current = self.slots[self.active];
            if !current.valid() || self.slots[i].time > current.time {
                self.active = i;
            }
        }
        let next = self.slots[self.active];
        let observed = next.valid()
            && entries[self.active].valid()
            && entries[self.active].time == next.time
            && entries[self.active].last == next.last;
        if observed {
            self.received = portfolio::now_ms();
        }
        Update {
            publish: publish || observed,
            observed,
            reference_changed: next.reference != previous.reference,
            refresh: false,
        }
    }

    pub(super) fn push(&mut self, q: &proto::PushQuote) -> Update {
        let i = q.trade_session as usize;
        if q.tag == 1 || i >= SLOTS.len() || !(1..4_102_444_800).contains(&q.timestamp) {
            return Update::default();
        }
        let current = self.slots[self.active];
        if q.timestamp < current.time {
            return Update::default();
        }
        let patch = Point {
            time: q.timestamp,
            last: decimal(&q.last_done),
            high: decimal(&q.high),
            low: decimal(&q.low),
            volume: q.volume as f64,
            turnover: decimal(&q.turnover),
            ..Default::default()
        };
        let slot = &mut self.slots[i];
        let rollover = !slot.valid() || slot.day(self.market, i) != patch.day(self.market, i);
        let observed = patch.valid();
        if !observed && (rollover || i != self.active) {
            return Update::default();
        }
        let before = *slot;
        if rollover {
            *slot = Point::default();
        }
        slot.patch(patch);
        if observed {
            self.received = portfolio::now_ms();
        } else {
            slot.time = before.time;
        }
        self.active = i;
        Update {
            publish: observed || *slot != before,
            observed,
            reference_changed: false,
            refresh: rollover && current.valid(),
        }
    }
}

/// A New York overnight with the three most recent session snapshots.
#[cfg(feature = "test-support")]
pub(crate) fn specimen(at: i64) -> Sessions {
    let mut set = Sessions::new(Market::Us);
    let ext = |hours, last, prev, low, high, volume| proto::ExtendedQuote {
        timestamp: at - hours * 3600,
        last_done: format!("{last}"),
        prev_close: format!("{prev}"),
        high: format!("{high}"),
        low: format!("{low}"),
        turnover: format!("{}", last * volume as f64),
        volume,
    };
    set.snapshot(&proto::SecurityQuote {
        timestamp: at - 10 * 3600,
        last_done: "143.51".into(),
        prev_close: "146.2".into(),
        high: "145.9".into(),
        low: "142.88".into(),
        volume: 48_258_100,
        turnover: "6991962324".into(),
        pre_market_quote: Some(ext(17_i64, 144.3, 146.2, 143.76, 146.08, 3_210_000)),
        post_market_quote: Some(ext(6_i64, 149.4, 143.51, 143.16, 150., 1_204_100)),
        over_night_quote: Some(ext(0_i64, 147.83, 143.51, 147.59, 149.52, 234_708)),
        ..Default::default()
    });
    set.received = (at as f64 + 0.37) * 1000.;
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(day: u32, utc_hour: i64) -> i64 {
        crate::calendar::days_from_civil(2026, 9, day) * 86_400 + utc_hour * 3600
    }

    fn initial() -> proto::SecurityQuote {
        proto::SecurityQuote {
            symbol: "NVDA.US".into(),
            last_done: "120".into(),
            prev_close: "125".into(),
            volume: 301_000,
            high: "130.12".into(),
            low: "118".into(),
            timestamp: time(22, 20),
            post_market_quote: Some(proto::ExtendedQuote {
                timestamp: time(22, 21),
                last_done: "122".into(),
                prev_close: "120".into(),
                volume: 84,
                high: "125.00".into(),
                low: "120.04".into(),
                ..Default::default()
            }),
            over_night_quote: Some(proto::ExtendedQuote {
                timestamp: time(23, 1),
                last_done: "0".into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn tick(time: i64, session: i32, price: &str) -> proto::PushQuote {
        proto::PushQuote {
            timestamp: time,
            trade_session: session,
            last_done: price.into(),
            ..Default::default()
        }
    }

    #[test]
    fn price_time_and_reference_always_travel_together() {
        let mut set = Sessions::new(Market::Us);
        assert!(set.snapshot(&initial()).observed);
        let (q, source) = set.quote();
        assert_eq!((q.last, q.open, q.session), (122., 120., Some(Session::Post)));
        assert_eq!(q.range, crate::model::PriceRange::new(120.04, 122., 125.));
        assert_eq!(source, Some(time(22, 21) as f64 * 1000.));
        assert_eq!(set.latest().unwrap().volume, Some(84.));
        assert_eq!(set.api_stats().unwrap().volume, Some(301_000.));
        assert_eq!(set.api_stats().unwrap().source_time, source);
        assert_eq!(set.get(None).unwrap().change, Some(-5.));
        assert!(set.get(Some(Session::Overnight)).is_none());
        assert!(set.push(&tick(time(22, 22), trade_session::POST, "123.5")).observed);
        let stats = set.latest().unwrap();
        assert_eq!((stats.last, stats.change, stats.high), (123.5, Some(3.5), Some(125.)));
        assert!(!set.snapshot(&initial()).observed);
        assert_eq!(set.latest().unwrap().last, 123.5);
    }

    #[test]
    fn the_new_regular_session_waits_for_its_own_close_and_ignores_old_corrections() {
        let mut set = Sessions::new(Market::Us);
        set.snapshot(&initial());
        let at = time(23, 14);
        let push = tick(at, trade_session::INTRADAY, "132");
        let changed = set.push(&push);
        assert!(changed.observed && changed.refresh);
        let stats = set.latest().unwrap();
        assert_eq!(
            (stats.last, stats.change_pct, stats.high, stats.volume),
            (132., None, None, None)
        );
        assert_eq!(set.push(&tick(at - 5, trade_session::PRE, "129")), Update::default());
        assert_eq!(set.push(&proto::PushQuote { tag: 1, ..push }), Update::default());
        let mut q = initial();
        assert!(!set.snapshot(&q).observed);
        assert_eq!(set.latest().unwrap().change_pct, None);
        q.timestamp = at - 1;
        q.last_done = "131".into();
        q.prev_close = "120".into();
        q.volume = 729;
        let supplied = set.snapshot(&q);
        assert!(supplied.reference_changed && !supplied.observed);
        let stats = set.latest().unwrap();
        assert_eq!((stats.last, stats.change_pct, stats.volume), (132., Some(10.), Some(729.)));
        assert_eq!(stats.source_time, Some(at as f64 * 1000.));
        let range = set.push(&proto::PushQuote {
            high: "133.55".into(),
            ..tick(at + 1, trade_session::INTRADAY, "")
        });
        assert!(range.publish && !range.observed);
        assert_eq!(set.latest().unwrap().high, Some(133.55));
        assert_eq!(set.latest().unwrap().source_time, stats.source_time);
    }

    #[test]
    fn an_overnight_reference_survives_midnight_in_new_york() {
        let mut set = Sessions::new(Market::Us);
        let mut q = initial();
        q.over_night_quote = Some(proto::ExtendedQuote {
            timestamp: time(23, 2),
            last_done: "123".into(),
            prev_close: "120".into(),
            ..Default::default()
        });
        set.snapshot(&q);
        let push = set.push(&tick(time(23, 5), trade_session::OVERNIGHT, "126"));
        assert!(push.observed && !push.refresh);
        assert_eq!(set.latest().unwrap().change_pct, Some(5.));
        let push = set.push(&tick(time(24, 2), trade_session::OVERNIGHT, "145"));
        assert!(push.observed && push.refresh);
        assert_eq!(set.latest().unwrap().change_pct, None);
    }
}
