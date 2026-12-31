//! One presentation surface per finder. A change of selection transforms
//! the cage while the label and central reading change together.
use candlewick_prism::{
    Cut, Glass,
    capital::{Lens, Sector},
};

use super::*;
use crate::ui::{
    holdings::{series_color, summary},
    prism::{Shutter, rgb},
};

pub(super) struct Preview {
    selected: Option<(String, Cut)>,
    shutter: Option<Shutter>,
    reveal: Reveal,
    surface: Prism,
}

impl Preview {
    pub fn new(cx: &gpui_kit::App) -> Self {
        Self { selected: None, shutter: None, reveal: Reveal::start(cx), surface: Prism::default() }
    }

    pub fn render(
        &mut self,
        app: &App,
        funds: Option<&Portfolio>,
        entry: Option<&Entry>,
        p: Palette,
        w: &mut Window,
        cx: &gpui_kit::App,
    ) -> AnyElement {
        let id = entry.and_then(Entry::instrument).map(|i| {
            let meta = i.metadata();
            (i.id(), Gauge::cut(meta.asset_class, &meta.asset_id))
        });
        if id != self.selected {
            self.shutter = self
                .selected
                .take()
                .zip(id.as_ref())
                .map(|((_, cut), _)| Shutter::select(self.shutter, cut, cx));
            self.selected = id;
            self.reveal = Reveal::start(cx);
        }
        let phase = if self.shutter.is_none() { self.reveal.phase(370., w, cx) } else { 1. };
        let short = w.viewport_size().height < px(452.);
        let docked = compact(w);
        let showing_quote = self.selected.is_some();
        let dock = |image: AnyElement, title: String, value: String, detail: String| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .items_center()
                .pr_1()
                .child(div().w(px(83.)).h_full().flex_shrink_0().child(image))
                .child(ui::tabular(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .text_color(p.muted)
                        .text_size(px(11.))
                        .child(div().truncate().child(title))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.foreground)
                                .child(value),
                        )
                        .child(
                            div()
                                .truncate()
                                .when(showing_quote, |d| d.text_color(p.glow))
                                .child(detail),
                        ),
                ))
        };
        let body = div()
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .py(px(12.))
            .gap(px(4.))
            .text_color(p.muted)
            .text_size(px(11.));
        let line = || div().w_full().px(px(16.)).text_center().truncate().flex_shrink_0();
        let title =
            || line().text_size(px(15.)).text_color(p.foreground).font_weight(FontWeight::SEMIBOLD);
        let art = || div().relative().min_h_0().flex_1().w_full();
        let value = |s: String| {
            let size = match s.chars().count() {
                0..=12 => 23.,
                13..=16 => 19.,
                _ => 15.,
            };
            ui::tabular(
                line()
                    .text_size(px(size))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.foreground)
                    .child(s),
            )
        };
        let mark = || self.surface.element(Glass::Mark, p, phase, (0., 0.)).size_full();
        match entry {
            Some(Entry::Instrument(c)) => {
                let item = &c.instrument;
                let now = crate::portfolio::now_ms() as u64;
                let row = Row::read(&app.shared().model(), item, now);
                let mut gauge = Gauge::quote(
                    row.cut,
                    row.movement(false).filter(|_| !row.stale),
                    row.reported_range(),
                    p,
                );
                let phase = self.shutter.map_or(phase, |mechanism| {
                    let pose = mechanism.frame(row.cut, w, cx);
                    gauge.focus(pose);
                    pose.amount
                });
                if docked {
                    let value = if row.quote.is_some() {
                        format!("{}  {}", row.price, item.quote)
                    } else {
                        item.symbol.clone()
                    };
                    let detail = if row.stale {
                        format!("{} · {}", item.source_label(), t!("watch.old"))
                    } else if row.quote.is_some() {
                        format!("{} · {}", item.source_label(), row.stamp())
                    } else {
                        item.source_label()
                    };
                    let width = f32::from(w.viewport_size().width);
                    let trail = if width >= 530. && row.has_trail() {
                        let ink = if row.stale { p.muted } else { p.glow };
                        Some(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .w(px(width * 0.32))
                                .flex_none()
                                .mr_4()
                                .text_center()
                                .text_color(p.muted)
                                .text_size(px(10.))
                                .child(
                                    watch::trail(&row, now, crate::tape::HOUR, ink, None)
                                        .w_full()
                                        .h(px(36.)),
                                )
                                .child(t!("finder.scope")),
                        )
                    } else {
                        None
                    };
                    return dock(
                        self.surface
                            .element(gauge.glass, p, phase, (-0.55, -0.29))
                            .size_full()
                            .into_any_element(),
                        item.pair_label(),
                        value,
                        detail,
                    )
                    .children(trail)
                    .into_any_element();
                }
                let scale = gauge.extent.map(|n| format!("±{}%", format::amount(n)));
                let mut header = vec![class_name(row.class)];
                header.extend(row.session);
                let name = InstrumentName::of(item);
                let quote = item.quote.clone();
                let mut view = body
                    .child(
                        div()
                            .w_full()
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id("finder-source")
                                    .test_support()
                                    .aria_label(item.provider.name())
                                    .flex_shrink_0()
                                    .text_color(p.glow)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(item.provider.name()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(format!("·  {}", header.join("  ·  "))),
                            ),
                    )
                    .child(title().child(format!("{}{}", name.name, name.detail)))
                    .child(
                        art()
                            .child(
                                self.surface
                                    .element(gauge.glass, p, phase, (-0.55, -0.29))
                                    .absolute()
                                    .inset_0(),
                            )
                            .child(gauge.ruler(p).absolute().inset_0())
                            .children(scale.map(|s| {
                                div()
                                    .absolute()
                                    .top(px(3.))
                                    .right(px(13.))
                                    .text_size(px(10.))
                                    .child(s)
                            })),
                    );
                if row.quote.is_some() {
                    view = view
                        .child(value(row.price.clone()))
                        .child(
                            line().text_size(px(12.)).text_color(row.color(false, p)).child(
                                format!("{}   {}   {}", quote, row.basis(), row.change(false)),
                            ),
                        )
                        .child(line().text_color(if row.stale { p.amber } else { p.muted }).child(
                            if row.stale {
                                format!("{}  ·  {}", t!("watch.old"), row.stamp())
                            } else {
                                row.stamp()
                            },
                        ));
                    if short {
                        return view.into_any_element();
                    }
                    if !row.has_trail()
                        && let Some(scale) = watch::compass(&row, p)
                    {
                        view = view.child(scale.w(px(198.)).h(px(35.)).mt(px(6.)).flex_shrink_0());
                    } else if row.samples.len() > 1 {
                        view = view
                            .child(
                                watch::trail(&row, now, crate::tape::HOUR, p.glow, None)
                                    .w(px(198.))
                                    .h(px(36.))
                                    .flex_shrink_0(),
                            )
                            .child(line().child(t!("finder.scope")));
                    }
                } else {
                    let pair = if quote.is_empty() {
                        item.symbol.clone()
                    } else {
                        format!("{}   ·   {}", item.symbol, quote)
                    };
                    view = view
                        .child(line().text_color(p.foreground).text_size(px(13.)).child(pair))
                        .children(name.venue.map(|venue| line().child(venue)))
                        .children(c.liquidity.map(|v| {
                            line().child(
                                t!("settings.watchlist.liquidity", value = format::compact(v))
                                    .to_owned(),
                            )
                        }))
                        .when(c.manual, |b| {
                            b.child(line().text_color(p.amber).child(t!("finder.manual")))
                        })
                        .child(line().child(t!("finder.noQuote")));
                }
                view.into_any_element()
            }
            Some(Entry::Holdings) => {
                let Some(funds) = funds else {
                    if docked {
                        return dock(
                            mark().into_any_element(),
                            t!("workspace.holdings").into(),
                            t!("watch.shielded").into(),
                            String::new(),
                        )
                        .into_any_element();
                    }
                    return body
                        .py(px(74.))
                        .child(art().child(mark()))
                        .child(line().child(t!("watch.shielded")))
                        .into_any_element();
                };
                let minimum = app.shared().model().settings.hide_below_usd;
                let shares = summary::allocation(funds, minimum, false).shares;
                let mut start = 0.;
                let slices = shares
                    .iter()
                    .map(|s| {
                        let share = (s.pct * 0.01) as f32;
                        let sector =
                            Sector { start, share, rgb: rgb(series_color(s.series, p)), lift: 0. };
                        start += share;
                        sector
                    })
                    .collect();
                let lens = Lens { slices, spread: 0. };
                let surface = self.surface.clone();
                let optic = if shares.is_empty() {
                    mark().into_any_element()
                } else {
                    optics::plate(move |g, _| surface.capital(g, lens, p.dark, 1.85, 0.555, phase))
                        .size_full()
                        .into_any_element()
                };
                let unit = funds.valuation.currency;
                if docked {
                    let value = funds.total.map_or_else(
                        || "—".into(),
                        |v| {
                            format!(
                                "{}  {}",
                                format::measured_value(v, unit.decimals()),
                                unit.code()
                            )
                        },
                    );
                    let label = match (funds.partial, funds.total) {
                        (_, None) => t!("workspace.holdingsEmpty"),
                        (true, Some(_)) => t!("watch.subtotal"),
                        _ => t!("workspace.holdingsCaption"),
                    };
                    return dock(optic, t!("workspace.holdings").into(), value, label.into())
                        .into_any_element();
                }
                let mut view = body
                    .pt(px(31.))
                    .pb(px(28.))
                    .child(title().child(t!("workspace.holdings")))
                    .child(art().child(optic));
                if let Some(total) = funds.total {
                    let label = if funds.partial {
                        t!("watch.subtotal")
                    } else {
                        t!("workspace.holdingsCaption")
                    };
                    view = view
                        .child(line().child(format!("{}   ·   {}", label, unit.code())))
                        .child(value(format::measured_value(total, unit.decimals())));
                } else {
                    view = view.child(line().child(t!("workspace.holdingsEmpty")));
                }
                if !short && !shares.is_empty() {
                    view = view.child(line().pt(px(15.)).child(t!("finder.portfolio")));
                    let count = shares.len();
                    let mut sorted = shares;
                    sorted.sort_by(|a, b| b.pct.total_cmp(&a.pct));
                    for share in sorted.into_iter().filter(summary::Share::callout).take(3) {
                        let name = match share.name {
                            summary::Name::Asset(code) => code,
                            summary::Name::Others => t!("common.holdings.others").into(),
                            summary::Name::Stablecoins => t!("holdings.stablecoins").into(),
                        };
                        view = view.child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .px(px(29.))
                                .text_size(px(12.))
                                .child(
                                    div()
                                        .rounded_full()
                                        .size(px(6.))
                                        .bg(series_color(share.series, p)),
                                )
                                .child(div().flex_1().min_w_0().truncate().child(name))
                                .child(ui::tabular(
                                    div()
                                        .text_color(p.foreground)
                                        .child(summary::weight(share.pct, count, false)),
                                )),
                        );
                    }
                }
                view.into_any_element()
            }
            None if docked => dock(
                mark().into_any_element(),
                String::new(),
                crate::app::NAME.into(),
                String::new(),
            )
            .into_any_element(),
            None => body
                .py(px(75.))
                .child(art().child(mark()))
                .child(line().child(crate::app::NAME))
                .into_any_element(),
        }
    }
}
