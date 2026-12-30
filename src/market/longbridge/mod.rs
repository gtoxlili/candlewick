//! Longbridge: US, Hong Kong and China A-share stocks, through the user's own
//! OpenAPI credentials (see `credentials.rs`).

mod api;
mod proto;
mod service;
mod sessions;
mod stream;

pub use sessions::Sessions;
#[cfg(feature = "test-support")]
pub(crate) use sessions::specimen;

use crate::app::App;
use tokio::sync::{oneshot, watch};

use self::proto::{adjust, cmd, period, trade_session};
use super::{
    BoxFuture, Candidate, Candle, ChartMode, ChartSpec, Error, IntervalSpec, Provider, ProviderId,
    Search, StatsSpan, Trade, clock::Market,
};
use crate::{
    i18n::{self, Locale},
    model::{FeedControl, Instrument},
};

pub struct Longbridge;

struct IntervalDef {
    secs: u32,
    period: i32,
    /// Trades can be bucketed by time alone: every session starts on the
    /// half hour, so candles up to 30 minutes line up with the clock.
    aligned: bool,
    /// Only the regular session counts, as in Longbridge's own daily candles.
    regular_only: bool,
}

const INTERVALS: [IntervalDef; 7] = [
    IntervalDef { secs: 60, period: period::MIN_1, aligned: true, regular_only: false },
    IntervalDef { secs: 300, period: period::MIN_5, aligned: true, regular_only: false },
    IntervalDef { secs: 900, period: period::MIN_15, aligned: true, regular_only: false },
    IntervalDef { secs: 1800, period: period::MIN_30, aligned: true, regular_only: false },
    IntervalDef { secs: 3600, period: period::MIN_60, aligned: false, regular_only: false },
    IntervalDef { secs: 86_400, period: period::DAY, aligned: false, regular_only: true },
    IntervalDef { secs: 604_800, period: period::WEEK, aligned: false, regular_only: true },
];

/// Longbridge's most candles per request.
const MAX_PAGE: usize = 1000;

impl Provider for Longbridge {
    fn id(&self) -> ProviderId {
        ProviderId::Longbridge
    }

    fn instrument_meta(&self, instrument: &Instrument) -> super::InstrumentMeta {
        super::InstrumentMeta {
            asset_id: format!("stock:{}", instrument.symbol),
            asset_class: super::AssetClass::Stock,
            quantity_unit: super::QuantityUnit::Shares,
            price_kind: super::PriceKind::Market,
            usd_conversion: None,
        }
    }

    fn validate(&self, instrument: &mut Instrument) -> Result<(), String> {
        instrument.symbol = instrument.symbol.trim().to_uppercase();
        let invalid = || t!("error.invalidStock", symbol = instrument.symbol);
        let (code, _) = instrument.symbol.rsplit_once('.').ok_or_else(invalid)?;
        let code_ok = !code.is_empty()
            && code.len() <= 12
            && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
        if market_of(&instrument.symbol).is_none() || !code_ok || instrument.base != code {
            return Err(invalid());
        }
        instrument.quote = match market_of(&instrument.symbol).unwrap() {
            Market::Us => "USD",
            Market::Hk => "HKD",
            _ => "CNY",
        }
        .to_owned();
        if let Some(name) = &mut instrument.name {
            *name = name.trim().chars().take(40).collect();
        }
        Ok(())
    }

    fn bare(&self, symbol: &str) -> Option<Instrument> {
        let symbol = symbol.trim().to_uppercase();
        if symbol.is_empty() {
            return None;
        }
        let mut item = Instrument::bare(ProviderId::Longbridge, &symbol);
        // Preserve opaque broker identifiers on the read-only API. Where
        // a market is known, the same validation as search supplies units.
        if let Some(market) = market_of(&symbol)
            && let Some((code, _)) = symbol.rsplit_once('.')
        {
            item.base = code.to_owned();
            if self.validate(&mut item).is_ok() {
                item.decimals = Some(decimals(market, code));
            }
        }
        Some(item)
    }

    fn search<'a>(&'a self, query: &'a str) -> BoxFuture<'a, Search> {
        Box::pin(search(query))
    }

    fn watch(&self, app: App, control: watch::Receiver<FeedControl>) -> BoxFuture<'static, ()> {
        Box::pin(service::run(app, control))
    }

    fn chart_spec(&self, instrument: &Instrument) -> ChartSpec {
        let market = market_of(&instrument.symbol);
        ChartSpec {
            source: ProviderId::Longbridge,
            presentation: super::Presentation::Trading,
            trades: true,
            refresh_secs: 30,
            intervals: INTERVALS
                .iter()
                .map(|i| IntervalSpec {
                    secs: i.secs,
                    mode: ChartMode::Candle,
                    aligned: i.aligned,
                    regular_only: i.regular_only,
                })
                .collect(),
            stats_span: StatsSpan::Today,
            volume_unit: None,
            turnover_unit: instrument.quote.clone(),
            // Daily candles open at the exchange's midnight; labels read its date.
            day_offset: market.map_or(0, |m| m.utc_offset(api::now())),
            // Ten levels at most, and tick sizes that change with the price:
            // nothing worth grouping.
            book_steps: Vec::new(),
            book: true,
            onchain: false,
            link: Some(format!(
                "https://longbridge.com/{}/quote/{}",
                language(),
                instrument.symbol
            )),
        }
    }

    fn history<'a>(
        &'a self,
        instrument: &'a Instrument,
        interval: u32,
        end: Option<f64>,
        limit: usize,
    ) -> BoxFuture<'a, Result<Vec<Candle>, Error>> {
        Box::pin(history(instrument, interval, end, limit))
    }

    fn recent_trades<'a>(
        &'a self,
        instrument: &'a Instrument,
        limit: usize,
    ) -> BoxFuture<'a, Result<Vec<Trade>, Error>> {
        Box::pin(async move {
            let request = proto::TradesRequest {
                symbol: instrument.symbol.clone(),
                count: limit.clamp(1, MAX_PAGE) as i32,
            };
            let response: proto::TradesResponse = service::call(cmd::TRADES, &request).await?;
            let mut trades: Vec<Trade> = response.trades.iter().map(stream::trade).collect();
            trades.sort_by(|a, b| a.time.total_cmp(&b.time).then(a.id.cmp(&b.id)));
            Ok(trades)
        })
    }

    fn stream(
        &self,
        instrument: Instrument,
        stop: oneshot::Receiver<()>,
        events: crate::market::channel::Sender,
    ) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            let closed = events.clone();
            let (_keep, inner_stop) = oneshot::channel();
            tokio::select! {
                _ = stop => {},
                () = closed.closed() => {},
                () = stream::run(instrument, inner_stop, events) => {},
            }
        })
    }
}

/// What the account may see, from the last login.
#[derive(Debug, Clone)]
pub struct Account {
    pub markets: Vec<MarketAccess>,
}

#[derive(Debug, Clone)]
pub struct MarketAccess {
    /// `US`, `HK` or `CN`.
    pub market: &'static str,
    /// Quote packages as Longbridge names them, e.g. `LV1 Real-time Quotes`.
    pub packages: Vec<String>,
    /// Why there are none, as Longbridge puts it.
    pub note: Option<String>,
}

impl Account {
    fn from_profile(profile: &proto::QuoteProfileResponse) -> Self {
        let markets = ["US", "HK", "CN"]
            .into_iter()
            .filter_map(|market| {
                let detail = profile.quote_level_detail.as_ref()?.by_market_code.get(market)?;
                Some(MarketAccess {
                    market,
                    packages: detail.packages.iter().map(|p| p.name.clone()).collect(),
                    note: Some(detail.warning_msg.clone()).filter(|note| !note.is_empty()),
                })
            })
            .collect();
        Self { markets }
    }
}

/// The account, logging in to find out if needed.
pub async fn account() -> Result<Account, Error> {
    service::account().await
}

/// The account as of the last login, if there was one with these credentials.
pub fn last_account() -> Option<Account> {
    service::last_account()
}

/// New credentials make the last login's account meaningless.
pub fn forget_account() {
    service::forget_account();
}

/// What Longbridge calls the app's language, for its site, its names and
/// its messages: it speaks Simplified Chinese and English.
fn language() -> &'static str {
    match i18n::current() {
        Locale::ZhCn => "zh-CN",
        Locale::En | Locale::Ja => "en",
    }
}

/// The market a symbol trades in, by its suffix.
pub fn market_of(symbol: &str) -> Option<Market> {
    match symbol.rsplit_once('.')?.1 {
        "US" => Some(Market::Us),
        "HK" => Some(Market::Hk),
        "SH" | "SZ" => Some(Market::Cn),
        _ => None,
    }
}

async fn search(query: &str) -> Search {
    let symbols = guesses(query);
    if symbols.is_empty() {
        return Search::default();
    }
    let request = proto::MultiSecurityRequest { symbol: symbols };
    match service::call::<_, proto::StaticInfoResponse>(cmd::STATIC_INFO, &request).await {
        Ok(response) => Search {
            candidates: response
                .secu_static_info
                .into_iter()
                .filter_map(candidate)
                .map(|instrument| Candidate { instrument, manual: false, liquidity: None })
                .collect(),
            notes: Vec::new(),
        },
        Err(e) => Search { candidates: Vec::new(), notes: vec![e.to_string()] },
    }
}

/// The symbols a typed code may stand for: letters are US tickers, up to five
/// digits a Hong Kong code, six digits a Shanghai or Shenzhen one.
fn guesses(query: &str) -> Vec<String> {
    let query: String =
        query.trim().to_uppercase().chars().filter(|c| !c.is_whitespace()).collect();
    if query.is_empty() || query.len() > 16 {
        return Vec::new();
    }
    if market_of(&query).is_some() {
        return vec![query];
    }
    if query.chars().all(|c| c.is_ascii_digit()) {
        return match query.len() {
            1..=5 => vec![format!("{}.HK", query.trim_start_matches('0'))]
                .into_iter()
                .filter(|s| s != ".HK")
                .collect(),
            6 => vec![format!("{query}.SH"), format!("{query}.SZ")],
            _ => Vec::new(),
        };
    }
    let ticker = query.starts_with(|c: char| c.is_ascii_alphabetic())
        && query.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
    if ticker { vec![format!("{query}.US")] } else { Vec::new() }
}

fn candidate(info: proto::StaticInfo) -> Option<Instrument> {
    let market = market_of(&info.symbol)?;
    let (code, _) = info.symbol.rsplit_once('.')?;
    // The name in the app's language; Longbridge has no Japanese, and
    // English names read better there than Chinese ones.
    let (preferred, other) = match i18n::current() {
        Locale::ZhCn => (info.name_cn, info.name_en),
        Locale::En | Locale::Ja => (info.name_en, info.name_cn),
    };
    let name = if preferred.is_empty() { other } else { preferred };
    Some(Instrument {
        provider: ProviderId::Longbridge,
        base: code.to_owned(),
        quote: info.currency,
        name: Some(name).filter(|n| !n.is_empty()),
        decimals: Some(decimals(market, code)),
        pinned: false,
        venue: None,
        symbol: info.symbol,
    })
}

/// Price precision by market: cents in the US and for Chinese shares, a
/// tenth of that for Hong Kong quotes and Chinese funds (codes 1… and 5…).
fn decimals(market: Market, code: &str) -> u8 {
    match market {
        Market::Us => 2,
        Market::Hk => 3,
        Market::Cn if code.starts_with(['1', '5']) => 3,
        Market::Cn => 2,
    }
}

async fn history(
    instrument: &Instrument,
    interval: u32,
    end: Option<f64>,
    limit: usize,
) -> Result<Vec<Candle>, Error> {
    let def = INTERVALS
        .iter()
        .find(|i| i.secs == interval)
        .ok_or_else(|| Error::Message(t!("error.unsupportedInterval", seconds = interval)))?;
    let market = market_of(&instrument.symbol)
        .ok_or_else(|| Error::Message(t!("error.invalidStock", symbol = instrument.symbol)))?;
    // US minute candles include the extended sessions, as the menu bar does.
    let sessions = if market == Market::Us && !def.regular_only {
        trade_session::ALL
    } else {
        trade_session::INTRADAY
    };
    let adjust_type = if def.regular_only { adjust::FORWARD } else { adjust::NONE };
    let count = limit.clamp(1, MAX_PAGE) as i32;
    let symbol = instrument.symbol.clone();
    let response: proto::CandlesticksResponse = match end {
        None => {
            let request = proto::CandlesticksRequest {
                symbol,
                period: def.period,
                count,
                adjust_type,
                trade_session: sessions,
            };
            service::call(cmd::CANDLESTICKS, &request).await?
        }
        Some(end) => {
            // Backwards from just before `end`, in the exchange's time.
            let t = market.local(end as i64 - 1);
            let request = proto::HistoryCandlesticksRequest {
                symbol,
                period: def.period,
                adjust_type,
                query_type: 1,
                offset_request: Some(proto::OffsetQuery {
                    direction: 0,
                    date: format!("{:04}{:02}{:02}", t.year, t.month, t.day),
                    minute: format!("{:02}{:02}", t.hour, t.minute),
                    count,
                }),
                trade_session: sessions,
            };
            service::call(cmd::HISTORY_CANDLESTICKS, &request).await?
        }
    };
    let mut candles: Vec<Candle> = response
        .candlesticks
        .iter()
        .map(|c| Candle {
            time: c.timestamp as f64,
            open: decimal(&c.open),
            high: decimal(&c.high),
            low: decimal(&c.low),
            close: decimal(&c.close),
            turnover: super::Turnover::reported(c.turnover.parse().ok()),
            origin: Default::default(),
        })
        // A candle without prices (seen for indexes) can't be drawn.
        .filter(|c| c.low > 0.0 && c.high > 0.0)
        .filter(|c| end.is_none_or(|end| c.time < end))
        .collect();
    candles.sort_by(|a, b| a.time.total_cmp(&b.time));
    candles.dedup_by(|a, b| a.time == b.time);
    Ok(candles)
}

fn decimal(text: &str) -> f64 {
    text.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_symbols_from_codes() {
        assert_eq!(guesses(" aapl "), ["AAPL.US"]);
        assert_eq!(guesses("brk.b"), ["BRK.B.US"]);
        assert_eq!(guesses("00700"), ["700.HK"]);
        assert_eq!(guesses("600519"), ["600519.SH", "600519.SZ"]);
        assert_eq!(guesses("700.hk"), ["700.HK"]);
        assert!(guesses("0").is_empty());
        assert!(guesses("茅台").is_empty());
    }

    #[test]
    fn symbol_only_history_has_a_label_and_the_same_units_as_search() {
        for (symbol, name, quote, decimals) in [
            ("AAPL.US", "AAPL", "USD", 2),
            ("brk.b.us", "BRK.B", "USD", 2),
            ("700.HK", "700", "HKD", 3),
            ("510300.SH", "510300", "CNY", 3),
        ] {
            let item = Longbridge.bare(symbol).unwrap();
            assert_eq!(item.pair_label(), name);
            assert_eq!(item.quote, quote);
            assert_eq!(item.decimals, Some(decimals));
        }
    }

    #[test]
    fn daily_label_keeps_the_exchange_date_on_both_sides_of_dst() {
        let item = Longbridge.bare("AAPL.US").unwrap();
        let mut spec = Longbridge.chart_spec(&item);
        let day = crate::calendar::days_from_civil(2026, 3, 9);
        for season in [-4, -5] {
            spec.day_offset = season * 3600;
            for opening in [4, 5] {
                let epoch = day * 86400 + opening * 3600;
                assert_eq!((epoch + spec.date_offset()).div_euclid(86400), day);
            }
        }
    }

    #[test]
    fn validates_stock_entries() {
        let mut aapl = Instrument {
            provider: ProviderId::Longbridge,
            symbol: "aapl.us".into(),
            base: "AAPL".into(),
            quote: "USD".into(),
            name: Some(" 苹果 ".into()),
            decimals: Some(2),
            pinned: false,
            venue: None,
        };
        assert!(Longbridge.validate(&mut aapl).is_ok());
        assert_eq!((aapl.symbol.as_str(), aapl.name.as_deref()), ("AAPL.US", Some("苹果")));
        aapl.base = "MSFT".into();
        assert!(Longbridge.validate(&mut aapl).is_err());
    }
}
