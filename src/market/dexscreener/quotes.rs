//! Menu bar quotes for pools: DEX Screener's statistics, polled every
//! [`POLL`] for every watched pool in one request per chain. Nothing is
//! polled while nobody can see the bar.

use std::{collections::BTreeMap, time::Duration};

use crate::app::App;
use tokio::{sync::watch, time::sleep};

use super::{ID, gecko, parse, screener};
use crate::{
    market,
    model::{FeedControl, Quote, Status},
};

/// DEX Screener's edge turns a response over every 30 seconds; twice that
/// catches each new one within moments.
const POLL: Duration = Duration::from_secs(15);
const MAX_BACKOFF_SECS: u64 = 60;

pub async fn run(app: App, mut control: watch::Receiver<FeedControl>) {
    // The key as saved; the settings command hands over changes directly.
    gecko::configure(control.borrow().credentials.coingecko.clone().map(|k| k.key));
    let mut failures: u32 = 0;
    let mut live = false;
    loop {
        let wanted = market::wanted(&control.borrow_and_update(), ID);
        let market::Demand { symbols, paused, .. } = &wanted;
        if symbols.is_empty() || *paused != 0 {
            let status = if symbols.is_empty() { Status::Idle } else { Status::Paused };
            market::set_status(&app, ID, status);
            failures = 0;
            live = false;
            if market::changed(&mut control, ID, &wanted).await.is_err() {
                return;
            }
            continue;
        }
        if !live {
            market::set_status(&app, ID, Status::Connecting);
        }
        let origin = market::Origin::begin(ID, wanted.epoch);
        let (pairs, failure) = tokio::select! {
            found = refresh(symbols) => found,
            changed = market::changed(&mut control, ID, &wanted) => {
                if changed.is_err() { return; }
                failures = 0;
                continue;
            }
        };
        live = true;
        let delay = match failure {
            None => {
                failures = 0;
                POLL
            }
            Some(e) => {
                log::warn!("dexscreener quotes failed: {e}");
                failures += 1;
                Duration::from_secs((1u64 << (failures - 1).min(6)).min(MAX_BACKOFF_SECS))
            }
        };
        apply(&app, origin, &pairs, symbols, delay);
        tokio::select! {
            () = sleep(delay) => {}
            changed = market::changed(&mut control, ID, &wanted) => {
                if changed.is_err() {
                    return;
                }
                // Another pool set: ask again right away.
                failures = 0;
            }
        }
    }
}

/// One round over every chain's pools. Return the successful quotes even if a
/// chain failed. Only the missing pools are marked as stale.
async fn refresh(symbols: &[String]) -> (Vec<screener::Pair>, Option<market::Error>) {
    let mut by_chain: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for symbol in symbols {
        if let Some((chain, address)) = parse(symbol) {
            by_chain.entry(chain).or_default().push(address);
        }
    }
    let mut failure = None;
    let mut found = Vec::new();
    for (chain, addresses) in &by_chain {
        match screener::pairs(chain, addresses).await {
            Ok(pairs) => found.extend(pairs),
            Err(e) => failure = Some(e),
        }
    }
    (found, failure)
}

fn apply(
    app: &App,
    origin: market::Origin,
    pairs: &[screener::Pair],
    symbols: &[String],
    delay: Duration,
) {
    let mut pending: std::collections::HashSet<_> = symbols.iter().map(String::as_str).collect();
    let quotes: Vec<_> = pairs
        .iter()
        .filter_map(|pair| {
            let last = pair.price()?;
            let symbol = pair.symbol();
            if !pending.remove(symbol.as_str()) {
                return None;
            }
            let quote = Quote { last, open: pair.open().unwrap_or_default(), ..Default::default() };
            Some((market::instrument_id(ID, &symbol), quote, None))
        })
        .collect();
    let missed =
        pending.into_iter().map(|s| (market::instrument_id(ID, s), delay.as_secs())).collect();
    if market::record_poll(app, origin, quotes, missed) {
        market::quotes_changed(app);
    }
}
