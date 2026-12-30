//! Optional live protocol check. Only fixed public instruments. Does not
//! initialize App, a profile, account workers, the local API or notifications.

use super::*;
use std::time::{Duration, Instant};
use tokio::time::timeout;

async fn sample(mut item: Instrument) -> bool {
    let provider = item.provider.provider();
    let now = Instant::now();
    if item.provider.is_exchange() {
        item.base = "BTC".into();
        item.quote = "USDT".into();
        item.decimals = Some(2);
    }
    let id = item.id();
    let spec = provider.chart_spec(&item);
    let history = async {
        let period = if spec.book { 900 } else { 86_400 };
        let candles = provider.history(&item, period, None, 18).await?;
        if candles.len() < 2
            || !candles.windows(2).all(|w| w[1].time > w[0].time)
            || !candles
                .iter()
                .all(|c| c.time > 0. && c.close > 0. && c.low <= c.close && c.high >= c.close)
        {
            return Err(Error::Message("invalid history".into()));
        }
        let exchange = candles[0].origin == HistorySource::ShanghaiGold;
        let bars = if exchange {
            let reports = archive::totals(&candles).await?;
            if reports.len() != candles.len()
                || reports.iter().zip(&candles).any(|(r, c)| {
                    r.time != c.time
                        || r.close != c.close
                        || r.high != c.high
                        || r.low != c.low
                        || r.open != c.open
                })
            {
                return Err(Error::Message("SGE publication mismatch".into()));
            }
            reports
        } else {
            candles[..candles.len() - 1].to_vec()
        };
        for c in &bars {
            let valid = match c.turnover {
                Turnover::Unknown => spec.presentation == Presentation::NetAssetValue,
                Turnover::Amount(v) => spec.presentation == Presentation::Commodity && v > 0.,
                Turnover::Spot(pair) | Turnover::Split { total: pair, .. } => {
                    let mean = pair.amount / pair.volume;
                    (spec.source.is_exchange() || exchange)
                        && mean >= c.low * (1. - 1e-8)
                        && mean <= c.high * (1. + 1e-8)
                        && (spec.source != ProviderId::Binance
                            || matches!(c.turnover, Turnover::Split { .. }))
                }
            };
            if !valid {
                return Err(Error::Message("invalid candle totals or units".into()));
            }
        }
        Ok((candles.len(), candles.last().unwrap().time, candles[0].origin))
    };
    let stream = async {
        let (tx, mut rx) = channel::channel();
        let (stop, rx_stop) = oneshot::channel();
        let task = tokio::spawn(provider.stream(item.clone(), rx_stop, tx));
        let mut stats = None;
        let mut depth = 0;
        let mut prints = 0;
        let mut offline = 0;
        let _ = timeout(Duration::from_secs(19), async {
            while let Some(event) = rx.recv().await {
                match event.event {
                    LiveEvent::Stats { stats: s } if s.last > 0. => stats = Some(s),
                    LiveEvent::Trades { trades } => prints += trades.len(),
                    LiveEvent::Book { books } => {
                        if let Some(b) = books.first() {
                            depth = b.bids.len().min(b.asks.len());
                        }
                    }
                    LiveEvent::State { state: FeedState::Offline } => offline += 1,
                    _ => {}
                }
                if stats.is_some() && (!spec.book || (depth >= 1 && prints > 0)) {
                    break;
                }
            }
        })
        .await;
        let _ = stop.send(());
        task.abort();
        (stats, depth, prints, offline)
    };
    let (bars, (stats, depth, prints, offline)) =
        tokio::join!(timeout(Duration::from_secs(25), history), stream);
    let source = stats.and_then(|s| s.source_time);
    println!(
        "{id} took {:.2?} history={bars:?} source_ms={source:?} depth={depth} trades={prints} reconnects={offline}",
        now.elapsed()
    );
    matches!(bars, Ok(Ok(_)))
        && stats.is_some()
        && (!spec.book || (source.is_some() && depth > 0 && prints > 0))
}

#[tokio::test]
#[ignore = "reads public exchange and Eastmoney market data over the network"]
async fn public_market_protocols() {
    let mut tasks = tokio::task::JoinSet::new();
    for (id, symbol) in [
        (ProviderId::Binance, "BTCUSDT"),
        (ProviderId::Bybit, "BTCUSDT"),
        (ProviderId::Okx, "BTC-USDT"),
        (ProviderId::Eastmoney, "118.AU9999"),
        (ProviderId::Eastmoney, "150.110022"),
    ] {
        tasks.spawn(sample(id.provider().bare(symbol).unwrap()));
    }
    let mut good = 0;
    while let Some(result) = tasks.join_next().await {
        good += usize::from(result.unwrap());
    }
    assert_eq!(good, 5, "see per-source checks above");
}

/// A result guessed on directory failure is not evidence of a listed pair.
#[tokio::test]
#[ignore = "searches public directories and reads three spot feeds"]
async fn spot_venues_together() {
    let found = timeout(Duration::from_secs(40), search("BTC/USDT")).await.unwrap();
    let spot: Vec<_> =
        found.candidates.into_iter().filter(|c| c.instrument.provider.is_exchange()).collect();
    let ids: Vec<_> = spot.iter().map(|c| (c.instrument.id(), c.manual)).collect();
    println!("Spot listings (id, unverified): {ids:?}");
    let readings =
        futures_util::future::join_all(spot.into_iter().map(|c| sample(c.instrument))).await;
    assert!(readings.iter().all(|&live| live));
    assert_eq!(
        ids,
        [
            ("binance:BTCUSDT".into(), false),
            ("bybit:BTCUSDT".into(), false),
            ("okx:BTC-USDT".into(), false)
        ]
    );
}
