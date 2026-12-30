//! The column beside a chart that has no book or tape worth showing: what
//! kind of investment this is and the facts its holder looks at, then what
//! the user holds of it. Funds get their returns over the published values,
//! gold its unit and session, indexes their day.

use gpui_kit::{
    Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    component::{scroll::ScrollableElement as _, tooltip::Tooltip},
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::super::{market::Market, model_state::ChartModel};
use crate::{
    format,
    market::{AssetClass, Candle},
    ui::{
        self, optics,
        prism::{Gauge, Prism},
        theme::Palette,
        widgets,
    },
};

pub struct ProfilePanel {
    model: Entity<ChartModel>,
    prism: Prism,
    entered: Option<optics::Reveal>,
    generation: u64,
}

impl ProfilePanel {
    pub fn new(model: Entity<ChartModel>) -> Self {
        Self { model, prism: Default::default(), entered: None, generation: 0 }
    }
}

/// The change from the last close at or before `days` before the latest one
/// to the latest, in percent; none when the loaded values do not reach back
/// that far.
fn period_change(candles: &[Candle], days: u32) -> Option<f64> {
    let start = super::super::dates::reference(candles, days)?;
    format::change_pct(candles.last()?.close, start.close)
}

/// A decline is anchored to observations, including its first recovery.
/// High/low wicks do not count as closes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Decline {
    pub peak: Candle,
    pub trough: Candle,
    pub recovery: Option<Candle>,
    pub percentage: f64,
}

pub(crate) fn decline(bars: &[Candle]) -> Option<Decline> {
    if bars.len() < 2 {
        return None;
    }
    let first = bars[0];
    let mut best = Decline { peak: first, trough: first, recovery: None, percentage: 0. };
    let mut top = first;
    for &c in bars {
        if !c.close.is_finite() || c.close <= 0. {
            return None;
        }
        if c.close >= top.close {
            top = c;
        }
        let percentage = (top.close - c.close) / top.close * 100.;
        if percentage > best.percentage {
            best = Decline { peak: top, trough: c, recovery: None, percentage };
        } else if best.recovery.is_none() && best.percentage > 0. && c.close >= best.peak.close {
            best.recovery = Some(c);
        }
    }
    Some(best)
}

fn decline_strip(
    m: &Entity<ChartModel>,
    p: Palette,
    cx: &gpui_kit::App,
) -> impl IntoElement + use<> {
    let model = m.read(cx);
    let bars = model.visible_observations(true);
    let active = model.inspect_decline;
    let result = decline(bars);
    let value = result.map_or_else(|| "—".into(), |v| format!("{:.2}%", v.percentage));
    let m = m.clone();
    let mut area = div()
        .id("chart-drawdown")
        .test_support()
        .flex_none()
        .mt_2()
        .mb_1()
        .px_2()
        .py_2()
        .rounded(px(8.))
        .bg(if active { p.brass.opacity(0.08) } else { p.fill })
        .on_hover(move |hover, _, cx| {
            m.update(cx, |m, cx| {
                if m.inspect_decline != *hover {
                    m.inspect_decline = *hover;
                    cx.notify();
                }
            })
        })
        .tooltip(|w, cx| Tooltip::new(t!("chart.profile.declineHint")).build(w, cx))
        .child(row(t!("chart.profile.drawdown"), value, p));
    let Some(d) = result.filter(|d| d.percentage > 0.) else {
        return area;
    };
    let offset = model.spec().map_or(0, |s| s.date_offset());
    let period = model.market().map_or(86400, |m| m.interval());
    let stamp = |c: Candle| super::super::labels::candle_label(c.time, period, offset);
    let mut high = bars[0].close;
    let start = bars[0].time;
    let duration = (bars.last().unwrap().time - start).max(1.);
    let data: Vec<_> = bars
        .iter()
        .map(|c| {
            high = high.max(c.close);
            (
                ((c.time - start) / duration) as f32,
                ((high - c.close) / high * 100. / d.percentage) as f32,
                c.time == d.trough.time,
            )
        })
        .collect();
    area = area.child(
        optics::plate(move |g, _| {
            let w = (g.w - 6.).max(1.);
            let width = (w * period as f32 / duration as f32 * 0.68).clamp(0.7, 4.);
            g.fill(2., 3., w + 2., 0.7, p.border);
            let x = |c: Candle| 3. + ((c.time - start) / duration) as f32 * w;
            for (pos, v, focus) in data {
                let x = 3. + w * pos;
                let h = v * (g.h - 9.);
                let ink = if focus { p.brass } else { p.violet };
                g.fill(
                    x - width * 0.5,
                    3.,
                    width,
                    h.max(0.65),
                    optics::gradient(180., ink.opacity(0.22), ink),
                );
                if focus {
                    g.dot((x, 3. + h), 2.2, p.brass);
                    g.bloom((x, 3. + h), 7., p.amber.opacity(0.56));
                }
            }
            g.dot((x(d.peak), 3.), 2.3, p.glow);
            if let Some(c) = d.recovery {
                g.dot((x(c), 3.), 2.3, p.glow);
            }
        })
        .h(px(46.))
        .w_full(),
    );
    let cell = |title: &'static str, text: &str| {
        div()
            .flex_1()
            .min_w_0()
            .child(div().text_color(p.muted).child(title))
            .child(ui::tabular(div().whitespace_nowrap().child(text.to_owned())))
    };
    area.child(
        div()
            .pt_1()
            .flex()
            .gap_1()
            .text_size(px(10.5))
            .child(cell(t!("chart.profile.peak"), &stamp(d.peak)))
            .child(cell(t!("chart.profile.trough"), &stamp(d.trough)))
            .child(match d.recovery {
                Some(c) => cell(t!("chart.profile.recovered"), &stamp(c)),
                None => cell(t!("chart.profile.unrecovered"), "—"),
            }),
    )
}

pub(in crate::ui) fn class_name(class: AssetClass) -> &'static str {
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
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let app = model.app().clone();
        let palette = Palette::current(&app, cx);
        let Some(instrument) = model.instrument().cloned() else { return div() };
        let meta = instrument.metadata();
        let class = meta.asset_class;
        let stats = model.market().and_then(Market::stats);
        let candles = model.analysis().candles();
        let decimals = format::decimals(stats.map_or(0., |s| s.last), instrument.decimals);
        let price = |value: Option<f64>| {
            value.map_or_else(|| "—".to_owned(), |v| format::price(v, decimals))
        };
        let source = model.spec().map(|spec| spec.source.name()).unwrap_or_default();

        let mut facts = div().flex().flex_col();
        match class {
            AssetClass::Fund => {
                let date = |c: Candle| {
                    super::super::labels::candle_label(
                        c.time,
                        86_400,
                        model.spec().map_or(0, |s| s.date_offset()),
                    )
                };
                for (days, name) in [
                    (30, t!("chart.profile.month")),
                    (90, t!("chart.profile.quarter")),
                    (180, t!("chart.profile.halfYear")),
                    (365, t!("chart.profile.year")),
                ] {
                    let reference = super::super::dates::reference(candles, days);
                    let tip = match reference.zip(candles.last()) {
                        Some((start, last)) => format!(
                            "{}   {}   →   {}   {}",
                            date(start),
                            price(Some(start.close)),
                            date(*last),
                            price(Some(last.close))
                        ),
                        None => t!("chart.overview.loadPeriod").to_owned(),
                    };
                    let entity = self.model.clone();
                    facts = facts.child(
                        signed_row(name, period_change(candles, days), palette)
                            .id(("fund-period", days as usize))
                            .test_support()
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(move |row| row.bg(palette.fill))
                            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                            .on_click(move |_, _, cx| {
                                entity.update(cx, |model, cx| model.select_overview_range(days, cx))
                            }),
                    );
                }
                facts = facts.child(
                    div()
                        .pt_1()
                        .text_xs()
                        .text_color(palette.faint)
                        .whitespace_normal()
                        .child(t!("chart.profile.navNote")),
                );
            }
            AssetClass::Gold => {
                let [(high_label, high), (low_label, low)] =
                    super::stats::gold_extremes(model, stats);
                facts = facts
                    .child(row(t!("chart.profile.unit"), t!("chart.profile.perGram"), palette))
                    .child(row(high_label, price(high), palette))
                    .child(row(low_label, price(low), palette))
                    .child(row(
                        t!("chart.profile.previousClose"),
                        price(stats.and_then(|s| Some(s.last - s.change?))),
                        palette,
                    ))
                    .child(
                        div()
                            .pt_1()
                            .text_size(px(10.5))
                            .text_color(palette.faint)
                            .whitespace_normal()
                            .child(t!("gold.dateNote")),
                    );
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

        let position = model.position().map(|(asset, currency)| {
            let unit = widgets::quantity_unit(meta.quantity_unit);
            let measure = |id: &'static str, title: &'static str, text: String, ink| {
                let full = text.clone();
                div()
                    .id(id)
                    .tooltip(move |w, cx| Tooltip::new(format!("{title}   {full}")).build(w, cx))
                    .flex()
                    .items_center()
                    .gap_2()
                    .py(px(5.))
                    .child(div().text_color(palette.muted).whitespace_nowrap().child(title))
                    .child(
                        optics::numeric_line(text, ink, 12., optics::Align::End).flex_1().min_w_0(),
                    )
            };
            let money = |v: f64| {
                format!("{} {}", format::measured_value(v, currency.decimals()), currency.code())
            };
            div()
                .flex()
                .flex_col()
                .child(heading(t!("chart.profile.yours"), palette))
                .child(measure(
                    "profile-quantity",
                    t!("chart.profile.quantity"),
                    format!("{} {unit}", format::number(asset.amount)),
                    palette.foreground,
                ))
                .child(measure(
                    "profile-value",
                    if asset.partial {
                        t!("chart.readout.partial")
                    } else {
                        t!("chart.profile.value")
                    },
                    asset.value.map(money).unwrap_or_else(|| "—".into()),
                    if asset.partial { palette.brass } else { palette.foreground },
                ))
                .when_some(asset.cost, |section, cost| {
                    section.child(measure(
                        "profile-cost",
                        t!("chart.profile.cost"),
                        format!(
                            "{} {}",
                            format::measured_value(cost, format::decimals(cost, None)),
                            currency.code()
                        ),
                        palette.foreground,
                    ))
                })
                .when_some(asset.pnl, |section, pnl| {
                    section.child(measure(
                        "profile-pnl",
                        t!("chart.profile.pnl"),
                        format!(
                            "{} {}",
                            format::measured_delta(pnl, currency.decimals()),
                            currency.code()
                        ),
                        palette.measured(pnl),
                    ))
                })
        });

        if self.generation != model.generation() {
            self.entered = None;
            self.generation = model.generation();
        }
        let phase =
            self.entered.get_or_insert_with(|| optics::Reveal::start(cx)).phase(780., w, cx);
        let pct = stats.and_then(|s| s.change_pct);
        let extremes = stats.and_then(|s| {
            let prior = s.last - s.change?;
            let range = crate::model::PriceRange::from_stats(s)?;
            Some((format::change_pct(range.low, prior)?, format::change_pct(range.high, prior)?))
        });
        let gauge = Gauge::quote(Gauge::cut(class, &meta.asset_id), pct, extremes, palette);
        let basis =
            if class == AssetClass::Fund { t!("watch.fromNav") } else { t!("watch.fromClose") };
        let mut headline = div()
            .relative()
            .w_full()
            .h(px(170.))
            .flex_none()
            .child(
                self.prism
                    .element(gauge.glass, palette, phase, (-0.56, -0.34))
                    .absolute()
                    .inset_0(),
            )
            .child(gauge.ruler(palette).absolute().inset_0());
        if let Some(extent) = gauge.extent {
            let limit = t!("chart.profile.radius", v = format::compact(extent));
            headline = headline.child(
                div()
                    .absolute()
                    .bottom(px(1.))
                    .right(px(10.))
                    .text_size(px(10.))
                    .text_color(palette.muted)
                    .child(limit),
            );
        }
        let legend = div()
            .flex()
            .items_center()
            .justify_between()
            .pb_2()
            .text_size(px(11.))
            .child(div().text_color(palette.muted).child(basis))
            .child(ui::tabular(
                div()
                    .text_color(palette.movement(pct))
                    .child(pct.map(format::change_signed).unwrap_or_else(|| "—".to_string())),
            ));
        let section = div()
            .w_full()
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
            .child(headline)
            .child(legend)
            .child(div().border_t_1().border_color(palette.border).child(facts))
            .child(decline_strip(&self.model, palette, cx))
            .children(position)
            .pb_4();
        div().size_full().child(div().size_full().overflow_y_scrollbar().child(section))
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
                turnover: Default::default(),
                origin: Default::default(),
            })
            .collect()
    }

    // property: a period's change compares the latest value with the last one
    // published on or before the period's start, and needs data reaching it.
    #[test]
    fn period_change_starts_at_the_last_value_before_the_period() {
        let candles = closes(&[(0., 1.0), (20., 1.2), (29., 1.1), (31., 1.5), (60., 1.65)]);
        // Day 29's 1.1 is the last value on or before day 30; 1.65 is 50% above it.
        assert_eq!(period_change(&candles, 30).map(|p| (p * 100.).round() / 100.), Some(50.0));
        assert_eq!(period_change(&candles, 90), None, "the values do not reach 90 days back");
    }

    // property: the drawdown is the deepest fall from any earlier high.
    #[test]
    fn drawdown_is_the_deepest_fall_from_a_running_high() {
        let candles = closes(&[(0., 2.), (1., 4.), (2., 3.), (3., 5.), (4., 2.5), (5., 6.)]);
        let d = decline(&candles).unwrap();
        assert_eq!(d.percentage, 50.);
        assert_eq!(d.peak.time, candles[3].time);
        assert_eq!(d.trough.time, candles[4].time);
        assert_eq!(d.recovery.unwrap().time, candles[5].time);
        assert!(decline(&candles[..5]).unwrap().recovery.is_none());
        assert!(decline(&[]).is_none());
    }
}
