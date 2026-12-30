//! A view of a listed spot market in the other direction. Keep the view's
//! identity separate from the exchange symbol. In particular, a future
//! listing of BTC/ETH must not silently change a saved chart or alert.

use std::borrow::Cow;

use super::{Exchange, valid_asset};
use crate::{
    market::{Candle, Level, LiveEvent, Stats, Trade},
    model::Instrument,
};

pub fn symbol(base: &str, quote: &str) -> String {
    format!("~{base}-{quote}")
}

pub fn split(id: &str) -> Option<(&str, &str)> {
    let (base, quote) = id.strip_prefix('~')?.split_once('-')?;
    (valid_asset(base) && valid_asset(quote) && base != quote).then_some((base, quote))
}

impl Instrument {
    pub fn inverse_of(&self) -> Option<String> {
        if !self.provider.is_exchange() {
            return None;
        }
        let (base, quote) = split(&self.symbol)?;
        Some(format!("{quote}/{base}"))
    }
}

/// Exchange calls always see the listed pair. Reciprocals have no uniform
/// tick, so request the raw book and display prices by magnitude.
pub fn native<E: Exchange>(view: &Instrument) -> Cow<'_, Instrument> {
    let Some((base, quote)) = split(&view.symbol) else { return Cow::Borrowed(view) };
    let mut native = Instrument::bare(E::ID, &E::symbol(quote, base));
    native.base = quote.into();
    native.quote = base.into();
    Cow::Owned(native)
}

pub fn reciprocal(value: f64) -> Option<f64> {
    let inverse = value.recip();
    (inverse.is_finite() && inverse > 0.).then_some(inverse)
}

pub fn candle(candle: Candle) -> Option<Candle> {
    Some(Candle {
        time: candle.time,
        open: reciprocal(candle.open)?,
        high: reciprocal(candle.low)?,
        low: reciprocal(candle.high)?,
        close: reciprocal(candle.close)?,
        turnover: candle.turnover.inverse(),
        origin: Default::default(),
    })
}

fn quantity(price: f64, qty: f64) -> Option<f64> {
    let converted = price * qty;
    (converted.is_finite() && converted > 0.).then_some(converted)
}

pub fn trade(trade: Trade) -> Option<Trade> {
    Some(Trade {
        price: reciprocal(trade.price)?,
        qty: quantity(trade.price, trade.qty)?,
        direction: trade.direction.reversed(),
        ..trade
    })
}

fn levels(side: &mut Vec<Level>) {
    side.retain_mut(|level| {
        let Some(price) = reciprocal(level.price) else { return false };
        let Some(qty) = quantity(level.price, level.qty) else { return false };
        *level = Level { price, qty };
        true
    });
}

fn stats(native: Stats) -> Option<Stats> {
    let last = reciprocal(native.last)?;
    let open = native.change.and_then(|delta| reciprocal(native.last - delta));
    Some(Stats {
        last,
        high: native.low.and_then(reciprocal),
        low: native.high.and_then(reciprocal),
        volume: native.turnover.filter(|n| n.is_finite()),
        turnover: native.volume.filter(|n| n.is_finite()),
        change: open.map(|open| last - open),
        change_pct: open.and_then(|open| crate::portfolio::pct(last, open)),
        ..native
    })
}

pub fn event(event: LiveEvent) -> Option<LiveEvent> {
    Some(match event {
        LiveEvent::Stats { stats: value } => LiveEvent::Stats { stats: stats(value)? },
        LiveEvent::Tick { price, time } => LiveEvent::Tick { price: reciprocal(price)?, time },
        LiveEvent::Book { mut books } => {
            for book in std::sync::Arc::make_mut(&mut books) {
                // Best ask becomes best bid. The ordering within each side
                // already starts with the best price.
                std::mem::swap(&mut book.asks, &mut book.bids);
                levels(&mut book.asks);
                levels(&mut book.bids);
            }
            LiveEvent::Book { books }
        }
        LiveEvent::Trades { trades } => {
            LiveEvent::Trades { trades: trades.iter().copied().filter_map(trade).collect() }
        }
        LiveEvent::State { .. } => event,
        LiveEvent::Sessions(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{Book, Provider, binance::Binance, okx::Okx};

    #[test]
    fn identities_survive_resolution_without_a_watchlist() {
        for (provider, native_symbol) in [(&Binance as &dyn Provider, "ETHBTC"), (&Okx, "ETH-BTC")]
        {
            let mut view = provider.bare("~btc-eth").unwrap();
            provider.validate(&mut view).unwrap();
            assert_eq!(view.pair_label(), "BTC/ETH");
            assert_eq!(view.inverse_of().as_deref(), Some("ETH/BTC"));
            assert_eq!(view.metadata().asset_id, "crypto:BTC");
            assert_eq!(view.metadata().usd_conversion.unwrap().base, "ETH");
            let spec = provider.chart_spec(&view);
            assert_eq!(spec.volume_unit.as_deref(), Some("BTC"));
            assert_eq!(spec.turnover_unit, "ETH");
            assert!(spec.book_steps.is_empty());
            let listed = provider.bare(native_symbol).unwrap();
            assert_eq!(listed.metadata().asset_id, "crypto:ETH");
            assert_eq!(listed.quote, "BTC");
            assert_eq!(spec.link, provider.chart_spec(&listed).link);
            std::mem::swap(&mut view.base, &mut view.quote);
            assert!(provider.validate(&mut view).is_err());
            assert!(provider.bare("~BTC-BTC").is_none());
            assert!(provider.bare("~BTC-ETH-USDT").is_none());
        }
    }

    #[test]
    fn high_low_volume_and_percentage_have_the_new_denomination() {
        let bar = Candle {
            time: 1.,
            open: 0.025,
            high: 0.05,
            low: 0.02,
            close: 0.04,
            turnover: Default::default(),
            origin: Default::default(),
        };
        let inverted = candle(bar).unwrap();
        assert_eq!(
            (inverted.time, inverted.open, inverted.high, inverted.low, inverted.close),
            (1., 40., 50., 20., 25.)
        );
        let s =
            stats(super::super::stats(0.04, 0.025, 0.05, 0.02, 100., 3., Some(1_790_827_843_818.)))
                .unwrap();
        assert_eq!(
            (s.last, s.high, s.low, s.volume, s.turnover),
            (25., Some(50.), Some(20.), Some(3.), Some(100.))
        );
        assert_eq!((s.change, s.change_pct), (Some(-15.), Some(-37.5)));
        for price in [f64::NAN, f64::INFINITY, -1., 0.] {
            assert!(candle(Candle { low: price, ..bar }).is_none());
        }
    }

    #[test]
    fn taker_and_book_sides_flip_and_quantity_is_in_btc() {
        let trade = trade(Trade {
            id: 42,
            price: 0.04,
            qty: 2.,
            time: 1.,
            direction: crate::market::TradeDirection::from_sell(false),
            extended: false,
        })
        .unwrap();
        assert_eq!(
            (trade.id, trade.price, trade.qty, trade.direction),
            (42, 25., 0.08, crate::market::TradeDirection::Sell)
        );
        let book = Book {
            bids: vec![Level { price: 0.025, qty: 8. }],
            asks: vec![Level { price: 0.04, qty: 2. }, Level { price: 0.05, qty: 1. }],
        };
        let Some(LiveEvent::Book { books }) = event(LiveEvent::Book { books: vec![book].into() })
        else {
            panic!()
        };
        let book = &books[0];
        assert_eq!((book.bids[0].price, book.bids[1].price, book.bids[0].qty), (25., 20., 0.08));
        assert_eq!((book.asks[0].price, book.asks[0].qty), (40., 0.2));
    }
}
