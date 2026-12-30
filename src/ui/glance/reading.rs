//! The interactive price scale and its printed readings.
use super::*;

impl Glance {
    fn turn(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.button == MouseButton::Right || event.click_count >= 2 {
            self.angles = REST;
            self.dragging = None;
        } else {
            self.dragging =
                Some(Drag { origin: event.position, moved: false, angles: self.angles });
        }
        cx.notify();
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = &mut self.dragging {
            if event.pressed_button != Some(MouseButton::Left) {
                self.dragging = None;
                cx.notify();
                return;
            }
            let d = event.position - drag.origin;
            drag.moved |= f32::from(d.x).hypot(f32::from(d.y)) > 3.5;
            if !drag.moved {
                return;
            }
            self.angles = (
                drag.angles.0 + f32::from(d.x) * 0.018,
                (drag.angles.1 - f32::from(d.y) * 0.009).clamp(-0.76, 0.76),
            );
            cx.notify();
        }
    }

    fn release(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = self.dragging.take() {
            let d = e.position - drag.origin;
            if !drag.moved && f32::from(d.x).hypot(f32::from(d.y)) <= 3.5 {
                self.inspect_history(w, cx);
            }
            cx.notify();
        }
    }

    fn cancel_turn(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.dragging.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn print(&mut self, p: Palette, w: &Window, cx: &gpui_kit::App) -> ticker::Print {
        let i = self.active();
        let row = &self.watch.rows[i];
        let series =
            row.quote.filter(|_| !row.stale && self.at().is_none() && self.dragging.is_none()).map(
                |q| ticker::Series { id: i as u64, session: q.session, intraday: q.time.intraday },
            );
        self.ticker.show(&row.price, series, p, w, cx)
    }

    fn figure(
        &self,
        measurement: focus::Measurement,
        pulse: f32,
        p: Palette,
        phase: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let gauge = measurement.gauge;
        let (yaw, pitch) = self.angles;
        let mut figure = div()
            .id("quick-glass")
            .activate(cx, Self::inspect_history)
            .aria_label(t!("map.past"))
            .aria_description(t!("watch.rotate"))
            .aria_keyshortcuts("D")
            .test_support()
            .absolute()
            .right_0()
            .top_0()
            .h_full()
            .w(px(self.space.object))
            .cursor(if self.dragging.is_some() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::turn))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::turn))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::cancel_turn))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.turning = *over;
                cx.notify();
            }))
            .child({
                let lens = self.lens.clone();
                let gauge_bounds = self.gauge_bounds.clone();
                let angle = if self.changed.is_none() && measurement.sweep.is_none() {
                    yaw + (1. - ui::ease_out(phase)) * 0.73
                } else {
                    yaw
                };
                optics::plate(move |g, _| {
                    gauge_bounds.set(g.bounds);
                    if let Some(sweep) = measurement.sweep {
                        lens.sweep(g, std::sync::Arc::new(sweep), p.dark, phase, (angle, pitch));
                    } else {
                        lens.paint(g, gauge.glass, p, phase, (angle, pitch));
                    }
                })
                .size_full()
            })
            .child(gauge.sight(p, pulse).absolute().inset_0());
        if let Some(limit) = gauge.extent {
            figure = figure.child(self.edge(limit, p, cx));
            for (up, sign) in [(true, "+"), (false, "−")] {
                figure = figure.child(ui::tabular(
                    div()
                        .absolute()
                        .right(px(12.))
                        .text_size(px(10.))
                        .when(up, |s| s.top(px(self.space.scale_top())))
                        .when(!up, |s| s.bottom(px(self.space.scale_top())))
                        .text_color(p.muted)
                        .child(format!("{sign}{}%", format::amount(limit))),
                ));
            }
        }
        figure.child(
            div()
                .absolute()
                .bottom(px(2.))
                .right(px(16.))
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(10.5))
                .text_color(if self.turning { p.glow } else { p.muted })
                .child(Icon::new(IconName::ChartLine).size(px(12.)))
                .child(t!("rewind.enter")),
        )
    }

    pub(super) fn focus_reading(
        &self,
        row: &Row,
        print: ticker::Print,
        p: Palette,
        pose: Pose,
        spread: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let (baseline, label) = self.baseline(row);
        let pct = self.pct(row);
        let color = self.direction(row, pct, p);
        let mut measurement = self.measure(row, pct, p);
        let range = measurement.range;
        let sampled = self.at().is_some() && measurement.sweep.is_some();
        if let Some(sweep) = &mut measurement.sweep {
            sweep.spread = spread;
            sweep.cut = pose.cut;
            sweep.spin = pose.spin;
        } else {
            measurement.gauge.focus(pose);
        }
        let space = self.space;
        let compact = space.compact();
        let ratio = space.leading / 195.;
        let price_size = (315. * ratio / row.price.len().max(1) as f32)
            .clamp(13., if compact { 29. } else { 34. } * ratio);
        let decimals = row.quote.map_or(2, |q| format::decimals(q.last, row.instrument.decimals));
        let value = |amount: f64| format::price(amount, decimals);
        let difference = row
            .quote
            .zip(baseline)
            .filter(|_| pct.is_some())
            .map(|(q, base)| format::measured_delta(q.last - base, decimals));
        let separate = !matches!(row.class, AssetClass::Crypto | AssetClass::Token);
        let provider = row.instrument.provider.name();
        let source =
            if separate && !row.instrument.base.is_empty() && row.name != row.instrument.base {
                format!("{}  ·  {provider}", row.instrument.base)
            } else {
                provider.to_owned()
            };
        let old = row.stale;
        let pending = self.since && self.at().is_none() && row.since.is_some_and(|m| !m.observed);
        let source =
            if space.width < 390. && (pending || row.stale) { provider.to_owned() } else { source };
        let note = if row.stale {
            format!("{source}  ·  {}", t!("watch.old"))
        } else if pending {
            format!(
                "{source}  ·  {}",
                if row.class == AssetClass::Fund {
                    t!("watch.awaitNav")
                } else {
                    t!("watch.awaitNext")
                }
            )
        } else if row.quote.is_none() {
            format!("{source}  ·  {}", t!("watch.waiting"))
        } else if let Some(session) = row.session {
            format!("{source}  ·  {session}")
        } else if row.instrument.quote.is_empty() || row.class == AssetClass::Crypto {
            source
        } else {
            format!("{}  ·  {}", source, row.instrument.quote)
        };
        let route = self.chart_route(row);
        let title = if separate { row.name.clone() } else { row.instrument.pair_label() };
        let data = |label: String, text: String, ink| {
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .text_size(px(11.))
                .child(div().whitespace_nowrap().text_color(p.muted).child(label))
                .child(
                    optics::numeric_line(text, ink, 11., optics::Align::Start).flex_1().min_w_0(),
                )
        };
        let mark = baseline.map(value).unwrap_or_else(|| "—".into());
        let wide = self.watch.rows.len() == 1 && !row.has_trail();
        let compass = if self.at().is_none() && !self.since && !compact && !wide {
            watch::compass(row, p)
        } else {
            None
        };
        let source_range = compass.is_some();
        let info = if let Some((low, high)) = range.filter(|_| self.since || sampled) {
            let lo = if sampled { t!("watch.sampleLow") } else { t!("watch.rangeLow") };
            let hi = if sampled { t!("watch.sampleHigh") } else { t!("watch.rangeHigh") };
            let values = [(lo, low), (hi, high)];
            let label = format!(
                "{lo}  {}, {hi}  {}",
                format::measured_pct(low),
                format::measured_pct(high)
            );
            div()
                .id("quick-range")
                .role(Role::Label)
                .aria_value(label.clone())
                .test_support()
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(w, cx)
                })
                .w_full()
                .child(
                    optics::plate(move |g, cx| {
                        let mid = g.h * 0.5;
                        let width = 0.5 * g.w - 4.;
                        for (i, (caption, n)) in values.into_iter().enumerate() {
                            let x = i as f32 * g.w * 0.5;
                            let text = format::measured_pct(n);
                            let value = optics::text_width(g.window, text.clone(), 11.);
                            let word = optics::text_width(g.window, caption, 11.);
                            let compact = word + value + 5. > width;
                            let name = if !compact {
                                caption
                            } else if i == 0 {
                                "↓"
                            } else {
                                "↑"
                            };
                            let advance = if compact { 12. } else { word + 5. };
                            g.label((x, mid), name, 11., p.muted, optics::Align::Start, cx);
                            g.numeral(
                                (x + advance, mid),
                                text,
                                (11., width - advance),
                                p.measured(n),
                                optics::Align::Start,
                                cx,
                            );
                        }
                    })
                    .w_full()
                    .h(px(16.)),
                )
                .into_any_element()
        } else {
            div()
                .text_size(px(11.))
                .text_color(p.muted)
                .truncate()
                .child(row.stamp())
                .into_any_element()
        };
        div()
            .relative()
            .flex_shrink_0()
            .h(px(space.lens))
            .child(self.figure(measurement, print.phase, p, pose.amount, cx))
            .child(ui::tabular(
                div()
                    .id("quick-focus")
                    .role(Role::Button)
                    .aria_label(format!("{title}, {note}"))
                    .aria_value(format!(
                        "{} {}, {}",
                        row.price,
                        row.instrument.quote,
                        pct.map(|v| self.print_pct(v)).unwrap_or_default()
                    ))
                    .aria_description(format!("{label} {mark}, {}", row.stamp()))
                    .aria_keyshortcuts("Enter")
                    .test_support()
                    .absolute()
                    .top_0()
                    .left(px(INSET))
                    .h_full()
                    .w(px(space.leading))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .cursor_pointer()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(14.))
                                    .child(title),
                            )
                            .child(
                                Icon::new(IconName::ArrowUpRight).size(px(12.)).text_color(p.faint),
                            )
                            .when(row.minute, |s| s.child(self.minute_button(p, cx))),
                    )
                    .child(
                        div().w_full().child(
                            optics::plate(move |g, cx| {
                                g.fit(
                                    (0., g.h * 0.5),
                                    note,
                                    (11., g.w),
                                    if old { p.amber } else { p.muted },
                                    optics::Align::Start,
                                    cx,
                                );
                            })
                            .h(px(16.))
                            .w_full(),
                        ),
                    )
                    .child(
                        div()
                            .id("quick-price")
                            .test_support()
                            .when(row.minute, |s| {
                                s.on_mouse_down(MouseButton::Left, cx.listener(Self::pull_price))
                            })
                            .mt(px(if compact { 2. } else { 8. }))
                            .text_size(px(price_size))
                            .line_height(px(if compact { 33. } else { 42. }))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(if row.stale { p.muted } else { p.foreground })
                            .truncate()
                            .child(print.text),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .mt(px(1.))
                            .text_color(color)
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(16.))
                                    .child(
                                        pct.map(|v| self.print_pct(v))
                                            .unwrap_or_else(|| "—".into()),
                                    ),
                            )
                            .children(difference.map(|d| {
                                optics::numeric_line(d, color, 12., optics::Align::Start)
                                    .flex_1()
                                    .min_w_0()
                            })),
                    )
                    .child(
                        div()
                            .mt(px(if compact {
                                4.
                            } else if source_range {
                                7.
                            } else {
                                18.
                            }))
                            .flex()
                            .flex_col()
                            .gap(px(if compact {
                                0.
                            } else if source_range {
                                2.
                            } else {
                                4.
                            }))
                            .child(data(label, mark, p.foreground))
                            .child(info)
                            .when_some(compass, |s, scale| {
                                s.child(scale.w(px(172. * ratio)).h(px(29.)).mt(px(4.)))
                            }),
                    )
                    .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                        this.open(route.clone(), e.modifiers().secondary(cx), w)
                    })),
            ))
    }
}
