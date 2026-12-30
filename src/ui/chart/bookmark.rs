//! A chart may be opened at an observation from another surface. Prices
//! live in the bookmark only. Neither the feed nor the chart's candles know
//! about them. In particular, a receipt is not a trade at that instant.
mod strip;

use super::{ChartModel, ruler::Stamp};
use crate::{
    format,
    market::{Candle, ChartSpec, IntervalSpec, PriceKind},
    model::{Instrument, Quote},
    tape::Sample,
    ui::closes::{Close, DAY},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Clock {
    /// Local receipt times, in Unix milliseconds.
    Receipt(Origin),
    /// Closing boundaries in seconds. At a daily period this is the
    /// civil trading date encoded at UTC midnight, never a UTC close.
    Close(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Watch,
    Alert,
    Valuation { cached: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    at: i64,
    price: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bookmark {
    clock: Clock,
    marks: [Mark; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Placement {
    /// The source and chart use different time conventions.
    Incompatible,
    /// A time or date isn't present in the chart history.
    Absent,
    /// The request failed. A missing result is not evidence of a gap.
    Unverified,
    Loading,
    Bars {
        times: [f64; 2],
        different: bool,
    },
}

impl Bookmark {
    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn observations(self) -> [(i64, f64); 2] {
        self.marks.map(|m| (m.at, m.price))
    }

    fn new(clock: Clock, marks: [Mark; 2]) -> Option<Self> {
        if marks.iter().any(|p| p.at <= 0 || !p.price.is_finite() || p.price <= 0.) {
            return None;
        }
        format::change_pct(marks[1].price, marks[0].price)?;
        Some(Self { clock, marks })
    }

    pub(crate) fn receipts(a: Sample, b: Sample) -> Option<Self> {
        Self::new(
            Clock::Receipt(Origin::Watch),
            [a, b].map(|s| Mark { at: s.at as i64, price: s.price }),
        )
    }

    /// A dated publication is keyed by the date printed by the fund,
    /// even if the two polls were received in a different time zone.
    pub(crate) fn publications(
        item: &Instrument,
        from: Option<f64>,
        price: f64,
        latest: Quote,
    ) -> Option<Self> {
        let kind = item.metadata().price_kind;
        let mark = |source: Option<f64>, price| Some(Mark { at: kind.nav_day(source)?, price });
        Self::new(
            Clock::Close(DAY as u32),
            [mark(from, price)?, mark(latest.time.source, latest.last)?],
        )
    }

    pub(crate) fn alert(alert: &crate::alerts::Alert) -> Option<Self> {
        let hit = alert.triggered?;
        let (clock, at) = match alert.instrument.metadata().price_kind {
            PriceKind::Market => (Clock::Receipt(Origin::Alert), hit.fired_at as i64),
            kind @ PriceKind::Nav { .. } => {
                (Clock::Close(DAY as u32), kind.nav_day(hit.source_time)?)
            }
        };
        Self::new(clock, [Mark { at, price: hit.price }; 2])
    }

    /// Link the original price that was shown in the holding. An account
    /// refresh or a later FX conversion is not a quote receipt.
    pub(crate) fn valuation(
        item: &Instrument,
        price: Option<f64>,
        received: Option<u64>,
        published: Option<f64>,
        cached: bool,
    ) -> Option<Self> {
        let (clock, at) = match item.metadata().price_kind {
            PriceKind::Market => (Clock::Receipt(Origin::Valuation { cached }), received? as i64),
            kind @ PriceKind::Nav { .. } => (Clock::Close(DAY as u32), kind.nav_day(published)?),
        };
        Self::new(clock, [Mark { at, price: price? }; 2])
    }

    pub(crate) fn reported(row: &crate::ui::watch::Row) -> Option<Self> {
        if row.class != crate::market::AssetClass::Fund || row.stale {
            return None;
        }
        let q = row.quote?;
        Self::publications(&row.instrument, q.time.previous_nav, q.open, q)
    }

    pub(crate) fn since(row: &crate::ui::watch::Row, start: Sample) -> Option<Self> {
        let since = row.since.filter(|s| s.observed)?;
        let q = row.quote.filter(|_| !row.stale)?;
        if row.class == crate::market::AssetClass::Fund {
            return Self::publications(&row.instrument, since.nav_date, since.start.price, q);
        }
        Self::receipts(start, Sample { at: q.time.received as u64, price: q.last, gap: false })
    }

    pub(crate) fn closes(seconds: i64, a: Close, b: Close) -> Option<Self> {
        if !(1..=DAY).contains(&seconds) || a.time % seconds != 0 || b.time % seconds != 0 {
            return None;
        }
        Self::new(Clock::Close(seconds as u32), [a, b].map(|s| Mark { at: s.time, price: s.price }))
    }

    /// Select a compatible scale for this visit only. The next chart
    /// must still open at the user's own default period.
    pub(super) fn preferred(&self, spec: &ChartSpec) -> Option<u32> {
        match self.clock {
            Clock::Close(step) => spec.intervals.iter().any(|i| i.secs == step).then_some(step),
            Clock::Receipt(origin) => {
                let span = if origin != Origin::Watch {
                    // An alert or a cached valuation may be opened much later.
                    (crate::portfolio::now_ms() as i64).saturating_sub(self.marks[0].at).max(0)
                        as u64
                        / 1000
                } else {
                    self.marks[0].at.abs_diff(self.marks[1].at) / 1000
                };
                // Allow context at both ends within one ordinary page.
                let min = span.div_ceil(600).max(60);
                let steps = spec
                    .intervals
                    .iter()
                    .filter(|i| i.aligned && (1..DAY as u32).contains(&i.secs))
                    .map(|i| i.secs);
                steps.clone().filter(|&s| u64::from(s) >= min).min().or_else(|| steps.max())
            }
        }
    }

    fn matches(self, rows: &[Candle], interval: IntervalSpec, offset: i64) -> Placement {
        let secs = interval.secs;
        if secs == 0
            || match self.clock {
                Clock::Receipt(_) => !interval.aligned || secs >= DAY as u32,
                Clock::Close(step) => secs != step,
            }
        {
            return Placement::Incompatible;
        }
        let find = |mark: Mark| {
            let stamp = match self.clock {
                Clock::Receipt(_) => {
                    // [start, end). At exactly 11:00:00.000 a local receipt
                    // belongs to the 11:00 bar. A 10:45 close at that same
                    // instant belongs to the preceding 15-minute bar.
                    let t = mark.at.div_euclid(1000);
                    t - t.rem_euclid(i64::from(secs))
                }
                Clock::Close(_) if secs == DAY as u32 => mark.at,
                Clock::Close(_) => mark.at - i64::from(secs),
            };
            let key = Stamp::new(stamp as f64, secs, 0)?;
            let row = rows.get(key.find(rows, offset)?)?;
            if !row.close.is_finite() || row.close <= 0. {
                return None;
            }
            let changed = matches!(self.clock, Clock::Close(_)) && row.close != mark.price;
            Some((row.time, changed))
        };
        if let [Some((a, x)), Some((b, y))] = self.marks.map(find) {
            Placement::Bars { times: [a.min(b), a.max(b)], different: x || y }
        } else {
            Placement::Absent
        }
    }

    pub(super) fn placement(self, m: &ChartModel) -> Placement {
        let (Some(spec), Some(market)) = (m.spec(), m.market()) else { return Placement::Absent };
        let series = market.current();
        if !series.ready() && series.fault().is_none() {
            return Placement::Loading;
        }
        let result = self.matches(m.analysis().candles(), series.interval(), spec.date_offset());
        if result == Placement::Absent
            && (series.fault().is_some() || series.older_fault().is_some())
        {
            if series.loading() { Placement::Loading } else { Placement::Unverified }
        } else {
            result
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::ChartMode;

    fn period(secs: u32) -> IntervalSpec {
        IntervalSpec { secs, aligned: true, regular_only: false, mode: ChartMode::Candle }
    }
    fn bar(t: i64) -> Candle {
        Candle {
            time: t as f64,
            open: 3.,
            close: 4.,
            high: 5.,
            low: 2.,
            origin: Default::default(),
            turnover: Default::default(),
        }
    }
    fn close(time: i64) -> Close {
        Close { time, price: 4., gap: false, origin: Default::default() }
    }
    #[test]
    fn the_same_boundary_identifies_different_bars_for_receipt_and_close() {
        let rows = [bar(900), bar(1800), bar(3600)];
        let at = |at| Sample { at, price: 12., gap: false };
        let visit = Bookmark::receipts(at(1_799_999), at(1_800_000)).unwrap();
        assert_eq!(
            visit.matches(&rows, period(900), 0),
            Placement::Bars { times: [900., 1800.], different: false }
        );
        let point = Bookmark::closes(900, close(1800), close(1800)).unwrap();
        assert_eq!(
            point.matches(&rows, period(900), 0),
            Placement::Bars { times: [900., 900.], different: false }
        );
        assert_eq!(point.matches(&rows, period(60), 0), Placement::Incompatible);
        assert!(Bookmark::closes(900, close(1801), close(1800)).is_none());
        let outage = Bookmark::receipts(at(2_700_000), at(3_600_000)).unwrap();
        assert_eq!(outage.matches(&rows, period(900), 0), Placement::Absent);
        assert_eq!(visit.matches(&rows, period(86400), 0), Placement::Incompatible);
        let clock = IntervalSpec { aligned: false, ..period(900) };
        assert_eq!(visit.matches(&rows, clock, 0), Placement::Incompatible);
    }
    #[test]
    fn broad_visits_use_the_widest_supported_intraday_bars() {
        let item = &crate::model::Settings::default().watchlist[0];
        let mut spec = item.provider.provider().chart_spec(item);
        let a = Sample { at: 1_000_000, price: 1., gap: false };
        let b = Sample { at: a.at + 900_000_000, ..a };
        let visit = Bookmark::receipts(a, b).unwrap();
        spec.intervals = vec![period(60), period(900), period(300), period(86400)];
        assert_eq!(visit.preferred(&spec), Some(900));
        spec.intervals[1].aligned = false;
        assert_eq!(visit.preferred(&spec), Some(300));
        assert_eq!(Bookmark::receipts(a, a).unwrap().preferred(&spec), Some(60));
        spec.intervals = vec![period(86400)];
        assert_eq!(visit.preferred(&spec), None);
    }

    #[test]
    fn nav_publications_carry_the_printed_date_including_same_day_corrections() {
        let item = crate::market::ProviderId::Eastmoney.provider().bare("150.110022").unwrap();
        let date = crate::calendar::days_from_civil(2026, 11, 6) * DAY;
        let instant = ((date - 8 * 3600) * 1000) as f64;
        let mut q = Quote { last: 4., open: 3., ..Quote::default() };
        q.time.source = Some(instant);
        q.time.received = instant + 42. * 3_600_000.;
        let from = Some(instant - (DAY * 1000) as f64);
        let visit = Bookmark::publications(&item, from, q.open, q).unwrap();
        assert_eq!(visit.marks.map(|m| m.at), [date - DAY, date]);
        let correction = Bookmark::publications(&item, q.time.source, 4.01, q).unwrap();
        let nav = Bookmark::valuation(
            &item,
            Some(q.last),
            Some(q.time.received as u64),
            q.time.source,
            false,
        )
        .unwrap();
        assert_eq!(nav.marks.map(|m| m.at), [date; 2]);
        assert!(Bookmark::valuation(&item, Some(q.last), Some(12_000), None, false).is_none());
        let time = date - 8 * 3600;
        assert_eq!(
            correction.matches(&[bar(time)], period(86400), 8 * 3600),
            Placement::Bars { times: [time as f64; 2], different: true }
        );
        assert!(Bookmark::publications(&item, None, q.open, q).is_none());
        q.time.source = None;
        assert!(Bookmark::publications(&item, from, q.open, q).is_none());
    }

    #[test]
    fn valuation_links_use_the_price_receipt_even_when_the_price_is_cached() {
        let item = &crate::model::Settings::default().watchlist[0];
        assert!(Bookmark::valuation(item, Some(42.), None, Some(902.), false).is_none());
        assert!(Bookmark::valuation(item, None, Some(912_345), None, false).is_none());
        let mark = Bookmark::valuation(item, Some(42.), Some(912_345), Some(801.), true).unwrap();
        assert_eq!(mark.clock, Clock::Receipt(Origin::Valuation { cached: true }));
        assert_eq!(mark.marks, [Mark { at: 912_345, price: 42. }; 2]);
    }

    #[test]
    fn dates_match_by_printed_date_and_changed_prices_are_marked() {
        let day = crate::calendar::days_from_civil(2026, 3, 6) * DAY;
        let a = close(day);
        let b = Close { price: 4.0001, ..close(day + 3 * DAY) };
        let m = Bookmark::closes(DAY, b, a).unwrap();
        let ny = [bar(a.time + 5 * 3600), bar(b.time + 4 * 3600)];
        let sh = [bar(a.time - 8 * 3600), bar(b.time - 8 * 3600)];
        for (bars, zone) in [(ny, -4), (sh, 8)] {
            assert_eq!(
                m.matches(&bars, period(86400), zone * 3600),
                Placement::Bars { times: bars.map(|x| x.time), different: true }
            );
            let duplicate = [bars[0], bars[0], bars[1]];
            assert_eq!(m.matches(&duplicate, period(86400), zone * 3600), Placement::Absent);
        }
        assert_eq!(m.marks[0].price, b.price);
    }
}
