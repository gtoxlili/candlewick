//! Compare changes in quoted prices. A point is identified by its receipt
//! bucket, its interval end, or its *trading date*. These clocks never mix.

use crate::{
    format,
    market::{AssetClass, Candle},
    model::Instrument,
    tape::Sample,
    ui::{
        chart::labels,
        closes::{self, DAY, Days},
    },
};

pub use crate::ui::closes::Close as Point;
const QUARTER_HOUR: i64 = 900;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Local,
    Day,
    Month,
    Quarter,
}

impl Period {
    pub const ALL: [Self; 4] = [Self::Local, Self::Day, Self::Month, Self::Quarter];

    pub fn name(self) -> &'static str {
        match self {
            Self::Local => t!("study.local"),
            Self::Day => t!("chart.span_rolling24h"),
            Self::Month => t!("study.month"),
            Self::Quarter => t!("study.quarter"),
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Local => t!("study.receipts"),
            Self::Day => t!("study.intraday"),
            Self::Month | Self::Quarter => t!("study.tradingDays"),
        }
    }

    pub fn stamp(self, time: i64) -> String {
        match self {
            Self::Local => format::clock(time as f64 * 1000.),
            Self::Day => labels::candle_label(time as f64, 900, 0),
            Self::Month | Self::Quarter => labels::candle_label(time as f64, 86400, 0),
        }
    }

    pub fn daily(self) -> bool {
        matches!(self, Self::Month | Self::Quarter)
    }
    pub fn covers(self, class: AssetClass) -> bool {
        match self {
            Self::Local => class != AssetClass::Fund,
            Self::Day => matches!(class, AssetClass::Crypto | AssetClass::Token),
            _ => true,
        }
    }

    /// High and low used for the interval view are the greatest and least
    /// plotted prices. They aren't intra-candle extrema.
    fn span(self) -> i64 {
        match self {
            Self::Local => 3600,
            Self::Day => DAY,
            Self::Month => 30 * DAY,
            Self::Quarter => 90 * DAY,
        }
    }
}

#[derive(Default, Clone)]
pub struct Series(pub Vec<Point>);

impl Series {
    pub fn local(samples: &[Sample], now_ms: u64) -> Self {
        let step = crate::tape::STEP;
        Self(
            samples
                .iter()
                // A quote near the end of a bucket was not available at
                // its start. The unfinished bucket can still be replaced.
                .take_while(|s| s.at / step < now_ms / step)
                .map(|s| Point {
                    time: ((s.at / step + 1) * step / 1000) as i64,
                    price: s.price,
                    gap: s.gap,
                    origin: Default::default(),
                })
                .collect(),
        )
    }

    pub(super) fn historical(
        item: &Instrument,
        period: Period,
        candles: &[Candle],
        now: i64,
    ) -> Self {
        let intraday = period == Period::Day;
        let step = if intraday { QUARTER_HOUR } else { DAY };
        let mut values = closes::completed(item, step, candles, now, Days::Prior);
        if intraday {
            values.retain(|p| p.time >= now - 2 * DAY);
        }
        Self(values)
    }

    fn point(&self, time: i64) -> Option<Point> {
        self.0.binary_search_by_key(&time, |p| p.time).ok().map(|i| self.0[i])
    }

    pub fn at(&self, time: i64) -> Option<f64> {
        self.point(time).map(|p| p.price)
    }

    pub(super) fn bookmark(
        &self,
        period: Period,
        samples: &[Sample],
        a: i64,
        b: i64,
    ) -> Option<crate::ui::chart::Bookmark> {
        use crate::{tape::STEP, ui::chart::Bookmark};
        match period {
            Period::Local => {
                let receipt = |at| {
                    // Recover the observation inside this exact closed
                    // bucket. Its boundary is not its receipt time.
                    let time = u64::try_from(at).ok()?.checked_mul(1_000)?;
                    let i = samples.partition_point(|p| p.at < time).checked_sub(1)?;
                    let sample = *samples.get(i)?;
                    let boundary = (sample.at / STEP + 1) * STEP;
                    (boundary == time && sample.price == self.point(at)?.price).then_some(sample)
                };
                Bookmark::receipts(receipt(a)?, receipt(b)?)
            }
            Period::Day => Bookmark::closes(QUARTER_HOUR, self.point(a)?, self.point(b)?),
            _ => Bookmark::closes(DAY, self.point(a)?, self.point(b)?),
        }
    }

    pub fn within(&self, start: i64, end: i64) -> &[Point] {
        let a = self.0.partition_point(|pt| pt.time < start);
        let b = self.0.partition_point(|pt| pt.time <= end);
        &self.0[a..b]
    }

    pub fn usable(&self) -> bool {
        self.0.len() > 1
    }
}

pub async fn load(item: Instrument, period: Period, now: i64) -> Result<Series, closes::Problem> {
    let secs = if period == Period::Day { QUARTER_HOUR } else { DAY };
    let length = (period.span() / secs) as usize + 3;
    let candles = closes::load(item.clone(), secs, length).await?;
    Ok(Series::historical(&item, period, &candles, now))
}

/// A basis and a comparison end are available only on a real observation
/// shared by *all* the series being compared. Empty series are reported
/// separately. A missing close never turns into a zero percent return.
#[derive(Default, Clone)]
pub struct Clock(pub std::sync::Arc<[i64]>);

impl Clock {
    pub fn common<'a>(lines: impl Iterator<Item = &'a Series>, period: Period) -> Self {
        let mut lines = lines.filter(|series| series.usable());
        let Some(first) = lines.next() else { return Self::default() };
        let mut times: Vec<_> = first.0.iter().map(|pt| pt.time).collect();
        for other in lines {
            times.retain(|time| other.at(*time).is_some());
        }
        if let Some(&end) = times.last() {
            let earliest = end - period.span();
            if matches!(period, Period::Month | Period::Quarter) {
                // Match the daily chart's previous-published-value basis.
                let skip = times.partition_point(|t| *t <= earliest).saturating_sub(1);
                times.drain(..skip);
            } else {
                times.retain(|time| *time >= earliest);
            }
        }
        Self(times.into())
    }

    pub fn interval(&self) -> Option<(i64, i64)> {
        let first = *self.0.first()?;
        let last = *self.0.last()?;
        (last > first).then_some((first, last))
    }

    pub const FADE: f32 = 0.15;
    pub fn alignment(phase: f32) -> f32 {
        ((phase - Self::FADE) / (1. - Self::FADE * 2.)).clamp(0., 1.)
    }

    /// The common clock can unroll to equally spaced observations. Every
    /// X denotes the same real record in the plot, pointer and axis labels.
    pub fn x(&self, index: usize, mix: f32) -> f32 {
        let Some((first, last)) = self.interval() else {
            return 0.;
        };
        let at = self.0[index];
        let real = ((at - first) as f64 / (last - first) as f64) as f32;
        let even = index as f32 / (self.0.len() - 1) as f32;
        real + (even - real) * mix
    }

    pub fn pick(&self, x: f32, mix: f32) -> Option<i64> {
        let (first, last) = self.interval()?;
        if mix == 0. {
            return self.nearest(first + ((last - first) as f64 * f64::from(x)).round() as i64);
        }
        let mut lo = 0;
        let mut hi = self.0.len() - 1;
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if self.x(mid, mix) <= x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(self.0[if x - self.x(lo, mix) <= self.x(hi, mix) - x { lo } else { hi }])
    }

    pub fn nearest(&self, t: i64) -> Option<i64> {
        let next = self.0.partition_point(|&pt| pt < t);
        let right = self.0.get(next).copied();
        let left = next.checked_sub(1).and_then(|i| self.0.get(i).copied());
        match (left, right) {
            (Some(a), Some(b)) => Some(if t - a <= b - t { a } else { b }),
            _ => left.or(right),
        }
    }
}

/// Greatest difference between price changes measured from the same
/// observation. Consider the interval after the chosen origin only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    pub time: i64,
    pub amount: f64,
    pub high: usize,
    pub low: usize,
}

impl Clock {
    pub fn widest(&self, curves: &[&Series], anchor: i64) -> Option<Gap> {
        if curves.len() < 2 {
            return None;
        }
        let bases = curves.iter().map(|s| s.at(anchor)).collect::<Option<Vec<_>>>()?;
        let mut best: Option<Gap> = None;
        for &time in self.0.iter() {
            if time <= anchor {
                continue;
            }
            let (mut hi, mut lo) = ((0, f64::NEG_INFINITY), (0, f64::INFINITY));
            for (i, (row, &base)) in curves.iter().zip(bases.iter()).enumerate() {
                let change = format::change_pct(row.at(time)?, base)?;
                if change > hi.1 {
                    hi = (i, change);
                }
                if change < lo.1 {
                    lo = (i, change);
                }
            }
            let amount = hi.1 - lo.1;
            if amount > 0. && best.is_none_or(|old| amount > old.amount) {
                best = Some(Gap { time, amount, high: hi.0, low: lo.0 });
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_observation_in_a_local_bucket_is_never_backdated() {
        let feed = [
            Sample { at: 4_995, price: 60., gap: false },
            Sample { at: 8_700, price: 65., gap: false },
            Sample { at: 10_001, price: 97., gap: true },
        ];
        assert!(Series::local(&feed, 4_999).0.is_empty());
        let closed = Series::local(&feed, 10_001);
        assert_eq!(closed.at(0), None);
        assert_eq!(closed.at(5), Some(60.));
        assert_eq!(closed.at(10), Some(65.));
        assert_eq!(closed.at(15), None);
        assert!(Series::local(&feed, 15_000).0.last().unwrap().gap);
    }

    #[test]
    fn the_common_dates_remain_pickable_through_every_phase() {
        let axis = Clock(vec![1, 10, 11, 12, 16, 18, 5000, 9000, 9001].into());
        for f in 0..=30 {
            let mix = f as f32 / 30.;
            for (i, &time) in axis.0.iter().enumerate() {
                assert_eq!(axis.pick(axis.x(i, mix), mix), Some(time));
            }
        }
    }

    #[test]
    fn the_daily_origin_is_the_last_common_close_on_or_before_the_target() {
        let prices = |days: &[i64]| {
            Series(
                days.iter()
                    .map(|d| Point {
                        time: d * DAY,
                        price: 42.,
                        gap: false,
                        origin: Default::default(),
                    })
                    .collect(),
            )
        };
        let a = prices(&[2, 3, 6, 8, 9, 35, 38]);
        let b = prices(&[1, 3, 6, 7, 9, 34, 38]);
        let clock = Clock::common([&a, &b].into_iter(), Period::Month);
        assert_eq!(*clock.0, [6 * DAY, 9 * DAY, 38 * DAY]);
    }

    #[test]
    fn prior_shanghai_nav_and_utc_close_meet_on_the_labelled_day_not_midnight_utc() {
        let nav = crate::market::ProviderId::Eastmoney.provider().bare("150.110022").unwrap();
        let coin = crate::model::Settings::default().watchlist.remove(0);
        let utc = 1_704_067_200; // 2024-01-01
        let bar = |time: i64, price| Candle {
            time: time as f64,
            open: price,
            high: price,
            low: price,
            close: price,
            turnover: Default::default(),
            origin: Default::default(),
        };
        let now = utc + 3 * DAY + 1;
        let a = Series::historical(
            &nav,
            Period::Month,
            &[bar(utc - 28_800, 1.0), bar(utc + 2 * DAY - 28_800, 1.01)],
            now,
        );
        let b = Series::historical(
            &coin,
            Period::Month,
            &[
                bar(utc, 101.),
                bar(utc + DAY, 150.),
                bar(utc + 2 * DAY, 102.),
                bar(utc + 3 * DAY, 800.),
            ],
            now,
        );
        let clock = Clock::common([&a, &b].into_iter(), Period::Month);
        assert_eq!(clock.interval(), Some((utc, utc + 2 * DAY)));
        assert_eq!(clock.nearest(utc + DAY), Some(utc));
        assert_eq!(a.at(utc + DAY), None);
        assert!(a.0[1].gap);
        assert!(!b.0[1].gap);
        assert_eq!(b.at(utc + 3 * DAY), None);
    }

    #[test]
    fn intraday_requires_closed_intervals_and_does_not_join_a_missing_bar() {
        let item = crate::model::Settings::default().watchlist.remove(0);
        let bars = [900., 2700., 3600.].map(|time| Candle {
            time,
            open: 9.,
            high: 11.,
            low: 8.,
            close: 10.,
            turnover: Default::default(),
            origin: Default::default(),
        });
        let series = Series::historical(&item, Period::Day, &bars, 3750);
        assert_eq!(series.at(900), None);
        assert_eq!(series.at(1800), Some(10.));
        assert!(series.0.last().unwrap().gap);
        assert_eq!(series.at(4500), None);
    }

    #[test]
    fn widest_is_in_percentage_points_between_common_observations_after_the_anchor() {
        let path = |prices: [f64; 5]| {
            Series(
                prices
                    .into_iter()
                    .enumerate()
                    .filter_map(|(time, price)| {
                        (price > 0.).then_some(Point {
                            time: time as i64,
                            price,
                            gap: false,
                            origin: Default::default(),
                        })
                    })
                    .collect(),
            )
        };
        let a = path([500., 100., 90., 102., 105.]);
        let b = path([1., 10., 14., 10., 9.]);
        let c = path([5., 10., 0., 11., 11.]);
        let curves = [&a, &b, &c];
        let times = Clock::common(curves.into_iter(), Period::Day);
        assert_eq!(times.widest(&curves, 1), Some(Gap { high: 2, low: 1, time: 4, amount: 20. }));
        assert!(times.widest(&curves, 4).is_none());
        assert!(times.widest(&[&a], 0).is_none());
    }
}
