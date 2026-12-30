//! Select a step to compare its inputs at each endpoint; selecting a
//! single position exposes the arithmetic, including its conversion.
use super::*;

fn reason(r: Reason) -> &'static str {
    match r {
        Reason::Measured => t!("changes.matched"),
        Reason::Entered => t!("changes.entered"),
        Reason::Left => t!("changes.left"),
        Reason::PriceArrived => t!("changes.arrived"),
        Reason::PriceLost => t!("changes.lost"),
        Reason::Coverage => t!("changes.coverage"),
        Reason::Unknown => t!("changes.unknown"),
        Reason::Combined => t!("changes.combined"),
        Reason::Cached => t!("changes.cached"),
    }
}
pub(super) fn formula(e: Effect) -> &'static str {
    match e {
        Effect::Price => t!("changes.priceInfo"),
        Effect::Conversion => t!("changes.fxInfo"),
        Effect::Amount => t!("changes.sizeInfo"),
        Effect::Scope => t!("changes.scopeInfo"),
    }
}

use crate::format::number;

fn price(part: &Part) -> String {
    part.price.map_or_else(
        || "—".to_owned(),
        |v| format!("{} {}", format::threshold(v, part.decimals), part.unit),
    )
}

fn value_of(part: Option<&Part>, rate: f64, unit: Currency) -> String {
    part.and_then(|v| v.usd)
        .map_or_else(|| "—".into(), |value| format::price(value * rate, unit.decimals()))
}
fn rule(v: &Comparison, row: &Row, step: Option<Effect>, end: bool) -> (String, String) {
    let part = if end { row.after.as_ref() } else { row.before.as_ref() };
    let Some(part) = part else { return ("—".into(), String::new()) };
    let balance = value_of(Some(part), v.rates[usize::from(end)], v.unit);
    let quantity = number(part.amount);
    match step {
        Some(Effect::Price) => (price(part), part.at.map(stamp).unwrap_or_default()),
        Some(Effect::Conversion) => (
            row.factors.map_or_else(|| "—".into(), |(a, b)| number(if end { b } else { a })),
            format!("{} → {}", part.unit, v.unit.code()),
        ),
        Some(Effect::Amount) => (quantity, price(part)),
        _ if part.price.is_none() => (balance, quantity),
        _ => (balance, format!("{} × {}", quantity, price(part))),
    }
}

fn explanation(row: &Row, step: Option<Effect>) -> String {
    if step == Some(Effect::Scope) && row.reason == Reason::Measured {
        return t!("changes.attributed").to_owned();
    }
    if let (Some(a), Some(b), Some((k0, k1))) = (&row.before, &row.after, row.factors)
        && let (Some(p0), Some(p1)) = (a.price, b.price)
    {
        let n = number;
        match step {
            Some(Effect::Price) => format!("{} × ({} − {}) × {}", n(a.amount), n(p1), n(p0), n(k0)),
            Some(Effect::Conversion) => {
                format!("{} × {} × ({} − {})", n(a.amount), n(p1), n(k1), n(k0))
            }
            Some(Effect::Amount) => {
                format!("({} − {}) × {} × {}", n(b.amount), n(a.amount), n(p1), n(k1))
            }
            _ => format!(
                "({} × {} × {}) − ({} × {} × {})",
                n(b.amount),
                n(p1),
                n(k1),
                n(a.amount),
                n(p0),
                n(k0)
            ),
        }
    } else {
        reason(row.reason).to_owned()
    }
}

impl Changes {
    fn entry(
        &self,
        i: usize,
        height: Pixels,
        p: Palette,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let v = self.view.as_ref().expect("comparison list");
        let row = &v.rows[i];
        let part = row.part();
        let chosen = Some(i) == self.row;
        let effect = row.effect(self.effect);
        let title = part.asset.clone();
        let note = if row.reason == Reason::Measured {
            part.platform.clone()
        } else {
            format!("{}   ·   {}", part.platform, reason(row.reason))
        };
        let reading = effect.map_or_else(|| "—".into(), |x| format::signed(x, v.unit.decimals()));
        let [before, after] = [false, true].map(|b| rule(v, row, self.effect, b));
        let full = format!(
            "{}   {}   {}    {}    →    {}    {}    {}",
            part.platform,
            title,
            part.venue.as_deref().unwrap_or_default(),
            before.0,
            after.0,
            explanation(row, self.effect),
            effect.map_or_else(|| "—".into(), number)
        );
        let number = |(a, b): (String, String), color| {
            let font = if a.len() > 15 { 11. } else { 13. };
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(1.))
                .text_right()
                .child(div().text_size(px(font)).truncate().text_color(color).child(a))
                .when(!compact && !b.is_empty(), |s| {
                    s.child(div().text_size(px(10.5)).truncate().text_color(p.faint).child(b))
                })
        };
        let tone = self.effect.map_or(p.glow, |k| ink(p, k));
        let weight = if effect.is_some() { p.foreground } else { p.faint };
        let measured = row.reason == Reason::Measured;
        let wash = if chosen { tone.opacity(0.12) } else { gpui_kit::transparent_black() };
        let ratio = v
            .rows
            .first()
            .and_then(|first| first.effect(self.effect))
            .zip(effect)
            .filter(|(a, _)| a.abs() > 0.)
            .map_or(0., |(a, b)| (b / a).abs().min(1.) as f32);
        ui::tabular(
            div()
                .id(("changes-entry", i))
                .role(gpui_kit::Role::Button)
                .aria_label(format!("{title}   {note}"))
                .aria_value(format!("{reading} {}", v.unit.code()))
                .aria_description(full.clone())
                .aria_selected(chosen)
                .test_support()
                .w_full()
                .flex()
                .items_center()
                .gap(px(11.))
                .cursor_pointer()
                .h(height)
                .border_b_1()
                .border_color(p.border.opacity(0.56))
                .bg(wash)
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.focus(&this.focus, cx);
                    this.row = (this.row != Some(i)).then_some(i);
                    this.clear = false;
                    cx.notify();
                }))
                .hover(move |s| s.bg(tone.opacity(0.083)))
                .tooltip(move |w, cx| Tooltip::new(full.clone()).build(w, cx))
                .child(div().w(px(3.)).h(px(20.)).bg(if chosen {
                    tone
                } else {
                    gpui_kit::transparent_black()
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .text_color(weight)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(if measured { p.faint } else { p.amber })
                                .truncate()
                                .child(note),
                        ),
                )
                .child(number(before, p.muted))
                .child(number(after, weight))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_right()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(
                            div()
                                .text_color(p.movement(effect))
                                .truncate()
                                .text_size(px(if reading.len() > 14 { 11. } else { 13. }))
                                .child(reading),
                        )
                        .child(
                            optics::plate(move |g, _| {
                                g.fill(
                                    g.w * (1. - ratio),
                                    0.,
                                    g.w * ratio,
                                    1.3,
                                    tone.opacity(0.66),
                                );
                            })
                            .w_full()
                            .h(px(1.5)),
                        ),
                )
                .child(div().w(px(3.))),
        )
    }

    pub(super) fn ledger(
        &self,
        v: &Comparison,
        p: Palette,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let effect = self.effect;
        let unit = v.unit.code();
        let desc = self
            .row
            .and_then(|i| v.rows.get(i))
            .map(|r| {
                let tail = r
                    .effect(effect)
                    .map_or_else(String::new, |value| format!("   ≈   {} {unit}", number(value)));
                format!("{}    ·    {}{tail}", r.part().asset, explanation(r, effect))
            })
            .unwrap_or_else(|| {
                effect.map_or_else(|| t!("changes.order").to_owned(), |k| formula(k).to_owned())
            });
        let help = desc.clone();
        let tone = effect.map_or(p.foreground, |k| ink(p, k));
        let caption = match effect {
            Some(Effect::Price) => name(Effect::Price),
            Some(Effect::Amount) => name(Effect::Amount),
            Some(Effect::Conversion) => t!("changes.rateInput"),
            _ => t!("changes.balance"),
        };
        let heading = |label: String| div().flex_1().min_w_0().truncate().text_right().child(label);
        let count = v.rows.len();
        let view = cx.entity();
        let (min, preferred) = if compact { (36., 38.) } else { (42., 50.) };
        let list = ui::widgets::Ledger::new("changes-ledger", min, preferred).list(
            count,
            &self.scroll,
            move |range, height, _, cx| {
                view.update(cx, |this, cx| {
                    let n = this.view.as_ref().map_or(0, |v| v.rows.len());
                    range
                        .filter(|i| *i < n)
                        .map(|i| this.entry(i, height, p, compact, cx))
                        .collect()
                })
            },
        );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .mx(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .flex_shrink_0()
                    .h(px(if compact { 33. } else { 42. }))
                    .child(
                        Button::new("changes-all")
                            .xsmall()
                            .ghost()
                            .when(effect.is_none(), |b| b.text_color(p.glow).bg(p.glow.alpha(0.09)))
                            .label(t!("changes.overall"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                w.focus(&this.focus, cx);
                                this.select(None, cx);
                            })),
                    )
                    .child(ui::tabular(
                        div()
                            .id("changes-calculation")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.5))
                            .text_color(tone)
                            .tooltip(move |w, cx| Tooltip::new(help.clone()).build(w, cx))
                            .child(desc),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(25.))
                    .items_center()
                    .id("changes-head")
                    .test_support()
                    .gap(px(11.))
                    .text_size(px(11.))
                    .border_b_1()
                    .border_color(p.border)
                    .text_color(p.muted)
                    .child(div().w(px(3.)))
                    .child(div().flex_1().min_w_0().truncate().child(t!("changes.item")))
                    .child(heading(format!("{}  ·  {caption}", t!("changes.before"))))
                    .child(heading(format!("{}  ·  {caption}", t!("changes.after"))))
                    .child(heading(format!(
                        "{}  ·  {unit}",
                        effect.map_or(t!("changes.difference"), name)
                    )))
                    .child(div().w(px(3.))),
            )
            .child(div().relative().flex_1().min_h_0().child(list).vertical_scrollbar(&self.scroll))
    }
}
