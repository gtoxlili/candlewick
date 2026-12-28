//! Panels: the order book and trades beside the chart, the hover card over
//! it, the day's figures below it, and the buy/sell split above the trades
//! where there is no book. They read the market, spec and analysis through
//! [`ChartModel`] and change choices through its commands.

mod hover;
mod order_book;
pub mod profile;
mod stats;
mod trades;

pub use hover::HoverCard;
pub use order_book::OrderBookPanel;
pub use profile::ProfilePanel;
pub use stats::{FlowHeader, StatsGrid};
pub use trades::TradesPanel;

use crate::{
    format,
    market::{Book, Level, Onchain},
    ui::chart::model_state::ChartModel,
};
use gpui_kit::{Entity, IntoElement, ParentElement, SharedString, Styled, div, px, relative};

use crate::model::Instrument;

/// Decimals for prices in this window: the pair's tick precision when the
/// instrument states it, else about six significant digits of the last price.
pub(crate) fn price_decimals(instrument: Option<&Instrument>, last: Option<f64>) -> usize {
    format::decimals(last.unwrap_or(0.0), instrument.and_then(|i| i.decimals))
}

/// Running totals from the best level outwards.
pub(crate) fn totals(levels: &[Level]) -> Vec<f64> {
    let mut total = 0.0;
    levels.iter().map(|level| (total += level.qty, total).1).collect()
}

/// One scale for both sides of the book, so their depth bars compare.
pub(crate) fn deepest(ask_totals: &[f64], bid_totals: &[f64]) -> f64 {
    let deepest =
        ask_totals.last().copied().unwrap_or(0.0).max(bid_totals.last().copied().unwrap_or(0.0));
    if deepest > 0.0 { deepest } else { 1.0 }
}

/// Share of resting size on the bid side across the visible depth, 0–100.
/// None when the book has no multi-level depth (e.g. a top-of-book quote alone).
pub fn bid_share(book: &Book) -> Option<f64> {
    if !book.has_depth() {
        return None;
    }
    let bids: f64 = book.bids.iter().map(|level| level.qty).sum();
    let asks: f64 = book.asks.iter().map(|level| level.qty).sum();
    let total = bids + asks;
    if total > 0.0 { Some(bids / total * 100.0) } else { None }
}

/// Whether this instrument counts book and trade sizes in whole shares.
pub(crate) fn whole_qty(instrument: Option<&Instrument>) -> bool {
    instrument.is_some_and(|i| i.metadata().quantity_unit == crate::market::QuantityUnit::Shares)
}

/// Formats a book, quote or trade size according to the instrument's unit.
pub(crate) fn format_qty(value: f64, whole: bool) -> String {
    if whole { format::shares(value) } else { format::qty(value) }
}

/// Share of the day's swaps that bought the token, 0–100.
pub fn buy_share(onchain: &Onchain) -> Option<f64> {
    let total = f64::from(onchain.buys + onchain.sells);
    (total > 0.0).then(|| f64::from(onchain.buys) / total * 100.0)
}

/// Width of the price column; the size column takes the rest, the trailing
/// column (total or clock) has the last share. The same for heads and rows.
pub(crate) const PRICE_COLUMN: f32 = 0.36;
pub(crate) const TRAILING_COLUMN: f32 = 0.30;

/// How much of the scale one level's running total covers, 0–1.
pub(crate) fn bar_share(total: f64, scale: f64) -> f32 {
    if scale <= 0.0 { 0.0 } else { (total / scale).clamp(0.0, 1.0) as f32 }
}

/// Decimals that show a grouping step exactly: `0.001` → 3, `10` → 0.
pub(crate) fn step_decimals(step: f64) -> usize {
    (-(step.log10() + 1e-9).floor()).max(0.0) as usize
}

/// Column heads, loading spinner and spread pill, shared across side panels.
pub(crate) use self::order_book::{header_row, loading, spread_pill};

/// The bid/ask (or buy/sell) split bar: a share filling from the left in the
/// up color, the rest in the down color.
pub(crate) fn share_bar(share: f64, palette: crate::ui::theme::Palette) -> impl IntoElement {
    div()
        .h(px(4.))
        .flex()
        .gap(px(2.))
        .overflow_hidden()
        .rounded_full()
        .child(div().rounded_full().bg(palette.up).w(relative((share / 100.0) as f32)))
        .child(div().flex_1().rounded_full().bg(palette.down))
}

/// `share%`/`100 − share%` ends above the bar, in their colors.
pub(crate) fn share_ends(
    left_label: impl Into<SharedString>,
    right_label: impl Into<SharedString>,
    palette: crate::ui::theme::Palette,
) -> impl IntoElement {
    let left: SharedString = left_label.into();
    let right: SharedString = right_label.into();
    div()
        .flex()
        .justify_between()
        .text_size(px(10.))
        .mb(px(4.))
        .child(div().text_color(palette.up).whitespace_nowrap().child(left))
        .child(div().text_color(palette.down).whitespace_nowrap().child(right))
}

/// The app handle the model holds, for reading settings while rendering.
pub(crate) fn app_of(model: &Entity<ChartModel>, cx: &gpui_kit::App) -> crate::app::App {
    model.read(cx).app().clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{Book, Level, Onchain};

    fn level(price: f64, qty: f64) -> Level {
        Level { price, qty }
    }

    fn book(bids: &[(f64, f64)], asks: &[(f64, f64)]) -> Book {
        Book {
            bids: bids.iter().map(|(p, q)| level(*p, *q)).collect(),
            asks: asks.iter().map(|(p, q)| level(*p, *q)).collect(),
        }
    }

    fn onchain(buys: u32, sells: u32) -> Onchain {
        Onchain { liquidity: None, market_cap: None, fdv: None, buys, sells }
    }

    #[test]
    fn totals_run_from_the_best_level_outwards() {
        assert_eq!(
            totals(&[level(1.0, 2.0), level(2.0, 3.0), level(3.0, 0.5)]),
            vec![2.0, 5.0, 5.5]
        );
        assert!(totals(&[]).is_empty());
        assert_eq!(deepest(&[2.0, 5.0], &[3.0, 4.0]), 5.0);
        assert_eq!(deepest(&[2.0], &[]), 2.0);
        assert_eq!(deepest(&[], &[]), 1.0);
        assert_eq!(bar_share(2.5, 5.0), 0.5);
        assert_eq!(bar_share(7.0, 5.0), 1.0);
        assert_eq!(bar_share(-1.0, 5.0), 0.0);
        assert_eq!(bar_share(1.0, 0.0), 0.0);
    }

    #[test]
    fn shares_read_percent_of_their_totals() {
        assert_eq!(bid_share(&book(&[(1.0, 3.0), (0.9, 1.0)], &[(2.0, 1.0)])), Some(80.0));
        assert_eq!(bid_share(&book(&[], &[(2.0, 1.0), (2.1, 1.0)])), Some(0.0));
        assert_eq!(bid_share(&book(&[(1.0, 3.0)], &[(2.0, 1.0)])), None);
        assert_eq!(bid_share(&book(&[], &[(2.0, 1.0)])), None);
        assert_eq!(bid_share(&book(&[], &[])), None);
        assert_eq!(buy_share(&onchain(7, 3)), Some(70.0));
        assert_eq!(buy_share(&onchain(0, 0)), None);
    }

    #[test]
    fn step_decimals_show_the_step_exactly() {
        assert_eq!(step_decimals(0.001), 3);
        assert_eq!(step_decimals(0.01), 2);
        assert_eq!(step_decimals(0.1), 1);
        assert_eq!(step_decimals(1.0), 0);
        assert_eq!(step_decimals(10.0), 0);
    }
}
