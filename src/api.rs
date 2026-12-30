//! What the windows call to read and change settings, keys, quotes and
//! holdings.

use crate::app::{App, Topic};

use crate::{
    agent::{self, AgentStatus},
    alerts::{self, Alert, Error as AlertError},
    bar,
    credentials::{ApiKey, CoinGeckoKey, LongbridgeKeys},
    i18n::{self, Locale},
    market::{self, Candle, ChartSpec, ProviderId, Trade, dexscreener, longbridge, ths},
    model::{self, Instrument, Settings},
    platform,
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

/// Guard before the first credential probe, system call, or login prompt.
fn require_integrations() -> CmdResult<()> {
    if crate::app::PREVIEW || crate::app::offscreen() {
        return Err(CommandError::Invalid(t!("settings.preview.noAccess").to_owned()));
    }
    Ok(())
}

pub fn get_settings(app: &App) -> Settings {
    let shared = app.shared();
    shared.model().settings.clone()
}

/// Validates, persists and applies settings; returns them normalized.
pub fn save_settings(app: &App, settings: Settings) -> CmdResult<Settings> {
    let shared = app.shared();
    let settings = crate::app::scope(settings).validated().map_err(CommandError::Invalid)?;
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
        if settings.cover_balances && !model.settings.cover_balances {
            model.valuations.clear();
        }
        Ok(std::mem::replace(&mut model.settings, settings.clone()))
    })?;
    if settings.ths_enabled != before.ths_enabled {
        ths::configure(settings.ths_enabled);
        market::quotes_changed(app);
    }
    if !crate::app::PREVIEW
        && !crate::app::offscreen()
        && settings.agent_access != before.agent_access
    {
        agent::sync(app);
    }
    if settings.language != before.language {
        if !crate::app::PREVIEW && !crate::app::offscreen() {
            platform::remember_language(settings.language);
        }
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
    !crate::app::PREVIEW && !crate::app::offscreen() && platform::login_item_enabled()
}

pub fn set_login_item(enabled: bool) -> CmdResult<bool> {
    require_integrations()?;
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
    require_integrations()?;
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
    if shared.edit_credentials(|next| next.longbridge = keys)? {
        longbridge::forget_account();
        market::quotes_changed(app);
    }
    Ok(get_longbridge(app))
}

/// Logs in with the saved credentials (unless already logged in) and
/// returns what the account may see.
pub async fn check_longbridge() -> CmdResult<longbridge::Account> {
    require_integrations()?;
    Ok(longbridge::account().await?)
}

pub fn ths_problem() -> Option<&'static str> {
    ths::problem()
}

/// Reuse the current CLI login or request browser authorization. Only an
/// explicit action in Settings may open the browser.
pub async fn connect_ths() -> CmdResult<()> {
    require_integrations()?;
    Ok(ths::connect().await?)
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
    require_integrations()?;
    let key = key
        .map(|key| key.chars().filter(|c| !c.is_whitespace()).collect::<String>())
        .filter(|key| !key.is_empty());
    let access = match &key {
        Some(key) => Some(dexscreener::coingecko_check(key).await?),
        None => None,
    };
    let shared = app.shared();
    shared.edit_credentials(|next| next.coingecko = key.clone().map(|key| CoinGeckoKey { key }))?;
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
    require_integrations()?;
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
    if shared.edit_credentials(|next| {
        match key {
            Some(key) => next.exchanges.insert(exchange, key),
            None => next.exchanges.remove(&exchange),
        };
    })? {
        bar::request_render(app);
        app.notify(Topic::Portfolio);
    }
    Ok(get_exchange_keys(app))
}

/// Read both marks under one lock. A position aggregates a whole asset
/// in the display currency. A cost line belongs to this quote instrument
/// alone, and requires a cost for every matching manual record.
#[derive(Default, PartialEq)]
pub(crate) struct ChartPosition {
    pub asset: Option<(crate::portfolio::Asset, crate::currency::Currency)>,
    pub unit_cost: Option<f64>,
}

impl ChartPosition {
    pub fn read(app: &App, instrument: Option<&Instrument>) -> Self {
        let Some(item) = instrument else { return Self::default() };
        let model = app.shared().model();
        if !model.has_holdings() {
            return Self::default();
        }
        let asset_id = item.metadata().asset_id;
        let portfolio = model.portfolio();
        let currency = portfolio.valuation.currency;
        let asset = portfolio.assets.into_iter().find(|a| a.id == asset_id).map(|a| (a, currency));
        let id = item.id();
        let inputs = model
            .manual
            .entries
            .iter()
            .map(|h| &h.input)
            .filter(|entry| entry.instrument.id() == id);
        let unit_cost = weighted_cost(inputs.map(|entry| (entry.amount, entry.cost)));
        Self { asset, unit_cost }
    }
}

fn weighted_cost(entries: impl Iterator<Item = (f64, Option<f64>)>) -> Option<f64> {
    let (mut amount, mut paid) = (0., 0.);
    for (size, cost) in entries {
        amount += size;
        paid += size * cost?;
    }
    if amount <= 0. || !amount.is_finite() {
        return None;
    }
    let result = paid / amount;
    result.is_finite().then_some(result)
}

#[test]
fn cost_line_requires_a_complete_finite_aggregate() {
    let average = |values: &[(f64, Option<f64>)]| weighted_cost(values.iter().copied());
    assert_eq!(average(&[]), None);
    assert_eq!(average(&[(1., Some(0.)), (3., Some(4.))]), Some(3.));
    assert_eq!(average(&[(1., None), (3., Some(4.))]), None);
    assert_eq!(average(&[(1e308, Some(0.5)); 2]), None);
    assert_eq!(average(&[(1., Some(1e308)); 2]), None);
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

/// Only UI edits have an open form to compare. Verify it under the very
/// lock that commits the replacement or removal. HTTP operations keep
/// their explicit by-id semantics.
pub fn edit_manual_holding(
    app: &App,
    before: &crate::manual::Holding,
    next: Option<crate::manual::Input>,
) -> Result<(), crate::manual::Error> {
    let path = app.shared().settings_path.with_file_name("manual-holdings.json");
    app.shared().update_instruments(|model| {
        model.manual.check_original(before)?;
        if let Some(input) = next {
            model.manual.replace(&path, &before.id, input).map(|_| ())
        } else {
            model.manual.remove(&path, &before.id)
        }
    })?;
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
    target: impl Into<alerts::Target>,
    live: Option<f64>,
) -> Result<Alert, AlertError> {
    let alert = alerts::create(app.shared(), instrument, target.into(), live)?;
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
/// a price alert uses it.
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

/// Only a displayed Au99.99 study requests published exchange amounts.
pub(crate) async fn gold_reports(bars: &[Candle]) -> CmdResult<Vec<Candle>> {
    Ok(market::archive::totals(bars).await?)
}

pub async fn chart_trades(instrument: Instrument, limit: usize) -> CmdResult<Vec<Trade>> {
    Ok(instrument.provider.provider().recent_trades(&instrument, limit).await?)
}

/// Chart windows share a provider stream until its last reader leaves.
pub(crate) fn chart_stream(app: &App, instrument: Instrument) -> market::channel::Stream {
    app.charts().subscribe(app, instrument)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Quote, Shared, Status};
    use gpui_kit::TestAppContext;

    #[test]
    fn same_pair_independent_quotes_cost_alert_pin_and_subscription_lifetimes() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let cx = TestAppContext::single();
        let path = dir.path().join("settings.json");
        let (shared, mut feed) = Shared::new(
            Settings::default(),
            path.clone(),
            Default::default(),
            dir.path().join("credentials.json"),
        );
        let app = cx.update(|cx| App::new(cx, runtime.handle().clone(), shared));
        let pairs = ProviderId::EXCHANGES.map(|source| source.provider().usdt_pair("BTC").unwrap());
        let [binance, bybit, okx] = &pairs;
        for (pair, last) in pairs.iter().zip([100., 101., 102.]) {
            add_to_watchlist(&app, pair.clone()).unwrap();
            let mut m = app.shared().model();
            m.feeds.entry(pair.provider).or_default().status = Status::Live;
            assert!(market::record_quote(
                &mut m,
                pair.id(),
                Quote { last, ..Default::default() },
                None
            ));
        }
        assert_eq!(get_settings(&app).watchlist.len(), 5);
        let view = bar::view(&app);
        for (i, pair) in [0, 3, 4].into_iter().zip(&pairs) {
            assert!(view.rows[i].detail.contains(pair.provider.name()));
        }
        feed.borrow_and_update();
        let settings = pin(&app, &bybit.id()).unwrap();
        assert!(!feed.has_changed().unwrap());
        assert_eq!(model::load(&path), settings);
        assert_eq!(settings.pinned().unwrap().id(), bybit.id());
        assert_eq!(alert_baseline(&app, binance, None), Some(100.));
        assert_eq!(alert_baseline(&app, bybit, None), Some(101.));
        assert_eq!(alert_baseline(&app, okx, None), Some(102.));

        let a = create_alert(&app, binance.clone(), 120., None).unwrap();
        let b = create_alert(&app, bybit.clone(), 120., None).unwrap();
        let crossing = Quote { last: 125., ..Default::default() };
        {
            let m = app.shared().model();
            let id = bybit.id();
            let fired: Vec<_> = m.alerts.crossings(&id, crossing).map(|(id, _)| id).collect();
            assert_eq!(fired, [b.id.as_str()]);
        }
        let lot = create_manual_holding(
            &app,
            crate::manual::Input {
                platform: "Custody".into(),
                instrument: okx.clone(),
                cost: Some(95.),
                amount: 2.,
            },
        )
        .unwrap();
        assert_eq!(ChartPosition::read(&app, Some(okx)).unit_cost, Some(95.));
        assert_eq!(ChartPosition::read(&app, Some(bybit)).unit_cost, None);
        for pair in [okx, bybit] {
            remove_from_watchlist(&app, &pair.id()).unwrap();
            assert_eq!(feed.borrow().symbols[&pair.provider], std::slice::from_ref(&pair.symbol));
        }
        assert_eq!(get_settings(&app).watchlist, Settings::default().watchlist);
        remove_alert(&app, &b.id).unwrap();
        assert!(!feed.borrow().symbols.contains_key(&bybit.provider));
        assert_eq!(get_instrument_alerts(&app, &binance.id()).unwrap()[0].id, a.id);
        remove_manual_holding(&app, &lot.id).unwrap();
        assert!(!feed.borrow().symbols.contains_key(&okx.provider));
        assert_eq!(alert_baseline(&app, binance, None), Some(100.));
    }
}
