//! The bar, holdings, alerts, charts and one-shot API reads share one round
//! of CLI snapshots. A chart can request a symbol outside the watchlist.

use std::{collections::BTreeMap, sync::LazyLock, time::Duration};

use tokio::{
    sync::{oneshot, watch},
    time::sleep,
};

use super::{
    ID, POLL,
    api::{self, Snapshot},
    cli, session,
};
use crate::{
    app::App,
    market::{self, Error, FeedState, LiveEvent},
    model::{FeedControl, Quote, Status},
};

#[derive(Clone, Copy, PartialEq)]
enum Update {
    Connecting,
    Offline,
    Quote(Snapshot),
}

struct Channel {
    readers: usize,
    updates: watch::Sender<Update>,
}

type Channels = BTreeMap<String, Channel>;
static CHARTS: LazyLock<watch::Sender<Channels>> =
    LazyLock::new(|| watch::Sender::new(BTreeMap::new()));

/// Register synchronously so cancellation (including task abort) always
/// releases exactly one subscription. Only the first and last wake the feed.
struct Subscription(String);

impl Subscription {
    fn open(symbol: String) -> (Self, watch::Receiver<Update>) {
        let mut receiver = None;
        CHARTS.send_if_modified(|channels| {
            let channel = channels.entry(symbol.clone()).or_insert_with(|| Channel {
                readers: 0,
                updates: watch::Sender::new(Update::Connecting),
            });
            channel.readers += 1;
            receiver = Some(channel.updates.subscribe());
            channel.readers == 1
        });
        (Self(symbol), receiver.expect("subscribed"))
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        CHARTS.send_if_modified(|channels| {
            let Some(channel) = channels.get_mut(&self.0) else { return false };
            channel.readers -= 1;
            if channel.readers != 0 {
                return false;
            }
            channels.remove(&self.0);
            true
        });
    }
}

pub async fn stream(
    symbol: String,
    mut stop: oneshot::Receiver<()>,
    events: crate::market::channel::Sender,
) {
    let (_subscription, mut updates) = Subscription::open(symbol);
    let mut state = None;
    loop {
        let update = *updates.borrow_and_update();
        let next = match update {
            Update::Connecting => FeedState::Connecting,
            Update::Offline => FeedState::Offline,
            Update::Quote(_) => FeedState::Live,
        };
        if state != Some(next) {
            if events.send(LiveEvent::State { state: next }).is_err() {
                return;
            }
            state = Some(next);
        }
        if let Update::Quote(snapshot) = update {
            if let Some(time) = snapshot.time {
                let _ = events.send(LiveEvent::Tick { price: snapshot.last, time });
            }
            let _ = events.send(LiveEvent::Stats { stats: snapshot.stats() });
        }
        tokio::select! {
            _ = &mut stop => return,
            () = events.closed() => return,
            result = updates.changed() => if result.is_err() { return; },
        }
    }
}

type Batch = BTreeMap<String, Snapshot>;

fn publish(batch: &Batch) {
    for (symbol, channel) in CHARTS.borrow().iter() {
        let next = batch.get(symbol).copied().map_or(Update::Offline, Update::Quote);
        channel.updates.send_if_modified(|old| {
            if *old == next {
                return false;
            }
            *old = next;
            true
        });
    }
}

pub async fn run(app: App, mut control: watch::Receiver<FeedControl>) {
    let mut charts = CHARTS.subscribe();
    let mut access = cli::ACCESS.subscribe();
    loop {
        let wanted = market::wanted(&control.borrow_and_update(), ID);
        let mut symbols = wanted.symbols.clone();
        symbols.extend(charts.borrow_and_update().keys().cloned());
        symbols.sort();
        symbols.dedup();
        let connected = *access.borrow_and_update() == cli::Access::Ready;
        let resting = if symbols.is_empty() {
            Some(Status::Idle)
        } else if !connected {
            Some(Status::NoCredentials)
        } else if wanted.paused != 0 {
            Some(Status::Paused)
        } else {
            None
        };
        if let Some(status) = resting {
            market::set_status(&app, ID, status);
            publish(&Batch::new());
        }
        tokio::select! {
            result = market::changed(&mut control, ID, &wanted) => if result.is_err() { return; },
            _ = charts.changed() => {},
            _ = access.changed() => app.notify(crate::app::Topic::Settings),
            () = poll(&app, &symbols,wanted.epoch), if resting.is_none() => unreachable!(),
        }
    }
}

async fn poll(app: &App, symbols: &[String], epoch: crate::model::AccountEpoch) {
    let mut failures = 0u32;
    let mut settled_until = None;
    market::set_status(app, ID, Status::Connecting);
    loop {
        let trading = session::trading_today().await;
        let now = session::now();
        let next = session::next_sample(now, trading);
        if next > now && settled_until.is_some_and(|until| now < until) {
            sleep(session::rest(next - now)).await;
            continue;
        }
        let origin = market::Origin::begin(ID, epoch);
        let mut batch = Batch::new();
        let result = refresh(symbols, &mut batch).await;
        let delay = match result {
            Ok(()) => {
                failures = 0;
                settled_until = (next > now).then_some(next);
                if next > now { session::rest(next - session::now()) } else { POLL }
            }
            Err(e) => {
                log::warn!("Tonghuashun snapshots: {e}");
                settled_until = None;
                let seconds = if cli::limited() {
                    86_400 - session::local(session::now()).1
                } else {
                    (3 << failures.min(5)).min(60)
                } as u64;
                failures += 1;
                Duration::from_secs(seconds)
            }
        };
        let missed = symbols
            .iter()
            .filter(|s| !batch.contains_key(*s))
            .map(|s| (market::instrument_id(ID, s), delay.as_secs()))
            .collect();
        let quotes = batch.iter().map(|(symbol, snapshot)| {
            let quote = Quote {
                last: snapshot.last,
                open: snapshot.prev_close.unwrap_or(0.0),
                range: crate::model::PriceRange::from_stats(snapshot.stats()),
                ..Default::default()
            };
            (market::instrument_id(ID, symbol), quote, snapshot.time)
        });
        // Publish to chart readers under the same pause fence as the
        // watchlist. An omitted code retains a clearly stale last mark.
        if market::record_batch(app, origin, quotes, Some(missed), || publish(&batch)) {
            market::quotes_changed(app);
        }
        sleep(delay).await;
    }
}

/// Preserve successful batches even if another domain is unavailable.
async fn refresh(symbols: &[String], batch: &mut Batch) -> Result<(), Error> {
    let directory = api::directory().await?;
    let mut groups = BTreeMap::<_, Vec<&str>>::new();
    for symbol in symbols {
        if let Some(kind) = directory.kind(symbol) {
            groups.entry(kind.domain()).or_default().push(symbol);
        }
    }
    let mut failure = None;
    for (domain, codes) in groups {
        for group in codes.chunks(100) {
            match api::snapshots(domain, group).await {
                Ok(rows) => batch.extend(rows),
                Err(e) => failure = Some(e),
            }
        }
    }
    if let Some(error) = failure {
        return Err(error);
    }
    if batch.is_empty() {
        return Err(Error::Message(t!("error.noQuote", source = ID.name())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_of_the_same_chart_share_a_snapshot_until_the_last_closes() {
        let symbol = "000001.SH";
        let (first, _) = Subscription::open(symbol.into());
        let (second, updates) = Subscription::open(symbol.into());
        assert_eq!(CHARTS.borrow()[symbol].readers, 2);
        drop(first);
        publish(&Batch::new());
        assert!(matches!(*updates.borrow(), Update::Offline));
        drop(second);
        assert!(!CHARTS.borrow().contains_key(symbol));
    }
}
