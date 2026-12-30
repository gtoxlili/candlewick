use super::*;

impl Panel {
    fn guide(&self) -> String {
        let mut lines = vec![
            t!("chart.turnover.scope"),
            t!("chart.turnover.sizing"),
            t!("chart.turnover.shortest"),
            t!("chart.turnover.keys"),
        ];
        if self.source.instrument.provider.is_exchange() || self.source.exchange {
            lines.push(t!("chart.turnover.spot"));
            if self.source.instrument.provider == ProviderId::Binance {
                lines.push(t!("chart.turnover.split"));
            }
        }
        lines.join("\n")
    }

    fn actions(&self, p: Palette, narrow: bool, cx: &mut Context<Self>) -> Div {
        let disabled = self.record.axis.is_none();
        let flat = self.held || self.equal;
        let label = if flat { t!("chart.turnover.axis") } else { t!("chart.turnover.equal") };
        let help = self.guide();
        let btn = |id: &'static str| Button::new(id).small().ghost();
        div()
            .flex()
            .items_center()
            .gap_1()
            .px(px(11.))
            .h(px(42.))
            .flex_none()
            .child(
                btn("turnover-back")
                    .icon(IconName::ArrowLeft)
                    .accessibility_label(t!("chart.turnover.back"))
                    .tooltip(format!("{}   V", t!("chart.turnover.back")))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(StudyEvent::Back))),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .child(t!("chart.turnover.title")),
            )
            .child(
                btn("turnover-info")
                    .xsmall()
                    .icon(IconName::Info)
                    .tooltip(help)
                    .accessibility_label(t!("chart.turnover.sizing")),
            )
            .child(div().flex_1())
            .child(
                btn("turnover-max")
                    .icon(IconName::Crosshair)
                    .when(!narrow, |b| b.label(t!("chart.turnover.largest")))
                    .accessibility_label(t!("chart.turnover.largest"))
                    .tooltip(format!("{}   M", t!("chart.turnover.largest")))
                    .disabled(self.record.top.is_none())
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.largest(cx);
                    })),
            )
            .child(
                btn("turnover-busy")
                    .label(t!("chart.turnover.half"))
                    .tooltip(format!("{}   H", t!("chart.turnover.shortest")))
                    .when(!disabled, |b| b.text_color(p.brass))
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.busiest(50, cx);
                    })),
            )
            .child(
                btn("turnover-flip")
                    .icon(if flat {
                        IconName::ChartNoAxesGantt
                    } else {
                        IconName::ChartCandlestick
                    })
                    .label(label)
                    .disabled(disabled)
                    .tooltip(t!("chart.turnover.space"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.equal = !this.equal;
                        this.angle(cx);
                    })),
            )
            .when(
                self.source.book.whole.absent > 0
                    && (self.source.exchange || self.source.book.step.is_some()),
                |s| {
                    s.child(
                        btn("turnover-refresh")
                            .icon(IconName::RefreshCw)
                            .accessibility_label(t!("chart.turnover.retry"))
                            .tooltip(t!("chart.turnover.retry"))
                            .disabled(self.request.is_some())
                            .on_click(cx.listener(|this, _, w, cx| {
                                w.focus(&this.focus, cx);
                                this.resolve(cx);
                            })),
                    )
                },
            )
    }
    fn head(&self, p: Palette) -> Div {
        let r = &self.record;
        let caption = if self.request.is_some() {
            t!("chart.turnover.checking").to_owned()
        } else if r.whole.gaps + r.whole.absent > 0 {
            t!("chart.turnover.absent", n = r.whole.absent, gaps = r.whole.gaps).to_string()
        } else if self.source.exchange {
            t!("chart.sge.settled", n = r.rows.len()).to_string()
        } else {
            t!("chart.turnover.finished", n = r.rows.len()).to_string()
        };
        let total = r.whole.amount.map(format::compact).unwrap_or_else(|| "—".into());
        let unit = self.source.unit.clone();
        let note = format!(
            "{}   ·   {}   ·   {}",
            if self.source.exchange {
                t!("chart.sge.name")
            } else {
                self.source.instrument.provider.name()
            },
            super::super::interval_label(self.source.interval),
            caption
        );
        let time = format!(
            "{}   →   {}",
            self.source.clock(&r.rows[0]),
            self.source.clock(r.rows.last().unwrap())
        );
        let info = self.guide();
        let hint = r
            .whole
            .amount
            .map_or_else(|| note.clone(), |v| format!("{}  {unit}\n{info}", format::number(v)));
        let summary = if let Some(i) = r.top {
            let row = &r.rows[i];
            format!(
                "{}    {}    {}",
                t!("chart.turnover.largest"),
                self.source.clock(row),
                format::compact(row.turnover.amount().unwrap())
            )
        } else {
            String::new()
        };
        div()
            .flex_none()
            .h(px(67.))
            .flex()
            .justify_between()
            .px(px(17.))
            .gap_2()
            .child(
                div()
                    .id(if self.request.is_some() {
                        "turnover-checking"
                    } else if self.record.axis.is_some() {
                        "turnover-total"
                    } else {
                        "turnover-incomplete"
                    })
                    .test_support()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(7.))
                            .child(
                                div()
                                    .text_size(px(27.))
                                    .line_height(px(34.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(total),
                            )
                            .child(div().text_color(p.muted).truncate().child(unit)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(if r.whole.amount.is_none() { p.amber } else { p.muted })
                            .child(note),
                    )
                    .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .justify_center()
                    .min_w_0()
                    .gap_1()
                    .child(div().text_size(px(12.)).truncate().child(time))
                    .child(div().text_color(p.muted).text_size(px(11.)).truncate().child(summary)),
            )
    }

    fn footer(&self, p: Palette, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.record;
        let selected = self.current();
        let span = selected.unwrap_or_else(|| r.all());
        let v = r.reading(span);
        let share = v
            .amount
            .zip(r.whole.amount)
            .filter(|&(_, all)| all > 0.)
            .map(|(x, all)| format!("{:.2}%", 100. * (x / all)))
            .unwrap_or_else(|| "—".into());
        let label = if let Some(target) = self.target {
            t!("chart.turnover.tight", part = target, n = span.count()).to_string()
        } else if selected.is_none() {
            t!("chart.turnover.drag").into()
        } else {
            t!("chart.turnover.count", n = span.count()).to_string()
        };
        let a = self.source.clock(&r.rows[span.first]);
        let segment = if selected.is_none() {
            String::new()
        } else if span.first == span.last {
            a
        } else {
            format!("{a}   →   {}", self.source.clock(&r.rows[span.last]))
        };
        let can_zoom = span.count() >= 2 && span.count() < r.rows.len();
        let zoom = if self.nested() && !can_zoom {
            t!("chart.turnover.full")
        } else {
            t!("chart.turnover.zoom")
        };
        let price = |value| self.source.price(value);
        let quote = self.source.unit.clone();
        let quantity = |q: Option<f64>| q.map(format::number).unwrap_or_else(|| "—".into());
        let movement = format::change_pct(v.close, v.open);
        let mut cells = vec![
            (
                format!("{} · {quote}", t!("chart.profile.turnover")),
                quantity(v.amount),
                p.foreground,
                1.31,
                v.amount,
            ),
            (t!("chart.turnover.share").to_owned(), share, p.brass, 0.82, None),
            (
                t!("chart.turnover.move").to_owned(),
                movement.map(format::measured_pct).unwrap_or_else(|| "—".into()),
                movement.map_or(p.faint, |v| p.measured(v)),
                0.86,
                None,
            ),
        ];
        if self.source.instrument.provider.is_exchange() || self.source.exchange {
            let base = if self.source.exchange {
                t!("chart.sge.grams")
            } else {
                &self.source.instrument.base
            };
            cells.push((
                format!("{} · {}", t!("chart.turnover.volume"), base),
                quantity(v.volume),
                p.foreground,
                1.17,
                v.volume,
            ));
            cells.push((
                t!("chart.turnover.mean").to_owned(),
                v.vwap().map(price).unwrap_or_else(|| "—".into()),
                p.violet,
                0.97,
                None,
            ));
            if self.source.instrument.provider == ProviderId::Binance {
                cells.push((
                    t!("chart.turnover.taker").to_owned(),
                    v.buy_share()
                        .map(|v| format!("{:.2}%", 100. * v))
                        .unwrap_or_else(|| "—".into()),
                    p.mint,
                    1.,
                    None,
                ));
            }
        } else {
            cells.push((t!("chart.ohlc.low").to_owned(), price(v.low), p.muted, 1., None));
            cells.push((t!("chart.ohlc.high").to_owned(), price(v.high), p.muted, 1., None));
        }
        let detail = cells
            .iter()
            .map(|(title, number, _, _, _)| format!("{title}   {number}"))
            .collect::<Vec<_>>()
            .join("\n");
        let metrics = optics::plate(move |g, cx| {
            let stride = g.w / cells.iter().map(|t| t.3).sum::<f32>();
            let mut x = 0.;
            for (title, line, ink, width, quantity) in cells {
                let limit = stride * width - 6.;
                let line = if let Some(v) = quantity
                    && (line.len() as f32) * 7.4 > limit
                {
                    let short = format::amount(v);
                    if (short.len() as f32) * 6.8 > limit || (short == "0" && v != 0.) {
                        format::compact(v)
                    } else {
                        short
                    }
                } else {
                    line
                };
                g.fit((x, 12.), title, (11., limit), p.muted, Align::Start, cx);
                g.fit((x, 33.), line, (14., limit), ink, Align::Start, cx);
                x += stride * width;
            }
        });
        let range = format!(
            "O  {}      H  {}      L  {}      C  {}",
            price(v.open),
            price(v.high),
            price(v.low),
            price(v.close)
        );
        let zone = if self.source.interval >= 86400 {
            t!("chart.turnover.dates")
        } else {
            t!("chart.turnover.local")
        };
        let keys = format!("{range}\n{}", self.guide());
        div()
            .flex_none()
            .px(px(17.))
            .pb(px(6.))
            .text_size(px(12.))
            .border_t_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(36.))
                    .child(
                        div()
                            .text_color(if self.target.is_some() { p.brass } else { p.glow })
                            .truncate()
                            .child(label),
                    )
                    .child(div().min_w_0().truncate().text_size(px(11.5)).child(segment))
                    .child(div().flex_1())
                    .when(self.selection().is_some(), |s| {
                        s.child(
                            Button::new("turnover-clear")
                                .xsmall()
                                .ghost()
                                .icon(IconName::Close)
                                .accessibility_label(t!("chart.turnover.clear"))
                                .tooltip(t!("chart.turnover.clear"))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    w.focus(&this.focus, cx);
                                    this.clear(cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("turnover-zoom")
                            .xsmall()
                            .ghost()
                            .icon(IconName::UnfoldHorizontal)
                            .when(!narrow, |b| b.label(zoom))
                            .disabled(!can_zoom && !self.nested())
                            .tooltip(format!("{zoom}   {}", crate::ui::keymap::cap("enter")))
                            .accessibility_label(zoom)
                            .on_click(cx.listener(|this, _, w, cx| {
                                w.focus(&this.focus, cx);
                                this.zoom(cx);
                            })),
                    )
                    .child(
                        Button::new("turnover-locate")
                            .xsmall()
                            .ghost()
                            .icon(IconName::ChartCandlestick)
                            .label(t!("chart.turnover.locate"))
                            .tooltip(format!("{}   G", t!("chart.turnover.locate")))
                            .disabled(selected.is_none() && !self.nested())
                            .on_click(cx.listener(|this, _, _, cx| this.locate(cx))),
                    ),
            )
            .child(
                div()
                    .h(px(47.))
                    .id("turnover-cells")
                    .child(metrics.size_full())
                    .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx)),
            )
            .child(
                div()
                    .id("turnover-help")
                    .h(px(25.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(div().min_w_0().truncate().child(range))
                    .child(div().flex_1())
                    .child(div().whitespace_nowrap().child(zone))
                    .tooltip(move |w, cx| Tooltip::new(keys.clone()).build(w, cx)),
            )
    }
}
impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let narrow = f32::from(w.viewport_size().width) < 1050.;
        let mix = self.fold.frame(w, cx);
        ui::tabular(
            div()
                .id("turnover-panel")
                .test_support()
                .track_focus(&self.focus)
                .size_full()
                .flex()
                .relative()
                .flex_col()
                .overflow_hidden()
                .text_color(p.foreground)
                .text_size(px(13.))
                .on_key_down(cx.listener(Self::key))
                .on_key_up(cx.listener(Self::lift))
                .child(optics::ground(p, (0.54, 0.60)).absolute().inset_0())
                .child(self.actions(p, narrow, cx))
                .child(self.head(p))
                .child(self.plot(p, mix, cx))
                .child(self.footer(p, narrow, cx)),
        )
    }
}
