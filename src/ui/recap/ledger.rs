use super::*;

impl Recap {
    fn instrument(
        &self,
        line: &Line,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let item = &line.item;
        let route = self.chart_route(line);
        let name = item.pair_label();

        let tooltip = t!("study.view", name = name.clone());
        let mut venue = item.provider.name().to_owned();
        if !item.provider.is_exchange() && !item.quote.is_empty() {
            venue.push_str("  ·  ");
            venue.push_str(&item.quote);
        }
        div()
            .id("recap-instrument")
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .hover(move |s| s.text_color(p.glow))
            .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                let route = route.clone();
                let _ = if e.modifiers().secondary(cx) {
                    window::show_new(&this.app, route)
                } else {
                    window::show(&this.app, route)
                };
            }))
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(15.))
                    .child(name),
            )
            .child(Icon::new(IconName::ArrowUpRight).size(px(12.)).text_color(p.muted))
            .child(div().flex_1())
            .child(div().flex_shrink_0().text_size(px(11.)).text_color(p.muted).child(venue))
    }

    fn detail(&self, line: &Line, p: Palette, compact: bool, cx: &mut Context<Self>) -> Div {
        let cursor = self.cursor.reading();
        let index = cursor.map_or(Some(line.last()), |pt| pt.index);
        let when = if let Some(i) = index { line.trace.points[i].at } else { cursor.unwrap().time };
        let title = match cursor {
            None => t!("recap.last"),
            Some(_) if index.is_none() => t!("watch.noSample"),
            _ => t!("study.reading"),
        };
        let price = index.map_or_else(|| "—".into(), |i| line.price(i));
        let exact = index.map(|i| {
            let sample = line.trace.points[i];
            format!(
                "{}   {}",
                precise(if i == 0 { line.trace.origin } else { sample.at }),
                format::threshold(sample.price, line.item.decimals)
            )
        });
        let size = if compact { 24. } else { 32. };
        let size =
            (size as f32).min((self.column_width() - 35.) / (price.len() as f32 * 0.61)).max(12.);
        let mut block = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(if compact { 3. } else { 6. }))
            .child(self.instrument(line, p, cx))
            .child(
                div()
                    .mt_1()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(11.5))
                    .text_color(p.muted)
                    .when(self.cursor.pinned(), |s| {
                        s.child(Icon::new(IconName::Pin).size(px(11.)).text_color(p.brass))
                    })
                    .child(title)
                    .child(div().flex_1())
                    .child(if compact { format::clock(when as f64) } else { precise(when) }),
            )
            .child(
                div()
                    .id("recap-reading")
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .min_h(px(size + 3.))
                    .when_some(exact, |s, info| {
                        s.tooltip(move |w, cx| Tooltip::new(info.clone()).build(w, cx))
                    })
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(size))
                            .child(price),
                    ),
            );
        let pct_sample = index.map(|i| line.changes[i]);
        block = block.child(
            div().flex().items_center().gap_2().h(px(if compact { 19. } else { 22. })).when_some(
                pct_sample,
                |s, value| {
                    s.child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(if compact { 14. } else { 16. }))
                            .text_color(p.measured(value))
                            .child(pct(value)),
                    )
                    .child(div().text_size(px(11.)).text_color(p.faint).child(t!("recap.since")))
                },
            ),
        );
        let mut statistics = div().mt_1().flex().flex_col();
        for (name, at, caption) in [
            ("recap-base", 0, t!("recap.base")),
            ("recap-high", line.trace.high, t!("recap.high")),
            ("recap-low", line.trace.low, t!("recap.low")),
            ("recap-end", line.last(), t!("recap.last")),
        ] {
            let sample = line.trace.points[at];
            let value = line.changes[at];
            let price = line.price(at);
            let exact = format!(
                "{}   {}   {}",
                precise(if at == 0 { line.trace.origin } else { sample.at }),
                format::threshold(sample.price, line.item.decimals),
                pct(value)
            );
            let pos = line.at(at);
            let tag = if at == 0 { p.muted } else { p.measured(value) };
            let active = cursor.is_some_and(|c| c.index == Some(at));
            let stamp = if compact { format::clock(sample.at as f64) } else { clock(sample.at) };
            statistics = statistics.child(
                div()
                    .id(name)
                    .test_support()
                    .h(px(if compact { 25. } else { 30. }))
                    .flex()
                    .gap_1()
                    .items_center()
                    .text_size(px(12.))
                    .rounded(px(5.))
                    .px_1()
                    .cursor_pointer()
                    .when(active, |s| s.bg(p.brass.alpha(0.1)))
                    .hover(move |s| s.bg(p.fill_strong))
                    .tooltip(move |w, cx| Tooltip::new(exact.clone()).build(w, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.point(Cursor::Pinned(pos), cx);
                    }))
                    .child(
                        div()
                            .w(px(if compact { 36. } else { 44. }))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_size(px(11.5))
                            .text_color(if active { p.brass } else { p.muted })
                            .child(caption),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .child(stamp),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_right()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .font_weight(FontWeight::MEDIUM)
                            .child(price),
                    )
                    .when(!compact && self.column_width() > 289., |s| {
                        s.child(
                            div()
                                .text_right()
                                .w(px(62.))
                                .whitespace_nowrap()
                                .text_size(px(11.))
                                .text_color(tag)
                                .child(pct(value)),
                        )
                    }),
            );
        }
        block.child(statistics)
    }

    fn comparison(
        &self,
        p: Palette,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let limit = self.lines.iter().map(Line::excursion).fold(0., f64::max);
        let extent = if limit > 0. { limit } else { 0.1 };
        let cursor = self.cursor.reading();
        let mut symbols = div()
            .id("recap-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col();
        for (i, line) in self.lines.iter().enumerate() {
            let active = self.active == i;
            let pointer = match cursor {
                Some(p) if !active => line.as_of(p.time),
                Some(p) => p,
                None => line.at(line.last()),
            };
            let stats = pointer.index.map(|j| line.changes[j]);
            let scale = |x: f64| (0.5 + 0.5 * x / extent) as f32;
            let left = scale(line.changes[line.trace.low]);
            let right = scale(line.changes[line.trace.high]);
            let x = stats.map(scale);
            let tone = stats.map_or(p.faint, |n| p.measured(n));
            let color = if active { p.glow } else { p.muted };
            let id = if line.item.provider.is_exchange()
                && !self
                    .lines
                    .iter()
                    .any(|l| l.item.base == line.item.base && l.item.provider != line.item.provider)
            {
                line.item.pair_label()
            } else {
                line.item.compact_label(self.lines.iter().map(|l| &l.item))
            };
            let exact = pointer.index.map_or_else(
                || t!("watch.noSample").to_owned(),
                |j| {
                    format!(
                        "{}   {}   {}",
                        line.item.provider.name(),
                        precise(line.trace.points[j].at),
                        line.price(j)
                    )
                },
            );
            symbols = symbols.child(
                div()
                    .id(("recap-item", i))
                    .test_support()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(px(6.))
                    .px_1()
                    .flex_shrink_0()
                    .h(px(if compact { 31. } else { 36. }))
                    .cursor_pointer()
                    .when(active, |d| d.bg(p.glow.alpha(0.095)))
                    .hover(move |s| s.bg(p.fill_strong))
                    .tooltip(move |w, cx| Tooltip::new(exact.clone()).build(w, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        if this.active != i {
                            this.select(i, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .overflow_hidden()
                            .text_size(px(if compact { 11.5 } else { 12.5 }))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if active { p.glow } else { p.foreground })
                            .child(id),
                    )
                    .child(
                        optics::plate(move |g, _| {
                            let (w, h) = (g.w - 6., g.h);
                            let y = h * 0.5;
                            let center = w * 0.5 + 3.;
                            g.fill(3., y, w, 0.7, p.border);
                            g.fill(center, 2., 0.8, h - 4., p.input);
                            g.fill(
                                3. + left * w,
                                y - 0.65,
                                ((right - left) * w).max(0.8),
                                1.3,
                                color,
                            );
                            for edge in [left, right] {
                                g.fill(3. + edge * w, y - 2.6, 0.8, 5.2, color);
                            }
                            if let Some(pos) = x {
                                g.dot((3. + pos * w, y), 3.7, p.background);
                                g.dot((3. + pos * w, y), 2.5, tone);
                            }
                        })
                        .w(px(if compact { 60. } else { 98. }))
                        .h(px(22.)),
                    )
                    .child(
                        div()
                            .w(px(65.))
                            .text_right()
                            .text_size(px(12.))
                            .text_color(tone)
                            .child(stats.map_or_else(|| "—".to_owned(), pct)),
                    ),
            );
        }
        div()
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .mt_2()
            .border_t_1()
            .border_color(p.border)
            .child(
                div()
                    .flex_shrink_0()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(t!("recap.moves"))
                    .child(div().flex_1())
                    .child(if let Some(x) = cursor {
                        format::clock(x.time as f64)
                    } else {
                        t!("recap.last").into()
                    }),
            )
            .child(symbols)
    }

    fn column_width(&self) -> f32 {
        (self.width * 0.352).clamp(244., 377.)
    }

    pub(super) fn ledger(&self, p: Palette, compact: bool, cx: &mut Context<Self>) -> Div {
        let line = &self.lines[self.active];
        ui::tabular(
            div()
                .w(px(self.column_width()))
                .h_full()
                .px(px(if compact { 12. } else { 19. }))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .border_l_1()
                .border_color(p.border)
                .child(self.detail(line, p, compact, cx))
                .child(self.comparison(p, compact, cx)),
        )
    }

    pub(super) fn footer(&self, p: Palette, compact: bool, _: &mut Context<Self>) -> Div {
        let line = &self.lines[self.active];
        let trace = &line.trace;
        let details = t!(
            "recap.receipts",
            count = trace.receipts,
            width = format::duration(trace.bucket_ms as f64 / 1000.)
        );
        let tip = t!("recap.note", time = precise(trace.origin));
        div()
            .h(px(37.))
            .px(px(if compact { 12. } else { 22. }))
            .flex_shrink_0()
            .flex()
            .gap_2()
            .items_center()
            .border_t_1()
            .border_color(p.border)
            .text_size(px(11.5))
            .text_color(p.muted)
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(details),
            )
            .when(trace.interrupted, |s| {
                s.child(div().flex_shrink_0().text_color(p.brass).child(t!("recap.break")))
            })
            .child(div().flex_1())
            .when(!compact, |s| s.child(t!("recap.keys")))
            .child(
                div()
                    .id("recap-info")
                    .cursor_pointer()
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                    .child(Icon::new(IconName::Info).size(px(13.))),
            )
    }
}

impl Recap {
    /// One candle per visit. Each opening is centred on its own baseline
    /// but all distances use the same percentage scale. An absent interval
    /// is a hollow marker, never a fabricated flat candle.
    pub(super) fn history(
        &self,
        p: Palette,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let line = &self.lines[self.active];
        let id = line.item.id();
        let name = line.item.pair_label();
        let bars: Vec<_> = self
            .visits
            .intervals
            .iter()
            .map(|span| {
                let (_, trace) = span.traces.iter().find(|(key, _)| *key == id)?;
                let prices = &trace.points;
                let start = prices.first()?.price;
                let change = |i: usize| format::change_pct(prices[i].price, start);
                Some((
                    change(trace.low)?,
                    change(trace.high)?,
                    change(prices.len() - 1)?,
                    trace.interrupted,
                ))
            })
            .collect();
        let max = bars.iter().flatten().map(|(lo, hi, _, _)| hi.max(-lo)).fold(0., f64::max);
        let limit = if max > 0. { max } else { 0.1 };
        let mut history = div().h(px(38.)).flex().items_center().flex_shrink_0();
        for (i, bar) in bars.into_iter().enumerate() {
            let here = self.index == i;
            let span = &self.visits.intervals[i];
            let change = bar.map_or_else(
                || t!("watch.noSample").to_owned(),
                |(lo, hi, n, gap)| {
                    format!(
                        "{}   {} {}   {} {}{}",
                        pct(n),
                        t!("recap.low"),
                        pct(lo),
                        t!("recap.high"),
                        pct(hi),
                        if gap { format!("   ·   {}", t!("recap.break")) } else { String::new() }
                    )
                },
            );
            let label =
                format!("{}    {} → {}\n{}", name, clock(span.from), clock(span.to), change);
            history = history.child(
                div()
                    .id(("recap-visit", i))
                    .test_support()
                    .cursor_pointer()
                    .w(px(if compact { 13. } else { 17. }))
                    .h_full()
                    .rounded(px(3.))
                    .when(here, |s| s.bg(p.glow.alpha(0.12)))
                    .hover(move |s| s.bg(p.fill_strong))
                    .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        if i < this.visits.intervals.len() && this.index != i {
                            this.interval(i, cx);
                        }
                    }))
                    .child(
                        optics::plate(move |g, _| {
                            let x = g.w * 0.5;
                            let y = g.h * 0.5;
                            g.fill(0., y, g.w, 0.75, p.input);
                            if let Some((low, high, delta, gap)) = bar {
                                let level = |v: f64| y - (y - 4.) * (v / limit) as f32;
                                let value = level(delta);
                                let color = p.measured(delta);
                                g.fill(x - 0.5, level(high), 1., level(low) - level(high), color);
                                g.fill(
                                    x - 2.7,
                                    y.min(value),
                                    5.4,
                                    (y - value).abs().max(1.),
                                    color,
                                );
                                if gap {
                                    g.dot((x, 2.), 0.94, p.brass);
                                }
                            } else {
                                g.dot((x, y), 2., p.faint);
                                g.dot((x, y), 1.25, p.background);
                            }
                            if here {
                                g.fill(1., g.h - 1.3, g.w - 2., 1.3, p.glow);
                            }
                        })
                        .size_full(),
                    ),
            );
        }
        history
    }
}
