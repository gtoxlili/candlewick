//! Market data behind one interface, whichever service provides it.
//!
//! A [`Provider`] finds instruments, keeps the menu bar quotes of its
//! watchlist entries current, and serves the chart window: candle history,
//! recent trades and a live stream of trades, order book and day statistics.
//! FeedControl reconciles the shared quotes. Charts subscribe through
//! channel::Pool. Scope special reads such as the Au99.99 daily archive
//! to the lifetime of the study requesting them.

mod binance;
mod bybit;
pub(crate) mod channel;
pub(crate) mod clock;
mod crypto;
pub mod dexscreener;
mod eastmoney;
pub(crate) use eastmoney::{archive, gold};
pub(crate) mod hours;
pub mod longbridge;
mod okx;
#[cfg(test)]
mod public;
pub mod ths;
mod turnover;
pub use turnover::Turnover;

use std::{collections::BTreeMap, future::Future, pin::Pin};

use crate::app::App;
use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, watch};

use self::crypto::account::Account;
use crate::{
    bar,
    credentials::ApiKey,
    http,
    model::{FeedControl, Instrument, Status},
};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderId {
    Binance,
    Bybit,
    Okx,
    Longbridge,
    /// China A-shares, indexes and funds from Tonghuashun (同花顺).
    Ths,
    /// On-chain pools on decentralized exchanges.
    DexScreener,
    /// Public CNY fund NAVs and Shanghai Gold Exchange Au99.99 quotes.
    Eastmoney,
}

impl ProviderId {
    pub const ALL: [Self; 7] = [
        Self::Binance,
        Self::Bybit,
        Self::Okx,
        Self::Longbridge,
        Self::Ths,
        Self::DexScreener,
        Self::Eastmoney,
    ];

    /// The crypto exchanges, one of which the settings pick for every pair
    /// (`Settings::exchange`).
    pub const EXCHANGES: [Self; 3] = [Self::Binance, Self::Bybit, Self::Okx];

    pub fn is_exchange(self) -> bool {
        Self::EXCHANGES.contains(&self)
    }

    /// The prefix of instrument ids.
    pub fn key(self) -> &'static str {
        match self {
            Self::Binance => "binance",
            Self::Bybit => "bybit",
            Self::Okx => "okx",
            Self::Longbridge => "longbridge",
            Self::Ths => "ths",
            Self::DexScreener => "dexscreener",
            Self::Eastmoney => "eastmoney",
        }
    }

    /// As the user knows it, in the app's language.
    pub fn name(self) -> &'static str {
        match self {
            Self::Binance => t!("common.provider.binance"),
            Self::Bybit => t!("common.provider.bybit"),
            Self::Okx => t!("common.provider.okx"),
            Self::Longbridge => t!("common.provider.longbridge"),
            Self::Ths => t!("common.provider.ths"),
            Self::DexScreener => t!("common.provider.dexscreener"),
            Self::Eastmoney => t!("common.provider.eastmoney"),
        }
    }

    pub fn provider(self) -> &'static dyn Provider {
        match self {
            Self::Binance => &binance::Binance,
            Self::Bybit => &bybit::Bybit,
            Self::Okx => &okx::Okx,
            Self::Longbridge => &longbridge::Longbridge,
            Self::Ths => &ths::Ths,
            Self::DexScreener => &dexscreener::DexScreener,
            Self::Eastmoney => &eastmoney::Eastmoney,
        }
    }
}

pub(crate) fn search_sources(exchange: ProviderId) -> impl Iterator<Item = ProviderId> {
    ProviderId::ALL
        .into_iter()
        .filter(move |provider| !provider.is_exchange() || *provider == exchange)
}

/// Every registered source participates in the shared search. Crypto pairs
/// come from the selected exchange; the other sources are independent of it.
pub async fn search(exchange: ProviderId, query: &str) -> Search {
    let searches = search_sources(exchange).map(|provider| provider.provider().search(query));
    let mut all = Search::default();
    for found in futures_util::future::join_all(searches).await {
        all.candidates.extend(found.candidates);
        all.notes.extend(found.notes);
    }
    all
}

/// Keeps the holdings of each exchange with an API key current, for as
/// long as the app runs.
pub fn watch_accounts(app: &App, control: &watch::Receiver<FeedControl>) {
    let (app, control) = (app.clone(), control.clone());
    app.spawn(crypto::account::run::<binance::Binance>(app.clone(), control.clone()));
    app.spawn(crypto::account::run::<bybit::Bybit>(app.clone(), control.clone()));
    app.spawn(crypto::account::run::<okx::Okx>(app.clone(), control));
}

/// Asks `exchange` whether `key` works.
pub async fn check_key(exchange: ProviderId, key: &ApiKey) -> Result<(), Error> {
    match exchange {
        ProviderId::Binance => binance::Binance::check(key).await,
        ProviderId::Bybit => bybit::Bybit::check(key).await,
        ProviderId::Okx => okx::Okx::check(key).await,
        ProviderId::Longbridge
        | ProviderId::Ths
        | ProviderId::DexScreener
        | ProviderId::Eastmoney => {
            Err(Error::Message(t!("error.noApiKey", source = exchange.name())))
        }
    }
}

/// `binance:BTCUSDT`
pub fn instrument_id(provider: ProviderId, symbol: &str) -> String {
    format!("{}:{symbol}", provider.key())
}

pub trait Provider: Send + Sync {
    fn id(&self) -> ProviderId;

    /// Instrument semantics shared by watchlists, holdings and API consumers.
    fn instrument_meta(&self, instrument: &Instrument) -> InstrumentMeta {
        InstrumentMeta {
            asset_id: instrument.id(),
            asset_class: AssetClass::Stock,
            quantity_unit: QuantityUnit::Units,
            price_kind: PriceKind::Market,
            usd_conversion: None,
        }
    }

    /// Normalizes an entry coming from the settings window and checks it.
    fn validate(&self, instrument: &mut Instrument) -> Result<(), String>;

    /// The direct spot pair used when this venue values a balance.
    /// Constructing the symbol does not establish that it is listed.
    fn usdt_pair(&self, _asset: &str) -> Option<Instrument> {
        None
    }

    /// The instrument a symbol alone names, written as the provider writes
    /// it and known by nothing else: all reading market data takes
    /// (`agent::api`). `None` for a symbol that can't be one of its.
    fn bare(&self, symbol: &str) -> Option<Instrument> {
        let symbol = symbol.trim().to_uppercase();
        (!symbol.is_empty()).then(|| Instrument::bare(self.id(), &symbol))
    }

    /// Instruments matching what someone typed, best first, ready to be added
    /// to the watchlist. An empty query may start loading whatever searching
    /// needs, and finds nothing.
    fn search<'a>(&'a self, query: &'a str) -> BoxFuture<'a, Search>;

    /// Frees whatever `search` keeps between calls: the settings window
    /// closed, so nobody is searching.
    fn drop_search_cache(&self) {}

    /// Keeps the quotes and feed status of this provider's watchlist entries
    /// current for as long as the app runs, following `control`.
    fn watch(&self, app: App, control: watch::Receiver<FeedControl>) -> BoxFuture<'static, ()>;

    /// What the chart window offers for `instrument`.
    fn chart_spec(&self, instrument: &Instrument) -> ChartSpec;

    /// Up to `limit` candles of `interval` seconds, oldest first: the latest
    /// ones, whose last is still forming, or those that opened before `end`.
    /// A service that pages smaller returns fewer; none means nothing older.
    fn history<'a>(
        &'a self,
        instrument: &'a Instrument,
        interval: u32,
        end: Option<f64>,
        limit: usize,
    ) -> BoxFuture<'a, Result<Vec<Candle>, Error>>;

    /// The latest trades, oldest first.
    fn recent_trades<'a>(
        &'a self,
        instrument: &'a Instrument,
        limit: usize,
    ) -> BoxFuture<'a, Result<Vec<Trade>, Error>>;

    /// Streams live data for `instrument` into `events` until `stop` fires
    /// (or its sender is dropped), reconnecting on its own meanwhile.
    fn stream(
        &self,
        instrument: Instrument,
        stop: oneshot::Receiver<()>,
        events: crate::market::channel::Sender,
    ) -> BoxFuture<'static, ()>;
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentMeta {
    pub asset_id: String,
    /// What kind of investment it is, which decides what its page shows.
    pub asset_class: AssetClass,
    pub quantity_unit: QuantityUnit,
    pub price_kind: PriceKind,
    pub usd_conversion: Option<Instrument>,
}

/// What an instrument is, as an investor tells them apart: each has its own
/// page, because what matters about it differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AssetClass {
    /// A pair on a crypto exchange: around the clock, a book and a tape.
    Crypto,
    /// A token priced by its on-chain pool: liquidity and swaps, no book.
    Token,
    /// A listed share, in sessions, against yesterday's close.
    Stock,
    /// A fund that trades on an exchange (ETF, LOF), quoted like a share.
    ListedFund,
    /// An index or a sector board: points, not something one holds.
    Index,
    /// An open-ended fund valued once a day at its published NAV.
    Fund,
    /// Physical gold quoted per gram.
    Gold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum QuantityUnit {
    Tokens,
    Shares,
    FundUnits,
    Grams,
    Units,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PriceKind {
    Market,
    Nav { utc_offset: i64 },
}

impl PriceKind {
    /// Civil date encoded at UTC midnight for comparison and formatting.
    /// Never use this as a publication timestamp.
    pub(crate) fn nav_day(self, source_ms: Option<f64>) -> Option<i64> {
        let Self::Nav { utc_offset } = self else { return None };
        let at = source_ms.filter(|t| t.is_finite() && *t > 0.)? as i64 / 1000;
        Some((at + utc_offset).div_euclid(86_400) * 86_400)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error("{0}")]
    Message(String),
}

impl Error {
    /// Private endpoints sometimes echo parts of a request on refusal.
    /// Keep the server’s error number in the endpoint log, but never
    /// repeat the response body or a user-facing explanation there.
    pub(super) fn diagnostic(&self) -> String {
        match self {
            Self::Http(e) => format!("{e:?}"),
            Self::Message(_) => "service refused the request".into(),
        }
    }

    /// The read may well work if asked again: the network or the service
    /// failed, rather than the service answering no (a refused key, a
    /// missing permission), which asking again won't change.
    pub fn transient(&self) -> bool {
        match self {
            Self::Message(_) => false,
            Self::Http(http::Error::Status(status)) => {
                matches!(status, 408 | 429) || *status >= 500 || *status < 400
            }
            Self::Http(_) => true,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Search {
    pub candidates: Vec<Candidate>,
    /// Why results may be missing, e.g. a list that could not be loaded.
    pub notes: Vec<String>,
}

/// A search result: a watchlist entry, not yet pinned.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub instrument: Instrument,
    /// Taken from the typed text because the instrument list was unavailable.
    pub manual: bool,
    /// What a pool holds, in USD: tells the pools of one token apart.
    pub liquidity: Option<f64>,
}

/// What the chart window offers for an instrument: data, not text; the window
/// names it in its own language.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartSpec {
    pub source: ProviderId,
    pub presentation: Presentation,
    /// Whether a trade tape exists, independently of the order book.
    pub trades: bool,
    /// How often provider-bucketed history needs checking, in seconds.
    pub refresh_secs: u32,
    pub intervals: Vec<IntervalSpec>,
    /// What the statistics cover.
    pub stats_span: StatsSpan,
    /// The base asset volume counts in; none for shares.
    pub volume_unit: Option<String>,
    pub turnover_unit: String,
    /// Seconds east of UTC at which daily candles open, for their date labels.
    pub day_offset: i64,
    /// Price steps the order book can be grouped by, finest first; book events
    /// carry it grouped by each. Empty: the book comes as it is.
    pub book_steps: Vec<f64>,
    /// The stream carries an order book. Trade tape availability is independent.
    pub book: bool,
    /// The statistics are a pool's: volume in the quote currency only, with
    /// liquidity, market cap and swap counts beside (`Stats::onchain`).
    pub onchain: bool,
    /// The instrument's page on the provider's website.
    pub link: Option<String>,
}

impl ChartSpec {
    /// A historic US daily candle may open at either 04:00 or 05:00 UTC.
    /// For its calendar label, both openings fall on the correct civil date
    /// at UTC−04. Keep the actual current offset for time and API consumers.
    pub(crate) fn date_offset(&self) -> i64 {
        if self.source == ProviderId::Longbridge && self.day_offset < 0 {
            -4 * 3600
        } else {
            self.day_offset
        }
    }
}

/// The asset's detail view, independent of which provider supplies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Presentation {
    Trading,
    NetAssetValue,
    Commodity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StatsSpan {
    /// The last 24 hours, as crypto counts a day.
    Rolling24h,
    /// The current trading day.
    Today,
    /// Change against the previous published valuation.
    Publication,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervalSpec {
    pub secs: u32,
    /// How the chart first shows it.
    pub mode: ChartMode,
    /// Candles line up with the clock (`time % secs == 0`), so the chart can
    /// bucket trades itself; otherwise new candles come from the provider.
    pub aligned: bool,
    /// Trades outside the regular session don't count.
    pub regular_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartMode {
    Line,
    Candle,
}

/// A completed exchange publication can differ from the feed of a live
/// quote. The optional HTTP response header exposes that distinction
/// without changing the v1 JSON records.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum HistorySource {
    #[default]
    Provider,
    ShanghaiGold,
}

/// Times are epoch seconds, as the chart library takes them.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Candle {
    pub time: f64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    /// Optional venue figures for internal study only. The local v1
    /// candles and history endpoints have a five-field wire contract.
    #[serde(skip)]
    pub turnover: Turnover,
    #[serde(skip)]
    pub origin: HistorySource,
}

/// Statistics over the provider's span (see [`ChartSpec::stats_span`]);
/// `None` where the provider gives none.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub last: f64,
    pub high: Option<f64>,
    pub low: Option<f64>,
    /// In the base asset (see [`ChartSpec::volume_unit`]).
    pub volume: Option<f64>,
    pub turnover: Option<f64>,
    /// Source quotation time in epoch milliseconds; a NAV uses its valuation date.
    pub source_time: Option<f64>,
    pub change: Option<f64>,
    pub change_pct: Option<f64>,
    /// What a pool adds to the picture; none for exchanges and stocks.
    pub onchain: Option<Onchain>,
    /// Latest price from the provider’s intraday minute series.
    #[serde(skip)]
    pub(crate) intraday: bool,
}

/// A pool's standing, over the same span as the rest of the statistics.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Onchain {
    /// USD in the pool.
    pub liquidity: Option<f64>,
    pub market_cap: Option<f64>,
    /// Fully diluted valuation, USD.
    pub fdv: Option<f64>,
    /// Swaps buying and selling the token.
    pub buys: u32,
    pub sells: u32,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Level {
    pub price: f64,
    pub qty: f64,
}

/// Best level first on both sides.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Book {
    pub bids: Vec<Level>,
    pub asks: Vec<Level>,
}

impl Book {
    /// Whether either side has more than one price level: real depth worth a
    /// ladder and an imbalance ratio, rather than a top-of-book quote alone.
    pub fn has_depth(&self) -> bool {
        self.asks.len() > 1 || self.bids.len() > 1
    }
}

/// Exchange aggressor side and stock trade direction are different data.
/// A neutral print is neither an up tick nor a purchase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeDirection {
    Buy,
    Sell,
    Up,
    Down,
    Neutral,
}
impl TradeDirection {
    pub fn from_sell(sell: bool) -> Self {
        if sell { Self::Sell } else { Self::Buy }
    }
    pub fn reversed(self) -> Self {
        match self {
            Self::Buy => Self::Sell,
            Self::Sell => Self::Buy,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::Neutral => Self::Neutral,
        }
    }
    // Keep the established local API's boolean `sell` representation.
    fn sell<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        matches!(self, Self::Sell | Self::Down).serialize(serializer)
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Trade {
    /// Increases with every trade of the instrument. Below 2^53, so a JSON
    /// reader keeps it exact.
    pub id: u64,
    pub price: f64,
    pub qty: f64,
    /// Epoch milliseconds.
    pub time: f64,
    #[serde(rename = "sell", serialize_with = "TradeDirection::sell")]
    pub direction: TradeDirection,
    /// Outside the regular session (US pre-market, post-market, overnight).
    pub extended: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedState {
    Connecting,
    Live,
    Offline,
}

#[derive(Debug, Clone)]
pub enum LiveEvent {
    State {
        state: FeedState,
    },
    Stats {
        stats: Stats,
    },
    /// A stock has distinct clocks, baselines and volumes per session.
    Sessions(std::sync::Arc<longbridge::Sessions>),
    /// The book grouped by each of the chart spec's `book_steps` in turn, or
    /// just the book when there are none.
    Book {
        books: std::sync::Arc<[Book]>,
    },
    /// New trades, oldest first.
    Trades {
        trades: std::sync::Arc<[Trade]>,
    },
    /// A price without a trade behind it (a polled quote): moves the
    /// forming candle, not the trade list. `time` in epoch milliseconds.
    Tick {
        price: f64,
        time: f64,
    },
}

/// Even when watch coalesces a pause and wake into a single change, the
/// socket, pending I/O and the slowest polling deadline must all restart.
#[derive(PartialEq)]
pub(crate) struct Demand {
    symbols: Vec<String>,
    paused: u8,
    epoch: crate::model::AccountEpoch,
}

pub fn wanted(control: &FeedControl, provider: ProviderId) -> Demand {
    Demand {
        symbols: control.symbols.get(&provider).cloned().unwrap_or_default(),
        paused: control.paused,
        epoch: control.chart_epoch(provider),
    }
}

/// Waits until this provider's part of `control` differs from `current`;
/// fails once the app is shutting down.
pub async fn changed(
    control: &mut watch::Receiver<FeedControl>,
    provider: ProviderId,
    current: &Demand,
) -> Result<(), watch::error::RecvError> {
    loop {
        control.changed().await?;
        if &wanted(&control.borrow_and_update(), provider) != current {
            return Ok(());
        }
    }
}

/// Records a provider's feed status for the bar.
pub fn set_status(app: &App, provider: ProviderId, status: Status) {
    {
        let shared = app.shared();
        let mut model = shared.model();
        let feed = model.feeds.entry(provider).or_default();
        if feed.status == status {
            return;
        }
        match status {
            Status::Live => {
                feed.stale = false;
                feed.live_since = Some(std::time::Instant::now());
            }
            // Paused: nothing arrives while asleep, so on wake the prices on
            // screen are old until the stream is live again.
            Status::Retrying { .. }
            | Status::Partial { .. }
            | Status::Paused
            | Status::NoCredentials => feed.stale = true,
            Status::Idle | Status::Connecting => {}
        }
        feed.status = status;
        if status != Status::Live {
            let crate::model::Model { tape, settings, .. } = &mut *model;
            tape.interrupt(&settings.watchlist, Some(provider));
        }
    }
    bar::request_render(app);
    app.notify(crate::app::Topic::Portfolio);
    app.notify(crate::app::Topic::Quotes);
}

/// Every quote consumer reads the same price. Source time, when supplied,
/// is separate from receipt time (notably for daily fund NAVs).
pub fn record_quote(
    model: &mut crate::model::Model,
    id: String,
    mut quote: crate::model::Quote,
    source_time: Option<f64>,
) -> bool {
    let Some(item) = model.quoted_instrument(&id) else { return false };
    if !crate::alerts::valid_price(quote.last) {
        return false;
    }
    quote.time = crate::model::QuoteTime {
        received: crate::portfolio::now_ms(),
        source: source_time,
        recorded_at: Some(std::time::Instant::now()),
        ..quote.time
    };
    // The first quote after a reconnect or a wake renews what was shown,
    // even at the same price: the row stops reading as possibly old.
    let renewed = model.quote_predates_feed(&id, item.provider);
    // A ticker's event clock can advance several times per second with no
    // change to the price. Keep recording it, but wake only the observers of
    // local samples. A different NAV date is itself new information.
    let changed = renewed
        || model.quotes.get(&id).is_none_or(|old| {
            (old.last, old.open, old.session) != (quote.last, quote.open, quote.session)
                || old.range != quote.range
                || old.time.intraday != quote.time.intraday
                || old.time.previous_nav != quote.time.previous_nav
                || (!item.provider.is_exchange() && old.time.source != source_time)
        });
    let visit = model.tape.record(&id, quote);
    model.quotes.insert(id, quote);
    changed || (visit && model.settings.watch_scale.is_some())
}

/// Bound to the connection that started a quote request or subscribed a
/// socket. The caller must not stamp a reply with whichever account happens
/// to be active at delivery time.
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    provider: ProviderId,
    epoch: crate::model::AccountEpoch,
    started: std::time::Instant,
}

impl Origin {
    pub(crate) fn begin(provider: ProviderId, epoch: crate::model::AccountEpoch) -> Self {
        Self { provider, epoch, started: std::time::Instant::now() }
    }
    fn accepts(self, control: &FeedControl, model: &crate::model::Model) -> bool {
        control.paused == 0
            && control.enabled(self.provider)
            && control.chart_epoch(self.provider) == self.epoch
            && model.resumed_at.is_none_or(|since| self.started >= since)
    }
}

/// Records a provider's batch and commits any crossings under the same model lock.
/// A valid repeated quote still counts, including the first quote after a pause.
/// The origin carries the start time and the connection generation. A batch that
/// started before the last resume may carry prices from before the pause,
/// so it must not refresh a stale row, enter a local trace or fire an alert.
pub(crate) fn record_live_quotes(
    app: &App,
    origin: Origin,
    quotes: impl IntoIterator<Item = (String, crate::model::Quote, Option<f64>)>,
) -> bool {
    record_batch(app, origin, quotes, None, || {})
}

/// Each polling round can succeed for one security and fail for another.
/// Keep failures until the same id receives a current price. Unscheduled
/// symbols retain their last successful state through other symbols' retries.
pub(super) fn record_poll(
    app: &App,
    origin: Origin,
    quotes: impl IntoIterator<Item = (String, crate::model::Quote, Option<f64>)>,
    failures: Vec<(String, u64)>,
) -> bool {
    record_batch(app, origin, quotes, Some(failures), || {})
}

fn record_batch(
    app: &App,
    origin: Origin,
    quotes: impl IntoIterator<Item = (String, crate::model::Quote, Option<f64>)>,
    failures: Option<Vec<(String, u64)>>,
    accepted: impl FnOnce(),
) -> bool {
    let shared = app.shared();
    let mut model = shared.model();
    if !origin.accepts(&shared.control.borrow(), &model) {
        return false;
    }
    let Origin { provider, started, .. } = origin;
    accepted();
    let before = model.tape.sample_revision;
    let mut changed = false;
    if let Some(problems) = failures {
        let feed = model.feeds.entry(provider).or_default();
        if feed.status != Status::Live {
            feed.status = Status::Live;
            feed.stale = false;
            feed.live_since = Some(started);
            changed = true;
        }
        for (id, seconds) in problems {
            if model.quoted_instrument(&id).is_some() {
                model.tape.interrupt_one(&id);
                changed |= model.feeds.get_mut(&provider).unwrap().failed.insert(id, seconds)
                    != Some(seconds);
            }
        }
    }
    let evaluate = model.feeds.get(&provider).is_some_and(Feed::accepts_alerts)
        && !model.alerts.armed.is_empty();
    let mut crossings = std::collections::HashMap::new();
    for (id, quote, source_time) in quotes {
        // An older snapshot arriving after a push is neither a crossing
        // nor a new observation. Equal times can still contain corrections.
        if let Some((at, prior)) =
            source_time.zip(model.quotes.get(&id).and_then(|q| q.time.source))
            && at < prior
        {
            continue;
        }
        if !crate::alerts::valid_price(quote.last) {
            continue;
        }
        if let Some(feed) = model.feeds.get_mut(&provider)
            && !feed.failed.is_empty()
        {
            changed |= feed.failed.remove(&id).is_some();
        }
        let alert_id = (evaluate && model.alerts.armed.contains_key(&id)).then(|| id.clone());
        changed |= record_quote(&mut model, id, quote, source_time);
        if let Some(id) = alert_id {
            for (alert_id, trigger) in model.alerts.crossings(&id, model.quotes[&id]) {
                crossings.entry(alert_id.to_owned()).or_insert(trigger);
            }
        }
    }
    if !changed && model.tape.sample_revision != before && app.windows_open() {
        // The ticker is identical. Only windows observing measurements
        // need to learn of the new sample.
        app.notify(crate::app::Topic::Quotes);
    }
    if !crossings.is_empty() {
        match model.alerts.fire(&crate::alerts::path(shared), crossings) {
            Ok(fired) => {
                shared.publish_instruments(&mut model);
                drop(model);
                app.notify(crate::app::Topic::Alerts);
                for alert in fired {
                    crate::alerts::post(app, alert);
                }
            }
            Err(error) => log::warn!("cannot save triggered price alerts: {error}"),
        }
    }
    changed
}

/// Called at each provider's existing coalescing/poll boundary.
pub fn quotes_changed(app: &App) {
    bar::request_render(app);
    app.notify(crate::app::Topic::Quotes);
    if !app.shared().model().manual.entries.is_empty() {
        app.notify(crate::app::Topic::Portfolio);
    }
}

/// Feed status of every provider, by provider.
pub type Feeds = BTreeMap<ProviderId, Feed>;

#[derive(Debug, Clone, Default)]
pub struct Feed {
    pub status: Status,
    /// Prices on screen may be old: set when a connection fails, cleared on
    /// the next successful connection.
    pub stale: bool,
    pub(crate) live_since: Option<std::time::Instant>,
    /// Failed, independently polled instruments and their retry delays.
    pub(crate) failed: BTreeMap<String, u64>,
}

impl Feed {
    pub(crate) fn summary(&self) -> Status {
        if self.status == Status::Live
            && let Some(seconds) = self.failed.values().min()
        {
            Status::Partial { count: self.failed.len(), retry_in_secs: *seconds }
        } else {
            self.status
        }
    }

    pub(crate) fn status_for(&self, id: &str) -> Status {
        if self.status == Status::Live
            && let Some(&retry_in_secs) = self.failed.get(id)
        {
            Status::Partial { count: 1, retry_in_secs }
        } else {
            self.status
        }
    }

    pub(crate) fn available(&self, id: &str) -> bool {
        self.accepts_alerts() && !self.failed.contains_key(id)
    }

    fn accepts_alerts(&self) -> bool {
        self.status == Status::Live && !self.stale
    }
}
