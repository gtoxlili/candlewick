//! Menu bar quotes: one websocket carries every watched pair of the exchange
//! into the shared model. It is dropped whenever the pair set changes or
//! nobody can see the menu bar (sleep, display off), and re-established with
//! exponential backoff after failures. [`snapshot`] uses the same socket for
//! one look at a set of pairs.

use std::{collections::HashMap, time::Duration};

use crate::app::App;
use futures_util::{SinkExt, StreamExt};
use tokio::{
    sync::watch,
    time::{Instant, MissedTickBehavior, interval_at, sleep, timeout, timeout_at},
};
use tokio_tungstenite::tungstenite::Message;

use super::{Exchange, KEEPALIVE, inverse};
use crate::{
    market,
    model::{FeedControl, Quote, Status},
    net,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Every exchange pings or answers ours within 20 seconds, so this much
/// silence means a dead link (typically a network change the socket never
/// noticed).
const SILENCE_LIMIT: Duration = Duration::from_secs(45);
/// Exchanges push each pair as its own frame: Binance all of them within
/// moments once a second, which waiting this long turns into a single redraw.
const COALESCE: Duration = Duration::from_millis(120);
/// OKX pushes a pair up to ten times a second; the bar redraws no more often
/// than this, whichever exchange it is.
const REDRAW_INTERVAL: Duration = Duration::from_secs(1);
/// A session that lasted this long was healthy, so reconnect immediately
/// (exchanges close connections after a day or so).
const HEALTHY_SESSION: Duration = Duration::from_secs(60);
const MAX_BACKOFF_SECS: u64 = 60;

enum End {
    Reconfigure,
    Shutdown,
    Lost(String),
}

pub async fn run<E: Exchange>(app: App, mut control: watch::Receiver<FeedControl>) {
    // Start from the server that last worked; failures walk to the next.
    let mut preferred = 0;
    let mut failures: u32 = 0;
    loop {
        let wanted = market::wanted(&control.borrow_and_update(), E::ID);
        let market::Demand { symbols, paused, .. } = &wanted;
        if symbols.is_empty() || *paused != 0 {
            let status = if symbols.is_empty() { Status::Idle } else { Status::Paused };
            market::set_status(&app, E::ID, status);
            if market::changed(&mut control, E::ID, &wanted).await.is_err() {
                return;
            }
            continue;
        }

        market::set_status(&app, E::ID, Status::Connecting);
        let server = (preferred + failures as usize) % E::SOCKETS.len();
        let (host, port) = E::SOCKETS[server];
        let started = Instant::now();
        let routes = Routes::new::<E>(symbols, wanted.epoch);
        let path = E::quotes_path(&routes.symbols);
        let connecting = net::connect(host, port, &path);
        let end = tokio::select! {
            result = timeout(CONNECT_TIMEOUT, connecting) => match result {
                Err(_) => End::Lost("connection timed out".to_owned()),
                Ok(Err(e)) => End::Lost(e.to_string()),
                Ok(Ok((socket, route))) => {
                    log::info!("streaming {} quotes from {host} ({route})", E::ID.key());
                    preferred = server;
                    pump::<E>(&app, &mut control, &wanted, &routes, socket).await
                }
            },
            changed = market::changed(&mut control, E::ID, &wanted) => match changed {
                Ok(()) => End::Reconfigure,
                Err(_) => End::Shutdown,
            },
        };

        let reason = match end {
            End::Shutdown => return,
            End::Reconfigure => {
                failures = 0;
                continue;
            }
            End::Lost(reason) => reason,
        };
        log::warn!("{} quotes from {host} ended: {reason}", E::ID.key());
        if started.elapsed() >= HEALTHY_SESSION {
            failures = 0;
            continue;
        }
        failures += 1;
        let delay = Duration::from_secs((1u64 << (failures - 1).min(6)).min(MAX_BACKOFF_SECS));
        market::set_status(&app, E::ID, Status::Retrying { retry_in_secs: delay.as_secs() });
        tokio::select! {
            () = sleep(delay) => {}
            changed = market::changed(&mut control, E::ID, &wanted) => if changed.is_err() { return },
        }
    }
}

async fn pump<E: Exchange>(
    app: &App,
    control: &mut watch::Receiver<FeedControl>,
    wanted: &market::Demand,
    routes: &Routes,
    mut socket: net::Socket,
) -> End {
    for frame in E::quotes_subscribe(&routes.symbols) {
        if let Err(e) = socket.send(Message::text(frame)).await {
            return End::Lost(e.to_string());
        }
    }
    market::set_status(app, E::ID, Status::Live);
    let mut keepalive = interval_at(Instant::now() + KEEPALIVE, KEEPALIVE);
    keepalive.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let silence = sleep(SILENCE_LIMIT);
    let flush = sleep(Duration::ZERO);
    let initial = fill_missing::<E>(app, routes);
    let mut starting = true;
    tokio::pin!(silence, flush, initial);
    let mut dirty = false;
    let mut redrawn: Option<Instant> = None;

    loop {
        tokio::select! {
            changed = market::changed(control, E::ID, wanted) => {
                return if changed.is_ok() { End::Reconfigure } else { End::Shutdown };
            }
            () = &mut initial, if starting => starting = false,
            message = socket.next() => {
                silence.as_mut().reset(Instant::now() + SILENCE_LIMIT);
                match message {
                    Some(Ok(Message::Text(text))) => {
                        if apply::<E>(app, routes, &text) && !dirty {
                            dirty = true;
                            let mut at = Instant::now() + COALESCE;
                            if let Some(redrawn) = redrawn {
                                at = at.max(redrawn + REDRAW_INTERVAL);
                            }
                            flush.as_mut().reset(at);
                        }
                    }
                    // Pings are answered by tungstenite on the next read.
                    Some(Ok(Message::Close(frame))) => {
                        let reason = frame.map(|f| f.reason.to_string()).unwrap_or_default();
                        return End::Lost(format!("the server closed the connection {reason}").trim_end().to_owned());
                    }
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return End::Lost(e.to_string()),
                    None => return End::Lost("disconnected".to_owned()),
                }
            }
            _ = keepalive.tick(), if E::PING.is_some() => {
                if let Some(ping) = E::PING
                    && let Err(e) = socket.send(Message::text(ping)).await
                {
                    return End::Lost(e.to_string());
                }
            }
            () = &mut flush, if dirty => {
                dirty = false;
                redrawn = Some(Instant::now());
                market::quotes_changed(app);
            }
            () = &mut silence => return End::Lost("no quotes for too long".to_owned()),
        }
    }
}

/// Subscribe once per listed symbol even when both directions are watched.
struct Routes {
    origin: market::Origin,
    symbols: Vec<String>,
    targets: HashMap<String, Vec<(String, bool)>>,
}

impl Routes {
    fn new<E: Exchange>(wanted: &[String], epoch: crate::model::AccountEpoch) -> Self {
        let mut targets = HashMap::<_, Vec<_>>::new();
        for symbol in wanted {
            let pair = inverse::split(symbol);
            let native =
                pair.map_or_else(|| symbol.clone(), |(base, quote)| E::symbol(quote, base));
            targets
                .entry(native)
                .or_default()
                .push((market::instrument_id(E::ID, symbol), pair.is_some()));
        }
        let mut symbols: Vec<_> = targets.keys().cloned().collect();
        symbols.sort();
        Self { origin: market::Origin::begin(E::ID, epoch), symbols, targets }
    }

    fn quotes(
        &self,
        tick: super::Tick<'_>,
    ) -> impl Iterator<Item = (String, Quote, Option<f64>)> + '_ {
        self.targets.get(tick.symbol.as_ref()).into_iter().flatten().filter_map(
            move |(id, inverted)| {
                let (last, open) = if *inverted {
                    (inverse::reciprocal(tick.last)?, inverse::reciprocal(tick.open).unwrap_or(0.))
                } else {
                    (tick.last, tick.open)
                };
                let range = if *inverted {
                    tick.range.and_then(|span| {
                        crate::model::PriceRange::new(
                            inverse::reciprocal(span.high)?,
                            last,
                            inverse::reciprocal(span.low)?,
                        )
                    })
                } else {
                    tick.range
                };
                Some((
                    id.clone(),
                    Quote { last, open, range, ..Default::default() },
                    tick.source_time,
                ))
            },
        )
    }
}

/// Give the first socket frames a chance. Check again after the REST call
/// so a late response can never replace a live tick.
async fn fill_missing<E: Exchange>(app: &App, routes: &Routes) {
    sleep(Duration::from_millis(1500)).await;
    let missing = |model: &crate::model::Model, id: &str| {
        !model.quotes.contains_key(id) || model.quote_predates_feed(id, E::ID)
    };
    let symbols: Vec<_> = {
        let model = app.shared().model();
        routes
            .symbols
            .iter()
            .filter(|symbol| routes.targets[*symbol].iter().any(|(id, _)| missing(&model, id)))
            .map(String::as_str)
            .collect()
    };
    if symbols.is_empty() {
        return;
    }
    let ticks = E::initial_quotes(&symbols).await;
    if ticks.is_empty() {
        return;
    }
    let quotes: Vec<_> = {
        let model = app.shared().model();
        ticks
            .into_iter()
            .flat_map(|tick| routes.quotes(tick))
            .filter(|(id, _, _)| missing(&model, id))
            .collect()
    };
    if market::record_live_quotes(app, routes.origin, quotes) {
        market::quotes_changed(app);
    }
}

fn apply<E: Exchange>(app: &App, routes: &Routes, text: &str) -> bool {
    let Some(tick) = E::quote(text) else { return false };
    market::record_live_quotes(app, routes.origin, routes.quotes(tick))
}

/// How long [`snapshot`] waits for pairs to answer once subscribed; a pair
/// the exchange doesn't list never does.
const SNAPSHOT_WAIT: Duration = Duration::from_secs(3);

/// What a price snapshot heard.
pub struct Snapshot {
    /// The last price and the one 24 hours before, by symbol.
    pub prices: HashMap<String, (f64, f64)>,
    /// The socket stayed up until every pair answered or the wait was over,
    /// so a pair missing from `prices` had its whole chance to answer.
    pub whole: bool,
}

/// A socket subscribed to the tickers of `symbols`, on the first of the
/// exchange's servers that answers.
pub async fn subscribe<E: Exchange>(symbols: &[String]) -> Result<net::Socket, String> {
    let path = E::quotes_path(symbols);
    let mut failure = String::new();
    let mut connected = None;
    for &(host, port) in E::SOCKETS {
        match timeout(CONNECT_TIMEOUT, net::connect(host, port, &path)).await {
            Ok(Ok((socket, _))) => {
                connected = Some(socket);
                break;
            }
            Ok(Err(e)) => failure = e.to_string(),
            Err(_) => failure = "connection timed out".to_owned(),
        }
    }
    let mut socket = connected.ok_or(failure)?;
    for frame in E::quotes_subscribe(symbols) {
        socket.send(Message::text(frame)).await.map_err(|e| e.to_string())?;
    }
    Ok(socket)
}

/// The prices of each of `symbols` that answers within [`SNAPSHOT_WAIT`],
/// from a short-lived socket: each pair's first frame is all it needs.
pub async fn snapshot<E: Exchange>(symbols: &[String]) -> Result<Snapshot, String> {
    let mut prices = HashMap::new();
    if symbols.is_empty() {
        return Ok(Snapshot { prices, whole: true });
    }
    let mut socket = subscribe::<E>(symbols).await?;
    let deadline = Instant::now() + SNAPSHOT_WAIT;
    let mut whole = true;
    while prices.len() < symbols.len() {
        let Ok(message) = timeout_at(deadline, socket.next()).await else { break };
        match message {
            Some(Ok(Message::Text(text))) => {
                if let Some(tick) = E::quote(&text)
                    && tick.last.is_finite()
                    && tick.last > 0.
                    && symbols.iter().any(|s| s == tick.symbol.as_ref())
                {
                    prices.insert(tick.symbol.into_owned(), (tick.last, tick.open));
                }
            }
            Some(Ok(_)) => {}
            Some(Err(_)) | None => {
                whole = false;
                break;
            }
        }
    }
    let _ = socket.close(None).await;
    Ok(Snapshot { prices, whole })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{crypto::Tick, okx::Okx};

    #[test]
    fn one_subscription_prices_both_watchlist_directions() {
        let routes = Routes::new::<Okx>(
            &["ETH-BTC".into(), "~BTC-ETH".into()],
            FeedControl::default().chart_epoch(Okx::ID),
        );
        assert_eq!(routes.symbols, ["ETH-BTC"]);
        let source_time = Some(1_790_827_843_818.);
        let tick = Tick {
            symbol: "ETH-BTC".into(),
            last: 0.04,
            open: 0.05,
            range: crate::model::PriceRange::new(0.025, 0.04, 0.05),
            source_time,
        };
        let quotes = routes
            .quotes(tick)
            .map(|(id, q, at)| {
                assert_eq!(at, source_time);
                let span = q.range.unwrap();
                if id.contains('~') {
                    assert_eq!(
                        (span.low, span.high, span.fraction(q.last)),
                        (20., 40., Some(0.25))
                    );
                }
                (id, q.last, q.open)
            })
            .collect::<Vec<_>>();
        assert_eq!(quotes, [("okx:ETH-BTC".into(), 0.04, 0.05), ("okx:~BTC-ETH".into(), 25., 20.)]);
    }
}
