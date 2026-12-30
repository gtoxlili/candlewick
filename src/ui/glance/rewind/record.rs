//! A sealed record of completed periods. Only the header above the plot
//! follows live quotes. A drag can move the end backwards within the record.

use std::sync::Arc;

use candlewick_prism::rewind::{Knot, Page};

use crate::{
    calendar::{civil, local},
    format::{self, Direction},
    market::{AssetClass, Candle},
    model::Instrument,
    ui::closes::{self, Close, DAY, Days},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::ui::glance) enum Span {
    Day,
    Week,
    Month,
    Quarter,
    Observations(usize),
}

impl Span {
    pub fn options(class: AssetClass) -> &'static [Self] {
        use Span::*;
        if matches!(class, AssetClass::Crypto | AssetClass::Token) {
            &[Day, Week, Month, Quarter]
        } else {
            &[Observations(20), Observations(60), Observations(120)]
        }
    }

    pub fn title(self) -> String {
        match self {
            Self::Day => t!("chart.span_rolling24h").to_owned(),
            Self::Week => t!("rewind.week").to_owned(),
            Self::Month => t!("study.month").to_owned(),
            Self::Quarter => t!("study.quarter").to_owned(),
            Self::Observations(n) => t!("rewind.readings", n = n),
        }
    }

    pub fn step(self) -> i64 {
        match self {
            Self::Day => 900,
            Self::Week => 3600,
            _ => DAY,
        }
    }

    pub fn samples(self) -> usize {
        // Both endpoints are closes. A day's difference needs 97 marks.
        match self {
            Self::Day => 97,
            Self::Week => 169,
            Self::Month => 31,
            Self::Quarter => 91,
            Self::Observations(n) => n,
        }
    }

    pub fn stamp(self, at: i64) -> String {
        if self.step() == DAY {
            let d = civil(at);
            format!("{}/{:02}/{:02}", d.year, d.month, d.day)
        } else {
            let d = local(at);
            format!("{:02}/{:02}  {:02}:{:02}", d.month, d.day, d.hour, d.minute)
        }
    }

    pub fn load_count(self, class: AssetClass) -> usize {
        // The history endpoint can include a forming interval. Even when
        // the limit is respected, gold can also carry tomorrow's date.
        self.samples()
            + match class {
                AssetClass::Fund => 0,
                AssetClass::Gold => 2,
                _ => 1,
            }
    }

    pub fn key(self, now: i64) -> i64 {
        now.div_euclid(self.step())
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Extrema {
    pub high: usize,
    pub low: usize,
}

impl Extrema {
    fn of(closes: &[Close]) -> Self {
        let (mut high, mut low) = (0, 0);
        for (i, q) in closes.iter().enumerate() {
            if q.price >= closes[high].price {
                high = i;
            }
            if q.price <= closes[low].price {
                low = i;
            }
        }
        Self { high, low }
    }
}

pub(super) struct Record {
    pub points: Vec<Close>,
    pub page: Arc<Page>,
    pub active: Extrema,
    pub span: Span,
    /// Strictly earlier closes compared with the chosen endpoint, after
    /// the same rounding as the change labels. No weight by elapsed time.
    pub counts: [usize; 3],
    pub missing: usize,
}

fn scale(p: f64, lo: f64, hi: f64) -> f32 {
    if hi > lo { ((p - lo) / (hi - lo)) as f32 } else { 0.5 }
}

impl Record {
    pub fn read(item: &Instrument, span: Span, rows: &[Candle], now: i64) -> Option<Self> {
        let step = span.step();
        let mut points = closes::completed(item, step, rows, now, Days::Published);
        let count = span.samples();
        let ordinal = matches!(span, Span::Observations(_));
        let first = if ordinal {
            points.drain(..points.len().saturating_sub(count));
            0
        } else {
            let last = span.key(now) * step - if step == DAY { DAY } else { 0 };
            let first = last - (count - 1) as i64 * step;
            points.retain(|p| p.time >= first && p.time <= last);
            first
        };
        if points.len() < 2 {
            return None;
        }
        let n = points.len();
        let range = Extrema::of(&points);
        let lo = points[range.low].price;
        let hi = points[range.high].price;
        // Any two closes may become endpoints. Validate the extreme
        // ratio up front so no normalization can ever receive infinity.
        format::change_pct(hi, lo)?;
        let knots = points
            .iter()
            .enumerate()
            .map(|(i, pt)| {
                let time = if ordinal {
                    i as f32 / (n - 1) as f32
                } else {
                    (pt.time - first) as f32 / ((count - 1) as i64 * step) as f32
                };
                Knot {
                    time,
                    level: scale(pt.price, lo, hi),
                    turned: 0.,
                    gap: !ordinal && i > 0 && pt.gap,
                }
            })
            .collect();
        let mut data = Self {
            points,
            span,
            active: range,
            missing: count.saturating_sub(n),
            page: Arc::new(Page {
                knots,
                end: 0,
                step: 1. / (if ordinal { n } else { count } - 1) as f32,
            }),
            counts: [0; 3],
        };
        data.finish(n - 1);
        Some(data)
    }

    pub fn last(&self) -> usize {
        self.points.len() - 1
    }

    pub fn finish(&mut self, end: usize) {
        let end = end.clamp(1, self.last());
        if end == self.page.end {
            return;
        }
        self.active = Extrema::of(&self.points[..=end]);
        self.counts = [0; 3];
        let page = Arc::make_mut(&mut self.page);
        page.end = end;
        let to = self.points[end].price;
        let change =
            |i: usize| format::change_pct(to, self.points[i].price).expect("validated range");
        let lo = change(self.active.high);
        let hi = change(self.active.low);
        for (i, knot) in page.knots.iter_mut().enumerate() {
            if i > end {
                knot.turned = 0.;
                continue;
            }
            let movement = change(i);
            knot.turned = scale(movement, lo, hi);
            if i < end {
                self.counts[match format::direction(movement) {
                    Direction::Up => 0,
                    Direction::Down => 1,
                    Direction::Flat => 2,
                }] += 1;
            }
        }
    }

    pub fn change(&self, from: usize) -> f64 {
        format::change_pct(self.points[self.page.end].price, self.points[from].price)
            .expect("validated range")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn close(at: i64, p: f64) -> Candle {
        Candle {
            time: at as f64,
            open: p,
            high: p,
            low: p,
            close: p,
            turnover: Default::default(),
            origin: Default::default(),
        }
    }
    #[test]
    fn a_frozen_endpoint_compares_from_each_origin_and_excludes_future_points() {
        let coin = crate::model::Settings::default().watchlist.remove(0);
        let rows = [80., 100., 120., 90., 140., 70., 90.].map(|p| close(0, p));
        let now = 1_704_067_200;
        let rows: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(i, row)| close(now - (6 - i as i64) * 900, row.close))
            .collect();
        let mut r = Record::read(&coin, Span::Day, &rows, now).unwrap();
        assert_eq!((r.points.len(), r.missing), (6, 91));
        assert_eq!((r.active.high, r.active.low), (4, 5));
        r.finish(3);
        assert_eq!((r.active.high, r.active.low), (2, 0));
        assert_eq!(r.counts, [1, 2, 0]);
        assert_eq!(r.change(0), 12.5);
        assert_eq!(r.change(2), -25.);
        assert_eq!(r.page.knots[0].turned, 1.);
        assert_eq!(r.page.knots[2].turned, 0.);
        assert!((r.page.knots[3].turned - 2. / 3.).abs() < 1e-6);
        r.finish(0);
        assert_eq!(r.page.end, 1);
    }
    #[test]
    fn missing_buckets_keep_their_width_and_a_flat_path_has_no_polarity() {
        let coin = crate::model::Settings::default().watchlist.remove(0);
        let now = 1_704_067_200;
        let data =
            Record::read(&coin, Span::Day, &[close(now - 97 * 900, 4.), close(now - 900, 4.)], now)
                .unwrap();
        assert_eq!(data.counts, [0, 0, 1]);
        assert_eq!(data.page.pick(0.44), None);
        assert_eq!(data.page.knots[0].time, 0.);
        assert_eq!(data.page.knots[1].time, 1.);
        assert_eq!(data.page.knots[1].level, 0.5);
        assert_eq!(data.page.knots[0].turned, 0.5);
    }
}
