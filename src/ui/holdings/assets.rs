//! Virtualized asset ledger. Unknown values and liabilities stay visible.
//! The hairline below each valuation uses the lens's positive denominator.

use super::*;
#[derive(Clone, Copy)]
struct Layout {
    widths: [f32; 6],
    height: Pixels,
}
use optics::Align;

pub(super) struct Row {
    pub key: String,
    pub group: Series,
    name: String,
    location: String,
    old: bool,
    partial: bool,
    units: String,
    price: String,
    value: String,
    ratio: Option<f64>,
    move_ratio: Option<f64>,
    pct: Option<f64>,
    change: Option<f64>,
    cost: Option<f64>,
    pnl: Option<f64>,
}

impl Row {
    pub fn new(
        asset: &Asset,
        group: Series,
        several: bool,
        old: bool,
        gross: f64,
        widest: f64,
        unit: Currency,
    ) -> Self {
        let ratio = asset.value.filter(|v| *v > 0. && gross > 0.).map(|v| v / gross);
        let move_ratio = asset.change.filter(|_| widest > 0.).map(|v| v.abs() / widest);
        let price = asset.price.map_or_else(
            || "—".into(),
            |q| {
                let decimals = if asset.stable && (q * 100.).round() / 100. == q {
                    2
                } else {
                    format::decimals(q, None)
                };
                format::measured_value(q, decimals)
            },
        );
        let value = asset
            .value
            .map(|v| format::measured_value(v, unit.decimals()))
            .unwrap_or_else(|| "—".into());
        Self {
            key: asset.id.clone(),
            group,
            name: asset.asset.clone(),
            location: where_held(asset, several),
            old,
            partial: asset.partial,
            units: format::number(asset.amount),
            price,
            value,
            ratio,
            move_ratio,
            pct: asset.change_pct,
            change: asset.change,
            cost: asset.cost,
            pnl: asset.pnl,
        }
    }
}

/// "Binance Spot 0.5 · OKX Trading 0.26", or just the wallet when there is
/// one of them on one exchange.
pub(super) fn where_held(asset: &Asset, several: bool) -> String {
    let name_of = |held: &crate::portfolio::Holding| {
        let location = match &held.source {
            crate::portfolio::HoldingSource::Exchange { exchange, wallet } => {
                let wallet = super::sources::wallet_name(*wallet);
                if several {
                    format!("{} {wallet}", super::sources::provider_name(*exchange))
                } else {
                    wallet.to_string()
                }
            }
            crate::portfolio::HoldingSource::Manual { platform, .. } => platform.clone(),
        };
        if asset.held.len() == 1 {
            location
        } else {
            format!("{location} {}", format::number(held.amount))
        }
    };
    asset.held.iter().map(name_of).collect::<Vec<_>>().join(" · ")
}

fn measure(width: f32, costed: bool) -> [f32; 6] {
    let span = (width - 58.).max(440.);
    let weights = if costed {
        [0.216, 0.129, 0.157, 0.161, 0.18, 0.157]
    } else {
        [0.27, 0.177, 0.181, 0.165, 0.207, 0.]
    };
    weights.map(|weight| weight * span)
}

impl HoldingsView {
    pub(super) fn toggle_small(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        self.small = !self.small;
        self.emphasis = None;
        self.hover = None;
        self.allocation.deactivate(cx);
        self.rebuild();
        if let Some(first) = self.overview.first_dust {
            self.scroll.scroll_to_item(first, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    pub(super) fn asset_edge(&self, bottom: bool) -> usize {
        let scroll = self.scroll.0.borrow();
        let base = &scroll.base_handle;
        let last = self.overview.rows.len().saturating_sub(1);
        let index = if bottom {
            let (i, over) = base.logical_scroll_bottom();
            i.saturating_sub(usize::from(over > px(0.5)))
        } else {
            let (i, over) = base.logical_scroll_top();
            i + usize::from(over < px(-0.5))
        };
        index.min(last)
    }

    fn asset_row(
        &self,
        index: usize,
        row: &Row,
        layout: Layout,
        focus: Option<Series>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sizes = layout.widths;
        let key = row.key.clone();
        let hover = key.clone();
        let active = focus == Some(row.group) && row.ratio.is_some()
            || self.hover.as_ref() == Some(&key)
            || matches!(self.selected_driver(),Some(summary::Cause::Asset{key:id,..}) if id==&key);
        let ink = if row.ratio.is_none() { p.faint } else { series_color(row.group, p) };
        let tone = |v| if row.old { p.muted } else { p.amount(v) };
        let quantity = |text, ink, size| optics::numeric_line(text, ink, size, Align::End);
        let cell = |i: usize| {
            div().w(px(sizes[i])).flex_shrink_0().min_w_0().flex().flex_col().items_end().pl(px(6.))
        };
        let location = if row.value == "—" {
            format!("{} · {}", t!("capital.unavailable"), row.location)
        } else if row.partial {
            format!("{} · {}", t!("capital.known"), row.location)
        } else if row.old {
            format!("{} · {}", t!("watch.old"), row.location)
        } else {
            row.location.clone()
        };
        let name = div()
            .w(px(sizes[0]))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().size(px(6.)).flex_shrink_0().rounded_full().bg(ink))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(div().font_weight(FontWeight::MEDIUM).truncate().child(row.name.clone()))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .truncate()
                            .text_color(if row.old || row.partial { p.amber } else { p.muted })
                            .child(location.clone()),
                    ),
            );
        let pct = row.pct.map(format::measured_pct).unwrap_or_else(|| "—".into());
        let bar = if self.sort == Sort::Value {
            row.ratio.map(|a| (a, ink))
        } else {
            row.move_ratio.map(|a| (a, tone(row.change)))
        };
        let price_color = if row.old { p.muted } else { p.foreground };
        let amount_change = self.movement(row.change);
        let basis = row
            .cost
            .map(|v| format::measured_value(v, format::decimals(v, None)))
            .unwrap_or_else(|| "—".into());
        let pnl = self.movement(row.pnl);
        let change = cell(3).child(quantity(pct.clone(), tone(row.pct), 12.5)).child(quantity(
            amount_change.clone(),
            tone(row.change),
            11.,
        ));
        let cost = cell(5).child(quantity(basis.clone(), p.muted, 12.5)).child(quantity(
            pnl.clone(),
            tone(row.pnl),
            11.,
        ));
        let value = cell(4)
            .gap(px(4.))
            .font_weight(FontWeight::MEDIUM)
            .child(quantity(row.value.clone(), price_color, 12.5))
            .child(
                optics::plate(move |g, _| {
                    if let Some((t, ink)) = bar {
                        g.fill(0., 1., g.w, 1., p.border);
                        let w = g.w * t.clamp(0., 1.) as f32;
                        g.fill(g.w - w, 0.5, w, 1.7, ink.opacity(0.81));
                    }
                })
                .h(px(3.))
                .w_full(),
            );
        let unit = self.currency().code();
        let mut tip = format!(
            "{location}\n{}   {}   ·   {}   {}\n{}   {}\n{}   {}   ·   {pct}",
            t!("holdings.amount"),
            row.units,
            t!("holdings.price"),
            row.price,
            t!("holdings.value", currency = unit),
            row.value,
            t!("common.holdings.dayPnl"),
            amount_change,
        );
        if row.cost.is_some() || row.pnl.is_some() {
            tip.push_str(&format!(
                "\n{}   {basis}   ·   {}   {pnl}",
                t!("capital.cost"),
                t!("capital.pnl")
            ));
        }
        let heading = format!("{}   ·   {unit}", row.name);
        ui::tabular(
            div()
                .id(("asset", index))
                .role(Role::Button)
                .aria_label(heading.clone())
                .aria_value(tip.clone())
                .aria_selected(active)
                .test_support()
                .cursor_pointer()
                .h(layout.height)
                .w_full()
                .pl(px(7.))
                .border_b_1()
                .border_color(p.border.opacity(0.66))
                .flex()
                .items_center()
                .when(active, |s| s.bg(optics::gradient(90., ink.alpha(0.119), ink.alpha(0.018))))
                .hover(move |s| s.bg(ink.alpha(0.102)))
                .tooltip(move |w, cx| Tooltip::new(format!("{heading}\n{tip}")).build(w, cx))
                .child(name)
                .child(cell(1).child(quantity(row.units.clone(), p.foreground, 12.5)))
                .child(cell(2).child(quantity(row.price.clone(), price_color, 12.5)))
                .child(change)
                .child(value)
                .when(sizes[5] > 0., |s| s.child(cost))
                .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                    if !*inside && this.hover.as_ref() == Some(&hover) {
                        this.hover = None;
                        cx.notify();
                    }
                }))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(row) = this.overview.rows.get(index)
                        && this.hover.as_ref() != Some(&row.key)
                    {
                        this.hover = Some(row.key.clone());
                        cx.notify();
                    }
                }))
                .on_scroll(cx.listener(|this, _, _, cx| {
                    if this.hover.take().is_some() {
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Explore::Asset(key.clone())))),
        )
        .into_any_element()
    }

    pub(super) fn assets(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let overview = &self.overview;
        let widths = measure(self.width, overview.costed);
        let titles = [
            t!("holdings.asset").to_owned(),
            t!("holdings.amount").into(),
            t!("holdings.price").into(),
            t!("common.holdings.dayPnl").into(),
            t!("holdings.value", currency = self.currency().code()),
            t!("holdings.costPnl").into(),
        ];
        let mut head = div()
            .h(px(28.))
            .flex_shrink_0()
            .pl(px(7.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(p.border);
        for (i, text) in titles.into_iter().enumerate() {
            if widths[i] > 0. {
                head = head.child(
                    optics::plate(move |g, cx| {
                        let (x, align) =
                            if i == 0 { (0., Align::Start) } else { (g.w, Align::End) };
                        g.fit((x, g.h * 0.5), text, (11., g.w - 4.), p.muted, align, cx);
                    })
                    .w(px(widths[i]))
                    .h_full()
                    .flex_shrink_0(),
                );
            }
        }
        let rows = overview.rows.clone();
        let view = cx.entity();
        let focused = self.highlighted();
        let list = Ledger::new("assets", 42., 46.).list(
            rows.len(),
            &self.scroll,
            move |range, height, _, cx| {
                let layout = Layout { widths, height };
                view.update(cx, |this, cx| {
                    range
                        .map(|index| this.asset_row(index, &rows[index], layout, focused, p, cx))
                        .collect()
                })
            },
        );
        let mut slate = div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .mx(px(18.))
            .overflow_hidden()
            .child(head)
            .when(!overview.rows.is_empty(), |s| {
                s.child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(list)
                        .vertical_scrollbar(&self.scroll),
                )
            });
        if overview.dust > 0 && !self.pending {
            let label = match (self.small, overview.dust) {
                (false, 1) => t!("holdings.smallMoreOne", count = 1),
                (false, count) => t!("holdings.smallMore", count = count),
                (true, 1) => t!("holdings.smallHideOne", count = 1),
                (true, count) => t!("holdings.smallHide", count = count),
            };
            let value = self.amount(Some(overview.dust_value));
            slate = slate.child(
                div()
                    .id("small-toggle")
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .aria_expanded(self.small)
                    .aria_value(t!("holdings.smallTotal", value = value))
                    .test_support()
                    .cursor_pointer()
                    .h(px(31.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .px_2()
                    .gap_2()
                    .text_color(p.muted)
                    .text_size(px(11.))
                    .hover(move |s| s.text_color(p.foreground).bg(p.fill))
                    .child(
                        Icon::new(if self.small { IconName::Minus } else { IconName::Plus })
                            .size(px(12.)),
                    )
                    .child(div().flex_1().child(label))
                    .child(t!("holdings.smallTotal", value = value))
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_small(w, cx))),
            );
        }
        slate
    }
}
