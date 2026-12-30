//! An exchange account through the user's API key, only ever read: what the
//! exchanges share in reading it (signing, the server's clock) and the task
//! that keeps its holdings current.
//!
//! Balances and positions refresh every two minutes, every ten seconds while
//! the holdings window is open, and when the dropdown opens on ones older
//! than fifteen seconds. Funding and earn balances change rarely and cost
//! more to ask for, so they refresh at most every five minutes. Prices come
//! from one short look at the exchange's tickers each time; while the
//! holdings window is open, a socket follows the held assets' tickers
//! instead, so the total moves with the market between refreshes.

mod catalog;
mod ledger;
pub use catalog::{Catalog, Contract, Contracts};
use ledger::Ledger;
pub use ledger::Read;

use std::{
    collections::HashMap,
    future::Future,
    sync::atomic::{AtomicI64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::app::App;
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, RequestBuilder, StatusCode};
use tokio::{
    sync::watch,
    time::{Instant, Interval, MissedTickBehavior, interval_at, sleep, sleep_until},
};
use tokio_tungstenite::tungstenite::Message;

use super::{Exchange, KEEPALIVE, quotes};
use crate::{
    bar,
    credentials::ApiKey,
    http,
    market::{Error, ProviderId},
    model::{AccountEpoch, FeedControl},
    net,
    portfolio::{self, Balance, Position, Price, now_ms},
};

/// What an exchange needs to read an account.
pub trait Account: Exchange {
    /// Checks that `key` works.
    fn check(key: &ApiKey) -> impl Future<Output = Result<(), Error>> + Send;

    /// The balances trading moves (spot, trading and futures wallets) and the
    /// open positions.
    fn trading(key: &ApiKey, catalog: &mut Catalog) -> impl Future<Output = Vec<Read>> + Send;

    /// The balances that change rarely: funding and earn.
    fn savings(key: &ApiKey) -> impl Future<Output = Vec<Read>> + Send;
}

const BACKGROUND: Duration = Duration::from_secs(120);
const WINDOW_OPEN: Duration = Duration::from_secs(10);
/// Holdings older than this refresh when the dropdown opens.
const FRESH: Duration = Duration::from_secs(15);
const SAVINGS: Duration = Duration::from_secs(300);
/// A pair that kept quiet through this many price snapshots in a row, each
/// on a socket that held to the end while other pairs answered, is taken as
/// one the exchange doesn't list. One quiet snapshot proves little: a quiet
/// pair's ticker can lag, and a slow link drops frames.
const QUIET_STRIKES: u8 = 2;
/// An unlisted pair isn't asked about again for this long.
const UNLISTED: Duration = Duration::from_secs(3600);
/// Live ticks reach the window in batches no closer than this.
const LIVE_FLUSH: Duration = Duration::from_secs(1);
/// This long without a frame means the live socket is dead.
const LIVE_SILENCE: Duration = Duration::from_secs(45);

/// What a refresh keeps for the next one, and for revaluing between them.
#[derive(Default)]
struct Kept {
    savings_checked: Option<Instant>,
    ledger: Ledger,
    catalog: Catalog,
    unlisted: HashMap<String, Instant>,
    /// Snapshots in a row each pair has kept quiet through, counting toward
    /// [`QUIET_STRIKES`].
    quiet: HashMap<String, u8>,
    /// By asset, as last seen.
    prices: HashMap<String, Price>,
    marks: HashMap<String, portfolio::PriceReceipt>,
}

impl Kept {
    /// The assets whose prices the holdings need, and their USDT pairs.
    fn needed<E: Exchange>(&self) -> (Vec<String>, Vec<String>) {
        let mut assets: Vec<&str> = self
            .ledger
            .balances()
            .filter(|b| b.amount != 0.0)
            .map(|b| b.asset.as_str())
            .chain(
                self.ledger
                    .positions()
                    .map(|p| p.pnl_asset.as_str())
                    .filter(|asset| !asset.is_empty()),
            )
            .filter(|&asset| !matches!(asset, "USD" | "USDT"))
            .collect();
        assets.sort_unstable();
        assets.dedup();
        let symbols = assets
            .iter()
            .map(|asset| E::symbol(asset, "USDT"))
            .filter(|symbol| !self.unlisted.contains_key(symbol))
            .collect();
        (assets.into_iter().map(str::to_owned).collect(), symbols)
    }

    /// A successful disposal removes the price even when the remaining
    /// portfolio is already covered by the live socket. Re-entering that
    /// asset later must not resurrect the old mark.
    fn prune<E: Exchange>(&mut self, assets: &[String]) {
        self.prices.retain(|asset, _| {
            assets.contains(asset) && !self.unlisted.contains_key(&E::symbol(asset, "USDT"))
        });
        self.marks.retain(|asset, _| self.prices.contains_key(asset));
    }

    /// Takes in a snapshot of `symbols`, the pairs [`Kept::needed`] gave for
    /// `assets`. New prices replace old ones, and a pair that kept quiet
    /// keeps its last price, unless its silence now marks it unlisted.
    /// Silence counts against a pair only in a whole snapshot in which
    /// another pair answered; otherwise it was the network.
    fn take<E: Exchange>(
        &mut self,
        assets: &[String],
        symbols: &[String],
        snapshot: &quotes::Snapshot,
    ) {
        let telling = snapshot.whole && !snapshot.prices.is_empty();
        self.quiet.retain(|symbol, _| symbols.contains(symbol));
        for symbol in symbols {
            if snapshot.prices.contains_key(symbol) {
                self.quiet.remove(symbol);
            } else if telling {
                let strikes = self.quiet.entry(symbol.clone()).or_default();
                *strikes += 1;
                if *strikes >= QUIET_STRIKES {
                    self.quiet.remove(symbol);
                    self.unlisted.insert(symbol.clone(), Instant::now());
                }
            }
        }
        self.prune::<E>(assets);
        for asset in assets {
            let symbol = E::symbol(asset, "USDT");
            if let Some(&(last, open)) = snapshot.prices.get(&symbol)
                && last.is_finite()
                && last > 0.
            {
                self.quote(asset.clone(), Price { last, open }, false);
            } else if let Some(receipt) = self.marks.get_mut(asset) {
                receipt.cached = true;
            }
        }
    }

    fn quote(&mut self, asset: String, price: Price, live: bool) -> bool {
        let mark = portfolio::PriceReceipt { at: now_ms() as u64, live, cached: false };
        let prior = self.marks.insert(asset.clone(), mark);
        self.prices.insert(asset, price) != Some(price)
            || prior.is_none_or(|time| {
                time.cached || time.live != live || mark.at.saturating_sub(time.at) >= 10_000
            })
    }

    fn priced<E: Exchange>(&self) -> portfolio::Holdings {
        let mut h =
            portfolio::value(E::ID, self.ledger.balances(), self.ledger.positions(), &self.prices);
        for (asset, source) in &mut h.pricing {
            if let portfolio::Pricing::Market { receipt, .. } = source {
                *receipt = self.marks.get(asset).copied();
            }
        }
        for row in &mut h.positions {
            row.settlement_stamp = self.marks.get(&row.position.pnl_asset).copied();
        }
        h.receipts = self.ledger.receipts();
        h
    }

    fn fresh<E: Exchange>(&self, assets: &[String], live: &Live) -> bool {
        let now = now_ms() as u64;
        assets.iter().all(|asset| {
            let symbol = E::symbol(asset, "USDT");
            self.unlisted.contains_key(&symbol)
                || (live.pairs.contains_key(&symbol)
                    && self.marks.get(asset).is_some_and(|stamp| {
                        !stamp.cached
                            && stamp.at <= now
                            && now - stamp.at <= LIVE_SILENCE.as_millis() as u64
                    }))
        })
    }
}

pub async fn run<E: Account>(app: App, mut control: watch::Receiver<FeedControl>) {
    let mut kept = Kept::default();
    let mut owner = None;
    loop {
        let (epoch, key) = {
            let current = control.borrow_and_update();
            (current.account_epoch(E::ID), current.credentials.exchanges.get(&E::ID).cloned())
        };
        // Credentials own cached amounts. A connection owns only its
        // requests, socket and pending flush. A coalesced watch update
        // cannot let a pre-sleep or pre-removal reply cross either boundary.
        if owner != Some(epoch.identity) {
            kept = Kept::default();
            owner = Some(epoch.identity);
        } else {
            for mark in kept.marks.values_mut() {
                mark.cached = true;
            }
        }
        let mut monitor = control.clone();
        let replaced = monitor.wait_for(|next| next.account_epoch(E::ID) != epoch);
        if let Some(key) = key {
            tokio::select! {
                biased;
                result=replaced=>if result.is_err(){return;},
                // A connection can change between polling the monitor and
                // polling the session. Restart unless the channel was closed.
                ()=session::<E>(&app,control.clone(),key,epoch,&mut kept)=>{
                    if control.has_changed().is_err() {return;}
                },
            }
        } else if replaced.await.is_err() {
            return;
        }
    }
}

async fn session<E: Account>(
    app: &App,
    mut control: watch::Receiver<FeedControl>,
    key: ApiKey,
    epoch: AccountEpoch,
    kept: &mut Kept,
) {
    let mut refreshed: Option<Instant> = None;
    let mut nudged = control.borrow().holdings_wanted;
    let mut live: Option<Live> = None;
    let flush = sleep(Duration::ZERO);
    tokio::pin!(flush);
    let mut dirty = false;
    loop {
        let (paused, window_open, nudge) = {
            let current = control.borrow_and_update();
            if current.account_epoch(E::ID) != epoch {
                return;
            }
            (current.paused != 0, current.holdings_open, current.holdings_wanted)
        };
        if !window_open || paused {
            live = None;
        }
        if paused {
            dirty = false;
            refreshed = None;
        }
        if nudge != nudged {
            nudged = nudge;
            if refreshed.is_some_and(|last| last.elapsed() >= FRESH) {
                refreshed = None;
            }
        }
        let interval = if window_open { WINDOW_OPEN } else { BACKGROUND };
        let due = refreshed.map_or_else(Instant::now, |at| at + interval);
        if !paused && Instant::now() >= due {
            refresh::<E>(app, &key, kept, live.as_ref(), epoch).await;
            refreshed = Some(Instant::now());
            // The window is open: follow the held assets between refreshes.
            // Connecting is quick; a failure just leaves the snapshots.
            let (assets, symbols) = kept.needed::<E>();
            let needed = {
                let next = control.borrow();
                next.account_epoch(E::ID) == epoch && next.holdings_open && next.paused == 0
            };
            if needed && live.as_ref().is_none_or(|l| l.symbols != symbols) {
                live = Live::open::<E>(symbols, &assets).await;
            }
            continue;
        }
        tokio::select! {
            ()=sleep_until(due),if !paused=>{}
            changed = control.changed() => if changed.is_err() {return;},
            tick = Live::next::<E>(&mut live) => match tick {
                Some((asset, price)) => {
                    if kept.quote(asset,price,true) && !dirty {
                        dirty = true;
                        flush.as_mut().reset(Instant::now() + LIVE_FLUSH);
                    }
                }
                None => live = None,
            },
            () = &mut flush, if dirty => {
                dirty = false;
                revalue::<E>(app, kept,epoch);
            }
        }
    }
}

async fn refresh<E: Account>(
    app: &App,
    key: &ApiKey,
    kept: &mut Kept,
    live: Option<&Live>,
    epoch: AccountEpoch,
) {
    let savings_due = kept.savings_checked.is_none_or(|at| at.elapsed() >= SAVINGS);
    let savings = async { if savings_due { E::savings(key).await } else { Vec::new() } };
    let (trading, savings) = tokio::join!(E::trading(key, &mut kept.catalog), savings);
    if savings_due {
        kept.savings_checked = Some(Instant::now());
    }
    let checked = now_ms() as u64;
    kept.ledger.apply(trading.into_iter().chain(savings), checked);
    kept.unlisted.retain(|_, since| since.elapsed() < UNLISTED);
    let (assets, symbols) = kept.needed::<E>();
    kept.prune::<E>(&assets);
    // A live socket already carrying every needed pair has fresher prices
    // than a snapshot would.
    let covered = live.is_some_and(|l| kept.fresh::<E>(&assets, l));
    if !covered {
        match quotes::snapshot::<E>(&symbols).await {
            Ok(snapshot) => kept.take::<E>(&assets, &symbols, &snapshot),
            Err(e) => {
                log::warn!("{} prices: {e}", E::ID.key());
                for mark in kept.marks.values_mut() {
                    mark.cached = true;
                }
            }
        }
    }
    let holdings = kept.priced::<E>();
    portfolio_changed(app, E::ID, epoch, |account| {
        account.holdings = Some(holdings);
        account.updated = kept.ledger.updated;
        account.checked = Some(checked as f64);
        account.error = kept.ledger.error.clone();
        true
    });
}

/// Prices moved: the same balances, valued again.
fn revalue<E: Account>(app: &App, kept: &Kept, epoch: AccountEpoch) {
    let holdings = kept.priced::<E>();
    portfolio_changed(app, E::ID, epoch, |account| {
        if account.holdings.is_none() {
            return false;
        }
        account.holdings = Some(holdings);
        true
    });
}

// Decode the exact instrument id subscribed by the provider. In
// particular BTC-USDT on OKX and BTCUSDT on Binance both value BTC.
fn targets<E: Exchange>(assets: &[String], symbols: &[String]) -> HashMap<String, String> {
    assets
        .iter()
        .filter_map(|asset| {
            let symbol = E::symbol(asset, "USDT");
            symbols.contains(&symbol).then(|| (symbol, asset.clone()))
        })
        .collect()
}

fn live_mark<E: Exchange>(pairs: &HashMap<String, String>, text: &str) -> Option<(String, Price)> {
    let tick = E::quote(text)?;
    let asset = pairs.get(tick.symbol.as_ref())?;
    (tick.last.is_finite() && tick.last > 0.)
        .then(|| (asset.clone(), Price { last: tick.last, open: tick.open }))
}

/// A socket following the held assets' tickers while the holdings window is
/// open.
struct Live {
    /// The pairs it subscribed to.
    symbols: Vec<String>,
    pairs: HashMap<String, String>,
    socket: net::Socket,
    keepalive: Interval,
    /// When the last frame arrived.
    heard: Instant,
}

impl Live {
    async fn open<E: Exchange>(symbols: Vec<String>, assets: &[String]) -> Option<Self> {
        if symbols.is_empty() {
            return None;
        }
        match quotes::subscribe::<E>(&symbols).await {
            Ok(socket) => {
                log::debug!("{} holdings follow {} pairs live", E::ID.key(), symbols.len());
                let mut keepalive = interval_at(Instant::now() + KEEPALIVE, KEEPALIVE);
                keepalive.set_missed_tick_behavior(MissedTickBehavior::Delay);
                let pairs = targets::<E>(assets, &symbols);
                Some(Self { symbols, pairs, socket, keepalive, heard: Instant::now() })
            }
            Err(e) => {
                log::warn!("{} live prices: {e}", E::ID.key());
                None
            }
        }
    }

    /// The next price by asset; `None` once the socket is gone (or there
    /// is none, in which case it waits forever). Keepalive frames go out in
    /// between.
    async fn next<E: Exchange>(live: &mut Option<Self>) -> Option<(String, Price)> {
        let Some(this) = live.as_mut() else {
            return std::future::pending().await;
        };
        loop {
            let silence = sleep_until(this.heard + LIVE_SILENCE);
            tokio::select! {
                message = this.socket.next() => {
                    this.heard = Instant::now();
                    match message {
                        Some(Ok(Message::Text(text))) => {
                            if let Some(mark)=live_mark::<E>(&this.pairs,&text) {
                                return Some(mark);
                            }
                        }
                        Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return None,
                        Some(Ok(_)) => {}
                    }
                }
                _ = this.keepalive.tick(), if E::PING.is_some() => {
                    if let Some(ping) = E::PING
                        && this.socket.send(Message::text(ping)).await.is_err()
                    {
                        return None;
                    }
                }
                () = silence => return None,
            }
        }
    }
}

/// Publication takes the same lock as a change to the identity. The epoch
/// guard closes the race even if a future completed on the cancelling poll.
fn portfolio_changed(
    app: &App,
    provider: ProviderId,
    epoch: AccountEpoch,
    change: impl FnOnce(&mut portfolio::Account) -> bool,
) {
    let shared = app.shared();
    {
        let mut model = shared.model();
        let control = shared.control.borrow();
        if control.account_epoch(provider) != epoch || control.paused != 0 {
            return;
        }
        if !model.accounts.get_mut(&provider).is_some_and(change) {
            return;
        }
    }
    bar::request_render(app);
    app.notify(crate::app::Topic::Portfolio);
}

/// Milliseconds on the exchange's clock, as far as it is known: requests
/// signed with a time too far from it are refused.
pub struct Clock(AtomicI64);

impl Clock {
    pub const fn new() -> Self {
        Self(AtomicI64::new(0))
    }

    pub fn now_ms(&self) -> i64 {
        local_ms() + self.0.load(Ordering::Relaxed)
    }

    /// The exchange said it is `server_ms` now.
    pub fn set(&self, server_ms: i64) {
        self.0.store(server_ms - local_ms(), Ordering::Relaxed);
    }
}

fn local_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Sends a signed request to the first of `hosts` that can be reached.
/// Exchanges explain a refusal in the body, so it comes back whatever the
/// status.
pub async fn send(
    hosts: &[&str],
    build: impl Fn(&Client, &str) -> RequestBuilder,
) -> Result<(StatusCode, String), Error> {
    let mut failure = None;
    for host in hosts {
        let sent = async {
            let response = http::send(|client| build(client, host)).await?;
            let status = response.status();
            Ok::<_, http::Error>((status, response.text().await?))
        };
        match sent.await {
            Ok(answer) => return Ok(answer),
            Err(e) => failure = Some(e),
        }
    }
    Err(failure.expect("at least one host").into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::binance::Binance;

    fn snapshot(prices: &[(&str, f64)], whole: bool) -> quotes::Snapshot {
        let prices = prices.iter().map(|&(s, p)| (s.to_owned(), (p, p))).collect();
        quotes::Snapshot { prices, whole }
    }

    #[test]
    fn a_late_snapshot_cannot_repopulate_a_removed_or_replaced_account() {
        use crate::{credentials::Credentials, model::Shared};
        use std::collections::BTreeMap;
        let dir = tempfile::tempdir().unwrap();
        let id = ProviderId::Okx;
        let key = ApiKey { key: "fixture".into(), secret: "unused".into(), passphrase: None };
        let configured =
            Credentials { exchanges: BTreeMap::from([(id, key.clone())]), ..Default::default() };
        let (shared, control) = Shared::new(
            Default::default(),
            dir.path().join("settings.json"),
            configured,
            dir.path().join("credentials.json"),
        );
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let cx = gpui_kit::TestAppContext::single();
        let app = cx.update(|cx| App::new(cx, runtime.handle().clone(), shared));
        let epoch = control.borrow().account_epoch(id);
        let publish = |version| {
            portfolio_changed(&app, id, version, |a| {
                a.holdings = Some(portfolio::Holdings::default());
                true
            })
        };
        publish(epoch);
        assert!(app.shared().model().accounts[&id].holdings.is_some());
        app.shared().edit_credentials(|c| c.exchanges.clear()).unwrap();
        publish(epoch);
        assert!(app.shared().model().accounts.is_empty());
        app.shared()
            .edit_credentials(|c| {
                c.exchanges.insert(id, key);
            })
            .unwrap();
        publish(epoch);
        assert!(app.shared().model().accounts[&id].holdings.is_none());
        let active = control.borrow().account_epoch(id);
        assert_ne!(active, epoch);
        app.shared().set_paused(1, true);
        app.shared().set_paused(2, true);
        app.shared().set_paused(2, false);
        publish(control.borrow().account_epoch(id));
        assert!(app.shared().model().accounts[&id].holdings.is_none());
        app.shared().set_paused(1, false);
        let awake = control.borrow().account_epoch(id);
        assert_eq!(active.identity, awake.identity);
        assert_ne!(active, awake);
        publish(active);
        assert!(app.shared().model().accounts[&id].holdings.is_none());
        publish(awake);
        assert!(app.shared().model().accounts[&id].holdings.is_some());
    }

    #[test]
    fn a_closed_balance_does_not_resurrect_on_a_future_missing_quote() {
        let mut k = Kept::default();
        k.quote("BTC".into(), Price { last: 10., open: 8. }, true);
        k.quote("ETH".into(), Price { last: 20., open: 19. }, true);
        k.prune::<Binance>(&["BTC".into()]);
        assert!(k.prices.contains_key("BTC") && k.marks.contains_key("BTC"));
        assert!(!k.prices.contains_key("ETH") && !k.marks.contains_key("ETH"));
    }

    #[test]
    fn a_live_mark_uses_the_subscribed_exchange_symbol_and_renews_the_same_balance() {
        use crate::market::{bybit::Bybit, okx::Okx};
        use crate::portfolio::{Pricing, Wallet};

        fn check<E: Exchange>(text: &str) {
            let mut kept = Kept::default();
            kept.ledger.apply(
                [Read::balances(
                    portfolio::Segment::Spot,
                    Ok(vec![Balance::new(Wallet::Spot, "BTC", 1.25)]),
                )],
                100,
            );
            let (assets, symbols) = kept.needed::<E>();
            let id = E::symbol("BTC", "USDT");
            let direct = E::ID.provider().usdt_pair("BTC").unwrap();
            assert_eq!(direct.provider, E::ID);
            assert_eq!(direct.symbol, id);
            assert_eq!(direct.metadata().asset_id, "crypto:BTC");
            kept.take::<E>(&assets, &symbols, &snapshot(&[(&id, 91.)], true));
            kept.take::<E>(&assets, &symbols, &snapshot(&[], false));
            let old = kept.priced::<E>();
            assert_eq!(old.total, 113.75);
            assert!(old.pricing["BTC"].receipt().unwrap().cached);
            let routes = targets::<E>(&assets, &symbols);
            let (asset, price) = live_mark::<E>(&routes, text).unwrap();
            assert_eq!(asset, "BTC");
            assert!(kept.quote(asset, price, true));
            let next = kept.priced::<E>();
            assert_eq!(next.total, 125.);
            assert_eq!(next.change, 12.5);
            assert!(matches!(next.pricing["BTC"], Pricing::Market { reference: Some(90.), .. }));
            let mark = next.pricing["BTC"].receipt().unwrap();
            assert!(mark.live && !mark.cached);
            assert!(live_mark::<E>(&routes, &text.replace("BTC", "POTATO")).is_none());
            assert!(live_mark::<E>(&routes, &text.replace("\"100\"", "\"0\"")).is_none());
            assert!(live_mark::<E>(&routes, &text.replace("\"100\"", "\"NaN\"")).is_none());
        }
        check::<Okx>(
            r#"{"arg":{"channel":"tickers","instId":"BTC-USDT"},"data":[{"instId":"BTC-USDT","last":"100","open24h":"90","high24h":"122","low24h":"83","vol24h":"42","volCcy24h":"123"}]}"#,
        );
        check::<Bybit>(
            r#"{"topic":"tickers.BTCUSDT","data":{"symbol":"BTCUSDT","lastPrice":"100","prevPrice24h":"90","highPrice24h":"122","lowPrice24h":"83","volume24h":"42","turnover24h":"123"}}"#,
        );
        check::<Binance>(r#"{"data":{"s":"BTCUSDT","c":"100","o":"90"}}"#);
    }

    // repro: on a flaky link the pairs of OKX's earn balances (BTC, ETH) went
    // unanswered, were taken as unlisted for hours and lost their prices, so
    // the total dropped those balances.
    #[test]
    fn a_failed_snapshot_keeps_the_prices_it_missed() {
        let assets = ["BTC".to_owned(), "ETH".to_owned()];
        let symbols = ["BTCUSDT".to_owned(), "ETHUSDT".to_owned()];
        let mut kept = Kept::default();
        kept.take::<Binance>(
            &assets,
            &symbols,
            &snapshot(&[("BTCUSDT", 80_000.0), ("ETHUSDT", 2_300.0)], true),
        );
        // Nothing answered, or the socket dropped halfway: the network, not the pairs.
        kept.take::<Binance>(&assets, &symbols, &snapshot(&[], true));
        kept.take::<Binance>(&assets, &symbols, &snapshot(&[("BTCUSDT", 81_000.0)], false));
        kept.take::<Binance>(&assets, &symbols, &snapshot(&[("BTCUSDT", 81_500.0)], false));
        assert!(kept.unlisted.is_empty());
        assert_eq!(kept.prices["ETH"].last, 2_300.0);
        assert_eq!(kept.prices["BTC"].last, 81_500.0);
    }

    #[test]
    fn a_pair_quiet_through_whole_snapshots_in_a_row_is_unlisted() {
        let assets = ["BTC".to_owned(), "NOPE".to_owned()];
        let symbols = ["BTCUSDT".to_owned(), "NOPEUSDT".to_owned()];
        let mut kept = Kept::default();
        kept.prices.insert("NOPE".to_owned(), Price { last: 1.0, open: 1.0 });
        kept.take::<Binance>(&assets, &symbols, &snapshot(&[("BTCUSDT", 80_000.0)], true));
        assert!(kept.unlisted.is_empty() && kept.prices.contains_key("NOPE"));
        kept.take::<Binance>(&assets, &symbols, &snapshot(&[("BTCUSDT", 80_000.0)], true));
        assert!(kept.unlisted.contains_key("NOPEUSDT"));
        assert!(!kept.prices.contains_key("NOPE"));
    }
}
