//! The comparison ledger is also the accessible text reading of the plot.

use super::*;
use gpui_kit::component::tooltip::Tooltip;

impl MarketView {
    pub(super) fn ledger(&self, p: Palette, compact: bool, cx: &mut Context<Self>) -> Div {
        let span = self.study.clock.interval();
        let start = self.study.anchor();
        let end = self.reading().or_else(|| span.map(|(_, end)| end));
        let range = self.width >= 748.;
        let price_width = if self.width > 940. { 156. } else { 119. };
        let change_width = if self.width > 940. { 118. } else { 88. };
        let sentence = |label: &'static str, when: Option<i64>| {
            when.map_or_else(|| label.to_owned(), |time| self.history.period.stamp(time))
        };
        let heading = div()
            .h(px(28.))
            .flex()
            .items_center()
            .text_size(px(11.))
            .gap_2()
            .text_color(p.muted)
            .border_b_1()
            .border_color(p.border)
            .child(div().min_w_0().flex_1().truncate().child(t!("study.instrument")))
            .child(
                div()
                    .w(px(price_width))
                    .text_right()
                    .truncate()
                    .child(sentence(t!("study.pinned"), start)),
            )
            .child(
                div()
                    .w(px(price_width))
                    .text_right()
                    .truncate()
                    .child(sentence(t!("study.value"), end)),
            )
            .child(div().w(px(change_width)).text_right().child(t!("study.returnPct")))
            .when(range, |s| s.child(div().w(px(175.)).text_center().child(t!("study.range"))))
            .child(div().w(px(27.)));
        let mut table = div().flex().flex_col().mx(px(20.)).child(heading);
        for (i, layer) in self.study.layers.iter().enumerate() {
            let Some(row) = self.watch.rows.iter().find(|row| row.id == layer.id) else { continue };
            let id = row.id.clone();
            let ink = color(i, p);
            let instrument = row.instrument.clone();
            let title = t!("study.view", name = row.instrument.quote_label());
            let price = |time: Option<i64>| time.and_then(|at| layer.series.at(at));
            let number = |v: f64| format::quote(v, row.instrument.decimals);
            let bookmark = start
                .zip(end)
                .and_then(|(a, b)| layer.series.bookmark(self.history.period, &row.samples, a, b));
            let pct = price(end).zip(price(start)).and_then(|(b, a)| format::change_pct(b, a));
            let metric = |amount: Option<f64>| {
                let value = amount.map_or_else(|| "—".into(), number);
                let size = if value.len() > 13 { 11. } else { 13. };
                div()
                    .w(px(price_width))
                    .text_right()
                    .whitespace_nowrap()
                    .truncate()
                    .text_size(px(size))
                    .child(value)
            };
            let label = div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(div().size(px(8.)).rounded_full().bg(ink))
                .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(
                    if compact {
                        row.instrument.quote_label()
                    } else {
                        row.instrument.pair_label()
                    },
                ))
                .child(Icon::new(IconName::ArrowUpRight).size(px(12.)).text_color(p.faint));
            let provider = if layer
                .series
                .0
                .first()
                .is_some_and(|c| c.origin == crate::market::HistorySource::ShanghaiGold)
            {
                t!("chart.sge.published")
            } else {
                row.instrument.provider.name()
            };
            let source = if row.instrument.quote.is_empty() {
                provider.to_owned()
            } else {
                format!("{}  ·  {}", provider, row.instrument.quote)
            };
            let help = layer.status.clone().unwrap_or(title);
            let line = ui::tabular(
                div()
                    .id(("study-line", i))
                    .test_support()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(ink.alpha(0.056)))
                    .tooltip(move |w, cx| Tooltip::new(help.clone()).build(w, cx))
                    .child(div().flex_1().min_w_0().flex().flex_col().child(label).when(
                        !compact,
                        |s| {
                            s.child(
                                div()
                                    .pl(px(15.))
                                    .text_size(px(11.))
                                    .text_color(p.faint)
                                    .truncate()
                                    .child(source),
                            )
                        },
                    ))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        let route = Route::Instrument(instrument.clone(), bookmark);
                        let _ = if event.modifiers().secondary(cx) {
                            window::show_new(&this.app, route)
                        } else {
                            window::show(&this.app, route)
                        };
                    })),
            );
            let line = if let Some(status) = &layer.status {
                line.child(
                    div()
                        .min_w_0()
                        .max_w(px(price_width * 2.))
                        .text_size(px(12.))
                        .truncate()
                        .text_color(p.muted)
                        .child(status.clone()),
                )
            } else {
                line.child(metric(price(start)))
                    .child(metric(price(end)))
                    .child(
                        div()
                            .w(px(change_width))
                            .text_right()
                            .whitespace_nowrap()
                            .text_color(pct.map_or(p.faint, |v| p.measured(v)))
                            .font_weight(FontWeight::MEDIUM)
                            .child(pct.map(format::measured_pct).unwrap_or_else(|| "—".into())),
                    )
                    .when(range, |s| {
                        s.child(div().w(px(175.)).flex().justify_center().children(span.map(
                            |(first, last)| {
                                let values = layer.series.within(first, last);
                                let (lo, hi) = values
                                    .iter()
                                    .filter(|v| {
                                        !self.common_only()
                                            || self.study.clock.0.binary_search(&v.time).is_ok()
                                    })
                                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                                        (lo.min(v.price), hi.max(v.price))
                                    });
                                range_reading(
                                    number(lo),
                                    number(hi),
                                    price(end)
                                        .filter(|_| hi > lo)
                                        .map(|value| ((value - lo) / (hi - lo)) as f32),
                                    ink,
                                    p,
                                )
                            },
                        )))
                    })
            };
            table = table.child(
                div()
                    .h(px(if compact { 36. } else { 50. }))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(p.border.opacity(0.66))
                    .child(line)
                    .child(
                        Button::new(("study-remove", i))
                            .ghost()
                            .small()
                            .icon(IconName::Close)
                            .accessibility_label(t!("study.remove"))
                            .tooltip(t!("study.remove"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selection.update(cx, |chosen, cx| chosen.toggle(&id, cx));
                            })),
                    ),
            );
        }
        table
    }
}

fn range_reading(low: String, high: String, x: Option<f32>, ink: Hsla, p: Palette) -> Div {
    div()
        .w(px(140.))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(1.))
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(px(10.))
                .text_color(p.muted)
                .gap_2()
                .child(div().min_w_0().truncate().child(low))
                .child(div().min_w_0().truncate().child(high)),
        )
        .child(
            optics::plate(move |g, _| {
                g.fill(3., 3., g.w - 6., 1., p.input);
                if let Some(t) = x {
                    let dx = (g.w - 6.) * t.clamp(0., 1.);
                    g.fill(3., 3., dx, 1., ink.opacity(0.7));
                    g.dot((dx + 3., 3.5), 2.5, ink);
                }
            })
            .w_full()
            .h(px(7.)),
        )
}
