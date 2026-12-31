//! Settings, live quotes and feed status, shared by the feed tasks, the bar
//! renderer and the windows' API (`api.rs`).

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, atomic::AtomicBool},
};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::{
    credentials::Credentials,
    i18n::Language,
    market::{self, Feeds, ProviderId},
    portfolio,
};

pub const MAX_INSTRUMENTS: usize = 30;

/// A watchlist entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instrument {
    pub provider: ProviderId,
    /// The provider's symbol, e.g. `BTCUSDT`.
    pub symbol: String,
    /// Crypto: the base asset (`BTC`). Stocks: the code (`AAPL`, `700`).
    pub base: String,
    /// Crypto: the quote asset (`USDT`). Stocks: the currency.
    pub quote: String,
    /// A stock's name, e.g. 腾讯控股.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Decimals of the tick size. `None` falls back to a magnitude rule.
    #[serde(default)]
    pub decimals: Option<u8>,
    /// Shown in the bar (the menu bar, the taskbar), not only in the
    /// dropdown. At most one entry is.
    #[serde(default)]
    pub pinned: bool,
    /// Where a pool trades: its chain and DEX, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub venue: Option<Venue>,
}

/// Where an on-chain pool trades.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Venue {
    /// `Solana`, `BNB Chain`
    pub chain: String,
    /// `Raydium`, `Uniswap`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dex: Option<String>,
}

impl Instrument {
    pub fn metadata(&self) -> market::InstrumentMeta {
        self.provider.provider().instrument_meta(self)
    }

    fn preset(base: &str, pinned: bool) -> Self {
        Self {
            provider: ProviderId::Binance,
            symbol: format!("{base}USDT"),
            base: base.to_owned(),
            quote: "USDT".to_owned(),
            name: None,
            decimals: Some(2),
            pinned,
            venue: None,
        }
    }

    /// An instrument known by its symbol alone (see `Provider::bare`).
    pub fn bare(provider: ProviderId, symbol: &str) -> Self {
        Self {
            provider,
            symbol: symbol.to_owned(),
            base: String::new(),
            quote: String::new(),
            name: None,
            decimals: None,
            pinned: false,
            venue: None,
        }
    }

    /// `binance:BTCUSDT`: how windows and menus refer to it.
    pub fn id(&self) -> String {
        market::instrument_id(self.provider, &self.symbol)
    }

    /// The bar's name for it: `BTC` for USD-like quotes, `ETH/BTC`
    /// otherwise; a pool's token; US tickers as they are, other stocks by
    /// name.
    pub fn short_label(&self) -> String {
        if self.base.is_empty() {
            return self.symbol.clone();
        }
        if self.provider.is_exchange() {
            return if is_usd_like(&self.quote) { self.base.clone() } else { self.pair_label() };
        }
        if self.provider == ProviderId::DexScreener {
            return self.base.clone();
        }
        match &self.name {
            Some(name) if !self.symbol.ends_with(".US") => name.clone(),
            _ => self.base.clone(),
        }
    }

    /// `BTC/USDT`; a pool's token and chain: `$WIF · Solana`; a stock's
    /// name and code: `苹果 AAPL`, `腾讯控股 700`.
    pub fn pair_label(&self) -> String {
        if self.base.is_empty() {
            return self.symbol.clone();
        }
        if self.provider.is_exchange() {
            return format!("{}/{}", self.base, self.quote);
        }
        if self.provider == ProviderId::DexScreener {
            return match &self.venue {
                Some(venue) => format!("{} · {}", self.base, venue.chain),
                None => self.base.clone(),
            };
        }
        match &self.name {
            Some(name) => format!("{name} {}", self.base),
            None => self.base.clone(),
        }
    }

    /// The venue next to a pair. A DEX can have several pools on one
    /// chain, even with the same token symbols.
    pub fn source_label(&self) -> String {
        if self.provider == ProviderId::DexScreener
            && let Some((_, address)) = self.symbol.split_once('/')
        {
            let dex = self.venue.as_ref().and_then(|v| v.dex.as_deref()).unwrap_or("DEX");
            let tail =
                address.chars().skip(address.chars().count().saturating_sub(6)).collect::<String>();
            return format!("{dex} · …{tail}");
        }
        self.provider.name().to_owned()
    }

    pub fn quote_label(&self) -> String {
        format!("{} · {}", self.pair_label(), self.source_label())
    }

    /// Name a quote in a compact set (ticker, comparison or legend).
    /// Add only the fields needed to tell the selected markets apart.
    pub fn compact_label<'a>(&self, items: impl IntoIterator<Item = &'a Instrument>) -> String {
        let (name, venue) = self.compact_parts(items);
        if let Some(source) = venue { format!("{name} · {source}") } else { name }
    }

    pub fn compact_parts<'a>(
        &self,
        items: impl IntoIterator<Item = &'a Instrument>,
    ) -> (String, Option<String>) {
        let mut venue = false;
        let mut quote = false;
        let mut same_chain = false;
        for other in items {
            if self.base != other.base
                || (self.provider == other.provider && self.symbol == other.symbol)
            {
                continue;
            }
            venue |= self.provider != other.provider || self.provider == ProviderId::DexScreener;
            quote |= self.provider.is_exchange()
                && other.provider.is_exchange()
                && self.quote != other.quote;
            same_chain |= self.provider == ProviderId::DexScreener
                && self.provider == other.provider
                && self.symbol.split_once('/').map(|p| p.0)
                    == other.symbol.split_once('/').map(|p| p.0);
        }
        let name = if quote { self.pair_label() } else { self.short_label() };
        let source = venue.then(|| {
            if self.provider == ProviderId::DexScreener
                && !same_chain
                && let Some(v) = &self.venue
            {
                return v.chain.clone();
            }
            self.source_label()
        });
        (name, source)
    }

    /// The dropdown row's name and the dimmed part after it: `BTC` `/USDT`,
    /// `$WIF` ` Solana`, `AAPL` ` 苹果`, `腾讯控股` ` 700`.
    pub fn row_label(&self) -> (String, String) {
        if self.base.is_empty() {
            return (self.symbol.clone(), String::new());
        }
        if self.provider.is_exchange() {
            return (self.base.clone(), format!("/{}", self.quote));
        }
        if self.provider == ProviderId::DexScreener {
            let chain = self.venue.as_ref().map(|v| format!(" {}", v.chain)).unwrap_or_default();
            return (self.base.clone(), chain);
        }
        let short = self.short_label();
        let other = if short == self.base { self.name.clone() } else { Some(self.base.clone()) };
        (short, other.map(|other| format!(" {other}")).unwrap_or_default())
    }
}

fn is_usd_like(quote: &str) -> bool {
    matches!(quote, "USDT" | "USDC" | "FDUSD" | "USD1" | "TUSD" | "BUSD" | "USD" | "U")
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColorScheme {
    #[default]
    GreenUp,
    RedUp,
}

/// Fixed symmetric range for the optional per-watchlist strip. A change
/// to the range never changes the underlying reference price.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WatchScale {
    Tenth,
    Half,
    One,
    Five,
}

impl WatchScale {
    pub const CHOICES: [Option<Self>; 5] =
        [None, Some(Self::Tenth), Some(Self::Half), Some(Self::One), Some(Self::Five)];

    pub fn limit(self) -> f64 {
        match self {
            Self::Tenth => 0.1,
            Self::Half => 0.5,
            Self::One => 1.,
            Self::Five => 5.,
        }
    }

    pub fn label(self) -> String {
        format!("±{}%", self.limit())
    }
}

/// Decimals of a tick size past this are taken as unknown; exchanges quote no
/// finer than 10^-13.
const MAX_DECIMALS: u8 = 18;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub fn dark(self, system: bool) -> bool {
        match self {
            Self::System => system,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Display unit for portfolio values, independent of market quote units.
    pub currency: crate::currency::Currency,
    /// Fold fully valued assets below this many USD. Zero shows every asset.
    pub hide_below_usd: u32,
    /// Use the official CLI’s current Tonghuashun session.
    pub ths_enabled: bool,
    pub watchlist: Vec<Instrument>,
    pub show_symbol: bool,
    pub show_change: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watch_scale: Option<WatchScale>,
    /// The bar shows the total holdings instead of a pinned entry (which is
    /// then unpinned: the bar shows one thing).
    pub holdings_in_bar: bool,
    pub color_scheme: ColorScheme,
    pub appearance: Appearance,
    /// Cover balances on surfaces the user opens while working elsewhere.
    pub cover_balances: bool,
    /// Check for, download and apply updates on its own (`update.rs`).
    pub auto_update: bool,
    /// AI agents may read data and maintain manual holdings (`agent`).
    pub agent_access: bool,
    /// What the app speaks (`i18n`).
    pub language: Language,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            currency: crate::currency::Currency::default(),
            hide_below_usd: 1,
            ths_enabled: false,
            watchlist: vec![
                Instrument::preset("BTC", true),
                Instrument::preset("ETH", false),
                Instrument::preset("SOL", false),
            ],
            show_symbol: true,
            show_change: false,
            watch_scale: None,
            holdings_in_bar: false,
            color_scheme: ColorScheme::GreenUp,
            appearance: Appearance::System,
            cover_balances: false,
            auto_update: true,
            agent_access: false,
            language: Language::System,
        }
    }
}

impl Settings {
    /// Offer three different market clocks on first launch, without any
    /// account, holding or synthetic quotes. Keep this distinct from field
    /// defaults: an omitted watch_scale in a saved profile means "off".
    pub(crate) fn first_run() -> Self {
        let mut settings = Self { watch_scale: Some(WatchScale::One), ..Self::default() };
        let source = ProviderId::Eastmoney.provider();
        for (symbol, name) in [("118.AU9999", "Au99.99"), ("150.110022", "易方达消费行业股票")]
        {
            let mut item = source.bare(symbol).expect("public watchlist instrument");
            item.name = Some(name.into());
            settings.watchlist.push(item);
        }
        settings
    }

    pub fn validated(mut self) -> Result<Self, String> {
        if self.watchlist.len() > MAX_INSTRUMENTS {
            return Err(t!("error.watchlistFull", max = MAX_INSTRUMENTS));
        }
        let mut seen = HashSet::new();
        for instrument in &mut self.watchlist {
            instrument.provider.provider().validate(instrument)?;
            if instrument.decimals.is_some_and(|d| d > MAX_DECIMALS) {
                instrument.decimals = None;
            }
            if !seen.insert(instrument.id()) {
                return Err(t!("error.duplicate", symbol = instrument.symbol));
            }
        }
        if self.watchlist.iter().filter(|instrument| instrument.pinned).count() > 1 {
            return Err(t!("error.onePinned").to_owned());
        }
        if self.holdings_in_bar {
            for instrument in &mut self.watchlist {
                instrument.pinned = false;
            }
        }
        Ok(self)
    }

    /// Avoid repeating the same venue down a single-source list.
    pub(crate) fn show_source(&self, item: &Instrument) -> bool {
        self.watchlist.iter().any(|other| {
            if item.provider == ProviderId::DexScreener {
                item.provider == other.provider
                    && item.base == other.base
                    && item.symbol != other.symbol
            } else {
                item.provider != other.provider
                    && ((item.provider.is_exchange() && other.provider.is_exchange())
                        || item.symbol == other.symbol)
            }
        })
    }

    /// The entry shown in the bar, if any.
    pub fn pinned(&self) -> Option<&Instrument> {
        self.watchlist.iter().find(|instrument| instrument.pinned)
    }

    pub fn instrument(&self, id: &str) -> Option<&Instrument> {
        self.watchlist.iter().find(|instrument| instrument.id() == id)
    }

    /// What each provider streams: the symbol sets only, order and flags don't matter.
    pub fn symbols(&self) -> BTreeMap<ProviderId, Vec<String>> {
        let mut symbols: BTreeMap<ProviderId, Vec<String>> = BTreeMap::new();
        for instrument in &self.watchlist {
            symbols.entry(instrument.provider).or_default().push(instrument.symbol.clone());
        }
        for list in symbols.values_mut() {
            list.sort();
        }
        symbols
    }
}

/// Only a missing configuration starts a new watchlist.
pub fn load(path: &Path) -> Settings {
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<Settings>(&bytes) {
            Ok(settings) => settings.validated().unwrap_or_default(),
            Err(e) => {
                log::warn!("settings file unreadable, using defaults: {e}");
                Settings::default()
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Settings::first_run(),
        Err(e) => {
            log::warn!("cannot read settings: {e}");
            Settings::default()
        }
    }
}

pub(crate) fn preserve_unreadable(
    path: &Path,
    valid: impl FnOnce(&[u8]) -> bool,
) -> io::Result<()> {
    match fs::read(path) {
        Ok(data) if valid(&data) => Ok(()),
        Ok(_) => Err(io::Error::new(io::ErrorKind::InvalidData, t!("error.originalProtected"))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Writes through a temp file so a crash never leaves half a JSON document.
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    // A corrupt file loads into a usable default window. That window may
    // not replace the only copy of the user's settings on the next edit.
    preserve_unreadable(path, |data| {
        serde_json::from_slice::<Settings>(data).ok().and_then(|old| old.validated().ok()).is_some()
    })?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    fs::rename(&tmp, path)
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Quote {
    pub last: f64,
    /// Reference price (24h ago, previous close or previous NAV); zero when unknown.
    pub open: f64,
    /// The range delivered together with this specific price and session.
    /// Its endpoints are not local observations or a guessed opening candle.
    pub range: Option<PriceRange>,
    /// Set outside the regular session (US stocks).
    pub session: Option<Session>,
    pub time: QuoteTime,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PriceRange {
    pub low: f64,
    pub high: f64,
}

impl PriceRange {
    pub fn new(low: f64, last: f64, high: f64) -> Option<Self> {
        (0. < low && low <= last && last <= high && high.is_finite()).then_some(Self { low, high })
    }
    pub fn from_stats(stats: crate::market::Stats) -> Option<Self> {
        Self::new(stats.low?, stats.last, stats.high?)
    }
    pub fn fraction(self, price: f64) -> Option<f64> {
        if self.high > self.low && (self.low..=self.high).contains(&price) {
            Some((price - self.low) / (self.high - self.low))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Session {
    Pre,
    Post,
    Overnight,
}

impl Session {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pre => t!("session.pre"),
            Self::Post => t!("session.post"),
            Self::Overnight => t!("session.overnight"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    /// Nothing to stream.
    Idle,
    Paused,
    #[default]
    Connecting,
    Live,
    /// Only some polled symbols failed. Their last prices are not current.
    Partial {
        count: usize,
        retry_in_secs: u64,
    },
    /// The connection failed; the next attempt is this far off.
    Retrying {
        retry_in_secs: u64,
    },
    /// Waits for the user to enter credentials; not retried.
    NoCredentials,
}

impl Status {
    /// Short line under the watchlist in the dropdown; empty (hidden) while
    /// live. `source` names the provider.
    pub fn caption(self, source: &str) -> String {
        match self {
            Self::Idle | Self::Live => String::new(),
            Self::Paused => t!("status.paused").to_owned(),
            Self::Connecting => t!("status.connecting", source = source),
            Self::Partial { count, retry_in_secs } => {
                t!("status.partial", source = source, count = count, seconds = retry_in_secs)
            }
            Self::Retrying { retry_in_secs } => {
                t!("status.retrying", source = source, seconds = retry_in_secs)
            }
            Self::NoCredentials if crate::app::PREVIEW => t!("status.preview", source = source),
            Self::NoCredentials => t!("status.noCredentials", source = source),
        }
    }
}

/// What the feed tasks need to know: which symbols, whether to run at all,
/// and the credentials to log in with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedControl {
    pub symbols: BTreeMap<ProviderId, Vec<String>>,
    /// Bit set of reasons the machine is not being looked at (see `platform::Pause`).
    pub paused: u8,
    pub credentials: Credentials,
    account_epoch: BTreeMap<ProviderId, u64>,
    ths_enabled: bool,
    connection_epoch: u64,
    /// The holdings window is open: holdings refresh often.
    pub holdings_open: bool,
    /// Manual records also need portfolio display exchange rates.
    pub manual_holdings: bool,
    /// Goes up when someone is about to look at the holdings (the dropdown
    /// opened), so old ones refresh.
    pub holdings_wanted: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AccountEpoch {
    pub identity: u64,
    connection: u64,
}

/// Closed history and quote streams share the same source boundary.
/// Link interruptions do not revoke a completed reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceAccess {
    pub enabled: bool,
    revision: u64,
}

impl FeedControl {
    pub(crate) fn access(&self, provider: ProviderId) -> SourceAccess {
        SourceAccess {
            enabled: self.enabled(provider),
            revision: self.chart_epoch(provider).identity,
        }
    }

    pub(crate) fn enabled(&self, provider: ProviderId) -> bool {
        match provider {
            ProviderId::Ths => self.ths_enabled,
            ProviderId::Longbridge => self.credentials.longbridge.is_some(),
            _ => true,
        }
    }

    pub(crate) fn chart_epoch(&self, provider: ProviderId) -> AccountEpoch {
        let mut epoch = self.account_epoch(provider);
        // Public exchange sockets are independent of private wallets.
        if provider.is_exchange() {
            epoch.identity = 0;
        }
        epoch
    }

    pub(crate) fn account_epoch(&self, provider: ProviderId) -> AccountEpoch {
        AccountEpoch {
            identity: self.account_epoch.get(&provider).copied().unwrap_or_default(),
            connection: self.connection_epoch,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct QuoteTime {
    pub(crate) intraday: bool,
    /// Source valuation date of the previous published NAV. Never infer
    /// this from the weekday or the current date.
    pub(crate) previous_nav: Option<f64>,
    pub received: f64,
    pub source: Option<f64>,
    pub(crate) recorded_at: Option<std::time::Instant>,
}

fn feed_symbols(
    settings: &Settings,
    manual: &crate::manual::Store,
    alerts: &crate::alerts::Store,
) -> BTreeMap<ProviderId, Vec<String>> {
    let mut symbols = settings.symbols();
    for instrument in manual.instruments.values().chain(alerts.armed.values()) {
        symbols.entry(instrument.provider).or_default().push(instrument.symbol.clone());
    }
    for list in symbols.values_mut() {
        list.sort();
        list.dedup();
    }
    symbols
}

pub struct Model {
    pub settings: Settings,
    pub exchange_rates: crate::currency::ExchangeRates,
    /// By instrument id.
    pub quotes: HashMap<String, Quote>,
    pub(crate) tape: crate::tape::Tape,
    pub(crate) valuations: crate::valuation::Journal,
    pub feeds: Feeds,
    /// Holdings of each exchange with an API key.
    pub accounts: BTreeMap<ProviderId, portfolio::Account>,
    pub manual: crate::manual::Store,
    pub(crate) alerts: crate::alerts::Store,
    /// The last resume invalidates cached readings and in-flight requests.
    pub(crate) resumed_at: Option<std::time::Instant>,
}

impl Model {
    fn invalidate_source(&mut self, provider: ProviderId, enabled: bool) {
        // Preserve the last known price for display, but it is no longer
        // eligible for an alert, a fresh mark or a new reference price.
        if let Some(feed) = self.feeds.get_mut(&provider) {
            feed.stale = true;
            feed.failed.clear();
            feed.status = if enabled { Status::Connecting } else { Status::NoCredentials };
        }
        self.tape.interrupt(&self.settings.watchlist, Some(provider));
    }

    pub fn portfolio(&self) -> portfolio::Portfolio {
        self.portfolio_in(self.settings.currency)
    }

    /// A workspace can temporarily inspect another unit without changing
    /// the menu, the agent API or the saved preference. Always start in USD.
    pub fn portfolio_in(&self, currency: crate::currency::Currency) -> portfolio::Portfolio {
        let prices = self.manual_prices();
        portfolio::Portfolio::of(
            &self.accounts,
            self.manual.entries.iter().map(|entry| entry.valued(&prices)),
            self.manual.error.as_deref(),
        )
        .converted(self.exchange_rates.valuation(currency))
    }

    pub fn symbols(&self) -> BTreeMap<ProviderId, Vec<String>> {
        feed_symbols(&self.settings, &self.manual, &self.alerts)
    }

    pub fn has_holdings(&self) -> bool {
        !self.accounts.is_empty() || !self.manual.entries.is_empty()
    }

    /// Includes triggered alerts so their notifications can still open charts.
    pub fn instrument(&self, id: &str) -> Option<&Instrument> {
        self.quoted_instrument(id).or_else(|| self.alerts.instrument(id))
    }

    pub(crate) fn quoted_instrument(&self, id: &str) -> Option<&Instrument> {
        self.settings
            .instrument(id)
            .or_else(|| self.manual.instruments.get(id))
            .or_else(|| self.alerts.armed.get(id))
    }

    /// Whether the quote of `id` arrived before its feed last came back
    /// (a reconnect, a wake): the feed may be live again while this price is
    /// still the one from before.
    pub fn quote_predates_feed(&self, id: &str, provider: ProviderId) -> bool {
        let since = self.feeds.get(&provider).and_then(|feed| feed.live_since);
        self.quotes.get(id).is_some_and(|quote| {
            quote.time.recorded_at < since || quote.time.recorded_at < self.resumed_at
        })
    }

    pub fn manual_prices(&self) -> crate::manual::Prices<'_> {
        crate::manual::Prices {
            quotes: &self.quotes,
            feeds: &self.feeds,
            rates: &self.exchange_rates,
            resumed: self.resumed_at,
        }
    }
}

pub struct Shared {
    model: Mutex<Model>,
    pub control: watch::Sender<FeedControl>,
    pub render_pending: AtomicBool,
    pub settings_path: PathBuf,
    credentials: Mutex<Credentials>,
    credentials_path: PathBuf,
}

impl Shared {
    pub(crate) fn set_paused(&self, bit: u8, paused: bool) {
        // Serialize a pause with alert evaluation on the feed thread.
        let mut model = self.model();
        if paused {
            let Model { tape, settings, .. } = &mut *model;
            tape.interrupt(&settings.watchlist, None);
        }
        self.control.send_if_modified(|control| {
            let before = control.paused;
            if paused {
                control.paused |= bit;
            } else {
                control.paused &= !bit;
            }
            if before == 0 && control.paused != 0 {
                // A quick sleep and wake can be coalesced into a single watch
                // update. Invalidate in-flight replies even in that case.
                control.connection_epoch = control.connection_epoch.wrapping_add(1);
                for h in model.accounts.values_mut().filter_map(|a| a.holdings.as_mut()) {
                    h.interrupt();
                }
            }
            if before != 0 && control.paused == 0 {
                model.resumed_at = Some(std::time::Instant::now());
            }
            control.paused != before
        });
    }

    /// Serialize changes to instruments and publication of their subscriptions.
    /// The model lock remains held until the matching control state is visible.
    pub fn update_instruments<T, E>(
        &self,
        update: impl FnOnce(&mut Model) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut model = self.model();
        let result = update(&mut model)?;
        self.publish_instruments(&mut model);
        Ok(result)
    }

    /// Publish subscriptions while still holding the lock that protects their sources.
    pub(crate) fn publish_instruments(&self, model: &mut MutexGuard<'_, Model>) {
        let Model { tape, settings, .. } = &mut **model;
        tape.follow(settings);
        let kept: HashSet<_> = model
            .quotes
            .keys()
            .filter(|id| model.quoted_instrument(id).is_some())
            .cloned()
            .collect();
        model.quotes.retain(|id, _| kept.contains(id));
        let symbols = model.symbols();
        for (source, feed) in &mut model.feeds {
            if !feed.failed.is_empty() {
                feed.failed.retain(|id, _| {
                    symbols.get(source).is_some_and(|list| {
                        list.iter().any(|s| crate::market::instrument_id(*source, s) == *id)
                    })
                });
            }
        }
        let manual_holdings = !model.manual.entries.is_empty();
        self.control.send_if_modified(|control| {
            let source_changed = control.ths_enabled != model.settings.ths_enabled;
            if source_changed {
                control.ths_enabled = model.settings.ths_enabled;
                model.invalidate_source(ProviderId::Ths, control.ths_enabled);
                let epoch = control.account_epoch.entry(ProviderId::Ths).or_default();
                *epoch = epoch.wrapping_add(1);
            }
            let changed = source_changed
                || control.symbols != symbols
                || control.manual_holdings != manual_holdings;
            control.symbols = symbols;
            control.manual_holdings = manual_holdings;
            changed
        });
    }

    pub fn new(
        settings: Settings,
        settings_path: PathBuf,
        credentials: Credentials,
        credentials_path: PathBuf,
    ) -> (Self, watch::Receiver<FeedControl>) {
        let (exchange_rates, manual) = if settings_path.as_os_str().is_empty() {
            (crate::currency::ExchangeRates::default(), crate::manual::Store::default())
        } else {
            (
                crate::currency::ExchangeRates::load(
                    &settings_path.with_file_name("exchange-rates.json"),
                ),
                crate::manual::Store::load(&settings_path.with_file_name("manual-holdings.json")),
            )
        };
        let alerts = if settings_path.as_os_str().is_empty() {
            crate::alerts::Store::default()
        } else {
            crate::alerts::Store::load(&settings_path.with_file_name("alerts.json"))
        };
        let (control, rx) = watch::channel(FeedControl {
            symbols: feed_symbols(&settings, &manual, &alerts),
            ths_enabled: settings.ths_enabled,
            credentials: credentials.clone(),
            manual_holdings: !manual.entries.is_empty(),
            ..FeedControl::default()
        });
        let shared = Self {
            model: Mutex::new(Model {
                tape: crate::tape::Tape::new(&settings),
                valuations: Default::default(),
                settings,
                exchange_rates,
                quotes: HashMap::new(),
                feeds: Feeds::new(),
                accounts: credentials
                    .exchanges
                    .keys()
                    .map(|&p| (p, portfolio::Account::new(p)))
                    .collect(),
                manual,
                alerts,
                resumed_at: None,
            }),
            control,
            render_pending: AtomicBool::new(false),
            settings_path,
            credentials: Mutex::new(credentials),
            credentials_path,
        };
        (shared, rx)
    }

    /// Save a candidate before publishing it. The lock also serializes a
    /// background token renewal with a UI edit to a different source.
    pub(crate) fn edit_credentials(&self, edit: impl FnOnce(&mut Credentials)) -> io::Result<bool> {
        let mut stored = self.credentials();
        let mut next = stored.clone();
        edit(&mut next);
        if *stored == next {
            return Ok(false);
        }
        crate::credentials::save(&self.credentials_path, &next)?;
        let mut m = self.model();
        // Clear the old equity in the same critical section that changes
        // its generation. A slow reply cannot repopulate a removed account.
        self.control.send_modify(|control| {
            for provider in ProviderId::EXCHANGES {
                let new = next.exchanges.get(&provider);
                if stored.exchanges.get(&provider) != new {
                    m.valuations.clear();
                    let epoch = control.account_epoch.entry(provider).or_default();
                    *epoch = epoch.wrapping_add(1);
                    if new.is_some() {
                        m.accounts.insert(provider, portfolio::Account::new(provider));
                    } else {
                        m.accounts.remove(&provider);
                    }
                }
            }
            for (provider, changed) in [
                (ProviderId::Longbridge, stored.longbridge != next.longbridge),
                (ProviderId::DexScreener, stored.coingecko != next.coingecko),
            ] {
                if changed {
                    if provider == ProviderId::Longbridge {
                        m.invalidate_source(provider, next.longbridge.is_some());
                    }
                    let epoch = control.account_epoch.entry(provider).or_default();
                    *epoch = epoch.wrapping_add(1);
                }
            }
            control.credentials = next.clone();
        });
        *stored = next;
        Ok(true)
    }

    pub fn credentials(&self) -> MutexGuard<'_, Credentials> {
        self.credentials.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn model(&self) -> MutexGuard<'_, Model> {
        self.model.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reported_ranges_must_contain_the_last_price_and_may_exclude_the_reference() {
        for (low, last, high) in [
            (0., 100., 110.),
            (99., 98., 110.),
            (99., 111., 110.),
            (f64::NAN, 100., 110.),
            (99., f64::NAN, 110.),
            (99., 100., f64::INFINITY),
        ] {
            assert_eq!(PriceRange::new(low, last, high), None);
        }
        assert_eq!(PriceRange::new(100., 100., 100.).unwrap().fraction(100.), None);
        let span = PriceRange::new(98., 100., 106.).unwrap();
        assert_eq!(span.fraction(100.), Some(0.25));
        assert_eq!(span.fraction(91.), None);
    }

    #[test]
    fn settings_and_keys_reject_unreadable_originals_without_changing_live_state() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        let keys = dir.path().join("credentials.json");
        let broken = b"{incomplete";
        std::fs::write(&settings, broken).unwrap();
        std::fs::write(&keys, broken).unwrap();
        assert!(save(&settings, &Settings::default()).is_err());
        assert_eq!(std::fs::read(&settings).unwrap(), broken);
        let (shared, observer) =
            Shared::new(Settings::default(), settings, Credentials::default(), keys.clone());
        let insert = |next: &mut Credentials| {
            next.exchanges.insert(
                ProviderId::Okx,
                crate::credentials::ApiKey {
                    key: "unused".into(),
                    secret: "fixture".into(),
                    passphrase: None,
                },
            );
        };
        assert!(shared.edit_credentials(insert).is_err());
        assert!(shared.credentials().exchanges.is_empty());
        assert!(shared.model().accounts.is_empty());
        assert!(!observer.has_changed().unwrap());
        assert_eq!(std::fs::read(&keys).unwrap(), broken);
    }

    // contract: UI and HTTP writers publish the subscriptions belonging to
    // their state before the next instrument mutation can proceed.
    #[test]
    fn instrument_updates_publish_before_the_next_writer() {
        use std::{
            sync::{Arc, mpsc},
            time::Duration,
        };
        let dir = tempfile::tempdir().unwrap();
        let (shared, _receiver) = Shared::new(
            Settings::default(),
            dir.path().join("settings.json"),
            Default::default(),
            dir.path().join("credentials.json"),
        );
        let shared = Arc::new(shared);
        // A slow subscription consumer holds publication while two real
        // writers update different entries through the production boundary.
        let pending_publication = shared.control.borrow();
        let (first_mutated, mutated) = mpsc::channel();
        let first = shared.clone();
        let first = std::thread::spawn(move || {
            first
                .update_instruments(|model| -> Result<(), ()> {
                    model
                        .settings
                        .watchlist
                        .push(ProviderId::Eastmoney.provider().bare("118.AU9999").unwrap());
                    first_mutated.send(()).unwrap();
                    Ok(())
                })
                .unwrap()
        });
        mutated.recv_timeout(Duration::from_secs(2)).unwrap();
        let (started, running) = mpsc::channel();
        let (second_mutated, entered) = mpsc::channel();
        let second = shared.clone();
        let second = std::thread::spawn(move || {
            started.send(()).unwrap();
            second
                .update_instruments(|model| -> Result<(), ()> {
                    second_mutated.send(()).unwrap();
                    model
                        .settings
                        .watchlist
                        .push(ProviderId::Eastmoney.provider().bare("150.000216").unwrap());
                    Ok(())
                })
                .unwrap();
        });
        running.recv_timeout(Duration::from_secs(2)).unwrap();
        let premature = entered.recv_timeout(Duration::from_millis(100));
        drop(pending_publication);
        first.join().unwrap();
        second.join().unwrap();
        assert_eq!(
            premature,
            Err(mpsc::RecvTimeoutError::Timeout),
            "a newer state must not overtake an unpublished mutation"
        );
        assert_eq!(
            shared.control.borrow().symbols[&ProviderId::Eastmoney],
            ["118.AU9999", "150.000216"]
        );
    }

    #[test]
    fn one_watchlist_keeps_spot_stocks_and_pools() {
        let mut settings = Settings::default();
        settings.watchlist.push(Instrument {
            provider: ProviderId::Longbridge,
            symbol: "AAPL.US".into(),
            base: "AAPL".into(),
            quote: "USD".into(),
            name: Some("苹果".into()),
            decimals: None,
            pinned: false,
            venue: None,
        });
        settings.watchlist.push(Instrument {
            provider: ProviderId::DexScreener,
            symbol: "solana/EP2ib6dYdEeqD8MfE2ezHCxX3kP3K2eLKkirfPm5eyMx".into(),
            base: "$WIF".into(),
            quote: "USD".into(),
            name: Some("dogwifhat".into()),
            decimals: None,
            pinned: false,
            venue: Some(Venue { chain: "Solana".into(), dex: Some("Raydium".into()) }),
        });
        for venue in [ProviderId::Bybit, ProviderId::Okx] {
            settings.watchlist.push(venue.provider().usdt_pair("BTC").unwrap());
        }
        let ids: Vec<_> = settings.watchlist.iter().map(Instrument::id).collect();
        let settings = settings.validated().unwrap();
        assert_eq!(settings.watchlist.iter().map(Instrument::id).collect::<Vec<_>>(), ids);
        assert_eq!(settings.pinned().unwrap().id(), "binance:BTCUSDT");
        assert_eq!(settings.symbols()[&ProviderId::Binance], ["BTCUSDT", "ETHUSDT", "SOLUSDT"]);
        assert_eq!(settings.symbols()[&ProviderId::Okx], ["BTC-USDT"]);
        assert_eq!(settings.symbols()[&ProviderId::Bybit], ["BTCUSDT"]);
        let pool = &settings.watchlist[4];
        assert_eq!(pool.short_label(), "$WIF");
        assert_eq!(pool.pair_label(), "$WIF · Solana");
        assert_eq!(pool.row_label(), ("$WIF".to_owned(), " Solana".to_owned()));

        let stored = serde_json::to_vec(&settings).unwrap();
        let round_trip: Settings = serde_json::from_slice(&stored).unwrap();
        assert_eq!(round_trip.validated().unwrap(), settings);
    }

    #[test]
    fn spot_venues_share_one_watchlist_limit() {
        let mut settings = Settings::default();
        for n in settings.watchlist.len()..MAX_INSTRUMENTS {
            let venue = ProviderId::EXCHANGES[n % ProviderId::EXCHANGES.len()];
            settings.watchlist.push(venue.provider().usdt_pair(&format!("COIN{n}")).unwrap());
        }
        let mut full = settings.validated().unwrap();
        full.watchlist.push(ProviderId::Okx.provider().usdt_pair("BTC").unwrap());
        assert!(full.validated().is_err());
    }

    // The bar shows one thing: the total holdings take the pinned entry's place.
    #[test]
    fn holdings_in_the_bar_unpin_the_entry() {
        let settings =
            Settings { holdings_in_bar: true, ..Default::default() }.validated().unwrap();
        assert!(settings.pinned().is_none());
    }

    #[test]
    fn at_most_one_entry_is_pinned() {
        let mut settings = Settings::default();
        settings.watchlist[1].pinned = true;
        assert!(settings.clone().validated().is_err());
        settings.watchlist[0].pinned = false;
        let settings = settings.validated().unwrap();
        assert_eq!(settings.pinned().map(|i| i.base.as_str()), Some("ETH"));
    }
}
