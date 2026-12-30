//! The audit view keeps rate inputs and per-venue figures from the same
//! model read as the displayed portfolio. Never infer a venue from a name.

use super::*;
use crate::{
    market::{AssetClass, ProviderId},
    model::{Model, Quote},
    portfolio::Pricing,
};

struct Venue {
    provider: ProviderId,
    asset: Asset,
    instrument: Option<Instrument>,
    time: Option<f64>,
    basis: Pricing,
    receipts: Vec<portfolio::Receipt>,
    error: Option<String>,
}

pub(super) struct Trace {
    exchanges: Vec<Venue>,
    entries: Vec<usize>,
    conversion: HashMap<String, Quote>,
}

impl Trace {
    pub fn of(model: &Model, f: &Portfolio, key: &str) -> Self {
        let exchanges = model
            .accounts
            .values()
            .filter_map(|account| {
                let holdings = account.holdings.as_ref()?;
                let asset = holdings.assets.iter().find(|a| a.id == key)?;
                let basis = holdings.pricing.get(&asset.asset).copied().unwrap_or(Pricing::Missing);
                let instrument =
                    account.exchange.provider().usdt_pair(&asset.asset).and_then(|pair| {
                        // Use a matching watchlist entry's precision when possible.
                        // A real market price also identifies its pair on its own.
                        model
                            .settings
                            .instrument(&pair.id())
                            .cloned()
                            .or_else(|| matches!(basis, Pricing::Market { .. }).then_some(pair))
                    });
                Some(Venue {
                    provider: account.exchange,
                    asset: asset.clone(),
                    instrument,
                    time: account.updated,
                    basis,
                    receipts: holdings.receipts.iter().filter(|r| r.has(asset)).cloned().collect(),
                    error: account.error.clone(),
                })
            })
            .collect();
        let mut conversion = HashMap::new();
        let entries = f
            .manual_holdings
            .iter()
            .enumerate()
            .filter_map(|(index, value)| {
                if value.metadata.asset_id != key {
                    return None;
                }
                if let Some(pair) = &value.metadata.usd_conversion
                    && let Some(q) = model.quotes.get(&pair.id())
                {
                    conversion.insert(pair.id(), *q);
                }
                Some(index)
            })
            .collect();
        Self { exchanges, entries, conversion }
    }
    fn count(&self) -> usize {
        self.exchanges.len() + self.entries.len()
    }
}

pub(super) fn stamp(time: f64) -> String {
    let date = crate::calendar::local((time / 1000.) as i64);
    format!("{}-{:02}-{:02} {}", date.year, date.month, date.day, format::clock(time))
}

impl Venue {
    fn quote_note(&self) -> (String, bool) {
        match self.basis {
            Pricing::Dollar if self.asset.asset == "USD" => {
                (t!("capital.fxUnit").to_owned(), false)
            }
            Pricing::Dollar => (format!("1 {} = 1 USD", self.asset.asset), false),
            Pricing::Market { receipt, .. } => {
                let label = format!("{}/USDT   ·   1 USDT = 1 USD", self.asset.asset);
                if let Some(receipt) = receipt {
                    let time = stamp(receipt.at as f64);
                    let when = if receipt.live {
                        t!("watch.received", time = time)
                    } else {
                        t!("capital.snapshot", time = time)
                    };
                    let cached = if receipt.cached {
                        format!("   ·   {}", t!("watch.old"))
                    } else {
                        String::new()
                    };
                    (format!("{label}   ·   {when}{cached}"), receipt.cached)
                } else {
                    (label, false)
                }
            }
            Pricing::ExchangeValue => (t!("capital.brokerValuation").to_owned(), false),
            Pricing::Missing => (t!("capital.unvalued").to_owned(), true),
        }
    }
}

fn metric(label: impl Into<SharedString>, value: String, ink: Hsla, p: Palette) -> AnyElement {
    let label = label.into();
    let tip = format!("{label}\n{value}");
    div()
        .id(label.clone())
        .role(Role::Label)
        .aria_label(label.clone())
        .aria_value(value.clone())
        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().truncate().text_size(px(11.)).text_color(p.muted).child(label))
        .child(optics::numeric_line(value, ink, 13., optics::Align::Start))
        .into_any_element()
}

fn change_metric(pct: Option<f64>, p: Palette) -> AnyElement {
    metric(
        t!("capital.changePct"),
        pct.map(format::measured_pct).unwrap_or_else(|| "—".into()),
        p.amount(pct),
        p,
    )
}

impl HoldingsView {
    fn source_values(
        &self,
        value: Option<f64>,
        change: Option<f64>,
        pct: Option<f64>,
        pnl: Option<f64>,
        p: Palette,
    ) -> Div {
        div()
            .flex()
            .gap_3()
            .child(metric(
                t!("holdings.value", currency = self.currency().code()),
                self.amount(value),
                p.foreground,
                p,
            ))
            .child(metric(t!("capital.impact"), self.movement(change), p.amount(change), p))
            .child(change_metric(pct, p))
            .child(metric(t!("capital.pnl"), self.movement(pnl), p.amount(pnl), p))
    }

    fn quote_path(&self, v: &crate::manual::Value, trace: &Trace) -> String {
        let code = &v.holding.input.instrument.quote;
        let rates = &self.book.rates;
        let dest = self.currency().code();
        if v.value.is_none() {
            return v.error.clone().unwrap_or_else(|| "—".into());
        }
        let source = if let Some(pair) = &v.metadata.usd_conversion {
            let Some(q) = trace.conversion.get(&pair.id()) else { return "—".into() };
            let rate = format::quote(q.last, pair.decimals);
            let mut when = ui::watch::quote_stamp(pair, *q);
            if v.conversion_cached {
                when = format!("{}  ·  {when}", t!("watch.old"));
            }
            format!("1 {code} = {rate} {}   ·   {}   {when}", pair.quote, pair.provider.name())
        } else if crate::currency::is_dollar_quote(code) {
            if code == "USD" { "USD".to_owned() } else { format!("1 {code} = 1 USD") }
        } else if let Some(date) = rates.snapshot.as_ref().map(|s| &s.date)
            && let Some(rate) = rates.usd_rate(code)
        {
            format!(
                "1 USD = {} {code}   ·   {}",
                format::amount(1. / rate),
                t!("capital.fxDate", date = date)
            )
        } else {
            return "—".into();
        };
        if dest == "USD" || dest == code {
            source
        } else {
            format!(
                "{source}   /   1 USD = {} {dest}",
                format::amount(self.book.funds.valuation.rate)
            )
        }
    }

    fn source_detail(
        &self,
        index: usize,
        height: Pixels,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(trace) = &self.book.trace else { return div().into_any_element() };
        let unit = self.currency().code();
        let mut header = div().flex().items_center().gap_2();
        let mut notes = Vec::new();
        let mut body = div().flex().flex_col().gap(px(9.));
        let link = if let Some(venue) = trace.exchanges.get(index) {
            let asset = &venue.asset;
            let held = assets::where_held(asset, false);
            let amount = format::number(asset.amount);
            let denominated = |n: Option<f64>, code: &str| {
                n.map_or_else(
                    || "—".into(),
                    |v| format!("{} {code}", format::measured_value(v, format::decimals(v, None))),
                )
            };
            header = header
                .child(div().font_weight(FontWeight::SEMIBOLD).child(venue.provider.name()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(held),
                );
            let rate = self.book.funds.valuation.rate;
            let last = venue.time.map_or_else(
                || t!("common.holdings.reading").to_owned(),
                |ms| t!("capital.brokerTime", time = stamp(ms)),
            );
            let cached = venue.receipts.iter().any(portfolio::Receipt::cached);
            let mut stamps = venue
                .receipts
                .iter()
                .filter_map(|r| {
                    let at = r.received?;
                    Some(format!("{}   {}", r.note(), stamp(at as f64)))
                })
                .collect::<Vec<_>>();
            if stamps.is_empty() {
                stamps.push(last);
            }
            notes.push((stamps.join("   ·   "), cached));
            notes.push(venue.quote_note());
            if unit != "USD"
                && let Some(value) = asset.value
            {
                let dollars = format::measured_value(value, 2);
                let fx = format::amount(rate);
                notes.push((
                    format!("{}  {dollars} USD   ·   1 USD = {fx} {unit}", t!("capital.broker")),
                    self.book.rates.error.is_some(),
                ));
            }
            if let Some(error) = &venue.error {
                notes.push((error.clone(), true));
            } else if asset.partial {
                notes.push((t!("capital.incomplete").to_owned(), true));
            }
            let move_by = asset.change.map(|v| v * rate);
            let pnl = asset.pnl.map(|v| v * rate);
            let reference = match venue.basis {
                Pricing::Market { reference, .. } => {
                    metric(t!("capital.ref24"), denominated(reference, "USDT"), p.muted, p)
                }
                _ => metric(t!("capital.broker"), denominated(asset.value, "USD"), p.foreground, p),
            };
            body = body
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(metric(t!("holdings.amount"), amount, p.foreground, p))
                        .child(metric(
                            if matches!(venue.basis, Pricing::ExchangeValue) {
                                t!("capital.implied")
                            } else {
                                t!("capital.unitPrice")
                            },
                            denominated(asset.price, venue.basis.unit().unwrap_or("USD")),
                            p.foreground,
                            p,
                        ))
                        .child(reference)
                        .child(metric(
                            t!("capital.cost"),
                            denominated(asset.cost, "USD"),
                            p.foreground,
                            p,
                        )),
                )
                .child(self.source_values(
                    asset.value.map(|v| v * rate),
                    move_by,
                    asset.change_pct,
                    pnl,
                    p,
                ));
            venue.instrument.clone().map(|symbol| {
                let mark = venue.basis.receipt().and_then(|r| {
                    ui::chart::Bookmark::valuation(&symbol, asset.price, Some(r.at), None, r.cached)
                });
                (symbol, mark)
            })
        } else {
            let Some(&record) = trace.entries.get(index - trace.exchanges.len()) else {
                return div().into_any_element();
            };
            let v = &self.book.funds.manual_holdings[record];
            let entry = v.holding.clone();
            let raw = &entry.input;
            let item = &raw.instrument;
            let symbol = item.clone();
            let quote = item.quote.clone();
            let app = self.app.clone();
            let currency = |price: Option<f64>| {
                price.map_or_else(
                    || "—".into(),
                    |price| {
                        format!(
                            "{} {quote}",
                            format::measured_value(price, format::decimals(price, item.decimals))
                        )
                    },
                )
            };
            let source = format!("{}   ·   {}", item.provider.name(), item.pair_label());
            let when = sources::watch_stamp(v);
            let native = if v.metadata.asset_class == AssetClass::Fund {
                t!("capital.nav")
            } else {
                t!("capital.unitPrice")
            };
            body = body
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(metric(
                            t!("holdings.amount"),
                            format!(
                                "{} {}",
                                raw.amount,
                                widgets::quantity_unit(v.metadata.quantity_unit)
                            ),
                            p.foreground,
                            p,
                        ))
                        .child(metric(native, currency(v.price), p.foreground, p))
                        .child(metric(
                            match v.metadata.asset_class {
                                AssetClass::Crypto | AssetClass::Token => t!("capital.ref24"),
                                AssetClass::Fund => t!("capital.refNav"),
                                _ => t!("capital.refClose"),
                            },
                            currency(v.reference),
                            p.muted,
                            p,
                        ))
                        .child(metric(
                            t!("capital.cost"),
                            raw.cost.map_or_else(
                                || "—".into(),
                                |q| format!("{} {quote}", format::threshold(q, item.decimals)),
                            ),
                            p.foreground,
                            p,
                        )),
                )
                .child(
                    self.source_values(
                        v.value,
                        v.change,
                        v.price
                            .zip(v.reference)
                            .and_then(|(price, reference)| format::change_pct(price, reference)),
                        v.pnl,
                        p,
                    ),
                );
            notes.push((
                self.quote_path(v, trace),
                v.error.is_some() || v.conversion_cached || self.book.rates.error.is_some(),
            ));
            let mut times = vec![];
            if v.price_cached {
                times.push(t!("watch.old").to_owned());
            }
            if !when.is_empty() {
                times.push(when);
            }
            if let Some(received) = v.received
                && v.price_updated.is_some()
            {
                times.push(t!("watch.received", time = stamp(received)));
            }
            times.push(t!("capital.updated", time = stamp(entry.updated)));
            notes.push((times.join("   ·   "), v.price_cached));
            header = header
                .child(
                    div()
                        .max_w(px(198.))
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(raw.platform.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .child(source),
                )
                .child(
                    Button::new(("edit-location", index))
                        .xsmall()
                        .ghost()
                        .icon(IconName::Pencil)
                        .label(t!("capital.edit"))
                        .accessibility_label(t!("capital.edit"))
                        .on_click(move |_, w, cx| {
                            registration::open(
                                &app,
                                registration::Target::Edit(Box::new(entry.clone())),
                                w,
                                cx,
                            );
                        }),
                );
            let mark = ui::chart::Bookmark::valuation(
                &symbol,
                v.price,
                v.received.map(|ms| ms as u64),
                v.price_updated,
                v.price_cached,
            );
            Some((symbol, mark))
        };
        if let Some((symbol, mark)) = link {
            header = header.child(
                Button::new(("quote-location", index))
                    .small()
                    .ghost()
                    .icon(IconName::ArrowUpRight)
                    .label(t!("monitor.chart"))
                    .text_color(p.glow)
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if event.modifiers().secondary(cx) {
                            let _ = window::show_new(
                                &this.app,
                                Route::Instrument(symbol.clone(), mark),
                            );
                        } else {
                            cx.emit(Explore::Symbol(symbol.clone(), mark));
                        }
                    })),
            );
        }
        let extra = notes.iter().map(|(line, _)| line.as_str()).collect::<Vec<_>>().join("\n");
        div()
            .id(("location", index))
            .role(Role::Group)
            .aria_description(extra.clone())
            .test_support()
            .w_full()
            .h(height)
            .flex()
            .flex_col()
            .justify_center()
            .gap_2()
            .px(px(13.))
            .py_3()
            .border_t_1()
            .border_color(p.border)
            .tooltip(move |w, cx| Tooltip::new(extra.clone()).build(w, cx))
            .child(header)
            .child(body)
            .child(div().flex().flex_col().gap(px(3.)).text_size(px(11.)).children(
                notes.into_iter().map(|(note, warning)| {
                    div().truncate().text_color(if warning { p.amber } else { p.muted }).child(note)
                }),
            ))
            .into_any_element()
    }

    pub(super) fn detail(
        &self,
        key: &str,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let f = &self.book.funds;
        let back = Button::new("asset-back")
            .ghost()
            .small()
            .icon(IconName::ArrowLeft)
            .label(t!("capital.back"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Explore::Overview)));
        let panel =
            div().id("capital-detail").test_support().flex().flex_col().flex_1().min_h_0().child(
                div()
                    .h(px(47.))
                    .flex_shrink_0()
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(back)
                    .child(self.currencies(p, cx)),
            );
        let (Some(asset), Some(trace)) =
            (f.assets.iter().find(|a| a.id == key), self.book.trace.as_ref())
        else {
            return panel.child(
                div().flex_1().flex().items_center().justify_center().child(t!("capital.gone")),
            );
        };
        let class = trace
            .entries
            .first()
            .map_or(AssetClass::Crypto, |&i| f.manual_holdings[i].metadata.asset_class);
        let price = asset
            .price
            .map_or_else(|| "—".into(), |q| format::measured_value(q, format::decimals(q, None)));
        let pct = asset.change_pct;
        let cut = ui::prism::Gauge::cut(class, &asset.id);
        let gauge = ui::prism::Gauge::quote(cut, pct, None, p);
        let step = self.entered.phase(584., w, cx);
        let unit = self.currency().code();
        let amt = self.amount(asset.value);
        let size = if amt.len() > 14 { 22. } else { 30. };
        let title = if asset.partial { t!("watch.subtotal") } else { t!("capital.nowValue") };
        let stats = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .gap_2()
            .child(
                div()
                    .truncate()
                    .text_size(px(17.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(asset.asset.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_size(px(11.)).text_color(p.muted).child(title))
                    .child(ui::tabular(
                        div()
                            .min_w_0()
                            .w(px(optics::text_width(w, amt.clone(), size) + 3.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(optics::numeric_line(
                                amt,
                                p.foreground,
                                size,
                                optics::Align::Start,
                            )),
                    ))
                    .child(div().text_size(px(13.)).text_color(p.muted).child(unit)),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(metric(
                        t!("holdings.amount"),
                        format::number(asset.amount),
                        p.foreground,
                        p,
                    ))
                    .child(metric(t!("capital.valuedPrice", unit = unit), price, p.foreground, p))
                    .child(metric(
                        t!("capital.impact"),
                        self.movement(asset.change),
                        p.amount(asset.change),
                        p,
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(metric(
                        t!("capital.cost"),
                        asset.cost.map_or_else(
                            || "—".into(),
                            |n| format::measured_value(n, format::decimals(n, None)),
                        ),
                        p.foreground,
                        p,
                    ))
                    .child(metric(
                        t!("capital.pnl"),
                        self.movement(asset.pnl),
                        p.amount(asset.pnl),
                        p,
                    ))
                    .child(change_metric(pct, p)),
            );
        let hero_height = (0.255 * f32::from(w.viewport_size().height)).clamp(182., 226.);
        let lens = div()
            .relative()
            .w(px(if self.width < 750. { 203. } else { 291. }))
            .h_full()
            .child(
                self.emblem
                    .element(gauge.glass, p, step, (-0.57 + (1. - step) * 0.42, -0.29))
                    .size_full(),
            )
            .child(gauge.ruler(p).absolute().inset_0());
        let view = cx.entity();
        let list = Ledger::new("asset-locations", 202., 217.).max_height(252.).list(
            trace.count(),
            &self.trace_scroll,
            move |range, height, _, cx| {
                view.update(cx, |this, cx| {
                    range.map(|i| this.source_detail(i, height, p, cx)).collect()
                })
            },
        );
        panel
            .child(
                div()
                    .mx_5()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_3()
                    .h(px(hero_height))
                    .child(stats)
                    .child(lens),
            )
            .child(
                div()
                    .mx_5()
                    .h(px(31.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(t!("capital.assetSource"))
                    .child(if trace.count() == 1 {
                        t!("capital.legOne").to_owned()
                    } else {
                        t!("capital.leg", n = trace.count())
                    }),
            )
            .child(
                div()
                    .relative()
                    .mx(px(15.))
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .vertical_scrollbar(&self.trace_scroll),
            )
            .child(self.status(p, cx))
    }
}
