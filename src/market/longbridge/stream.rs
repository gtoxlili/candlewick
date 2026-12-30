//! The chart's live feed for one stock: the day's statistics from quote
//! pushes, the book (as many levels as the account's quote package gives)
//! merged from depth pushes, and every trade. A snapshot starts it off and
//! follows every reconnection.

use std::{collections::BTreeMap, future::Future, pin::Pin};

use tokio::sync::oneshot;

use super::{
    decimal,
    proto::{self, cmd, trade_session},
    service::{self, Push},
};
use crate::{
    market::{Book, Error, FeedState, Level, LiveEvent, Trade},
    model::Instrument,
};

type Snapshot = Pin<Box<dyn Future<Output = Result<Depth, Error>> + Send>>;

pub(super) async fn run(
    instrument: Instrument,
    mut stop: oneshot::Receiver<()>,
    events: crate::market::channel::Sender,
) {
    let symbol = instrument.symbol;
    if !send(&events, LiveEvent::State { state: FeedState::Connecting }) {
        return;
    }
    let Ok(mut watch) = service::watch(&symbol) else {
        send(&events, LiveEvent::State { state: FeedState::Offline });
        return;
    };
    let mut pending: Option<Snapshot> = None;
    let mut depth: Option<Depth> = None;
    let mut live = false;

    loop {
        tokio::select! {
            _ = &mut stop => return,
            result = next(&mut pending) => {
                pending = None;
                let next = result.unwrap_or_else(|e| {
                    log::info!("depth for {symbol} unavailable: {e}");
                    Depth::default()
                });
                let book = next.book();
                depth = Some(next);
                if !send(&events, LiveEvent::Book { books: vec![book].into() }) {
                    return;
                }
            }
            push = watch.pushes.recv() => {
                let sent = match push {
                    None => {
                        send(&events, LiveEvent::State { state: FeedState::Offline });
                        return;
                    }
                    Some(Push::Offline) => {
                        pending = None;
                        depth = None;
                        live = false;
                        send(&events, LiveEvent::State { state: FeedState::Offline })
                    }
                    Some(Push::Unavailable) => {
                        live = false;
                        send(&events, LiveEvent::State { state: FeedState::Offline })
                    }
                    Some(Push::Resumed) => {
                        live = false;
                        depth = None;
                        pending = Some(Box::pin(snapshot(symbol.clone())));
                        send(&events, LiveEvent::State { state: FeedState::Connecting })
                    }
                    Some(Push::Quote(prices)) => {
                        let sent = send(&events, LiveEvent::Sessions(prices))
                            && (live || send(&events, LiveEvent::State { state: FeedState::Live }));
                        live = true;
                        sent
                    }
                    Some(Push::Depth(push)) => match &mut depth {
                        Some(depth) => {
                            depth.apply(&push.ask, &push.bid);
                            send(&events, LiveEvent::Book { books: vec![depth.book()].into() })
                        }
                        None => true,
                    },
                    Some(Push::Trades(push)) => {
                        let mut trades: Vec<Trade> = push.trade.iter().map(trade).collect();
                        trades.sort_by(|a, b| a.time.total_cmp(&b.time));
                        trades.is_empty() || send(&events, LiveEvent::Trades { trades: trades.into() })
                    }
                };
                if !sent {
                    return;
                }
            }
        }
    }
}

/// Resolves with the pending snapshot, or never while there is none.
async fn next(pending: &mut Option<Snapshot>) -> Result<Depth, Error> {
    match pending {
        Some(snapshot) => snapshot.await,
        None => std::future::pending().await,
    }
}

async fn snapshot(symbol: String) -> Result<Depth, Error> {
    let request = proto::SecurityRequest { symbol };
    let book: proto::DepthResponse = service::call(cmd::DEPTH, &request).await?;
    let mut depth = Depth::default();
    depth.replace(&book.ask, &book.bid);
    Ok(depth)
}

/// The book by position (1 = best), as depth pushes update it.
#[derive(Default)]
struct Depth {
    asks: BTreeMap<i32, Level>,
    bids: BTreeMap<i32, Level>,
}

impl Depth {
    /// A queried book lists its levels best first, without positions.
    fn replace(&mut self, asks: &[proto::Depth], bids: &[proto::Depth]) {
        let numbered = |levels: &[proto::Depth]| -> Vec<proto::Depth> {
            (1..)
                .zip(levels)
                .map(|(position, level)| proto::Depth { position, ..level.clone() })
                .collect()
        };
        *self = Self::default();
        self.apply(&numbered(asks), &numbered(bids));
    }

    /// Pushed changes, by position. A level without a price has emptied.
    fn apply(&mut self, asks: &[proto::Depth], bids: &[proto::Depth]) {
        for (side, levels) in [(&mut self.asks, asks), (&mut self.bids, bids)] {
            for level in levels {
                let price = decimal(&level.price);
                if price > 0.0 {
                    side.insert(level.position, Level { price, qty: level.volume as f64 });
                } else {
                    side.remove(&level.position);
                }
            }
        }
    }

    fn book(&self) -> Book {
        Book {
            asks: self.asks.values().copied().collect(),
            bids: self.bids.values().copied().collect(),
        }
    }
}

/// Longbridge trades carry no id, so one is made from the second and the
/// trade's content: the same trade gets the same id whether it arrives in a
/// push or a query, and ids still order by time.
pub(super) fn trade(trade: &proto::Trade) -> Trade {
    // FNV-1a over what distinguishes trades within a second.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let content = [
        trade.price.as_bytes(),
        &trade.volume.to_le_bytes(),
        trade.trade_type.as_bytes(),
        &[trade.direction as u8],
    ];
    for byte in content.into_iter().flatten() {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    use crate::market::TradeDirection;
    Trade {
        id: (trade.timestamp as u64) << 20 | (hash & 0xf_ffff),
        price: decimal(&trade.price),
        qty: trade.volume as f64,
        time: trade.timestamp as f64 * 1000.0,
        direction: match trade.direction {
            1 => TradeDirection::Down,
            2 => TradeDirection::Up,
            _ => TradeDirection::Neutral,
        },
        extended: trade.trade_session != trade_session::INTRADAY,
    }
}

/// False once the window is gone.
fn send(events: &crate::market::channel::Sender, event: LiveEvent) -> bool {
    events.send(event).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(price: &str, volume: i64, timestamp: i64) -> proto::Trade {
        proto::Trade {
            price: price.into(),
            volume,
            timestamp,
            trade_type: String::new(),
            direction: 2,
            trade_session: 0,
        }
    }

    #[test]
    fn neutral_is_a_real_direction_and_legacy_trade_json_keeps_its_boolean() {
        use crate::market::TradeDirection;
        for (code, side, sell) in [
            (0, TradeDirection::Neutral, false),
            (1, TradeDirection::Down, true),
            (2, TradeDirection::Up, false),
            (37, TradeDirection::Neutral, false),
        ] {
            let mut source = raw("10.5", 100, 1_790_000_000);
            source.direction = code;
            let print = trade(&source);
            assert_eq!(print.direction, side);
            let wire = serde_json::to_value(print).unwrap();
            assert_eq!(wire["sell"], sell);
            assert!(wire.get("direction").is_none());
        }
    }

    #[test]
    fn trade_ids_are_stable_and_ordered_by_time() {
        let a = trade(&raw("10.5", 100, 1_790_000_000));
        let again = trade(&raw("10.5", 100, 1_790_000_000));
        let other = trade(&raw("10.6", 100, 1_790_000_000));
        let later = trade(&raw("10.4", 100, 1_790_000_001));
        assert_eq!(a.id, again.id);
        assert_ne!(a.id, other.id);
        assert!(later.id > a.id && later.id > other.id);
        assert!(a.id < 1 << 53, "exact as a JSON number");
    }

    #[test]
    fn depth_pushes_update_levels_by_position() {
        let level = |position, price: &str, volume| proto::Depth {
            position,
            price: price.into(),
            volume,
            order_num: 1,
        };
        let mut depth = Depth::default();
        depth.replace(&[level(0, "10.1", 5), level(0, "10.2", 7)], &[level(0, "10.0", 3)]);
        depth.apply(&[level(2, "", 0)], &[level(1, "9.9", 4)]);
        let book = depth.book();
        assert_eq!(book.asks.iter().map(|l| l.price).collect::<Vec<_>>(), [10.1]);
        assert_eq!(book.bids.iter().map(|l| (l.price, l.qty)).collect::<Vec<_>>(), [(9.9, 4.0)]);
    }
}
