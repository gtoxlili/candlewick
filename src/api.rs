//! What the windows call to read and change settings, keys, quotes and
//! holdings.

use crate::app::{App, Topic};
use tokio::sync::{mpsc::UnboundedSender, oneshot};

use crate::{
    agent::{self, AgentStatus},
    alerts::{self, Alert, Error as AlertError},
    bar,
    credentials::{self, ApiKey, CoinGeckoKey, LongbridgeKeys, ThsKey},
    i18n::{self, Locale},
    market::{
        self, Candle, ChartSpec, LiveEvent, ProviderId, Search, Trade, dexscreener, longbridge, ths,
    },
    model::{self, Instrument, Settings},
    platform,
    portfolio::Portfolio,
    update::{self, UpdateView},
    window,
};

#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("{0}")]
    Invalid(String),
    #[error("{}", save_failed(.0))]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    LoginItem(String),
    #[error(transparent)]
    Market(#[from] market::Error),
}

fn save_failed(error: &std::io::Error) -> String {
    t!("error.saveFailed", error = error)
}

type CmdResult<T> = Result<T, CommandError>;

pub fn get_settings(app: &App) -> Settings {
    let shared = app.shared();
    shared.model().settings.clone()
}

/// Validates, persists and applies settings; returns them normalized.
pub fn save_settings(app: &App, settings: Settings) -> CmdResult<Settings> {
    let shared = app.shared();
    let settings = settings.validated().map_err(CommandError::Invalid)?;
    let before = shared.update_instruments(|model| -> CmdResult<Settings> {
        let currency_changed = model.settings.currency != settings.currency;
        let currency_available =
            model.exchange_rates.valuation(settings.currency).currency == settings.currency;
        if currency_changed && !currency_available && model.has_holdings() {
            return Err(CommandError::Invalid(
                t!("settings.display.currencyUnavailable").to_owned(),
            ));
        }
        model::save(&shared.settings_path, &settings)?;
        Ok(std::mem::replace(&mut model.settings, settings.clone()))
    })?;
    if settings.agent_access != before.agent_access {
        agent::sync(app);
    }
    if settings.language != before.language {
        platform::remember_language(settings.language);
        i18n::set(settings.language.locale());
        window::relabel(app);
    }
    bar::request_render(app);
    app.notify(Topic::Settings);
    if settings.currency != before.currency {
        app.notify(Topic::Portfolio);
    }
    Ok(settings)
}

/// The language the app speaks now, for a window as it opens; the `Locale`
/// topic tells it of changes (`window::relabel`).
pub fn get_locale() -> Locale {
    i18n::current()
}

/// Whether agents have the skill, as the settings window shows it.
pub fn get_agent(app: &App) -> AgentStatus {
    app.agent().status()
}

pub fn get_login_item() -> bool {
    platform::login_item_enabled()
}

pub fn set_login_item(enabled: bool) -> CmdResult<bool> {
    platform::set_login_item(enabled).map_err(CommandError::LoginItem)?;
    Ok(platform::login_item_enabled())
}

pub fn get_update(app: &App) -> UpdateView {
    update::view(app)
}

/// Starts a check; the result arrives as `update` events.
pub fn check_update(app: &App) {
    update::check_now(app);
}

pub fn restart_to_update(app: &App) {
    update::restart_now(app);
}

/// Instruments matching the query: pairs on the exchange picked, stocks,
/// and pools.
pub async fn search_instruments(app: &App, query: String) -> Search {
    let exchange = app.shared().model().settings.exchange;
    market::search(exchange, &query).await
}

/// The Longbridge credentials as the settings window shows them.
pub struct LongbridgeView {
    /// The app key's ends, enough to recognize it; the secrets never leave.
    pub app_key: Option<String>,
    pub account: Option<longbridge::Account>,
}

pub fn get_longbridge(app: &App) -> LongbridgeView {
    let shared = app.shared();
    let keys = shared.credentials().longbridge.clone();
    let account = keys.as_ref().and_then(|_| longbridge::last_account());
    LongbridgeView { app_key: keys.map(|keys| masked(&keys.app_key)), account }
}

/// Saves (or with `None`, removes) the Longbridge credentials.
pub fn set_longbridge(app: &App, keys: Option<LongbridgeKeys>) -> CmdResult<LongbridgeView> {
    let shared = app.shared();
    let keys = keys
        .map(|keys| {
            let clean = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            let keys = LongbridgeKeys {
                app_key: clean(&keys.app_key),
                app_secret: clean(&keys.app_secret),
                access_token: clean(&keys.access_token),
            };
            let complete = !keys.app_key.is_empty()
                && !keys.app_secret.is_empty()
                && !keys.access_token.is_empty();
            if complete {
                Ok(keys)
            } else {
                Err(CommandError::Invalid(t!("error.longbridgeIncomplete").to_owned()))
            }
        })
        .transpose()?;
    let credentials = {
        let mut stored = shared.credentials();
        stored.longbridge = keys;
        credentials::save(&shared.credentials_path, &stored)?;
        stored.clone()
    };
    longbridge::forget_account();
    shared.control.send_modify(|control| control.credentials = credentials);
    bar::request_render(app);
    Ok(get_longbridge(app))
}

/// Logs in with the saved credentials (unless already logged in) and
/// returns what the account may see.
pub async fn check_longbridge() -> CmdResult<longbridge::Account> {
    Ok(longbridge::account().await?)
}

/// Tonghuashun as the settings window shows it: the key, the account whose
/// watchlist the dropdown shows, and a QR sign-in under way.
pub struct ThsView {
    /// The key's ends, enough to recognize it; the key never leaves.
    pub key: Option<String>,
    pub account: Option<ths::AccountView>,
    pub sign_in: Option<ths::SignIn>,
}

pub fn get_ths(app: &App) -> ThsView {
    let shared = app.shared();
    let credentials = shared.credentials().clone();
    let model = shared.model();
    ThsView {
        key: credentials.ths.as_ref().map(|k| masked(&k.key)),
        account: credentials.ths_signed_in.then(|| ths::account_view(model.synced.as_ref())),
        sign_in: ths::sign_in_view(),
    }
}

/// Starts a QR sign-in; its code and how it ends arrive as `ths` events.
pub fn ths_sign_in(app: &App) {
    ths::sign_in(app);
}

pub fn ths_sign_in_cancel(app: &App) {
    ths::cancel_sign_in();
    app.notify(Topic::Ths);
}

pub fn ths_sign_out(app: &App) -> ThsView {
    ths::sign_out(app);
    get_ths(app)
}

/// Saves (or with `None`, removes) the Tonghuashun key, once Tonghuashun
/// takes it.
pub async fn set_ths(app: &App, key: Option<String>) -> CmdResult<ThsView> {
    let key = key
        .map(|key| key.chars().filter(|c| !c.is_whitespace()).collect::<String>())
        .filter(|key| !key.is_empty());
    if let Some(key) = &key {
        ths::check(key).await?;
    }
    let shared = app.shared();
    {
        let mut stored = shared.credentials();
        stored.ths = key.clone().map(|key| ThsKey { key });
        credentials::save(&shared.credentials_path, &stored)?;
        let credentials = stored.clone();
        shared.control.send_modify(|control| control.credentials = credentials);
    }
    ths::configure(key.clone());
    bar::request_render(app);
    Ok(get_ths(app))
}

/// The CoinGecko key as the settings window shows it.
pub struct CoinGeckoView {
    /// The key's ends, enough to recognize it; the key never leaves.
    pub key: Option<String>,
    /// What the key is, once probed.
    pub access: Option<dexscreener::Access>,
}

pub fn get_coingecko(app: &App) -> CoinGeckoView {
    let shared = app.shared();
    let key = shared.credentials().coingecko.clone();
    CoinGeckoView {
        access: key.as_ref().and_then(|_| dexscreener::coingecko_access()),
        key: key.map(|k| masked(&k.key)),
    }
}

/// Saves (or with `None`, removes) the CoinGecko key, once CoinGecko says
/// what it is.
pub async fn set_coingecko(app: &App, key: Option<String>) -> CmdResult<CoinGeckoView> {
    let key = key
        .map(|key| key.chars().filter(|c| !c.is_whitespace()).collect::<String>())
        .filter(|key| !key.is_empty());
    let access = match &key {
        Some(key) => Some(dexscreener::coingecko_check(key).await?),
        None => None,
    };
    let shared = app.shared();
    {
        let mut stored = shared.credentials();
        stored.coingecko = key.clone().map(|key| CoinGeckoKey { key });
        credentials::save(&shared.credentials_path, &stored)?;
        let credentials = stored.clone();
        shared.control.send_modify(|control| control.credentials = credentials);
    }
    dexscreener::configure_coingecko(key.clone());
    Ok(CoinGeckoView { key: key.map(|k| masked(&k)), access })
}

/// Asks CoinGecko again what the saved key is (its plan's usage moves).
pub async fn check_coingecko(app: &App) -> CmdResult<dexscreener::Access> {
    let shared = app.shared();
    let key = shared.credentials().coingecko.clone();
    let key =
        key.ok_or_else(|| CommandError::Invalid(t!("error.coingeckoKeyMissing").to_owned()))?;
    Ok(dexscreener::coingecko_check(&key.key).await?)
}

/// An exchange's API key as the settings window shows it.
pub struct ExchangeKey {
    pub exchange: ProviderId,
    /// The key's ends, enough to recognize it, when one is saved; the secrets
    /// never leave.
    pub key: Option<String>,
}

pub fn get_exchange_keys(app: &App) -> Vec<ExchangeKey> {
    let shared = app.shared();
    let credentials = shared.credentials();
    ProviderId::EXCHANGES
        .map(|exchange| ExchangeKey {
            exchange,
            key: credentials.exchanges.get(&exchange).map(|key| masked(&key.key)),
        })
        .into()
}

/// Saves (or with `None`, removes) an exchange's API key, once the exchange
/// confirms it works.
pub async fn set_exchange_key(
    app: &App,
    exchange: ProviderId,
    key: Option<ApiKey>,
) -> CmdResult<Vec<ExchangeKey>> {
    if !exchange.is_exchange() {
        return Err(CommandError::Invalid(t!("error.noApiKey", source = exchange.name())));
    }
    let key = key
        .map(|key| {
            let clean = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            let passphrase = key.passphrase.as_deref().map(str::trim).unwrap_or_default();
            let needs_passphrase = exchange == ProviderId::Okx;
            let key = ApiKey {
                key: clean(&key.key),
                secret: clean(&key.secret),
                passphrase: needs_passphrase.then(|| passphrase.to_owned()),
            };
            if key.key.is_empty()
                || key.secret.is_empty()
                || (needs_passphrase && passphrase.is_empty())
            {
                let incomplete = if needs_passphrase {
                    t!("error.keyIncompletePassphrase")
                } else {
                    t!("error.keyIncomplete")
                };
                return Err(CommandError::Invalid(incomplete.to_owned()));
            }
            Ok(key)
        })
        .transpose()?;
    if let Some(key) = &key {
        market::check_key(exchange, key).await?;
    }
    let shared = app.shared();
    let credentials = {
        let mut stored = shared.credentials();
        match key {
            Some(key) => stored.exchanges.insert(exchange, key),
            None => stored.exchanges.remove(&exchange),
        };
        credentials::save(&shared.credentials_path, &stored)?;
        stored.clone()
    };
    shared.control.send_modify(|control| control.credentials = credentials);
    Ok(get_exchange_keys(app))
}

pub fn get_portfolio(app: &App) -> Portfolio {
    let shared = app.shared();
    shared.model().portfolio()
}

/// What the user holds of `instrument`, synced and registered together, in
/// the portfolio's display currency; none when they hold none.
pub fn position(
    app: &App,
    instrument: &Instrument,
) -> Option<(crate::portfolio::Asset, crate::currency::Currency)> {
    let asset_id = instrument.metadata().asset_id;
    let portfolio = app.shared().model().portfolio();
    let currency = portfolio.valuation.currency;
    portfolio.assets.into_iter().find(|asset| asset.id == asset_id).map(|asset| (asset, currency))
}

/// The registered unit cost of `instrument`, weighted by quantity across
/// its records, in the instrument's own quote currency; none unless every
/// record of it states a cost.
pub fn cost_basis(app: &App, instrument: &Instrument) -> Option<f64> {
    let model = app.shared().model();
    let id = instrument.id();
    let records: Vec<_> =
        model.manual.entries.iter().filter(|entry| entry.input.instrument.id() == id).collect();
    if records.is_empty() {
        return None;
    }
    let (mut amount, mut paid) = (0., 0.);
    for record in records {
        let cost = record.input.cost?;
        amount += record.input.amount;
        paid += record.input.amount * cost;
    }
    (amount > 0.).then(|| paid / amount)
}

pub fn get_manual_holdings(app: &App) -> Result<Vec<crate::manual::Holding>, crate::manual::Error> {
    let model = app.shared().model();
    match &model.manual.error {
        Some(error) => Err(crate::manual::Error::Unavailable(error.clone())),
        None => Ok(model.manual.entries.clone()),
    }
}

/// UI and HTTP writes share one serialized, persist-before-publish path.
pub fn create_manual_holding(
    app: &App,
    input: crate::manual::Input,
) -> Result<crate::manual::Holding, crate::manual::Error> {
    let path = app.shared().settings_path.with_file_name("manual-holdings.json");
    let entry = app.shared().update_instruments(|model| model.manual.create(&path, input))?;
    manual_changed(app);
    Ok(entry)
}

pub fn replace_manual_holding(
    app: &App,
    id: &str,
    input: crate::manual::Input,
) -> Result<crate::manual::Holding, crate::manual::Error> {
    let path = app.shared().settings_path.with_file_name("manual-holdings.json");
    let entry = app.shared().update_instruments(|model| model.manual.replace(&path, id, input))?;
    manual_changed(app);
    Ok(entry)
}

pub fn remove_manual_holding(app: &App, id: &str) -> Result<(), crate::manual::Error> {
    let path = app.shared().settings_path.with_file_name("manual-holdings.json");
    app.shared().update_instruments(|model| model.manual.remove(&path, id))?;
    manual_changed(app);
    Ok(())
}

fn manual_changed(app: &App) {
    bar::request_render(app);
    app.notify(Topic::Portfolio);
}

pub fn get_alerts(app: &App) -> Result<Vec<Alert>, AlertError> {
    alerts::list(app.shared(), None)
}

pub fn get_instrument_alerts(app: &App, instrument_id: &str) -> Result<Vec<Alert>, AlertError> {
    alerts::list(app.shared(), Some(instrument_id))
}

/// `live` is the chart's own last price, used when no shared feed quotes
/// the instrument yet.
pub fn create_alert(
    app: &App,
    instrument: Instrument,
    target: f64,
    live: Option<f64>,
) -> Result<Alert, AlertError> {
    let alert = alerts::create(app.shared(), instrument, target, live)?;
    app.notify(Topic::Alerts);
    Ok(alert)
}

pub fn remove_alert(app: &App, id: &str) -> Result<(), AlertError> {
    alerts::remove(app.shared(), id)?;
    app.notify(Topic::Alerts);
    Ok(())
}

/// The price an alert set now would be measured against (see
/// `create_alert`); none when nothing current is known.
pub fn alert_baseline(app: &App, instrument: &Instrument, live: Option<f64>) -> Option<f64> {
    let shared = app.shared();
    let model = shared.model();
    alerts::baseline(shared, &model, instrument, live)
}

pub fn rearm_alert(app: &App, id: &str, live: Option<f64>) -> Result<Alert, AlertError> {
    let alert = alerts::rearm(app.shared(), id, live)?;
    app.notify(Topic::Alerts);
    Ok(alert)
}

/// `hk_abc1…wxyz`
fn masked(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 10 {
        return "…".to_owned();
    }
    let head: String = chars[..6].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

/// The instrument an id names, when the watchlist, a registered holding or
/// the synced Tonghuashun watchlist uses it.
pub fn known_instrument(app: &App, id: &str) -> Option<Instrument> {
    app.shared().model().instrument(id).cloned()
}

/// The newest record of `instrument`: a watchlist entry carries the name
/// and tick size the user added it with, which a search result may lack.
pub fn current_instrument(app: &App, instrument: &Instrument) -> Instrument {
    known_instrument(app, &instrument.id()).unwrap_or_else(|| instrument.clone())
}

pub fn chart_spec(instrument: &Instrument) -> ChartSpec {
    instrument.provider.provider().chart_spec(instrument)
}

pub async fn chart_history(
    instrument: Instrument,
    interval: u32,
    end: Option<f64>,
    limit: usize,
) -> CmdResult<Vec<Candle>> {
    Ok(instrument.provider.provider().history(&instrument, interval, end, limit).await?)
}

pub async fn chart_trades(instrument: Instrument, limit: usize) -> CmdResult<Vec<Trade>> {
    Ok(instrument.provider.provider().recent_trades(&instrument, limit).await?)
}

/// A live stream of one instrument into `events`. Dropping it stops the
/// stream at once, even in the middle of a request the source is waiting on.
pub struct Stream {
    _stop: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn chart_stream(
    app: &App,
    instrument: Instrument,
    events: UnboundedSender<LiveEvent>,
) -> Stream {
    let (stop, stopped) = oneshot::channel();
    let task = app.spawn(instrument.provider.provider().stream(instrument, stopped, events));
    Stream { _stop: stop, task }
}

/// Opens the instrument's page on its provider's website in the browser.
pub fn open_link(instrument: &Instrument) {
    if let Some(link) = chart_spec(instrument).link {
        platform::open_url(&link);
    }
}

/// Adds `instrument` to the end of the watchlist; the first entry also
/// takes the bar unless the bar shows the total.
pub fn add_to_watchlist(app: &App, instrument: Instrument) -> CmdResult<Settings> {
    let mut settings = get_settings(app);
    if settings.watchlist.iter().any(|entry| entry.id() == instrument.id()) {
        return Ok(settings);
    }
    // The watchlist holds one exchange's pairs; saving another's would drop it.
    if instrument.provider.is_exchange() && instrument.provider != settings.exchange {
        return Err(CommandError::Invalid(t!(
            "error.otherExchange",
            exchange = settings.exchange.name()
        )));
    }
    let mut entry = instrument;
    entry.pinned = settings.watchlist.is_empty() && !settings.holdings_in_bar;
    settings.watchlist.push(entry);
    save_settings(app, settings)
}

pub fn remove_from_watchlist(app: &App, id: &str) -> CmdResult<Settings> {
    let mut settings = get_settings(app);
    let was_pinned = settings.instrument(id).is_some_and(|entry| entry.pinned);
    settings.watchlist.retain(|entry| entry.id() != id);
    if was_pinned && let Some(first) = settings.watchlist.first_mut() {
        first.pinned = true;
    }
    save_settings(app, settings)
}

/// Moves the entry `id` to `index` in the watchlist.
pub fn move_in_watchlist(app: &App, id: &str, index: usize) -> CmdResult<Settings> {
    let mut settings = get_settings(app);
    let Some(from) = settings.watchlist.iter().position(|entry| entry.id() == id) else {
        return Ok(settings);
    };
    let entry = settings.watchlist.remove(from);
    let index = index.min(settings.watchlist.len());
    settings.watchlist.insert(index, entry);
    save_settings(app, settings)
}

/// Shows `id` in the bar, in place of whatever the bar showed.
pub fn pin(app: &App, id: &str) -> CmdResult<Settings> {
    let mut settings = get_settings(app);
    for entry in &mut settings.watchlist {
        entry.pinned = entry.id() == id;
    }
    settings.holdings_in_bar = false;
    save_settings(app, settings)
}
