//! Typed hithink-finance data. The same code directory resolves saved
//! instruments and serves interactive search without a command per keypress.

use std::{
    collections::BTreeMap,
    sync::{Arc, RwLock},
};

use serde::Deserialize;

use super::{Kind, cli, parse, session};
use crate::market::{Candle, Error, Stats};

const ASSET_TYPES: &str = "a-share,a-share-index,fund-etf,fund-lof";
const PAGE: usize = 10_000;

#[derive(Deserialize)]
struct Ticker {
    thscode: Option<String>,
    name: Option<String>,
    asset_type: String,
}

#[derive(Clone)]
pub struct Found {
    pub symbol: String,
    pub name: Option<String>,
    pub kind: Kind,
}

#[derive(Default)]
pub struct Directory {
    entries: BTreeMap<String, Found>,
}

impl Directory {
    fn add(&mut self, ticker: Ticker) {
        let Some(symbol) = ticker.thscode.as_deref().and_then(parse) else { return };
        let Some(kind) = Kind::of(&ticker.asset_type) else { return };
        self.entries.insert(symbol.clone(), Found { symbol, name: ticker.name, kind });
    }

    pub fn kind(&self, symbol: &str) -> Option<Kind> {
        self.entries.get(symbol).map(|ticker| ticker.kind)
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Found> {
        let query = query.to_uppercase();
        let mut hits = Vec::new();
        for ticker in self.entries.values() {
            let name = ticker.name.as_deref().unwrap_or_default().to_uppercase();
            let rank = if ticker.symbol == query
                || super::code(&ticker.symbol) == query
                || name == query
            {
                0
            } else if ticker.symbol.starts_with(&query) || name.starts_with(&query) {
                1
            } else if name.contains(&query) || ticker.symbol.contains(&query) {
                2
            } else {
                continue;
            };
            hits.push((rank, ticker));
        }
        hits.sort_by_key(|(rank, _)| *rank);
        hits.into_iter().take(limit).map(|(_, entry)| entry.clone()).collect()
    }
}

static DIRECTORY: RwLock<Option<(i64, Arc<Directory>)>> = RwLock::new(None);
static LOADING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn known_kind(symbol: &str) -> Option<Kind> {
    DIRECTORY.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.1.kind(symbol)
}

/// One load per Shanghai date, including Beijing and Tonghuashun boards
/// (the CLI otherwise defaults to Shanghai and Shenzhen).
pub async fn directory() -> Result<Arc<Directory>, Error> {
    let _loading = LOADING.lock().await;
    let day = session::local(session::now()).0;
    if let Some((date, directory)) = &*DIRECTORY.read().unwrap_or_else(|e| e.into_inner())
        && *date == day
    {
        return Ok(directory.clone());
    }
    let mut directory = Directory::default();
    let mut offset = 0;
    loop {
        let rows = cli::read::<Ticker>(&[
            "symbol",
            "list",
            "--asset-type",
            ASSET_TYPES,
            "--exchange",
            "SH,SZ,BJ,TI",
            "--limit",
            &PAGE.to_string(),
            "--offset",
            &offset.to_string(),
        ])
        .await?
        .list();
        let count = rows.len();
        let before = directory.entries.len();
        for ticker in rows {
            directory.add(ticker);
        }
        if count < PAGE {
            break;
        }
        if directory.entries.len() == before {
            return Err(cli::invalid());
        }
        offset += count;
    }
    if directory.entries.is_empty() {
        return Err(cli::invalid());
    }
    let directory = Arc::new(directory);
    *DIRECTORY.write().unwrap_or_else(|e| e.into_inner()) = Some((day, directory.clone()));
    Ok(directory)
}

#[derive(Deserialize)]
struct Row {
    thscode: Option<String>,
    last_price: Option<f64>,
    prev_price: Option<f64>,
    high_price: Option<f64>,
    low_price: Option<f64>,
    volume: Option<f64>,
    turnover: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub last: f64,
    pub prev_close: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub volume: Option<f64>,
    pub turnover: Option<f64>,
    /// Latest upstream time for the batch, in epoch milliseconds.
    pub time: Option<f64>,
}

impl Snapshot {
    pub fn stats(self) -> Stats {
        Stats {
            last: self.last,
            high: self.high,
            low: self.low,
            volume: self.volume,
            turnover: self.turnover,
            source_time: self.time,
            change: self.prev_close.map(|prev| self.last - prev),
            change_pct: self.prev_close.and_then(|prev| crate::portfolio::pct(self.last, prev)),
            intraday: false,
            onchain: None,
        }
    }
}

impl Row {
    fn snapshot(self, time: Option<f64>) -> Option<Snapshot> {
        let positive = |value: Option<f64>| value.filter(|v| *v > 0.0);
        let prev_close = positive(self.prev_price);
        Some(Snapshot {
            last: positive(self.last_price).or(prev_close)?,
            prev_close,
            high: positive(self.high_price),
            low: positive(self.low_price),
            volume: self.volume.filter(|v| *v >= 0.0),
            turnover: self.turnover.filter(|v| *v >= 0.0),
            time,
        })
    }
}

/// One batch of one kind. Funds (ETF and LOF together) take the singular
/// option even for a comma-separated list.
pub async fn snapshots(domain: &str, symbols: &[&str]) -> Result<Vec<(String, Snapshot)>, Error> {
    let option = if domain == "fund" { "--thscode" } else { "--thscodes" };
    let rows = cli::read::<Row>(&[domain, "snapshot", option, &symbols.join(",")]).await?;
    let timestamp = rows.timestamp.filter(|t| *t > 0).map(|t| t as f64);
    Ok(rows
        .list()
        .into_iter()
        .filter_map(|row| {
            let symbol = parse(row.thscode.as_deref()?)?;
            if !symbols.contains(&symbol.as_str()) {
                return None;
            }
            Some((symbol, row.snapshot(timestamp)?))
        })
        .collect())
}

#[derive(Deserialize)]
struct Bar {
    date_ms: i64,
    open_price: Option<f64>,
    high_price: Option<f64>,
    low_price: Option<f64>,
    close_price: Option<f64>,
    turnover: Option<f64>,
}

/// Daily candles of a code from `start` to `end` (epoch milliseconds, both
/// included), oldest first, each at its day's midnight in Shanghai. Shares
/// come forward-adjusted, which Tonghuashun does by taking dividends off:
/// far enough back the prices turn negative, and those days are left out.
/// Funds come forward-adjusted too, indexes as they are; LOFs have none.
pub async fn daily(kind: Kind, symbol: &str, start: i64, end: i64) -> Result<Vec<Candle>, Error> {
    if kind == Kind::Lof {
        return Ok(Vec::new());
    }
    let (start, end) = (start.to_string(), end.to_string());
    let mut args =
        vec![kind.domain(), "history", "--thscode", symbol, "--start-ms", &start, "--end-ms", &end];
    if kind == Kind::Stock {
        args.extend(["--adjust", "forward"]);
    }
    let bars = cli::read::<Bar>(&args).await?;
    let mut candles: Vec<Candle> = bars
        .list()
        .into_iter()
        .filter_map(|bar| {
            let candle = Candle {
                time: (bar.date_ms / 1000) as f64,
                open: bar.open_price?,
                high: bar.high_price?,
                low: bar.low_price?,
                close: bar.close_price?,
                turnover: crate::market::Turnover::reported(bar.turnover),
                origin: Default::default(),
            };
            let drawable =
                [candle.open, candle.high, candle.low, candle.close].iter().all(|p| *p > 0.0);
            drawable.then_some(candle)
        })
        .collect();
    candles.sort_by(|a, b| a.time.total_cmp(&b.time));
    candles.dedup_by(|a, b| a.time == b.time);
    Ok(candles)
}

#[derive(Deserialize)]
struct TradingDay {
    date_ms: i64,
}

/// The days Shanghai traded or trades on, from a year ago through today,
/// as the epoch milliseconds of their midnight.
pub async fn trading_days() -> Result<Vec<i64>, Error> {
    let days = cli::read::<TradingDay>(&["market", "calendar"]).await?;
    Ok(days.list().into_iter().map(|day| day.date_ms).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_separates_share_index_and_fund_and_skips_unquotable_markets() {
        let mut directory = Directory::default();
        for (code, name, kind) in [
            ("000001.SZ", "平安银行", "a-share"),
            ("000001.SH", "上证指数", "a-share-index"),
            ("885525.TI", "板块", "a-share-index"),
            ("510300.SH", "沪深300ETF", "fund-etf"),
            ("000510.CSI", "中证A500", "a-share-index"),
        ] {
            directory.add(Ticker {
                thscode: Some(code.into()),
                name: Some(name.into()),
                asset_type: kind.into(),
            });
        }
        assert_eq!(directory.search("000001", 8).len(), 2);
        assert_eq!(directory.search("平安", 8)[0].kind, Kind::Stock);
        assert_eq!(directory.search("300etf", 8)[0].kind, Kind::Etf);
        assert_eq!(directory.search("885525.ti", 8)[0].symbol, "885525.TI");
        assert!(directory.search("中证A500", 8).is_empty());
    }

    #[test]
    fn snapshot_distinguishes_missing_values_and_carries_upstream_time() {
        let read =
            |json| serde_json::from_str::<Row>(json).unwrap().snapshot(Some(1_797_665_808_000.));
        let row = read(r#"{"last_price":1516.44,"prev_price":1486.4,"volume":3347004}"#).unwrap();
        assert_eq!(row.stats().source_time, Some(1_797_665_808_000.));
        assert_eq!(row.volume, Some(3_347_004.));
        assert_eq!(row.turnover, None);
        assert_eq!(read(r#"{"last_price":123}"#).unwrap().stats().change_pct, None);
        let before_open = read(r#"{"last_price":0,"prev_price":1355.9,"high_price":0}"#).unwrap();
        assert_eq!((before_open.last, before_open.high), (1355.9, None));
        assert!(read(r#"{"last_price":null,"prev_price":null}"#).is_none());
    }
}
