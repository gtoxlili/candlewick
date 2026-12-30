use super::*;
use crate::portfolio::Payoff;

fn reason(missing: Missing) -> &'static str {
    match missing {
        Missing::Fixed => t!("trial.fixed"),
        Missing::Cached => t!("trial.cached"),
        Missing::Price => t!("trial.unpriced"),
        Missing::Rate => t!("trial.noRate"),
        Missing::Terms => t!("trial.unsupported"),
        Missing::Boundary => t!("trial.boundary"),
    }
}

fn size(row: &Leg) -> String {
    let suffix = match row.unit {
        Unit::Lots(unit) => widgets::quantity_unit(unit),
        Unit::Contract => row
            .contract
            .as_ref()
            .and_then(|p| p.size_unit.as_deref())
            .unwrap_or_else(|| t!("holdings.contracts")),
        Unit::Asset => row.label.as_str(),
    };
    format!("{} {suffix}", format::number(row.amount))
}

fn value(r: &Leg, change: f64, currency: Currency) -> String {
    let Some(delta) = r.effect(change) else { return "—".into() };
    format::measured_delta(delta, currency.decimals())
}

fn formula(row: &Leg, r: f64, unit: Currency) -> String {
    if let Err(missing) = row.law {
        return reason(missing).to_owned();
    }
    if row.blocked(r) {
        return t!("trial.beyond").to_owned();
    }
    let (Some(price), Some(k)) = (row.price, row.conversion) else { return "—".into() };
    let to = price * (1. + r);
    let (n, a, b, denom) = if let Some(p) = &row.contract {
        let Some(size) = p.payoff.amount(p.size, p.long) else {
            return t!("trial.unsupported").to_owned();
        };
        let (a, b) = if matches!(p.payoff, Payoff::Inverse { .. }) {
            (format!("1 / {}", format::number(price)), format!("1 / {}", format::number(to)))
        } else {
            (format::number(to), format::number(price))
        };
        (size, a, b, p.pnl_asset.as_str())
    } else {
        (row.amount, format::number(to), format::number(price), row.quote.as_str())
    };
    let native = row.law.map_or(0., |law| law.at(r)) / k;
    let math =
        format!("{} × ({a} − {b}) ≈ {} {denom}", format::number(n), format::signed_number(native));
    if k == 1. && denom == unit.code() {
        return math;
    }
    format!(
        "{math}   ×   {} ≈ {} {}",
        format::number(k),
        format::signed_number(native * k),
        unit.code()
    )
}

fn measure(width: f32) -> [f32; 3] {
    let v = (width * 0.142).clamp(92., 232.);
    [v, v, (width * 0.159).clamp(103., 262.)]
}

impl Session {
    fn row(
        &self,
        i: usize,
        width: f32,
        height: Pixels,
        p: Palette,
        weak: gpui_kit::WeakEntity<HoldingsView>,
    ) -> AnyElement {
        let row = &self.reading.rows[i];
        let r = self.change();
        let unit = self.reading.valuation.currency;
        let tracked = self.focus == Some(i);
        let [one, two, money] = measure(width);
        let enabled = row.law.is_ok();
        let selected = row.selected;
        let blocked = row.blocked(r);
        let effect = row.effect(r);
        let paint = if enabled { if selected { p.foreground } else { p.muted } } else { p.faint };
        let ink = if blocked && selected {
            p.amber
        } else if effect.is_some() {
            p.amount(effect)
        } else {
            p.muted
        };
        let source = row.provider.name();
        let mut location = row
            .platform
            .as_ref()
            .map_or_else(|| source.to_owned(), |platform| format!("{platform} · {source}"));
        if let Some(pos) = &row.contract {
            let side =
                if pos.long { t!("common.holdings.long") } else { t!("common.holdings.short") };
            let law = match pos.payoff {
                Payoff::Inverse { .. } => t!("accounts.inverse"),
                Payoff::Linear { .. } => t!("trial.linear"),
                _ => sources::kind_name(pos.kind),
            };
            location = format!("{side} · {law} · {location}");
        }
        let price = row.price.map_or_else(
            || "—".into(),
            |n| format::measured_value(n, format::decimals(n, row.decimals)),
        );
        let quote = if row.contract.is_some() {
            format!("{} · {}", t!("holdings.mark"), row.quote)
        } else {
            row.quote.clone()
        };
        let moved = if selected && !blocked {
            // A scenario price is a calculation, not a rounded trading
            // tick. Use the same significant digits as the equation below.
            row.price.map_or_else(|| "—".into(), |n| format::number(n * (1. + r)))
        } else {
            "—".into()
        };
        let status = if let Err(e) = row.law {
            reason(e).to_owned()
        } else if !selected {
            t!("trial.excluded").to_owned()
        } else if blocked {
            t!("trial.stopped").to_owned()
        } else {
            value(row, r, unit)
        };
        let opposite = (selected && r != 0.).then(|| {
            let result = value(row, -r, unit);
            let input = format::change_signed(-r * 100.);
            optics::plate(move |g, cx| {
                let y = g.h * 0.5;
                let pad =
                    g.fit((0., y), input, (10.5, g.w * 0.425), p.muted, optics::Align::Start, cx);
                g.numeral(
                    (g.w, y),
                    result,
                    (10.5, g.w - pad - 3.),
                    p.muted,
                    optics::Align::End,
                    cx,
                );
            })
            .w_full()
            .h(px(16.))
        });
        let quantity = size(row);
        let mut hint =
            format!("{}   ·   {location}\n{quantity}    ·    {price} {quote}", row.label);
        if let Some(when) = row.received {
            hint.push_str(&format!(
                "\n{}",
                t!("common.holdings.updated", time = detail::stamp(when as f64))
            ));
        }
        if let Some(pos) = &row.contract {
            hint.push_str(&format!(
                "\n{}  {} {}   ·   {}  {}",
                t!("holdings.unrealized"),
                format::signed_number(pos.pnl),
                pos.pnl_asset,
                t!("holdings.entry"),
                format::number(pos.entry)
            ));
            if let Some(limit) = pos.liquidation {
                hint.push_str(&format!(
                    "\n{}",
                    t!("holdings.liquidation", price = format::number(limit))
                ));
            } else {
                hint.push_str(&format!("\n{}", t!("trial.noLimit")));
            }
        }
        hint.push_str(&format!("\n{}", formula(row, r, unit)));
        if enabled {
            hint.push_str(&format!("\n{}", t!("trial.solo")));
        }
        let label = |text: String, w: f32, c: Hsla| {
            div().flex_shrink_0().w(px(w)).min_w_0().flex().flex_col().child(optics::numeric_line(
                text,
                c,
                12.,
                optics::Align::End,
            ))
        };
        let check = div()
            .size(px(15.))
            .flex_shrink_0()
            .rounded(px(4.))
            .border_1()
            .border_color(if selected {
                p.glow
            } else if enabled {
                p.input
            } else {
                p.border
            })
            .flex()
            .justify_center()
            .items_center()
            .when(selected, |s| {
                s.bg(p.glow.alpha(0.22))
                    .child(Icon::new(IconName::Check).size(px(11.)).text_color(p.glow))
            })
            .when(!enabled, |s| {
                s.child(Icon::new(IconName::Minus).size(px(9.)).text_color(p.faint))
            });
        ui::tabular(
            div()
                .id(("trial-row", i))
                .role(Role::CheckBox)
                .aria_label(row.label.clone())
                .aria_description(hint.clone())
                .aria_toggled(selected.into())
                .aria_disabled(!enabled)
                .test_support()
                .w_full()
                .h(height)
                .flex()
                .items_center()
                .pl(px(8.))
                .pr(px(14.))
                .gap(px(12.))
                .border_b_1()
                .border_color(p.border.opacity(0.65))
                .when(enabled, |s| {
                    s.cursor_pointer().hover(move |s| s.bg(p.fill_strong)).on_click(
                        move |ev: &ClickEvent, w, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.with_trial(w, cx, |s, cx| {
                                    s.toggle(i, ev.modifiers().shift, cx)
                                })
                            });
                        },
                    )
                })
                .when(selected, |s| s.bg(p.glow.alpha(0.04)))
                .when(tracked, |s| s.bg(p.glow.alpha(0.105)))
                .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                .child(check)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_color(paint)
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(row.label.clone()),
                        )
                        .child(
                            div().text_size(px(11.)).text_color(p.muted).truncate().child(location),
                        ),
                )
                .when(width > 762., |s| s.child(label(quantity, one, paint)))
                .child(
                    label(price, one, paint).child(
                        div()
                            .text_right()
                            .text_size(px(10.5))
                            .text_color(p.muted)
                            .truncate()
                            .child(quote),
                    ),
                )
                .child(label(moved, two, paint))
                .child(
                    if !enabled || !selected || blocked {
                        div().flex_shrink_0().w(px(money)).flex().flex_col().child(
                            div()
                                .text_right()
                                .text_size(px(12.))
                                .text_color(ink)
                                .truncate()
                                .child(status),
                        )
                    } else {
                        label(status, money, ink)
                    }
                    .children(opposite),
                ),
        )
        .into_any_element()
    }

    pub(super) fn table(&self, width: f32, p: Palette, cx: &mut Context<HoldingsView>) -> Div {
        let view = cx.entity();
        let list = Ledger::new("trial-rows", 42., 48.).list(
            self.reading.rows.len(),
            &self.scroll,
            move |range, height, _, cx| {
                let Some(session) = &view.read(cx).trial else { return Vec::new() };
                range
                    .filter(|&i| i < session.reading.rows.len())
                    .map(|i| session.row(i, width, height, p, view.downgrade()))
                    .collect()
            },
        );
        let [a, b, money] = measure(width);
        let head = |title: &'static str, w: f32| {
            div().w(px(w)).flex_shrink_0().truncate().text_right().child(title)
        };
        let header = div()
            .w_full()
            .h(px(24.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(12.))
            .pl(px(8.))
            .pr(px(14.))
            .text_size(px(11.))
            .text_color(p.muted)
            .border_b_1()
            .border_color(p.border)
            .child(div().min_w_0().flex_1().truncate().child(t!("trial.items")))
            .when(width > 762., |s| s.child(head(t!("holdings.size"), a)))
            .child(head(t!("trial.reference"), a))
            .child(head(t!("trial.price"), b))
            .child(head(t!("trial.impact"), money));
        let table =
            div().relative().min_h_0().flex_1().child(list).vertical_scrollbar(&self.scroll);
        let mut panel =
            div().min_h_0().flex_1().flex().flex_col().mx(px(18.)).child(header).child(table);
        if let Some(row) = self.focus.and_then(|i| self.reading.rows.get(i)) {
            let math = formula(row, self.change(), self.reading.valuation.currency);
            let full = format!("{}     {}", row.label, math);
            let note =
                if row.selected || row.law.is_err() { math } else { t!("trial.solo").to_owned() };
            panel = panel.child(ui::tabular(
                div()
                    .id("trial-math")
                    .test_support()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .flex_shrink_0()
                    .h(px(27.))
                    .border_t_1()
                    .border_color(p.border)
                    .tooltip(move |w, cx| Tooltip::new(full.clone()).build(w, cx))
                    .child(
                        div()
                            .text_color(p.glow)
                            .text_size(px(11.))
                            .max_w(px(135.))
                            .truncate()
                            .child(row.label.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .truncate()
                            .child(note),
                    ),
            ));
        }
        panel
    }
}
