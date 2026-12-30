//! Minute readings of Au99.99. Each printed time is the provider's
//! right edge in Shanghai. A carried-forward close without any turnover
//! is not a trade, even when it looks like a plausible current price.
use super::{Error, GoldEnvelope, Snapshot, bad_data, nav_time, positive};
use crate::http;
use serde::Deserialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

const QUOTE: &str = "https://push2.eastmoney.com/api/qt/stock/get?secid=118.AU9999&fields=f43,f44,f45,f48,f57,f58,f59,f60,f86";
const MINUTES: usize = 390;
static RETRY: Mutex<Option<Instant>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Minute {
    /// Minutes from 20:00 or 09:00. Offset 0 is an opening indication.
    pub offset: u16,
    pub price: f64,
    pub turnover: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Session {
    /// Absolute instant in UTC seconds. A Friday night and a Monday
    /// morning are deliberately not on adjacent civil dates.
    pub start: i64,
    pub night: bool,
    pub minutes: Vec<Minute>,
    pub through: u16,
    /// All minutes since the open were supplied up to this point.
    pub complete: u16,
}

#[derive(Clone, Debug)]
pub(crate) struct Record {
    pub sessions: Vec<Session>,
    /// Time *of the source update*, not of the last trade.
    pub updated: i64,
    reference: Option<f64>,
}

impl Record {
    fn snapshot(&self) -> Result<Snapshot, Error> {
        let last =
            self.sessions.iter().rev().find_map(|s| s.minutes.last()).ok_or_else(bad_data)?;
        let current = self.sessions.last().ok_or_else(bad_data)?;
        let end = current.start + i64::from(current.through) * 60;
        if end > self.updated + 60 || self.updated - end > 15 * 60 {
            return Err(bad_data());
        }
        // A source minute can omit opening matches from its high and low.
        // Never promote extrema of the observed closes to daily statistics.
        let turnover = self
            .sessions
            .iter()
            .all(|s| s.complete == s.through)
            .then(|| self.sessions.iter().flat_map(|s| &s.minutes).map(|m| m.turnover).sum::<f64>())
            .filter(|v| v.is_finite());
        Ok(Snapshot {
            last: last.price,
            reference: self.reference,
            turnover,
            source_time: Some(self.updated as f64 * 1000.),
            intraday: true,
            ..Default::default()
        })
    }
}

#[derive(Deserialize)]
struct Envelope {
    rc: i64,
    data: Option<Data>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    code: String,
    market: u16,
    pre_close: Option<f64>,
    time: i64,
    trends: Vec<String>,
}

fn period(date: &str) -> Option<(i64, bool, u16)> {
    if date.len() != 16 || date.as_bytes()[10] != b' ' || date.as_bytes()[13] != b':' {
        return None;
    }
    let day = (nav_time(date.get(..10)?)? / 1000.) as i64;
    let hour: u16 = date.get(11..13)?.parse().ok()?;
    let minute: u16 = date.get(14..)?.parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    let t = hour * 60 + minute;
    Some(match t {
        1200..=1439 => (day + 20 * 3600, true, t - 1200),
        0..=150 => (day - 4 * 3600, true, t + 240),
        540..=930 => (day + 9 * 3600, false, t - 540),
        _ => return None,
    })
}

impl Envelope {
    fn record(self) -> Result<Record, Error> {
        let data = self.data.ok_or_else(bad_data)?;
        if self.rc != 0
            || data.market != 118
            || !data.code.eq_ignore_ascii_case("AU9999")
            || data.time < 946684800
            || data.time >= 7258118400
            || data.trends.is_empty()
            || data.trends.len() > 5 * (MINUTES * 2 + 2)
        {
            return Err(bad_data());
        }
        let mut sessions: Vec<Session> = Vec::new();
        let mut previous = 0;
        for row in data.trends {
            let mut fields = row.split(',');
            let (start, night, offset) = fields.next().and_then(period).ok_or_else(bad_data)?;
            let close = fields.nth(1);
            let amount = |s: &str| s.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.);
            let volume = fields.nth(2).and_then(amount).ok_or_else(bad_data)?;
            let turnover = fields.next().and_then(amount).ok_or_else(bad_data)?;
            let at = start + i64::from(offset) * 60;
            if at <= previous || at > data.time + 60 || (turnover == 0.) != (volume == 0.) {
                return Err(bad_data());
            }
            previous = at;
            if sessions.last().is_none_or(|s| s.start != start) {
                sessions.push(Session {
                    start,
                    night,
                    minutes: Vec::new(),
                    through: 0,
                    complete: 0,
                });
            }
            let s = sessions.last_mut().unwrap();
            if offset == s.complete + 1 {
                s.complete = offset;
            }
            s.through = offset;
            if turnover > 0. {
                let price = close.and_then(positive).ok_or_else(bad_data)?;
                s.minutes.push(Minute { offset, price, turnover });
            }
        }
        Ok(Record {
            sessions,
            updated: data.time,
            reference: data.pre_close.filter(|x| x.is_finite() && *x > 0.),
        })
    }
}

pub(crate) async fn minutes(five_days: bool) -> Result<Record, Error> {
    let count = if five_days { 5 } else { 1 };
    let url = format!(
        "https://push2his.eastmoney.com/api/qt/stock/trends2/get?secid=118.AU9999&ndays={count}&fields1=f1,f2,f3,f4,f5,f6,f7,f8,f9,f10,f11,f12,f13&fields2=f51,f52,f53,f54,f55,f56,f57,f58"
    );
    let reply: Envelope = http::get_json(&url).await?;
    reply.record()
}

pub(super) async fn quote() -> Result<Snapshot, Error> {
    let check = RETRY.lock().unwrap().is_none_or(|deadline| deadline <= Instant::now());
    if check {
        match http::get_json::<GoldEnvelope>(QUOTE).await {
            Ok(envelope) => return envelope.snapshot(),
            // A transient transport failure can affect the quote server
            // alone. Respect refusals and throttling on either service.
            Err(http::Error::Connect | http::Error::Timeout | http::Error::Other) => {}
            Err(e) => return Err(e.into()),
        }
    }
    let result = minutes(false).await?.snapshot()?;
    if check {
        *RETRY.lock().unwrap() = Some(Instant::now() + Duration::from_secs(120));
    }
    Ok(result)
}
/// Deterministic Friday-night boundary and short final row for the studio.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn specimen() -> Record {
    let mut sessions = Vec::new();
    for (i, day) in [23, 24, 24, 25, 25, 28, 28, 29, 29].into_iter().enumerate() {
        let night = i % 2 == 0;
        let when = if night { "20:00" } else { "09:00" };
        let (start, _, _) = period(&format!("2026-12-{day} {when}")).unwrap();
        let through = if i == 8 { 108 } else { 390 };
        let mut price = 779.62 + (i as f64 * 1.31).sin() * 2.23;
        let mut seed = i as u32 + 12;
        let mut rand = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            f64::from(seed) / f64::from(u32::MAX)
        };
        let mut minutes = Vec::new();
        for offset in 1..=through {
            if rand() < if night { 0.69 } else { 0.08 } {
                continue;
            }
            price = (price * 100. + (rand() - 0.51) * 34.).round() / 100.;
            let turnover = (rand().powi(4) * 235. + 1.).floor() * price * 10.;
            minutes.push(Minute { offset, price, turnover });
        }
        sessions.push(Session { start, night, minutes, through, complete: through });
    }
    Record { updated: sessions.last().unwrap().start + 108 * 60 - 8, sessions, reference: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(rows: &[&str]) -> Result<Record, Error> {
        serde_json::from_value::<Envelope>(serde_json::json!({
            "rc":0, "data":{"market":118, "code":"AU9999", "preClose":778.90,
            "time":1798545899, "trends":rows}
        }))
        .unwrap()
        .record()
    }

    const START: &str = "2026-12-29 20:00,778.90,778.90,778.90,778.90,0,0.00,0.000";
    const TRADE: &str = "2026-12-29 20:04,773.00,773.00,773.00,773.00,128,989444.00,773.000";
    const LATEST: &str = "2026-12-29 20:05,773.00,775.90,775.90,773.00,82,634150.00,773.140";

    #[test]
    fn carried_prices_cannot_price_a_holding_or_fire_an_alert() {
        assert!(record(&[START]).unwrap().snapshot().is_err());
        let series = record(&[START, TRADE, LATEST]).unwrap();
        let q = series.snapshot().unwrap();
        assert_eq!(q.last, 775.90);
        assert_eq!(q.reference, Some(778.9));
        assert_eq!(q.source_time, Some(1798545899000.));
        assert!(q.intraday && q.high.is_none() && q.low.is_none());
        assert_eq!(series.sessions[0].minutes.len(), 2);
        assert_eq!(series.sessions[0].minutes[0].turnover, 989444.);
        assert_eq!(series.sessions[0].minutes[1].offset, 5);
        assert!(record(&[LATEST, TRADE]).is_err());
        assert!(record(&[LATEST, LATEST]).is_err());
        assert!(record(&[&LATEST.replace("20:05", "20:06")]).is_err());
        assert!(record(&[&LATEST.replace("775.90", "NaN")]).is_err());
        assert!(record(&[&LATEST.replace(",82,", ",0,")]).is_err());
    }

    #[test]
    fn night_minutes_are_not_reinterpreted_as_a_civil_trading_date() {
        let start = period("2026-12-25 20:00").unwrap();
        assert_eq!(period("2026-12-26 02:30"), Some((start.0, true, 390)));
        let day = period("2026-12-28 09:00").unwrap();
        assert_eq!(day.0 - start.0, 61 * 3600);
        assert_eq!(period("2026-12-28 15:30"), Some((day.0, false, 390)));
        for bad in ["2026-12-28 08:59", "2026-02-29 10:00", "2026-12-26 02:31"] {
            assert_eq!(period(bad), None);
        }
    }
}
