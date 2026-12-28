//! The column beside a chart that has no book or tape worth showing: what
//! kind of investment this is and the facts its holder looks at, then what
//! the user holds of it. Funds get their returns over the published values,
//! gold its unit and session, indexes their day.

use gpui_kit::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, Window,
    div, prelude::FluentBuilder as _, px,
};

use super::super::{market::Market, model_state::ChartModel};
use crate::{
    api, format,
    market::{AssetClass, Candle},
    ui::{self, theme::Palette, widgets},
};

pub struct ProfilePanel {
    model: Entity<ChartModel>,
}

impl ProfilePanel {
    pub fn new(model: Entity<ChartModel>) -> Self {
        Self { model }
    }
}

/// The change from the last close at or before `days` before the latest one
/// to the latest, in percent; none when the loaded values do not reach back
/// that far.
pub fn period_change(candles: &[Candle], days: f64) -> Option<f64> {
    let last = candles.last()?;
    let since = last.time - days * 86_400.;
    if candles.first()?.time > since {
        return None;
    }
    let start = candles.iter().rev().find(|candle| candle.time <= since)?;
    format::change_pct(last.close, start.close)
}

/// The deepest fall from a running high to a later low, in percent (a
/// positive number), over the closes given.
pub fn max_drawdown(candles: &[Candle]) -> Option<f64> {
    let mut peak = f64::MIN;
    let mut deepest: Option<f64> = None;
    for candle in candles {
        peak = peak.max(candle.close);
        if peak > 0. {
            let fall = (peak - candle.close) / peak * 100.;
            deepest = Some(deepest.map_or(fall, |deepest| deepest.max(fall)));
        }
    }
    deepest
}

fn class_name(class: AssetClass) -> &'static str {
    match class {
        AssetClass::Crypto => t!("chart.class.crypto"),
        AssetClass::Token => t!("chart.class.token"),
        AssetClass::Stock => t!("chart.class.stock"),
        AssetClass::ListedFund => t!("chart.class.listedFund"),
        AssetClass::Index => t!("chart.class.index"),
        AssetClass::Fund => t!("chart.class.fund"),
        AssetClass::Gold => t!("chart.class.gold"),
    }
}

fn row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    palette: Palette,
) -> gpui_kit::Div {
    div()
        .flex()
        .items_baseline()
        .justify_between()
        .gap_3()
        .py(px(5.))
        .child(div().text_color(palette.muted).whitespace_nowrap().child(label.into()))
        .child(ui::tabular(div().whitespace_nowrap().child(value.into())))
}

fn signed_row(label: &str, pct: Option<f64>, palette: Palette) -> gpui_kit::Div {
    let (text, color) = match pct {
        Some(pct) => (
            format::change_signed(pct),
            match format::direction(pct) {
                format::Direction::Up => palette.up,
                format::Direction::Down => palette.down,
                format::Direction::Flat => palette.foreground,
            },
        ),
        None => ("—".to_owned(), palette.faint),
    };
    div()
        .flex()
        .items_baseline()
        .justify_between()
        .gap_3()
        .py(px(5.))
        .child(div().text_color(palette.muted).whitespace_nowrap().child(label.to_owned()))
        .child(ui::tabular(div().text_color(color).whitespace_nowrap().child(text)))
}

fn heading(text: impl Into<SharedString>, palette: Palette) -> gpui_kit::Div {
    div()
        .pt_3()
        .pb_1()
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.muted)
        .child(text.into())
}

impl Render for ProfilePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let app = model.app().clone();
        let palette = Palette::current(&app, cx);
        let Some(instrument) = model.instrument().cloned() else { return div() };
        let meta = instrument.metadata();
        let class = meta.asset_class;
        let stats = model.market().and_then(Market::stats);
        let candles: Vec<Candle> =
            model.market().map(|market| market.current().candles().to_vec()).unwrap_or_default();
        let decimals = format::decimals(stats.map_or(0., |s| s.last), instrument.decimals);
        let price = |value: Option<f64>| {
            value.map_or_else(|| "—".to_owned(), |v| format::price(v, decimals))
        };
        let source = model.spec().map(|spec| spec.source.name()).unwrap_or_default();

        let mut facts = div().flex().flex_col();
        match class {
            AssetClass::Fund => {
                facts = facts
                    .child(signed_row(
                        t!("chart.profile.month"),
                        period_change(&candles, 30.),
                        palette,
                    ))
                    .child(signed_row(
                        t!("chart.profile.quarter"),
                        period_change(&candles, 90.),
                        palette,
                    ))
                    .child(signed_row(
                        t!("chart.profile.halfYear"),
                        period_change(&candles, 180.),
                        palette,
                    ))
                    .child(signed_row(
                        t!("chart.profile.year"),
                        period_change(&candles, 365.),
                        palette,
                    ))
                    .child(row(
                        t!("chart.profile.drawdown"),
                        max_drawdown(&candles)
                            .map_or_else(|| "—".to_owned(), |d| format!("{d:.2}%")),
                        palette,
                    ))
                    .child(
                        div()
                            .pt_1()
                            .text_xs()
                            .text_color(palette.faint)
                            .whitespace_normal()
                            .child(t!("chart.profile.navNote")),
                    );
            }
            AssetClass::Gold => {
                facts = facts
                    .child(row(t!("chart.profile.unit"), t!("chart.profile.perGram"), palette))
                    .child(row(
                        t!("chart.profile.dayHigh"),
                        price(stats.and_then(|s| s.high)),
                        palette,
                    ))
                    .child(row(
                        t!("chart.profile.dayLow"),
                        price(stats.and_then(|s| s.low)),
                        palette,
                    ))
                    .child(row(
                        t!("chart.profile.previousClose"),
                        price(stats.and_then(|s| Some(s.last - s.change?))),
                        palette,
                    ));
            }
            AssetClass::Index | AssetClass::Stock | AssetClass::ListedFund => {
                let amplitude = stats.and_then(|s| {
                    let (high, low) = (s.high?, s.low?);
                    let close = s.last - s.change?;
                    if close > 0. { Some((high - low) / close * 100.) } else { None }
                });
                facts = facts
                    .child(row(
                        t!("chart.profile.dayHigh"),
                        price(stats.and_then(|s| s.high)),
                        palette,
                    ))
                    .child(row(
                        t!("chart.profile.dayLow"),
                        price(stats.and_then(|s| s.low)),
                        palette,
                    ))
                    .child(row(
                        t!("chart.profile.amplitude"),
                        amplitude.map_or_else(|| "—".to_owned(), |a| format!("{a:.2}%")),
                        palette,
                    ))
                    .child(row(
                        t!("chart.profile.turnover"),
                        stats
                            .and_then(|s| s.turnover)
                            .map_or_else(|| "—".to_owned(), format::compact),
                        palette,
                    ))
                    .when(class == AssetClass::Index, |facts| {
                        facts.child(
                            div()
                                .pt_1()
                                .text_xs()
                                .text_color(palette.faint)
                                .whitespace_normal()
                                .child(t!("chart.profile.indexNote")),
                        )
                    });
            }
            _ => {}
        }

        let position = api::position(&app, &instrument).map(|(asset, currency)| {
            let unit = widgets::quantity_unit(meta.quantity_unit);
            let money = |value: Option<f64>| {
                value.map_or_else(
                    || "—".to_owned(),
                    |v| format!("{}{}", currency.symbol(), format::price(v, currency.decimals())),
                )
            };
            let pnl = asset.pnl.map(|pnl| {
                let color = match format::direction(pnl) {
                    format::Direction::Up => palette.up,
                    format::Direction::Down => palette.down,
                    format::Direction::Flat => palette.foreground,
                };
                (format::signed(pnl, currency.decimals()), color)
            });
            div()
                .flex()
                .flex_col()
                .child(heading(t!("chart.profile.yours"), palette))
                .child(row(
                    t!("chart.profile.quantity"),
                    format!("{} {unit}", format::amount(asset.amount)),
                    palette,
                ))
                .child(row(t!("chart.profile.value"), money(asset.value), palette))
                .when_some(asset.cost, |section, cost| {
                    section.child(row(
                        t!("chart.profile.cost"),
                        format!(
                            "{}{}",
                            currency.symbol(),
                            format::price(cost, format::decimals(cost, None))
                        ),
                        palette,
                    ))
                })
                .when_some(pnl, |section, (text, color)| {
                    section.child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .py(px(5.))
                            .child(div().text_color(palette.muted).child(t!("chart.profile.pnl")))
                            .child(ui::tabular(div().text_color(color).child(text))),
                    )
                })
        });

        div()
            .size_full()
            .px_4()
            .pt_1()
            .flex()
            .flex_col()
            .text_size(px(12.))
            .text_color(palette.foreground)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .pb_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(13.))
                            .child(class_name(class)),
                    )
                    .child(div().text_color(palette.muted).child(source)),
            )
            .child(div().border_t_1().border_color(palette.border).child(facts))
            .children(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closes(days_and_values: &[(f64, f64)]) -> Vec<Candle> {
        days_and_values
            .iter()
            .map(|&(day, close)| Candle {
                time: day * 86_400.,
                open: close,
                high: close,
                low: close,
                close,
            })
            .collect()
    }

    // property: a period's change compares the latest value with the last one
    // published on or before the period's start, and needs data reaching it.
    #[test]
    fn period_change_starts_at_the_last_value_before_the_period() {
        let candles = closes(&[(0., 1.0), (20., 1.2), (29., 1.1), (31., 1.5), (60., 1.65)]);
        // Day 29's 1.1 is the last value on or before day 30; 1.65 is 50% above it.
        assert_eq!(period_change(&candles, 30.).map(|p| (p * 100.).round() / 100.), Some(50.0));
        assert_eq!(period_change(&candles, 90.), None, "the values do not reach 90 days back");
    }

    // property: the drawdown is the deepest fall from any earlier high.
    #[test]
    fn drawdown_is_the_deepest_fall_from_a_running_high() {
        let candles = closes(&[(0., 2.), (1., 4.), (2., 3.), (3., 5.), (4., 2.5), (5., 6.)]);
        assert_eq!(max_drawdown(&candles), Some(50.));
        assert_eq!(max_drawdown(&[]), None);
    }
}
