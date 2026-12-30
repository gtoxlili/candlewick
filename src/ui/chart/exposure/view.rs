use super::*;
use gpui_kit::component::tooltip::Tooltip;

impl Panel {
    fn toolbar(&self, p: Palette, narrow: bool, cx: &mut Context<Self>) -> Div {
        let info = [
            t!("chart.exposure.legend"),
            t!("chart.exposure.volume"),
            t!("chart.exposure.scope"),
            t!("chart.exposure.sources"),
        ]
        .join("\n");
        let tools = self.edition.is_some();
        let zoom = self.edition.as_ref().is_some_and(|e| e.zoom.is_some());
        let full = if zoom { t!("chart.exposure.overview") } else { t!("chart.exposure.isolate") };
        let compact = if self.expanded() {
            t!("chart.exposure.exchange")
        } else {
            t!("chart.exposure.index")
        };
        let item = format!("{}    ·    {}", self.item.pair_label(), self.item.provider.name());
        div()
            .h(px(44.))
            .flex_shrink_0()
            .px_3()
            .flex()
            .gap_1()
            .items_center()
            .child(
                Button::new("exposure-back")
                    .small()
                    .ghost()
                    .icon(IconName::ArrowLeft)
                    .accessibility_label(t!("chart.turnover.back"))
                    .tooltip(format!("{}   Z", t!("chart.turnover.back")))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(StudyEvent::Back))),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .child(t!("chart.exposure.title")),
            )
            .child(
                Button::new("exposure-info")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Info)
                    .accessibility_label(t!("chart.exposure.title"))
                    .tooltip(info),
            )
            .child(
                div()
                    .ml_1()
                    .text_size(px(11.5))
                    .text_color(p.muted)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(item),
            )
            .when(self.locked, |s| {
                s.child(
                    Button::new("exposure-release")
                        .small()
                        .ghost()
                        .icon(IconName::Pin)
                        .text_color(p.brass)
                        .accessibility_label(t!("chart.horizon.locked"))
                        .tooltip(t!("chart.horizon.locked"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.locked = false;
                            cx.notify();
                        })),
                )
            })
            .when(tools, |s| {
                s.child(
                    Button::new("exposure-split")
                        .small()
                        .ghost()
                        .icon(IconName::UnfoldHorizontal)
                        .when(!narrow, |s| s.label(compact))
                        .accessibility_label(compact)
                        .tooltip(format!("{compact}   ·   Space"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.split = !this.split;
                            this.hold(false, cx);
                        })),
                )
                .child(
                    Button::new("exposure-zoom")
                        .small()
                        .ghost()
                        .icon(if zoom { IconName::Layers } else { IconName::Crosshair })
                        .label(full)
                        .accessibility_label(full)
                        .text_color(p.glow)
                        .tooltip(format!("{full}   {}", crate::ui::keymap::cap("enter")))
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.toggle(cx);
                        })),
                )
            })
            .child(
                Button::new("exposure-refresh")
                    .small()
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .accessibility_label(t!("map.refresh"))
                    .tooltip(format!("{}    R", t!("map.refresh")))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.refresh(cx);
                    })),
            )
    }

    fn reading(&self, e: &Edition, p: Palette, narrow: bool) -> impl IntoElement + use<> {
        let r = e.record.clone();
        let i = e.selected;
        let d = self.item.decimals;
        let base = self.item.base.clone();
        let unit = self.item.quote.clone();
        let price = move |v| format::quote(v, d);
        optics::plate(move |g, cx| {
            let row = r.rows[i];
            let previous = r.previous(i).map(|j| r.rows[j]);
            let q = r.quotes.partition_point(|j| *j <= i);
            let next = r.quotes.get(q).map(|&j| r.rows[j]);
            let w = g.w;
            let left = (0.238 * w).clamp(125., 234.);
            let right = w - left;
            let mid = w * 0.5;
            let trade = row.trade();
            let (name, ink) = match trade.map(|t| t.direction) {
                Some(TradeDirection::Buy) => (t!("chart.exposure.takerBuy"), p.up),
                Some(TradeDirection::Sell) => (t!("chart.exposure.takerSell"), p.down),
                Some(_) => (t!("chart.exposure.print"), p.glow),
                None => (t!("chart.exposure.ticker"), p.brass),
            };
            for x in [left, right] {
                g.fill(x, 8., 0.75, g.h - 18., p.border);
            }
            for (a, x, heading, empty) in [
                (previous, left * 0.5, t!("chart.exposure.earlier"), t!("chart.exposure.before")),
                (next, w - left * 0.5, t!("chart.exposure.later"), t!("chart.exposure.after")),
            ] {
                let label = if a.is_some() { heading } else { empty };
                g.fit((x, 13.), label, (11., left - 12.), p.muted, Align::Center, cx);
                if let Some(v) = a {
                    g.fit(
                        (x, 35.),
                        price(v.price),
                        (if narrow { 16. } else { 18. }, left - 10.),
                        p.brass,
                        Align::Center,
                        cx,
                    );
                    g.fit(
                        (x, 59.),
                        format::clock_ms(v.at),
                        (11., left - 10.),
                        p.muted,
                        Align::Center,
                        cx,
                    );
                } else {
                    g.label((x, 35.), "—", 17., p.faint, Align::Center, cx);
                }
            }
            let available = (right - left - 16.).max(1.);
            let head = format!("#{}   ·   {name}   ·   {}", i + 1, format::clock_ms(row.at));
            g.fit((mid, 12.), head, (11.5, available), ink, Align::Center, cx);
            let body = format!("{}  {}", price(row.price), unit);
            g.fit(
                (mid, 36.),
                body,
                (if narrow { 20. } else { 24. }, available),
                p.foreground,
                Align::Center,
                cx,
            );
            let qty = trade.map(|t| format!("{}  {}", format::number(t.qty), base));
            let gap = previous.and_then(|v| {
                let n = format::change_pct(row.price, v.price)?;
                let s = format::measured_delta(row.price - v.price, format::decimals(row.price, d));
                Some(format!(
                    "{}  {s}   {}",
                    t!("chart.exposure.measured"),
                    format::measured_pct(n)
                ))
            });
            let text = [qty, gap].into_iter().flatten().collect::<Vec<_>>().join("   ·   ");
            g.fit((mid, 61.), text, (11.5, available), p.muted, Align::Center, cx);
        })
        .h(px(78.))
        .w_full()
        .flex_shrink_0()
    }

    fn legend(&self, e: &Edition, p: Palette, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &e.record;
        let counts =
            t!("chart.exposure.counts", n = r.rows.len() - r.quotes.len(), m = r.quotes.len());
        let at = t!("chart.exposure.through", clock = format::clock_ms(r.rows.last().unwrap().at));
        let detail =
            if r.limited { t!("chart.exposure.limited", n = pulses::CAPACITY) } else { at };
        let label = format!("{}  ·  {}", t!("chart.exposure.print"), self.item.base);
        let glow = p.glow;
        let brass = p.brass;
        div()
            .flex_shrink_0()
            .h(px(29.))
            .px_4()
            .flex()
            .items_center()
            .text_size(px(11.))
            .gap_2()
            .text_color(p.muted)
            .child(
                div()
                    .whitespace_nowrap()
                    .text_color(if r.limited { p.brass } else { p.muted })
                    .child(detail),
            )
            .child(div().min_w_0().flex_1().truncate().child(counts))
            .when(!narrow, |s| {
                s.child(
                    Button::new("exposure-deviation")
                        .xsmall()
                        .ghost()
                        .label(t!("chart.exposure.difference"))
                        .tooltip(format!("{}    D", t!("chart.exposure.difference")))
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.step("d", cx);
                        })),
                )
            })
            .child(
                div()
                    .id("exposure-legend")
                    .flex()
                    .gap_1()
                    .items_center()
                    .whitespace_nowrap()
                    .tooltip(|w, cx| {
                        Tooltip::new(format!(
                            "{}\n{}",
                            t!("chart.exposure.legend"),
                            t!("chart.exposure.volume")
                        ))
                        .build(w, cx)
                    })
                    .child(
                        optics::plate(move |g, _| {
                            g.shape([(4., 0.), (8., 4.), (4., 8.), (0., 4.)], brass)
                        })
                        .size(px(8.)),
                    )
                    .child(t!("chart.exposure.ticker"))
                    .child(
                        optics::plate(move |g, _| g.dot((5., 4.), 3., glow)).w(px(10.)).h(px(8.)),
                    )
                    .child(label),
            )
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let width = f32::from(w.viewport_size().width);
        let narrow = width < 990.;
        let mut root = div()
            .id("exposure-panel")
            .test_support()
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .text_color(p.foreground)
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::up))
            .child(optics::ground(p, (0.37, 0.15)).absolute().inset_0())
            .child(self.toolbar(p, narrow, cx));
        if let Some(e) = &self.edition {
            let (n, totals) = e.record.totals(e.section());
            let mut summary = t!("chart.exposure.seen", n = n);
            if let Some((qty, avg)) = totals {
                let value = format::quote(avg, self.item.decimals);
                summary.push_str(&format!(
                    "   ·   {} {}   ·   {}  {value} {}",
                    format::number(qty),
                    self.item.base,
                    t!("chart.exposure.mean"),
                    self.item.quote
                ));
            }
            let help = format!(
                "{summary}\n{}\n{}",
                t!("chart.exposure.meanInfo"),
                t!("chart.exposure.tap")
            );
            let hint = if narrow {
                "Space".to_string()
            } else {
                format!("Space  ·  {}", t!("chart.exposure.separate"))
            };
            root = root
                .child(self.reading(e, p, narrow))
                .child(self.legend(e, p, narrow, cx))
                .child(self.field(p, w, cx))
                .child(
                    div()
                        .px_4()
                        .pb_2()
                        .flex()
                        .items_center()
                        .gap_3()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .child(
                            div()
                                .id("section-volume")
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(p.foreground)
                                .tooltip(move |w, cx| Tooltip::new(help.clone()).build(w, cx))
                                .child(summary),
                        )
                        .when(!narrow, |s| {
                            s.child(div().whitespace_nowrap().child(t!("chart.exposure.tap")))
                        })
                        .child(div().whitespace_nowrap().text_color(p.glow).child(hint)),
                );
        } else {
            root = root.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .child(
                        self.lens
                            .element(candlewick_prism::Glass::Mark, p, 1., (-0.28, 0.12))
                            .w(px(240.))
                            .h(px(167.)),
                    )
                    .child(
                        div()
                            .text_color(p.muted)
                            .text_size(px(12.))
                            .child(t!("chart.exposure.empty")),
                    ),
            );
        }
        ui::tabular(root)
    }
}
