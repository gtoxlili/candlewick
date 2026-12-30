//! Header: read the instrument, spec, market and mode; use model commands for choices and links.

use super::{
    market::{Market, VisibleStats},
    model_state::ChartModel,
};
use crate::{
    format,
    market::{Book, FeedState, Onchain, Presentation, ProviderId, StatsSpan},
    model::Instrument,
    ui::{optics::text_width, prefs::Mode, tabular, theme::Palette, ticker, widgets},
};
use gpui_kit::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window, div, px,
};
use gpui_kit::{
    assets::IconName,
    base::Disableable as _,
    component::{
        Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
};

/// What the change covers, as the badge appends it: `24h`, `today`.
fn span_label(span: StatsSpan) -> &'static str {
    match span {
        StatsSpan::Rolling24h => t!("chart.span_rolling24h"),
        StatsSpan::Today => t!("chart.span_today"),
        StatsSpan::Publication => t!("chart.overview.previousNav"),
    }
}

/// `+1.23% · +1,024.50 24h`: the badge line under the price.
fn badge_label(change_pct: f64, change: f64, decimals: usize, span: &str) -> String {
    format!("{} · {} {}", format::change_signed(change_pct), format::signed(change, decimals), span,)
}

/// Compare the same side even as the lead changes. Size in the supplied
/// book and counts of swaps have different units and different time bases.
fn insight_line(
    visible: Option<VisibleStats>,
    book: Option<&Book>,
    onchain: Option<&Onchain>,
) -> Option<String> {
    let stats = visible?;
    let stretch = if stats.live {
        t!("chart.lastSpan", span = format::duration(stats.span)).to_owned()
    } else {
        format::range(stats.from, stats.to)
    };
    let mut parts = vec![
        format!("{stretch} {}", format::change_signed(stats.change_pct)),
        t!("chart.amplitude", value = format!("{:.2}", stats.amplitude_pct)).to_owned(),
    ];
    if stats.live {
        if let Some(split) = book.and_then(super::panels::bid_share) {
            parts.push(t!("chart.bidSize", share = split.labels().0));
        }
        if let Some(split) = onchain.and_then(super::panels::buy_share) {
            parts.push(t!("chart.swapBuys", share = split.labels().0));
        }
    }
    Some(parts.join(" · "))
}

/// The instrument as the title bar names it: the short name, the dimmed
/// part after it, and where a pool trades.
pub(crate) struct InstrumentName {
    pub name: String,
    pub detail: String,
    pub venue: Option<String>,
}

impl InstrumentName {
    pub fn of(instrument: &Instrument) -> Self {
        if instrument.provider == ProviderId::DexScreener {
            let venue = instrument.venue.as_ref().map(|venue| {
                let mut parts = vec![venue.chain.clone()];
                if let Some(dex) = &venue.dex {
                    parts.push(dex.clone());
                }
                parts.join(" · ")
            });
            return Self {
                name: instrument.base.clone(),
                detail: instrument.name.as_ref().map(|name| format!(" {name}")).unwrap_or_default(),
                venue,
            };
        }
        if instrument.provider.is_exchange() {
            return Self {
                name: instrument.base.clone(),
                detail: format!("/{}", instrument.quote),
                venue: instrument.inverse_of().map(|pair| t!("common.inversePair", pair = pair)),
            };
        }
        // Stocks: US tickers read better than their names, other codes are
        // just numbers.
        let name = instrument.name.clone().unwrap_or_default();
        if instrument.symbol.ends_with(".US") || name.is_empty() {
            Self {
                name: instrument.base.clone(),
                detail: if name.is_empty() { String::new() } else { format!(" {name}") },
                venue: None,
            }
        } else {
            Self { name, detail: format!(" {}", instrument.base), venue: None }
        }
    }
}

pub(in crate::ui) fn price_unit(unit: &str, kind: Presentation) -> String {
    match kind {
        Presentation::Trading => unit.to_owned(),
        Presentation::NetAssetValue => format!("{unit} / {}", t!("chart.overview.perUnit")),
        Presentation::Commodity => format!("{unit} / {}", t!("chart.overview.perGram")),
    }
}

/// Leave space for a stable price column even when a translated title
/// is much wider than its icon. Expand tools one at a time into the
/// available width. Keeping both states of the distribution button in
/// the budget prevents a shift on press.
pub(super) struct Tools {
    pub price_width: f32,
    pub gold: bool,
    pub turnover: bool,
    pub horizon: bool,
    pub bands: bool,
}
impl Tools {
    pub fn fit(width: f32, kind: Presentation, study: bool, w: &Window) -> Self {
        let show_gold = kind == Presentation::Commodity;
        let show_amount = study && kind != Presentation::NetAssetValue;
        let mut available = width
            - 42.
            - if study { 99. } else { 0. }
            - if show_gold { 38. } else { 0. }
            - if show_amount { 34. } else { 0. };
        let mut take = |label: f32| {
            if available - label < 354. {
                return false;
            }
            available -= label;
            true
        };
        let extra = |title: &'static str| text_width(w, title, 11.5).ceil() + 7.;
        let gold = show_gold && take(extra(t!("gold.title")) + 5.);
        let bands =
            study && take(extra(t!("chart.bands.title")).max(extra(t!("chart.bands.dismiss"))));
        let turnover = show_amount && take(extra(t!("chart.turnover.title")));
        let horizon = study && take(extra(t!("chart.horizon.title")));
        Self { price_width: available.max(164.), gold, bands, turnover, horizon }
    }
}

pub(super) struct ShowExposure;
impl gpui_kit::EventEmitter<ShowExposure> for Hero {}

pub struct Hero {
    pub(super) ticker: ticker::Ticker,
    pub(super) resident: Option<crate::model::Quote>,
    pub(super) listener: Option<gpui_kit::Subscription>,
    pub model: Entity<ChartModel>,
    pub price_width: f32,
    pub width: f32,
}

impl Render for Hero {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.model.read(cx).app().clone();
        let palette = Palette::current(&app, cx);
        let stats = self.model.read(cx).market().and_then(Market::stats);
        // Listen to the resident stream only during the handoff. Other
        // instruments updating must not invalidate a chart on their own.
        if stats.is_some() {
            self.listener = None;
        } else if self.listener.is_none() {
            self.listener = Some(crate::ui::while_visible(
                &app,
                crate::app::Topic::Quotes,
                w,
                cx,
                |this, cx| {
                    if this.resident != this.model.read(cx).resident_quote() {
                        cx.notify();
                    }
                },
            ));
        }
        let model = self.model.read(cx);
        self.resident = model.resident_quote();
        let resident = self.resident;
        let last = stats.map(|s| s.last).or_else(|| resident.map(|q| q.last));
        let decimals = format::decimals(
            last.unwrap_or_default(),
            model.instrument().and_then(|instrument| instrument.decimals),
        );
        let span = model.spec().map_or(StatsSpan::Rolling24h, |spec| spec.stats_span);
        let sessions = model.market().and_then(Market::sessions).filter(|s| s.extended());
        let basis = sessions.map_or_else(
            || resident.and_then(|q| q.session).map_or_else(|| span_label(span), |v| v.label()),
            |s| s.session().map_or_else(|| t!("session.regular"), |v| v.label()),
        );

        let unit_label = model
            .spec()
            .map(|spec| price_unit(&spec.turnover_unit, spec.presentation))
            .unwrap_or_default();
        let text = last.map_or_else(|| "—".into(), |value| format::measured_value(value, decimals));
        let width = |s: &str, size: f32| text_width(w, s.to_string(), size) * 1.04 + 1.;
        let space = self.price_width - width(&unit_label, 12.) - 22.;
        let natural = width(&text, 34.);
        let delta = stats.map(|s| (s.change_pct, s.change)).or_else(|| {
            let q = resident?;
            Some((format::change_pct(q.last, q.open), None))
        });
        let badge = delta.and_then(|(pct, change)| {
            let Some(pct) = pct else {
                return sessions.map(|_| {
                    (format!("{basis}  —"), t!("session.waiting").to_owned(), palette.muted)
                });
            };
            let full = change
                .map(|v| badge_label(pct, v, decimals, basis))
                .unwrap_or_else(|| format!("{}  {}", format::change_signed(pct), basis));
            let short = width(&full, 12.5) + natural > space;
            let label = if short {
                format!("{}  {}", format::change_signed(pct), basis)
            } else {
                full.clone()
            };
            Some((label, full, palette.movement(Some(pct))))
        });
        let reserve = badge.as_ref().map_or(0., |v| width(&v.0, 12.5));
        let spoken = w.is_a11y_active().then(|| {
            let title = model.instrument().map_or_else(String::new, |i| i.pair_label());
            let movement = badge.as_ref().map_or(basis, |v| v.1.as_str());
            (title, format!("{text} {unit_label}, {movement}"))
        });
        let font = (34. * (space - reserve) / natural).clamp(14., 34.);
        let series = stats
            .filter(|_| model.market().is_some_and(|m| m.feed() == FeedState::Live))
            .map(|s| ticker::Series {
                id: model.generation(),
                session: sessions.and_then(|v| v.session()),
                intraday: s.intraday,
            });
        let price = tabular(
            div()
                .text_size(px(font))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(36.))
                .whitespace_nowrap()
                .text_color(palette.foreground)
                .child(self.ticker.show(&text, series, palette, w, cx).text),
        );
        let badge = badge.map(|(label, full, ink)| {
            div()
                .id("quote-delta")
                .test_support()
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(full.clone()).build(w, cx)
                })
                .text_color(ink)
                .whitespace_nowrap()
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .child(label)
        });
        let source = model.market().and_then(|m| {
            let item = model.instrument()?;
            if let Some(q) = resident {
                let origin = t!("chart.barQuote");
                let clock = crate::ui::watch::quote_stamp(item, q);
                let label =
                    if clock.is_empty() { origin.into() } else { format!("{origin}  ·  {clock}") };
                let mut tip = t!("chart.barQuoteHint").to_owned();
                if q.time.received > 0. {
                    let at = super::labels::candle_label(q.time.received / 1000., 1, 0);
                    tip.push_str(&format!("\n{}", t!("watch.received", time = at)));
                }
                return Some((label, tip));
            }
            let s = m.stats()?;
            let ms = m.received().unwrap_or_default();
            let mut label = crate::ui::watch::price_stamp(item, s.source_time, ms, s.intraday);
            if sessions.is_some()
                && let Some(time) = s.source_time
            {
                label = format!(
                    "{}  {}",
                    t!("session.local"),
                    super::labels::candle_label(time / 1000., 1, 0)
                );
            }
            let tip = if s.source_time.is_some() && ms > 0. {
                let local =
                    t!("watch.received", time = super::labels::candle_label(ms / 1000., 1, 0));
                format!("{label}  ·  {local}")
            } else {
                label.clone()
            };
            Some((label, tip))
        });

        let compare = resident.is_none() && model.spec().is_some_and(|s| s.source.is_exchange());
        let source = if compare {
            let mut label = source.map_or_else(|| "—".to_string(), |s| s.0);
            let latest = model
                .market()
                .and_then(|m| m.pulses.as_ref())
                .and_then(|ps| ps.items().rev().find(|p| p.trade().is_some()));
            let fmt = |price| format::price(price, decimals);
            let mut tip = t!("chart.exposure.hint").to_string();
            if let Some(tick) = stats.and_then(|s| s.source_time.map(|t| (t, s.last))) {
                label =
                    format!("{} {}", t!("chart.exposure.ticker"), format::clock_ms(tick.0 as u64));
                tip.push_str(&format!("\n{label}    {}", fmt(tick.1)));
                if let Some(at) = model.market().and_then(Market::received) {
                    tip.push_str(&format!(
                        "   ·   {}",
                        t!("watch.received", time = format::clock_ms(at as u64))
                    ));
                }
            }
            if let Some(trade) = latest {
                let print =
                    format!("{} {}", t!("chart.exposure.print"), format::clock_ms(trade.at));
                tip.push_str(&format!("\n{print}    {}", fmt(trade.price)));
                label.push_str(&format!("   ·   {print}"));
            }
            tip.push_str(&format!("\n{}    Z", t!("chart.exposure.title")));
            Some((label, tip))
        } else {
            source
        };
        let has_book = model.spec().is_none_or(|spec| spec.book);
        let book = has_book
            .then(|| {
                let books = model.market().map(Market::books).unwrap_or_default();
                let step = model.book_step().min(books.len().saturating_sub(1));
                books.get(step)
            })
            .flatten();
        let onchain = (!has_book).then(|| stats.and_then(|stats| stats.onchain)).flatten();
        let insight = if model.presentation() != crate::market::Presentation::Trading {
            let candles = model.visible_observations(false);
            candles.first().zip(candles.last()).filter(|_| candles.len() > 1).and_then(
                |(first, last)| {
                    let offset = model.spec()?.date_offset();
                    let date = |c: &crate::market::Candle| {
                        super::labels::candle_label(c.time, 86400, offset)
                    };
                    let stretch = format!("{} – {}", date(first), date(last));
                    let pct = format::change_pct(last.close, first.close)?;
                    let change = format::change_signed(pct);
                    Some(if model.presentation() == crate::market::Presentation::NetAssetValue {
                        t!("chart.overview.navChange", span = stretch, change = change)
                    } else {
                        let mut label =
                            t!("chart.overview.priceChange", span = stretch, change = change);
                        let low = candles.iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
                        let high = candles.iter().map(|c| c.high).fold(f64::NEG_INFINITY, f64::max);
                        if let Some(swing) = format::change_pct(high, low) {
                            label.push_str("  ·  ");
                            label.push_str(&t!(
                                "chart.readout.range",
                                value = format!("{swing:.2}")
                            ));
                        }
                        label
                    })
                },
            )
        } else {
            insight_line(model.visible_stats(), book, onchain.as_ref())
        };

        let insight = if model.presentation() == crate::market::Presentation::Commodity {
            let bars = model.visible_observations(false);
            if bars.iter().any(|c| c.origin == crate::market::HistorySource::ShanghaiGold) {
                let label =
                    if bars.iter().any(|c| c.origin == crate::market::HistorySource::Provider) {
                        t!("chart.sge.mixed")
                    } else {
                        t!("chart.sge.published")
                    };
                Some(
                    insight
                        .map_or_else(|| label.to_owned(), |line| format!("{label}   ·   {line}")),
                )
            } else {
                insight
            }
        } else {
            insight
        };
        let series = model.market().map(Market::current);
        let fault = series.and_then(|v| v.fault().or(v.older_fault()));
        let fallback = fault.and_then(|issue| {
            let s = series?;
            let status = if s.fault().is_none() {
                t!("chart.history.older")
            } else if s.candles().is_empty() && s.live().is_none() {
                t!("chart.history.offline")
            } else {
                t!("chart.history.last")
            };
            let action = if s.loading() {
                t!("chart.history.loading")
            } else if issue.limited() {
                t!("chart.history.scheduled")
            } else {
                t!("chart.history.again")
            };
            Some((
                format!("{status}   ·   {action}"),
                format!("{}\n{status}   ·   {action}", issue.reason.label()),
            ))
        });
        let retry = fault.is_some_and(|f| !f.limited() && series.is_some_and(|s| !s.loading()));
        let (insight, tip) = fallback.map_or_else(
            || (insight.clone(), insight.unwrap_or_default()),
            |(note, tip)| (Some(note), tip),
        );
        // Prefer a complete observation to a severed ratio. The clock
        // keeps its own room and the full insight stays in the tooltip.
        let insight = insight.map(|mut line| {
            if fault.is_none() {
                let width = |s: &str, size| text_width(w, s.to_owned(), size) * 1.03 + 1.;
                let clock = source.as_ref().map_or(0., |(s, _)| width(s, 11.5) + 8.);
                let room = self.width - 36. - clock - if compare { 18. } else { 0. };
                while let Some(index) = line.rfind(" · ") {
                    if width(&line, 11.5) <= room {
                        break;
                    }
                    line.truncate(index);
                }
            }
            line
        });
        let target = self.model.clone();
        div()
            .id("Hero")
            .test_support()
            .when_some(spoken, |s, (title, value)| {
                s.role(gpui_kit::Role::Group).aria_label(title).aria_value(value)
            })
            .size_full()
            .px(px(18.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .w(px(self.price_width))
                    .h(px(39.))
                    .gap(px(10.))
                    .child(price)
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.muted)
                            .whitespace_nowrap()
                            .child(unit_label),
                    )
                    .children(badge),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .items_center()
                    .h(px(17.))
                    .text_size(px(11.5))
                    .text_color(palette.muted)
                    .child(
                        div()
                            .id("visible-insight")
                            .role(gpui_kit::Role::Label)
                            .aria_value(tip.clone())
                            .when(fault.is_some(), |s| s.text_color(palette.amber))
                            .when(retry, |s| {
                                s.cursor_pointer()
                                    .hover(|s| s.text_color(palette.foreground))
                                    .on_click(move |_, _, cx| {
                                        target.update(cx, |m, cx| m.retry(cx));
                                    })
                            })
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                            })
                            .children(insight),
                    )
                    .children(source.map(|(label, tip)| {
                        div()
                            .id("source-clock")
                            .role(if compare {
                                gpui_kit::Role::Button
                            } else {
                                gpui_kit::Role::Label
                            })
                            .aria_label(label.clone())
                            .aria_description(tip.clone())
                            .test_support()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(if resident.is_some() {
                                palette.glow
                            } else {
                                palette.muted
                            })
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                            })
                            .child(label)
                            .when(compare, |s| {
                                s.flex()
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .hover(move |s| s.text_color(palette.foreground))
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ShowExposure)))
                                    .child(div().text_color(palette.glow).child("Z"))
                            })
                    })),
            )
    }
}

pub struct ModeToggle {
    pub model: Entity<ChartModel>,
}

impl Render for ModeToggle {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.model.read(cx).app().clone();
        let palette = Palette::current(&app, cx);
        let selected = palette.glow.opacity(0.13);
        let model = self.model.read(cx);
        let mode = model.mode();
        let entity = self.model.clone();
        let button = |line: bool| {
            let (id, icon, label, picked) = if line {
                ("chart-mode-line", IconName::ChartLine, t!("chart.line"), mode == Mode::Line)
            } else {
                (
                    "chart-mode-candle",
                    IconName::ChartCandlestick,
                    t!("chart.candles"),
                    mode == Mode::Candle,
                )
            };
            let entity = entity.clone();
            let next = if line { Mode::Line } else { Mode::Candle };
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .tooltip(label)
                .accessibility_label(label)
                .w(px(32.))
                .h(px(24.))
                .rounded(px(6.))
                .when(picked, |button| button.bg(selected).text_color(palette.glow))
                .when(!picked, |button| button.text_color(palette.muted))
                .on_click(move |_, _, cx| {
                    entity.update(cx, |model, cx| model.set_mode(next, cx));
                })
        };
        div().id("ModeToggle").size_full().flex().items_center().justify_end().child(
            div()
                .flex()
                .p(px(2.))
                .rounded(px(7.))
                .bg(palette.fill)
                .child(button(true))
                .child(button(false)),
        )
    }
}

pub struct LiveBadge {
    pub model: Entity<ChartModel>,
}

impl Render for LiveBadge {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.model.read(cx).app().clone();
        let palette = Palette::current(&app, cx);
        let model = self.model.read(cx);
        let state = model.market().map_or(FeedState::Connecting, Market::feed);
        let (status, label) = if model.disconnected() {
            (widgets::Status::Stale, t!("chart.sourceOff"))
        } else {
            match state {
                FeedState::Live => (
                    widgets::Status::Live,
                    match model.presentation() {
                        crate::market::Presentation::Trading => t!("chart.live"),
                        crate::market::Presentation::NetAssetValue => {
                            t!("chart.overview.published")
                        }
                        crate::market::Presentation::Commodity => t!("chart.overview.latestQuote"),
                    },
                ),
                FeedState::Connecting => (widgets::Status::Busy, t!("chart.connecting")),
                FeedState::Offline => (widgets::Status::Error, t!("chart.reconnecting")),
            }
        };
        let dot = div()
            .size(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .child(widgets::status_dot(status, palette));
        div()
            .id("LiveBadge")
            .size_full()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(6.))
            .text_size(px(12.))
            .text_color(palette.muted)
            .whitespace_nowrap()
            .children(
                model.spec().map(|s| div().text_color(palette.foreground).child(s.source.name())),
            )
            .child(dot)
            .child(label)
    }
}

/// Open a registration form bound to this exact quote instrument.
pub(super) fn holding_button(
    app: &crate::app::App,
    model: &Entity<ChartModel>,
    cx: &gpui_kit::App,
) -> Option<Button> {
    model.read(cx).instrument().filter(|i| crate::ui::holdings::registration::eligible(i))?;
    let app = app.clone();
    let chart = model.clone();
    let title = t!("holdings.manual.here");
    Some(
        Button::new("chart-holding")
            .ghost()
            .small()
            .icon(IconName::Wallet)
            .accessibility_label(title)
            .tooltip(format!("{title}   P"))
            .on_click(move |_, w, cx| {
                crate::ui::holdings::registration::from_chart(&app, &chart, w, cx)
            }),
    )
}

/// Toggle the current instrument on the watchlist.
pub(super) fn watchlist_button(
    app: &crate::app::App,
    model: &Entity<ChartModel>,
    cx: &gpui_kit::App,
) -> Option<Button> {
    let instrument = model.read(cx).instrument()?.clone();
    let id = instrument.id();
    let listed = app.shared().model().settings.instrument(&id).is_some();
    let label =
        if listed { t!("workspace.removeFromWatchlist") } else { t!("workspace.addToWatchlist") };
    let palette = Palette::current(app, cx);
    let app = app.clone();
    Some(
        Button::new("chart-watchlist")
            .ghost()
            .small()
            .accessibility_label(label)
            .tooltip(label)
            .child(
                Icon::new(if listed { IconName::StarFill } else { IconName::Star })
                    .size(px(14.))
                    .when(listed, |icon| icon.text_color(palette.amber)),
            )
            .on_click(move |_, window, cx| {
                let result = if listed {
                    crate::api::remove_from_watchlist(&app, &id)
                } else {
                    crate::api::add_to_watchlist(&app, instrument.clone())
                };
                if let Err(error) = result {
                    use gpui_kit::component::{WindowExt as _, notification::Notification};
                    window.push_notification(Notification::error(error.to_string()), cx);
                }
            }),
    )
}

/// The title bar's link to the instrument's page on its provider's site.
pub(super) fn link_button(model: &Entity<ChartModel>, cx: &gpui_kit::App) -> Button {
    let model_ref = model.read(cx);
    let label =
        model_ref.spec().map(|spec| t!("chart.openOn", source = spec.source.name()).to_owned());
    let enabled = model_ref.spec().is_some_and(|spec| spec.link.is_some());
    let entity = model.clone();
    Button::new("chart-open-link")
        .ghost()
        .small()
        .disabled(!enabled)
        .accessibility_label(label.clone().unwrap_or_default())
        .tooltip(label.unwrap_or_default())
        .child(Icon::new(IconName::ExternalLink).size(px(14.)))
        .on_click(move |_, _, cx| {
            entity.update(cx, |model, _| model.open_link());
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::Level;

    #[test]
    fn interval_labels_use_the_largest_whole_unit() {
        use crate::ui::chart::interval_label;

        assert_eq!(interval_label(60), "1m");
        assert_eq!(interval_label(300), "5m");
        assert_eq!(interval_label(3_600), "1h");
        assert_eq!(interval_label(14_400), "4h");
        assert_eq!(interval_label(86_400), "1D");
        assert_eq!(interval_label(1_209_600), "2W");
        // Not a whole minute: seconds.
        assert_eq!(interval_label(45), "45s");
        assert_eq!(interval_label(90), "90s");
    }

    #[test]
    fn badge_reads_percent_then_amount_then_span() {
        assert_eq!(badge_label(1.23, 1024.5, 2, "24h"), "+1.23% · +1,024.50 24h");
        assert_eq!(badge_label(-0.41, -345.67, 2, "today"), "−0.41% · −345.67 today");
        assert_eq!(badge_label(-0.004, -0.001, 2, "24h"), "0.00% · 0.00 24h");
        assert_eq!(badge_label(1.0, 0.004, 2, "24h"), "+1.00% · 0.00 24h");
        assert_eq!(badge_label(-0.004, -3.12, 2, "24h"), "0.00% · −3.12 24h");
    }

    #[test]
    fn instrument_names_follow_the_provider() {
        let exchange = Instrument {
            provider: ProviderId::Binance,
            symbol: "BTCUSDT".into(),
            base: "BTC".into(),
            quote: "USDT".into(),
            name: None,
            decimals: Some(2),
            pinned: false,
            venue: None,
        };
        let name = InstrumentName::of(&exchange);
        assert_eq!((name.name.as_str(), name.detail.as_str(), name.venue), ("BTC", "/USDT", None));

        let pool = Instrument {
            provider: ProviderId::DexScreener,
            symbol: "pool".into(),
            base: "$WIF".into(),
            quote: "SOL".into(),
            name: Some("dogwifhat".into()),
            decimals: None,
            pinned: false,
            venue: Some(crate::model::Venue {
                chain: "Solana".into(),
                dex: Some("Raydium".into()),
            }),
        };
        let name = InstrumentName::of(&pool);
        assert_eq!(name.name, "$WIF");
        assert_eq!(name.detail, " dogwifhat");
        assert_eq!(name.venue.as_deref(), Some("Solana · Raydium"));

        let us = Instrument {
            provider: ProviderId::Longbridge,
            symbol: "AAPL.US".into(),
            base: "AAPL".into(),
            quote: "USD".into(),
            name: Some("Apple".into()),
            decimals: Some(2),
            pinned: false,
            venue: None,
        };
        let name = InstrumentName::of(&us);
        assert_eq!((name.name.as_str(), name.detail.as_str()), ("AAPL", " Apple"));

        let hk = Instrument {
            provider: ProviderId::Longbridge,
            symbol: "700.HK".into(),
            base: "700".into(),
            quote: "HKD".into(),
            name: Some("Tencent".into()),
            decimals: Some(2),
            pinned: false,
            venue: None,
        };
        let name = InstrumentName::of(&hk);
        assert_eq!((name.name.as_str(), name.detail.as_str()), ("Tencent", " 700"));
    }

    #[test]
    fn book_size_always_uses_the_same_side() {
        let deep = |bids: f64, asks: f64| Book {
            bids: vec![
                Level { price: 1., qty: bids * 0.6 },
                Level { price: 0.99, qty: bids * 0.4 },
            ],
            asks: vec![
                Level { price: 2., qty: asks * 0.6 },
                Level { price: 2.01, qty: asks * 0.4 },
            ],
        };
        let top_only = Book {
            bids: vec![Level { price: 1., qty: 52. }],
            asks: vec![Level { price: 2., qty: 63. }],
        };
        let live = || {
            Some(VisibleStats {
                live: true,
                span: 3600.,
                from: 0.,
                to: 0.,
                change_pct: 1.23,
                amplitude_pct: 3.68,
            })
        };
        assert_eq!(
            insight_line(live(), Some(&deep(60., 40.)), None),
            Some("Last 1 hour +1.23% · Range 3.68% · Shown bid size 60%".to_owned())
        );
        assert_eq!(
            insight_line(live(), Some(&deep(30., 70.)), None),
            Some("Last 1 hour +1.23% · Range 3.68% · Shown bid size 30%".to_owned())
        );
        assert_eq!(
            insight_line(live(), Some(&deep(52., 48.)), None),
            Some("Last 1 hour +1.23% · Range 3.68% · Shown bid size 52%".to_owned())
        );
        assert_eq!(
            insight_line(live(), Some(&top_only), None),
            Some("Last 1 hour +1.23% · Range 3.68%".to_owned())
        );
        assert_eq!(
            insight_line(live(), Some(&deep(0., 0.)), None),
            insight_line(live(), None, None)
        );
        assert!(insight_line(live(), Some(&deep(7200., 0.01)), None).unwrap().ends_with(">99%"));
    }

    #[test]
    fn pool_swaps_lean_the_way_the_day_did() {
        let visible = VisibleStats {
            live: true,
            span: 3600.,
            from: 0.,
            to: 0.,
            change_pct: -2.5,
            amplitude_pct: 5.,
        };
        let onchain = Onchain {
            liquidity: Some(1.2e7),
            market_cap: None,
            fdv: Some(3.4e8),
            buys: 70,
            sells: 30,
        };
        assert_eq!(
            insight_line(Some(visible), None, Some(&onchain)),
            Some("Last 1 hour −2.50% · Range 5.00% · 24h buys by count 70%".to_owned())
        );
        let split = Onchain { buys: 45, sells: 55, ..onchain };
        assert_eq!(
            insight_line(Some(visible), None, Some(&split)),
            Some("Last 1 hour −2.50% · Range 5.00% · 24h buys by count 45%".to_owned())
        );
        let even = Onchain { buys: 50, sells: 50, ..onchain };
        assert_eq!(
            insight_line(Some(visible), None, Some(&even)),
            Some("Last 1 hour −2.50% · Range 5.00% · 24h buys by count 50%".to_owned())
        );
    }
}
