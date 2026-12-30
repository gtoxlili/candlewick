//! The grid is a read-only cut of the chart. Provider figures stay in
//! their original units. Percentages exported to a spreadsheet are in
//! percentage points and numeric cells never include grouping marks.

use super::*;
use crate::{
    calendar,
    market::{HistorySource, ProviderId, Turnover},
};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Field {
    Stamp,
    Open,
    High,
    Low,
    Close,
    Prior,
    Delta,
    Change,
    Drawdown,
    Volume,
    Amount,
    Buy,
    Source,
    Status,
}
#[derive(Clone, Copy)]
pub(super) struct Row {
    pub candle: Candle,
    prior: Option<f64>,
    drop: Option<f64>,
    pub gap: bool,
    pub live: bool,
}

fn observations(bars: &[Candle], fixed: Option<u32>, latest: Option<f64>) -> Vec<Row> {
    let mut peak = 0_f64;
    let mut previous = None::<Candle>;
    bars.iter()
        .map(|&candle| {
            let gap =
                previous.zip(fixed).is_some_and(|(v, dt)| candle.time - v.time != f64::from(dt));
            let prior = previous.filter(|_| !gap).map(|r| r.close);
            let live = latest == Some(candle.time);
            previous = Some(candle);
            if !live {
                peak = peak.max(candle.close);
            }
            let drop = if live { None } else { format::change_pct(candle.close, peak) };
            Row { candle, prior, drop, gap, live }
        })
        .collect()
}

#[derive(Clone)]
pub(super) struct Data {
    pub rows: Vec<Row>,
    pub fields: Vec<Field>,
    pub name: String,
    pub interval: u32,
    pub unit: String,
    pub volume: Option<String>,
    pub nav: bool,
    pub archive: bool,
    #[cfg(feature = "test-support")]
    pub sample: bool,
    pub provider: ProviderId,
    pub captured: u64,
    offset: i64,
    decimals: Option<u8>,
    pub presentation: Presentation,
}

impl Data {
    pub fn read(m: &ChartModel) -> Option<Self> {
        let spec = m.spec()?;
        let instrument = m.instrument()?;
        let market = m.market()?;
        let bars = m.visible_observations(false);
        if bars.is_empty() || !market.current().ready() {
            return None;
        }
        let nav = spec.presentation == Presentation::NetAssetValue;
        let interval = market.interval();
        let continuous = spec.source.is_exchange() || spec.source == ProviderId::DexScreener;
        let latest = market.current().live().filter(|_| !nav).map(|v| v.time);
        let rows = observations(bars, continuous.then_some(interval), latest);
        let archive = bars.iter().any(|v| v.origin == HistorySource::ShanghaiGold);
        use Field::*;
        let mut fields = if nav {
            vec![Stamp, Close, Prior, Delta, Change, Drawdown]
        } else {
            vec![Stamp, Open, High, Low, Close, Change]
        };
        if !nav {
            if archive
                || spec.volume_unit.is_some()
                    && bars
                        .iter()
                        .any(|c| matches!(c.turnover, Turnover::Spot(_) | Turnover::Split { .. }))
            {
                fields.push(Volume);
            }
            fields.push(Amount);
            if bars.iter().any(|c| matches!(c.turnover, Turnover::Split { .. })) {
                fields.push(Buy);
            }
            fields.push(Drawdown);
        }
        fields.extend([Status, Source]);
        Some(Self {
            rows,
            fields,
            archive,
            #[cfg(feature = "test-support")]
            sample: m.sample_time.is_some(),
            interval,
            nav,
            unit: spec.turnover_unit.clone(),
            volume: spec.volume_unit.clone(),
            name: instrument.pair_label(),
            provider: spec.source,
            offset: spec.date_offset(),
            presentation: spec.presentation,
            decimals: instrument.decimals,
            captured: crate::portfolio::now_ms() as u64,
        })
    }

    pub fn missing_reports(&self) -> impl Iterator<Item = Candle> + '_ {
        self.rows
            .iter()
            .filter(|r| {
                !r.live
                    && r.candle.origin == HistorySource::ShanghaiGold
                    && r.candle.turnover.amount().is_none()
            })
            .map(|r| r.candle)
    }

    pub fn insert_reports(&mut self, reports: &[Candle]) -> usize {
        let mut filled = 0;
        for row in &mut self.rows {
            let c = &mut row.candle;
            if !row.live
                && c.origin == HistorySource::ShanghaiGold
                && c.turnover.amount().is_none()
                && let Some(report) = crate::market::archive::matching(*c, reports)
            {
                c.turnover = report.turnover;
                filled += 1;
            }
        }
        filled
    }

    pub fn title(&self, field: Field, export: bool) -> String {
        use Field::*;
        let text = match field {
            Stamp if self.interval >= 86400 => t!("chart.sheet.date"),
            Stamp if export => t!("chart.sheet.utc"),
            Stamp => t!("chart.sheet.time"),
            Open => t!("chart.ohlc.open"),
            High => t!("chart.ohlc.high"),
            Low => t!("chart.ohlc.low"),
            Close if self.nav => t!("chart.overview.unitNav"),
            Close => t!("chart.ohlc.close"),
            Prior => t!("chart.sheet.prior"),
            Delta => t!("chart.sheet.diff"),
            Change => t!("chart.sheet.movePct"),
            Drawdown => t!("chart.sheet.drawdown"),
            Volume => t!("chart.turnover.volume"),
            Amount => t!("chart.sheet.amount"),
            Buy => t!("chart.sheet.buy"),
            Source => t!("chart.sheet.source"),
            Status => t!("chart.sheet.state"),
        };
        let currency = header::price_unit(&self.unit, self.presentation);
        let suffix = match field {
            Open | High | Low | Close | Prior | Delta if export => Some(currency.as_str()),
            Volume if self.archive => Some(t!("chart.sge.grams")),
            Volume => self.volume.as_deref(),
            Amount | Buy => Some(self.unit.as_str()),
            _ => None,
        };
        if let Some(suffix) = suffix.filter(|s| !s.is_empty()) {
            format!("{text} · {suffix}")
        } else {
            text.to_string()
        }
    }

    pub fn price(&self, n: f64) -> String {
        format::quote(n, self.decimals)
    }
    pub fn stamp(&self, c: Candle, export: bool) -> String {
        if self.interval >= 86400 {
            let d = calendar::civil(c.time as i64 + self.offset);
            return format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
        }
        if export {
            return calendar::rfc3339(c.time as i64);
        }
        let d = calendar::local(c.time as i64);
        let mut stamp = format!("{:02}/{:02}  {:02}:{:02}", d.month, d.day, d.hour, d.minute);
        if self.interval < 60 {
            stamp.push_str(&format!(":{:02}", d.second));
        }
        stamp
    }
    pub fn text(&self, i: usize, field: Field, export: bool) -> String {
        let row = self.rows[i];
        let c = row.candle;
        use Field::*;
        let value = match field {
            Stamp => return self.stamp(c, export),
            Open => Some(c.open),
            High => Some(c.high),
            Low => Some(c.low),
            Close => Some(c.close),
            Prior => row.prior,
            Delta => row.prior.map(|v| c.close - v),
            Change => row.change(),
            Drawdown => row.drop,
            Volume => match c.turnover {
                Turnover::Spot(total) | Turnover::Split { total, .. } => Some(total.volume),
                _ => None,
            },
            Amount => c.turnover.amount(),
            Buy => match c.turnover {
                Turnover::Split { buy, .. } => Some(buy.amount),
                _ => None,
            },
            Source => {
                return match c.origin {
                    HistorySource::ShanghaiGold if c.turnover.amount().is_some() => {
                        t!("chart.sge.report")
                    }
                    HistorySource::ShanghaiGold => t!("chart.sge.published"),
                    HistorySource::Provider => self.provider.name(),
                }
                .into();
            }
            Status => {
                let state = if self.nav {
                    t!("chart.overview.published")
                } else if row.live {
                    t!("chart.sheet.forming")
                } else {
                    t!("chart.sheet.closed")
                };
                return if row.gap {
                    format!("{state} · {}", t!("chart.sheet.missingBefore"))
                } else {
                    state.into()
                };
            }
        };
        let Some(v) = value.filter(|v| v.is_finite()) else {
            return if export { String::new() } else { "—".into() };
        };
        if export {
            return v.to_string();
        }
        match field {
            Change | Drawdown => format::measured_pct(v),
            Volume | Amount | Buy => format::number(v),
            Delta => format::measured_delta(v, format::decimals(c.close, self.decimals)),
            _ => self.price(v),
        }
    }
}
impl Row {
    pub fn change(self) -> Option<f64> {
        format::change_pct(self.candle.close, self.prior?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(time: f64, price: f64) -> Candle {
        Candle {
            time,
            open: price,
            high: price,
            low: price,
            close: price,
            origin: Default::default(),
            turnover: Default::default(),
        }
    }

    #[test]
    fn previous_is_visible_and_gap_sensitive_and_drawdown_excludes_the_live_edge() {
        let bars = [bar(60., 10.), bar(120., 15.), bar(240., 12.), bar(300., 6.)];
        let rows = observations(&bars, Some(60), Some(300.));
        assert_eq!(rows[0].change(), None);
        assert_eq!(rows[1].change(), Some(50.));
        assert!(rows[2].gap);
        assert_eq!(rows[2].prior, None);
        assert_eq!(rows[2].drop, Some(-20.));
        assert_eq!(rows[3].drop, None);
        assert!(rows[3].live);
        let nav = observations(&bars, None, None);
        assert!(!nav[2].gap);
        assert_eq!(nav[2].change(), Some(-20.));
        assert_eq!(nav[3].drop, Some(-60.));
    }
}
