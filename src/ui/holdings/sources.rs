//! Two distinct ledgers. Exchange wallets are already included in equity.
//! A registered platform groups the user's records, not quote providers.

use super::*;
use crate::{
    market::ProviderId,
    portfolio::{PositionKind, Receipt, Segment, Wallet},
};

pub(crate) fn provider_name(provider: ProviderId) -> SharedString {
    match provider {
        ProviderId::Binance => t!("common.provider.binance"),
        ProviderId::Bybit => t!("common.provider.bybit"),
        ProviderId::Okx => t!("common.provider.okx"),
        ProviderId::Longbridge => t!("common.provider.longbridge"),
        ProviderId::Ths => t!("common.provider.ths"),
        ProviderId::DexScreener => t!("common.provider.dexscreener"),
        ProviderId::Eastmoney => t!("common.provider.eastmoney"),
    }
    .into()
}

pub(crate) fn wallet_name(wallet: Wallet) -> SharedString {
    match wallet {
        Wallet::Spot => t!("holdings.wallet.spot"),
        Wallet::Trading => t!("holdings.wallet.trading"),
        Wallet::Funding => t!("holdings.wallet.funding"),
        Wallet::Earn => t!("holdings.wallet.earn"),
        Wallet::UsdFutures => t!("holdings.wallet.usdFutures"),
        Wallet::CoinFutures => t!("holdings.wallet.coinFutures"),
    }
    .into()
}

pub(super) fn kind_name(kind: PositionKind) -> &'static str {
    match kind {
        PositionKind::UsdtPerpetual => t!("holdings.kind.usdtPerpetual"),
        PositionKind::UsdtFutures => t!("holdings.kind.usdtFutures"),
        PositionKind::UsdcPerpetual => t!("holdings.kind.usdcPerpetual"),
        PositionKind::UsdcFutures => t!("holdings.kind.usdcFutures"),
        PositionKind::CoinPerpetual => t!("holdings.kind.coinPerpetual"),
        PositionKind::CoinFutures => t!("holdings.kind.coinFutures"),
        PositionKind::Option => t!("holdings.kind.option"),
        PositionKind::Margin => t!("holdings.kind.margin"),
        PositionKind::Other => t!("holdings.kind.other"),
    }
}

pub(super) enum Line {
    Checks(ProviderId, Vec<Receipt>),
    Head {
        title: String,
        value: Option<f64>,
        change: Option<f64>,
        complete: bool,
        status: String,
        warning: bool,
    },
    Wallet {
        wallet: Wallet,
        value: f64,
        width: f32,
    },
    Record(usize),
}

pub(super) fn group(f: &Portfolio) -> Vec<Line> {
    let mut lines = Vec::new();
    for account in &f.accounts {
        let notice = Receipt::issues(&account.receipts);
        let error = notice.is_some()
            || account.error.is_some()
            || account.partial
            || !account.cached_assets.is_empty();
        let status = if let Some(text) = &account.error {
            t!("holdings.refreshFailed", error = text)
        } else if let Some(note) = notice {
            note
        } else if account.partial && account.updated.is_some() {
            if account.total.is_some() {
                t!("capital.incomplete").to_owned()
            } else {
                t!("capital.unvalued").to_owned()
            }
        } else if !account.cached_assets.is_empty() {
            t!("capital.cachedParts", count = account.cached_assets.len())
        } else if let Some(t) = account.updated {
            t!("common.holdings.updated", time = ui::chart::labels::candle_label(t / 1000., 1, 0))
        } else {
            t!("common.holdings.reading").to_owned()
        };
        lines.push(Line::Head {
            title: account.exchange.name().to_owned(),
            value: account.total,
            change: account.movement().known,
            complete: account.movement().complete,
            status,
            warning: error,
        });
        let per_row = match account.receipts.len() {
            0..=5 => 5,
            n => n.div_ceil(2),
        };
        for row in account.receipts.chunks(per_row) {
            lines.push(Line::Checks(account.exchange, row.to_vec()));
        }
        let largest = account.wallets.iter().map(|w| w.value.abs()).fold(0., f64::max);
        for w in &account.wallets {
            let width = if largest > 0. { (w.value / largest) as f32 } else { 0. };
            lines.push(Line::Wallet { wallet: w.wallet, value: w.value, width });
        }
    }
    let mut platforms = std::collections::BTreeMap::<&str, Vec<usize>>::new();
    for (i, v) in f.manual_holdings.iter().enumerate() {
        platforms.entry(&v.holding.input.platform).or_default().push(i);
    }
    for (name, ids) in platforms {
        let mut total = None;
        let mut change = None;
        let mut complete = true;
        let mut partial = false;
        for &i in &ids {
            let v = &f.manual_holdings[i];
            if let Some(value) = v.value {
                *total.get_or_insert(0.) += value;
            }
            partial |= v.value.is_none() || v.stale;
            if let Some(value) = v.change {
                *change.get_or_insert(0.) += value;
            } else {
                complete = false;
            }
        }
        let status = if ids.iter().any(|&i| f.manual_holdings[i].value.is_none()) {
            t!("capital.incomplete").to_string()
        } else if partial {
            t!("watch.old").to_string()
        } else {
            t!("capital.count", count = ids.len())
        };
        lines.push(Line::Head {
            title: name.to_owned(),
            value: total,
            change,
            complete,
            status,
            warning: partial,
        });
        lines.extend(ids.into_iter().map(Line::Record));
    }
    lines
}

/// One calibration per independent endpoint. Never draw an empty
/// account at zero if that service didn't return any information.
fn check(exchange: ProviderId, r: &Receipt, p: Palette) -> impl IntoElement + use<> {
    let color = if r.issue.is_some() { p.amber } else { p.glow };
    let time = r.received.map(|at| ui::chart::labels::candle_label(at as f64 / 1000., 1, 0));
    let name = match r.segment {
        Segment::CoinFutures => "COIN-M",
        Segment::UsdFutures => "USDⓈ-M",
        _ => r.segment.label(),
    };
    let label = match (r.issue, time) {
        (Some(_), None) => t!("accounts.omitted").to_owned(),
        (Some(_), Some(_)) => t!("accounts.prior").to_owned(),
        (None, Some(t)) => t,
        _ => "—".to_owned(),
    };
    let mut note = vec![
        format!("{}    {}", exchange.name(), r.note()),
        t!("accounts.checked", time = super::detail::stamp(r.checked as f64)),
    ];
    if r.cached()
        && let Some(at) = r.received
    {
        note.push(t!("accounts.cachedAt", time = super::detail::stamp(at as f64)));
    }
    let note = note.join("\n");
    let level = if r.cached() {
        1
    } else if r.received.is_some() {
        2
    } else {
        0
    };
    ui::tabular(
        div()
            .id(format!("read-{}-{:?}", exchange.key(), r.segment))
            .role(Role::Label)
            .aria_label(name)
            .aria_value(label.clone())
            .aria_description(note.clone())
            .test_support()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.))
            .py(px(4.))
            .px(px(4.))
            .rounded(px(5.))
            .hover(|s| s.bg(p.fill))
            .tooltip(move |w, cx| Tooltip::new(note.clone()).build(w, cx))
            .child(div().text_size(px(11.)).text_color(p.muted).truncate().child(name))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        optics::plate(move |g, _| {
                            let y = g.h * 0.5;
                            g.fill(0., y - 4., 8., 0.85, color);
                            g.fill(0., y + 3., 8., 0.85, color);
                            if level > 0 {
                                let h = if level == 1 { 4. } else { 8. };
                                g.fill(1., y + 4. - h, 6., h, color.opacity(0.62));
                                g.fill(3.45, y + 3. - h, 1.15, h + 2., color);
                            } else {
                                g.fill(1., y, 6., 0.7, color);
                            }
                        })
                        .w(px(8.))
                        .h(px(12.))
                        .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(10.))
                            .text_color(if level < 2 { color } else { p.faint })
                            .child(label),
                    ),
            ),
    )
}

impl HoldingsView {
    fn source_row(&self, i: usize, p: Palette, height: Pixels, w: &Window) -> AnyElement {
        let line = &self.overview.sources[i];
        let unit = self.currency().code();
        let base = ui::tabular(
            div()
                .w_full()
                .h(height)
                .pr(px(13.))
                .pl(px(10.))
                .flex()
                .items_center()
                .gap_3()
                .border_b_1()
                .border_color(p.border.opacity(0.58)),
        );
        match line {
            Line::Checks(provider, receipts) => base
                .gap(px(5.))
                .children(receipts.iter().map(|receipt| check(*provider, receipt, p)))
                .into_any_element(),
            Line::Head { title, value, change, complete, status, warning } => {
                let pct = hero::day_pct(*value, *change).filter(|_| *complete);
                let tip = format!("{title}  ·  {status}");
                let account_value = format!("{} {unit}", self.amount(*value));
                let delta = self.movement(*change);
                let basis = if !complete && change.is_some() {
                    t!("capital.knownMove")
                } else {
                    t!("common.holdings.dayPnl")
                };
                base.id(SharedString::from(format!("capital-source-{title}")))
                    .role(Role::Label)
                    .aria_label(tip.clone())
                    .aria_value(format!("{account_value}, {basis} {delta} {unit}"))
                    .test_support()
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                    .bg(optics::gradient(90., p.glow.alpha(0.086), p.fill.opacity(0.5)))
                    .child(Icon::new(IconName::Wallet).size(px(15.)).text_color(if *warning {
                        p.amber
                    } else {
                        p.glow
                    }))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title.clone()),
                            )
                            .child(
                                div()
                                    .text_color(if *warning { p.amber } else { p.muted })
                                    .text_size(px(11.))
                                    .truncate()
                                    .child(status.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .text_size(px(12.))
                            .text_color(p.amount(*change))
                            .when(!complete && change.is_some(), |b| {
                                b.child(div().text_size(px(11.)).text_color(p.muted).child(basis))
                            })
                            .children(pct.map(format::measured_pct))
                            .child(delta),
                    )
                    .child(div().w(px(156.)).font_weight(FontWeight::MEDIUM).child(
                        optics::numeric_line(account_value, p.foreground, 13., optics::Align::End),
                    ))
                    .into_any_element()
            }
            Line::Wallet { wallet, value, width } => {
                let frac = *width;
                base.id(("wallet", i))
                    .role(Role::Label)
                    .aria_label(wallet_name(*wallet))
                    .aria_value(format!("{} {unit}", self.amount(Some(*value))))
                    .pl(px(36.))
                    .child(div().w(px(159.)).truncate().child(wallet_name(*wallet)))
                    .child(
                        optics::plate(move |g, _| {
                            let mid = g.h * 0.5;
                            let len = g.w * frac.abs().min(1.);
                            let c = if frac < 0. { p.amber } else { p.glow };
                            g.fill(0., mid, g.w, 0.7, p.border);
                            g.fill(
                                0.,
                                mid - 2.5,
                                len,
                                5.,
                                optics::gradient(90., c.alpha(0.08), c.alpha(0.47)),
                            );
                            g.fill(0., mid - 2.5, len, 0.8, c.opacity(0.84));
                            if len > 0. {
                                g.fill(len - 1., mid - 4., 1., 8., c);
                            }
                        })
                        .flex_1()
                        .h(px(19.)),
                    )
                    .child(
                        optics::numeric_line(
                            self.amount(Some(*value)),
                            p.foreground,
                            13.,
                            optics::Align::End,
                        )
                        .w(px(156.)),
                    )
                    .into_any_element()
            }
            Line::Record(index) => {
                let v = &self.book.funds.manual_holdings[*index];
                let record = v.holding.clone();
                let item = &record.input.instrument;
                let source = watch_stamp(v);
                let key = v.metadata.asset_id.clone();
                let location = format!("{}   ·   {}", item.provider.name(), source);
                let tip = format!(
                    "{}\n{}\n{} {}",
                    item.pair_label(),
                    location,
                    t!("holdings.amount"),
                    format::number(record.input.amount)
                );
                let note = v.error.clone().unwrap_or(location);
                let app = self.app.clone();
                base.child(
                    div()
                        .id(("registration-detail", *index))
                        .when(w.is_a11y_active(), |d| {
                            d.role(Role::Button)
                                .aria_label(item.pair_label())
                                .aria_description(note.clone())
                                .aria_value(format!(
                                    "{} {}  {} {unit}, {}  {} {unit}",
                                    format::number(record.input.amount),
                                    widgets::quantity_unit(v.metadata.quantity_unit),
                                    self.amount(v.value),
                                    t!("common.holdings.dayPnl"),
                                    self.movement(v.change)
                                ))
                        })
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.fill))
                        .px_1()
                        .h_full()
                        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(IconName::ArrowUpRight).size(px(13.)).text_color(p.faint))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().truncate().child(item.pair_label()))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .truncate()
                                        .text_color(if v.stale { p.amber } else { p.muted })
                                        .child(note),
                                ),
                        )
                        .child(div().text_color(p.muted).text_size(px(12.)).child(format!(
                            "{} {}",
                            format::number(record.input.amount),
                            widgets::quantity_unit(v.metadata.quantity_unit)
                        )))
                        .child(
                            optics::numeric_line(
                                self.movement(v.change),
                                p.amount(v.change),
                                13.,
                                optics::Align::End,
                            )
                            .w(px(100.)),
                        )
                        .child(
                            optics::numeric_line(
                                self.amount(v.value),
                                p.foreground,
                                13.,
                                optics::Align::End,
                            )
                            .w(px(123.)),
                        )
                        .on_click({
                            let view = self.app.clone();
                            move |_, _, _| {
                                let _ = window::show(&view, Route::Holding(key.clone()));
                            }
                        }),
                )
                .child(
                    Button::new(SharedString::from(format!("registered-{}", record.id)))
                        .small()
                        .ghost()
                        .icon(IconName::Pencil)
                        .accessibility_label(t!("holdings.manual.editTitle"))
                        .tooltip(t!("holdings.manual.editTitle"))
                        .on_click(move |_, w, cx| {
                            registration::open(
                                &app,
                                registration::Target::Edit(Box::new(record.clone())),
                                w,
                                cx,
                            );
                        }),
                )
                .into_any_element()
            }
        }
    }

    pub(super) fn accounts(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let rows = Ledger::new("accounts", 46., 50.).list(
            self.overview.sources.len(),
            &self.account_scroll,
            move |range, height, w, cx| {
                let this = view.read(cx);
                range.map(|i| this.source_row(i, p, height, w)).collect()
            },
        );
        div()
            .relative()
            .mx(px(18.))
            .min_h_0()
            .flex_1()
            .child(rows)
            .vertical_scrollbar(&self.account_scroll)
    }

    pub(super) fn positions(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let n = self.book.funds.positions.len();
        let panel = div().relative().mx(px(18.)).min_h_0().flex_1();
        if n == 0 {
            let accounts = &self.book.funds.accounts;
            let pending = accounts
                .iter()
                .any(|a| a.receipts.is_empty() && a.updated.is_none() && a.error.is_none());
            let incomplete = accounts.iter().any(|a| a.incomplete_positions());
            let label = if pending {
                t!("accounts.waiting")
            } else if incomplete {
                t!("accounts.unavailable")
            } else {
                t!("holdings.noOpenPositions")
            };
            return panel
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .text_color(if incomplete && !pending { p.amber } else { p.muted })
                .child(label);
        }
        let view = cx.entity();
        let list = Ledger::new("positions", 121., 143.).list(
            n,
            &self.position_scroll,
            move |range, height, w, cx| {
                let this = view.read(cx);
                range.map(|i| this.position_row(i, height, p, view.downgrade(), w)).collect()
            },
        );
        panel.child(list).vertical_scrollbar(&self.position_scroll)
    }

    fn position_row(
        &self,
        i: usize,
        height: Pixels,
        p: Palette,
        view: gpui_kit::WeakEntity<Self>,
        w: &Window,
    ) -> AnyElement {
        let holding = &self.book.funds.positions[i];
        let pos = &holding.position;
        let position_unit = pos.size_unit.as_deref().unwrap_or_else(|| t!("holdings.contracts"));
        let leg = if pos.long { t!("common.holdings.long") } else { t!("common.holdings.short") };
        let side = if pos.long { p.up } else { p.down };
        let leverage =
            pos.leverage.map(|n| format!("  {}×", format::amount(n))).unwrap_or_default();
        let kind = match pos.margin {
            portfolio::Margin::Isolated => t!("holdings.isolated"),
            portfolio::Margin::Cross => t!("holdings.cross"),
            portfolio::Margin::Portfolio => t!("accounts.portfolioMargin"),
            portfolio::Margin::Unknown => t!("accounts.unknownMargin"),
        };
        let label = format!("{leg}{leverage} · {kind}");
        let receipt = self
            .book
            .funds
            .accounts
            .iter()
            .find(|a| a.exchange == holding.exchange)
            .and_then(|a| a.position_receipt(pos.kind));
        let cached = receipt.is_some_and(Receipt::cached);
        let mut meta = format!("{}  ·  {}", holding.exchange.name(), kind_name(pos.kind));
        if cached {
            meta.insert_str(0, &format!("{}  ·  ", t!("accounts.prior")));
        }
        let settlement =
            if pos.pnl_asset.is_empty() { t!("accounts.unverified") } else { &pos.pnl_asset };
        let unit = self.currency().code();
        let pnl = if holding.pnl_value.is_some() {
            format!("{} {unit}", self.movement(holding.pnl_value))
        } else {
            format!("{} {}", format::signed_number(pos.pnl), settlement)
        };
        let decimals = format::decimals(pos.mark, None);
        let roe = summary::return_on_margin(holding);
        let raw = format!(
            "{} {}  ·  {} {}",
            t!("capital.pnl"),
            format::signed_number(pos.pnl),
            settlement,
            t!("capital.native")
        );
        let can_probe = pos.payoff != portfolio::Payoff::Unavailable;
        let target =
            portfolio::trial::Start::Position(holding.exchange, pos.symbol.clone(), pos.long);
        let mut hint = format!("{raw}\n{}", t!("capital.marginHint"));
        if can_probe {
            hint.push_str(&format!("\n{}", t!("trial.open")));
        }
        let tag = |name: &'static str, text: String| {
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(p.muted).text_size(px(10.5)).truncate().child(name))
                .child(div().text_size(px(12.)).truncate().child(text))
        };
        let trailing = summary::liquidation_distance(holding).zip(pos.liquidation);
        let (entry, mark) = (pos.entry, pos.mark);
        let rail = optics::plate(move |g, _| {
            let mid = g.h * 0.5;
            let mut lo = entry.min(mark);
            let mut hi = entry.max(mark);
            if let Some((_, liq)) = trailing {
                lo = lo.min(liq);
                hi = hi.max(liq);
            }
            if !lo.is_finite() || lo <= 0. || !hi.is_finite() {
                return;
            }
            let width = g.w;
            let x = |v: f64| {
                if hi > lo {
                    7. + (width - 14.) * ((v - lo) / (hi - lo)) as f32
                } else {
                    width * 0.5
                }
            };
            let a = x(entry);
            let b = x(mark);
            g.fill(6., mid, g.w - 12., 1., p.input);
            for tick in 0..=40 {
                let height = if tick % 10 == 0 { 3.5 } else { 1.3 };
                g.fill(
                    7. + (g.w - 14.) * tick as f32 / 40.,
                    mid - height,
                    0.65,
                    height * 2.,
                    p.input,
                );
            }
            if let Some((_, liq)) = trailing {
                let at = x(liq);
                g.fill(
                    at.min(b),
                    mid - 3.,
                    (at - b).abs(),
                    6.,
                    optics::gradient(
                        if at > b { 90. } else { 270. },
                        p.amber.alpha(0.015),
                        p.amber.alpha(0.23),
                    ),
                );
                g.fill(at - 0.55, mid - 6., 1.1, 12., p.amber);
                g.shape([(at - 3., mid - 10.), (at + 3., mid - 10.), (at, mid - 6.)], p.amber);
            }
            g.fill(a.min(b), mid - 0.75, (b - a).abs(), 1.5, p.glow);
            g.fill(a - 0.7, mid - 6., 1.4, 12., p.muted);
            g.bloom((b, mid), 7., p.glow);
            g.dot((b, mid), 3.6, p.glow);
            g.dot((b, mid), 1.6, p.background);
        })
        .flex_1()
        .h(px(23.));
        let change =
            format!("{}  {} {unit}", t!("common.holdings.dayPnl"), self.movement(holding.change));
        let warning = trailing.map(|(distance, value)| {
            format!(
                "{}  ·  {}",
                t!("holdings.liquidation", price = format::price(value, decimals)),
                t!("holdings.distance", pct = format::price(distance * 100., 2))
            )
        });
        let metrics = [
            (t!("holdings.size"), format!("{} {position_unit}", format::number(pos.size))),
            (t!("holdings.entry"), format::price(entry, decimals)),
            (t!("holdings.mark"), format::price(mark, decimals)),
            (t!("capital.exposure"), format!("{} {unit}", self.movement(holding.exposure_value))),
            (t!("capital.estimate"), roe.map(format::change_signed).unwrap_or_else(|| "—".into())),
        ];
        ui::tabular(
            div()
                .id(("position", i))
                .when(w.is_a11y_active(), |el| {
                    let facts = metrics
                        .iter()
                        .map(|(label, text)| format!("{label} {text}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    el.role(if can_probe { Role::Button } else { Role::Group })
                        .aria_label(format!("{} {label}, {meta}", pos.symbol))
                        .aria_value(format!(
                            "{}  {pnl}, {change}, {facts}  {}",
                            t!("capital.pnl"),
                            warning.as_deref().unwrap_or_default()
                        ))
                        .aria_description(hint.clone())
                })
                .test_support()
                .when(can_probe, |s| {
                    s.cursor_pointer().hover(|style| style.bg(p.fill)).on_click(move |_, _, cx| {
                        let _ = view.update(cx, |_, cx| cx.emit(Explore::Trial(target.clone())));
                    })
                })
                .w_full()
                .h(height)
                .pl_3()
                .pr_4()
                .py(px(((f32::from(height) - 111.) * 0.24).clamp(4., 19.)))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(((f32::from(height) - 105.) * 0.14).clamp(2., 15.)))
                .border_b_1()
                .border_color(p.border)
                .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                .child(
                    div()
                        .flex()
                        .gap(px(9.))
                        .items_baseline()
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(pos.symbol.clone()),
                        )
                        .child(div().text_size(px(12.)).text_color(side).child(label))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .text_size(px(11.))
                                .text_color(if cached { p.amber } else { p.muted })
                                .truncate()
                                .child(meta),
                        )
                        .child(
                            div()
                                .text_color(p.amount(holding.pnl_value))
                                .font_weight(FontWeight::MEDIUM)
                                .child(pnl),
                        )
                        .when(can_probe, |s| {
                            s.child(Icon::new(IconName::Ruler).size(px(14.)).text_color(p.glow))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .children(metrics.into_iter().map(|(name, text)| tag(name, text))),
                )
                .child(
                    div().flex().items_center().gap(px(12.)).child(rail).children(warning.map(
                        |warning| div().text_color(p.amber).text_size(px(12.)).child(warning),
                    )),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .child(raw)
                        .child(change),
                ),
        )
        .into_any_element()
    }
}

pub(super) fn watch_stamp(v: &crate::manual::Value) -> String {
    ui::watch::stamp(&v.holding.input.instrument, v.price_updated, v.received.unwrap_or_default())
}
