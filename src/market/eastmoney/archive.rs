//! Public Au99.99 closes and, on explicit inspection, settled turnover
//! from the Shanghai Gold Exchange. No last trade or valuation is ever
//! inferred from a daily publication.
use super::{Error, GoldHistory, nav_time};
use crate::{
    calendar, http,
    market::{Candle, HistorySource, Turnover},
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock, time::Duration};
use tokio::{sync::Mutex, time::Instant};

const PRICES: &str = "https://www.sge.com.cn/graph/Dailyhq";
const REPORTS: &str = "https://www.sge.com.cn/sjzx/quotation_daily_new";
const DAY: i64 = 86_400;
const OFFSET: i64 = super::SHANGHAI_OFFSET;

fn bad_data() -> Error {
    Error::Message(t!("error.sourceBadData", source = t!("chart.sge.name")))
}

#[derive(Default)]
struct Archive {
    prices: Vec<Candle>,
    /// Avoid hammering either service while a transport fault persists.
    until: Option<Instant>,
}
static ARCHIVE: LazyLock<Mutex<Archive>> = LazyLock::new(Mutex::default);

#[derive(Deserialize)]
struct Daily {
    /// Order differs from both Eastmoney and the SGE's own daily table.
    time: Vec<(String, f64, f64, f64, f64)>,
}

fn bar(time: &str, open: f64, close: f64, low: f64, high: f64) -> Option<Candle> {
    let time = nav_time(time)? / 1000.;
    if [open, close, low, high].into_iter().any(|p| !p.is_finite() || p <= 0.)
        || low > open.min(close)
        || high < open.max(close)
    {
        return None;
    }
    Some(Candle {
        time,
        open,
        high,
        low,
        close,
        turnover: Turnover::Unknown,
        origin: HistorySource::ShanghaiGold,
    })
}

impl Daily {
    fn valid(self) -> Result<Vec<Candle>, Error> {
        let last = self.time.last().ok_or_else(bad_data)?;
        if bar(&last.0, last.1, last.2, last.3, last.4).is_none() {
            return Err(bad_data());
        }
        let n = self.time.len();
        // Some older closes in the public archive fall outside the
        // printed range. Never "correct" an extreme to fit the close.
        let prices: Vec<_> =
            self.time.into_iter().filter_map(|(d, o, c, l, h)| bar(&d, o, c, l, h)).collect();
        if prices.len() * 100 < n * 98 || prices.windows(2).any(|w| w[0].time >= w[1].time) {
            return Err(bad_data());
        }
        Ok(prices)
    }
}

async fn read_prices() -> Result<Vec<Candle>, Error> {
    let response = http::send(|client| {
        client
            .post(PRICES)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body("instid=Au99.99")
    })
    .await?;
    let data = http::checked(response)?.json::<Daily>().await.map_err(http::Error::from)?;
    data.valid()
}

pub(super) async fn history(
    url: &str,
    end: Option<f64>,
    limit: usize,
) -> Result<Vec<Candle>, Error> {
    let mut archive = ARCHIVE.lock().await;
    if archive.until.is_none_or(|deadline| deadline <= Instant::now()) {
        match http::get_json::<GoldHistory>(url).await {
            Ok(payload) => return payload.history(end, limit),
            // Never change source after a refusal, throttling, a broken
            // schema or an explicit "no data" answer.
            Err(http::Error::Connect | http::Error::Other | http::Error::Timeout) => {}
            Err(e) => return Err(e.into()),
        }
        archive.prices = read_prices().await?;
        archive.until = Some(Instant::now() + Duration::from_secs(150));
    }
    let stop = end
        .map_or(archive.prices.len(), |before| archive.prices.partition_point(|c| c.time < before));
    Ok(archive.prices[stop.saturating_sub(limit)..stop].to_vec())
}

/// The daily table is more precise than the quote service's amount.
/// Never add a rounded figure to a series of exchange figures.
fn report(document: &str) -> Result<Vec<Candle>, Error> {
    let start = document.find("<table class=\"daily_new_table\">").ok_or_else(bad_data)?;
    let (_, tail) = document.split_at(start);
    let end = tail.find("</table>").ok_or_else(bad_data)?;
    let options = roxmltree::ParsingOptions { nodes_limit: 4096, ..Default::default() };
    let table = roxmltree::Document::parse_with_options(&tail[..end + 8], options)
        .map_err(|_| bad_data())?;
    let mut rows = table.descendants().filter(|e| e.has_tag_name("tr"));
    fn cells<'a>(row: roxmltree::Node<'a, '_>) -> Vec<&'a str> {
        row.children()
            .filter(|cell| cell.is_element())
            .map(|cell| cell.text().unwrap_or_default().trim())
            .collect()
    }
    let header = cells(rows.next().ok_or_else(bad_data)?);
    if header.get(..6) != Some(&["日期", "合约", "开盘价", "最高价", "最低价", "收盘价"][..])
        || header.get(8..11) != Some(&["加权平均价", "成交量（kg）", "成交金额（元）"][..])
    {
        return Err(bad_data());
    }
    let mut data = Vec::new();
    for row in rows {
        let fields = cells(row);
        if fields.len() != header.len() || fields[1] != "Au99.99" {
            continue;
        }
        let num = |i: usize| {
            fields[i].parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.).ok_or_else(bad_data)
        };
        let Some(mut point) = bar(fields[0], num(2)?, num(5)?, num(4)?, num(3)?) else {
            continue;
        };
        // The volume column is kg; the price column is CNY per gram.
        let amount = num(10)?;
        let grams = num(9)? * 1000.;
        let mean = amount / grams;
        if (mean - num(8)?).abs() > 0.011 || !(point.low..=point.high).contains(&mean) {
            continue;
        }
        point.turnover = Turnover::spot(Some(grams), Some(amount), None);
        data.push(point);
    }
    Ok(data)
}

/// Daily prices and the publication of totals can be revised separately.
/// Accept only the exact session and matching prices, comparing four
/// fields to well below one tick. Callers control which fields to adopt.
pub(crate) fn matching(c: Candle, reports: &[Candle]) -> Option<Candle> {
    let i = reports.binary_search_by(|v| v.time.total_cmp(&c.time)).ok()?;
    let r = reports[i];
    (r.origin == HistorySource::ShanghaiGold
        && r.turnover.amount().is_some()
        && [c.open - r.open, c.high - r.high, c.low - r.low, c.close - r.close]
            .iter()
            .all(|v| v.abs() < 1e-7))
    .then_some(r)
}

fn date(t: i64) -> String {
    let d = calendar::civil(t + OFFSET);
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

async fn read_table(first: i64, last: i64) -> Result<Vec<Candle>, Error> {
    let url =
        format!("{REPORTS}?start_date={}&end_date={}&inst_ids=Au99.99", date(first), date(last));
    let response = http::checked(http::send(|client| client.get(&url)).await?)?;
    let raw = response.bytes().await.map_err(http::Error::from)?;
    let page = std::str::from_utf8(&raw).map_err(|_| bad_data())?;
    report(page)
}

#[derive(Default)]
struct Settled {
    rows: BTreeMap<i64, Candle>,
    next: Option<Instant>,
}
static SETTLED: LazyLock<Mutex<Settled>> = LazyLock::new(Mutex::default);

/// Supplied only on demand for the selected date range. The public
/// search serves 20 entries per page, supports a month at most, and
/// starts on 2024-01-01. Request at most 20 weekdays per page.
pub(crate) async fn totals(bars: &[Candle]) -> Result<Vec<Candle>, Error> {
    let since = calendar::days_from_civil(2024, 1, 1) * DAY - OFFSET;
    let mut pending =
        bars.iter().map(|c| c.time as i64).filter(|t| *t >= since).collect::<Vec<_>>();
    let mut settled = SETTLED.lock().await;
    pending.retain(|t| !settled.rows.contains_key(t));
    let mut requests = 0;
    while let Some(&last) = pending.last() {
        let offset =
            pending.partition_point(|&t| t < last - 26 * DAY).max(pending.len().saturating_sub(20));
        let first = pending[offset];
        if requests >= 16 || settled.next.is_some_and(|at| at > Instant::now()) {
            break;
        }
        if requests > 0 {
            tokio::time::sleep(Duration::from_millis(230)).await;
        }
        let found = match read_table(first, last).await {
            Ok(page) => page,
            Err(e) => {
                let wait = if let Error::Http(http::Error::Throttled(wait)) = &e {
                    wait.unwrap_or(60).max(60)
                } else {
                    15
                };
                settled.next = Instant::now().checked_add(Duration::from_secs(wait));
                if requests == 0 {
                    return Err(e);
                }
                break;
            }
        };
        for row in found {
            let time = row.time as i64;
            if time >= first && time <= last {
                settled.rows.insert(time, row);
            }
        }
        requests += 1;
        pending.truncate(offset);
    }
    Ok(bars.iter().filter_map(|c| settled.rows.get(&(c.time as i64)).copied()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: &str = r#"
        <table class="daily_new_table">
        <thead><tr><th>日期</th><th>合约</th><th>开盘价</th><th>最高价</th>
          <th>最低价</th><th>收盘价</th><th>涨跌</th><th>涨跌幅</th><th>加权平均价</th>
          <th>成交量（kg）</th><th>成交金额（元）</th></tr></thead>
        <tbody><tr><!-- <td>1</td> -->
          <td>2026-12-28</td><td>Au99.99</td><td>783.00</td><td>785.50</td>
          <td>773.10</td><td>775.94</td><td>-6.31</td><td>-0.81%</td>
          <td>777.14</td><td>8886.78</td><td>6906285289.4</td>
        </tr></tbody></table>"#;

    #[test]
    fn day_report_is_cny_per_gram_and_never_the_international_contract() {
        let rows = report(ROW).unwrap();
        assert_eq!(rows.len(), 1);
        let row = rows[0];
        assert_eq!(date(row.time as i64), "2026-12-28");
        assert_eq!((row.open, row.high, row.low, row.close), (783., 785.5, 773.1, 775.94));
        assert_eq!(row.origin, HistorySource::ShanghaiGold);
        let pending = Candle { turnover: Default::default(), ..row };
        assert!(matching(pending, &rows).is_some());
        for mismatch in [
            Candle { time: pending.time + 86_400., ..pending },
            Candle { open: pending.open + 0.01, ..pending },
            Candle { high: pending.high + 0.01, ..pending },
            Candle { low: pending.low + 0.01, ..pending },
            Candle { close: pending.close + 0.01, ..pending },
        ] {
            assert!(matching(mismatch, &rows).is_none());
        }
        assert!(matching(pending, &[Candle { origin: HistorySource::Provider, ..row }]).is_none());
        assert!(matching(pending, &[pending]).is_none());
        let Turnover::Spot(t) = row.turnover else { panic!("missing kilogram conversion") };
        assert!((t.volume - 8_886_780.).abs() < 1e-6);
        assert_eq!(t.amount, 6_906_285_289.4);
        for invalid in [
            ROW.replace("Au99.99", "iAu99.99"),
            ROW.replace("777.14", "776.24"),
            ROW.replace("8886.78", "8886780"),
            ROW.replace("773.10", "781.10"),
        ] {
            assert!(report(&invalid).unwrap().is_empty());
        }
        assert!(report(&ROW.replace("kg", "g")).is_err());
        assert!(report(&ROW.replace("最高价", "结算价")).is_err());
    }

    #[test]
    fn prices_have_their_own_column_order_and_reject_non_chronological_or_invalid_tails() {
        let raw = r#"{"time":[["2026-12-25",785.53,782.25,778.52,788.0],["2026-12-28",783.0,775.94,773.1,785.5]]}"#;
        let read = |value: &str| serde_json::from_str::<Daily>(value).unwrap().valid();
        let rows = read(raw).unwrap();
        let c = rows[1];
        assert_eq!((c.open, c.close, c.low, c.high), (783., 775.94, 773.1, 785.5));
        assert_eq!(c.turnover.amount(), None);
        for invalid in [
            raw.replace("775.94", "770.45"),
            raw.replace("12-28", "12-25"),
            raw.replace("773.1", "0"),
        ] {
            assert!(read(&invalid).is_err());
        }
    }
}
