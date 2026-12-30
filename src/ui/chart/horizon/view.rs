use super::*;
use gpui_kit::base::Disableable as _;

impl Panel {
    fn notes(&self) -> String {
        [
            t!("chart.horizon.layout"),
            t!("chart.horizon.direction"),
            if self.source.nav() {
                t!("chart.horizon.nav")
            } else if self.source.timed {
                t!("chart.horizon.scope")
            } else {
                t!("chart.horizon.dates")
            },
            t!("chart.horizon.estimate"),
        ]
        .join("\n")
    }
    fn toolbar(&self, narrow: bool, p: Palette, cx: &mut Context<Self>) -> Div {
        let flip =
            if self.planar() { t!("chart.horizon.relief") } else { t!("chart.horizon.flat") };
        let label = t!("chart.horizon.link");
        let notes = self.notes();
        let source = if self.source.sge && self.source.primary {
            t!("chart.sge.mixed")
        } else if self.source.sge {
            t!("chart.sge.published")
        } else {
            self.source.item.provider.name()
        };
        let step = interval_label(self.source.interval);
        let meta = if narrow {
            format!("{step}   ·   {source}")
        } else {
            format!("{}   ·   {step}   ·   {source}", self.source.item.pair_label())
        };
        div()
            .h(px(45.))
            .px(px(12.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("horizon-back")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .accessibility_label(t!("chart.turnover.back"))
                    .tooltip(format!("{}   W", t!("chart.turnover.back")))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(StudyEvent::Back))),
            )
            .child(
                div()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(14.))
                    .child(t!("chart.horizon.title")),
            )
            .child(
                Button::new("horizon-detail")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Info)
                    .accessibility_label(t!("chart.horizon.description"))
                    .tooltip(notes),
            )
            .child(
                div()
                    .ml_2()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(p.muted)
                    .text_size(px(11.5))
                    .child(meta),
            )
            .when(self.selected.is_some(), |s| {
                s.when(self.locked && !narrow, |s| {
                    s.child(
                        Button::new("horizon-unlock")
                            .ghost()
                            .small()
                            .icon(IconName::Pin)
                            .label(t!("chart.horizon.locked"))
                            .text_color(p.brass)
                            .on_click(cx.listener(|this, _, _, cx| this.release(cx))),
                    )
                })
                .child(
                    Button::new("horizon-flat")
                        .ghost()
                        .small()
                        .icon(if self.planar() {
                            IconName::Layers
                        } else {
                            IconName::ChartNoAxesGantt
                        })
                        .label(flip)
                        .tooltip(t!("chart.horizon.direction"))
                        .accessibility_label(flip)
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.flat = !this.flat;
                            this.hold(false, cx);
                        })),
                )
                .child(
                    Button::new("horizon-link")
                        .disabled(self.rejected.is_some())
                        .small()
                        .ghost()
                        .icon(IconName::Crosshair)
                        .label(label)
                        .tooltip(format!("{label}    G"))
                        .accessibility_label(label)
                        .text_color(p.glow)
                        .on_click(cx.listener(|this, _, _, cx| this.link(cx))),
                )
            })
    }

    fn missing(
        &self,
        r: &Record,
        s: Pair,
        compact: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let endpoint = |letter: &'static str, i: usize, ink| {
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(div().text_color(ink).child(letter))
                .child(self.source.stamp(r.bars[i].time))
        };
        div()
            .w(px(if compact { 208. } else { 264. }))
            .min_h_0()
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .px_4()
            .gap_2()
            .text_size(px(12.))
            .border_l_1()
            .border_color(p.border)
            .child(
                div()
                    .id("horizon-missing")
                    .test_support()
                    .text_color(p.brass)
                    .text_size(px(15.))
                    .child(t!("chart.horizon.incomplete")),
            )
            .child(endpoint("A", s.from, p.brass))
            .child(endpoint("B", s.to, p.glow))
            .child(div().my_1().h(px(1.)).w_full().bg(p.border))
            .child(div().text_color(p.muted).child(t!("chart.horizon.break")))
            .child(
                Button::new("horizon-restore")
                    .small()
                    .ghost()
                    .label(format!("{}   Esc", t!("chart.horizon.restore")))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.release(cx);
                    })),
            )
    }

    fn axes(&self, p: Palette, compact: bool, cx: &mut Context<Self>) -> Div {
        let key = |axis: Axis, code: &'static str, id: &'static str| {
            let active = axis == self.axis;
            let tone = match axis {
                Axis::From => p.brass,
                Axis::Span => p.foreground,
                Axis::To => p.glow,
            };
            let ink = if active { tone } else { p.muted };
            div()
                .id(id)
                .test_support()
                .flex_1()
                .h_full()
                .flex()
                .gap(px(6.))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .rounded(px(4.))
                .text_size(px(11.))
                .text_color(ink)
                .when(active, |el| el.bg(tone.alpha(if p.dark { 0.125 } else { 0.093 })))
                .hover(move |s| s.bg(tone.alpha(0.16)))
                .tooltip(move |w, cx| {
                    Tooltip::new(format!("{}   {code}", axis.description())).build(w, cx)
                })
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.focus(&this.focus, cx);
                    this.cut(axis, cx);
                }))
                .child(code)
                .child(
                    optics::plate(move |g, _| {
                        let a = (0.7, 13.);
                        let b = (17.3, 13.);
                        let peak = (9., 1.);
                        g.shape([a, b, peak], ink.opacity(0.1));
                        g.stroke([a, peak, b, a], 0.86, ink.opacity(0.53));
                        let (start, end) = match axis {
                            Axis::Span => ((3.47, 9.), (14.53, 9.)),
                            Axis::From => ((6.23, 13.), (11.77, 5.)),
                            Axis::To => ((11.77, 13.), (6.23, 5.)),
                        };
                        g.stroke([start, end], 1.4, tone);
                        g.dot((9., 9.), 1.75, tone);
                        g.dot((9., 9.), 0.81, p.plot);
                    })
                    .w(px(18.))
                    .h(px(15.)),
                )
        };
        div()
            .h(px(if compact { 22. } else { 26. }))
            .flex_shrink_0()
            .my(px(if compact { 5. } else { 8. }))
            .flex()
            .rounded(px(5.))
            .bg(p.fill)
            .child(key(Axis::From, "A", "horizon-start"))
            .child(key(Axis::Span, "D", "horizon-span"))
            .child(key(Axis::To, "B", "horizon-end"))
    }

    fn value(&self, r: &Record, s: Pair, p: Palette, compact: bool, cx: &mut Context<Self>) -> Div {
        let first = r.bars[s.from];
        let last = r.bars[s.to];
        let delta = r.rate(s);
        let a = self.source.price(first.close);
        let b = self.source.price(last.close);
        let from = self.source.stamp(first.time);
        let to = self.source.stamp(last.time);
        let interval = self.source.length(s.span());
        let signed = format::measured_pct(delta);
        let amount = format!(
            "{} {}",
            format::measured_delta(
                last.close - first.close,
                format::decimals(last.close, self.source.item.decimals)
            ),
            super::super::header::price_unit(&self.source.unit, self.source.kind)
        );
        let locked = self.locked;
        let band = r.section(s, self.axis);
        let count = band.len();
        let mut shade = p.muted;
        if locked {
            shade = p.brass;
        }
        let ink = p.measured(delta);
        let stone = optics::plate(move |g, cx| {
            let (w, h) = (g.w, g.h);
            let size = if compact { 24. } else { 31. };
            g.fit((0., 10.), interval, (12., w - 25.), shade, Align::Start, cx);
            if locked {
                let x = w - 8.;
                g.stroke(
                    [(x - 4., 10.), (x, 6.), (x + 4., 10.), (x, 14.), (x - 4., 10.)],
                    1.3,
                    p.brass,
                );
            }
            let header = if compact { 34. } else { 45. };
            g.fit((0., header), signed, (size, w - 4.), ink, Align::Start, cx);
            g.fit((0., header + size * 0.79 + 2.), amount, (12., w - 2.), ink, Align::Start, cx);
            let padding = 9.;
            let y0 = h - padding - if compact { 19. } else { 24. };
            let low = h - padding;
            g.fill(4., y0 + 7., 0.8, low - y0 - 14., p.border);
            for (y, stamp, price, tone, mark) in
                [(y0, from, a, p.brass, "A"), (low, to, b, p.glow, "B")]
            {
                g.fit((4.5, y), mark, (11., 9.), tone, Align::Center, cx);
                g.fit((13., y), stamp, (11.5, w * 0.54 - 15.), p.muted, Align::Start, cx);
                g.fit((w, y), price, (13., w * 0.46 - 2.), p.foreground, Align::End, cx);
            }
        });
        let histogram = self.histogram(r, s, &band, p, cx);
        let axes = self.axes(p, compact, cx);
        let min_name = t!("chart.horizon.lowest");
        let max_name = t!("chart.horizon.highest");
        let stat = |key: &'static str, label: &'static str, x: Pair| {
            let value = r.rate(x);
            div()
                .id(if key == "H" { "horizon-peak" } else { "horizon-trough" })
                .test_support()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .rounded(px(5.))
                .h(px(if compact { 21. } else { 26. }))
                .hover(move |s| s.bg(p.fill_strong))
                .text_size(px(11.5))
                .child(div().w(px(13.)).text_color(p.faint).text_size(px(10.)).child(key))
                .child(div().flex_1().text_color(p.muted).child(label))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(p.measured(value))
                        .child(format::measured_pct(value)),
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.focus(&this.focus, cx);
                    this.pick(x, true, cx);
                }))
        };
        let label = t!("chart.horizon.sample", name = self.axis.name(), n = count);
        let rank = t!("chart.horizon.rank", n = band.above, k = band.tied);
        let [up, flat, down] = band.counts;
        let desc = if flat > 0 {
            format!("↑ {up}  = {flat}  ↓ {down}")
        } else if compact {
            format!("↑ {up}   ↓ {down}")
        } else {
            format!("↑ {up}   ·   ↓ {down}")
        };
        div()
            .w(px(if compact { 208. } else { 264. }))
            .min_h_0()
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .pl(px(if compact { 12. } else { 17. }))
            .pr(px(if compact { 14. } else { 19. }))
            .border_l_1()
            .border_color(p.border)
            .child(stone.w_full().h(px(if compact { 105. } else { 139. })).flex_shrink_0())
            .child(axes)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(11.5))
                    .child(div().flex_1().truncate().child(label))
                    .child(div().text_color(p.muted).text_size(px(10.5)).child(desc)),
            )
            .child(div().text_size(px(11.)).text_color(p.muted).child(rank))
            .child(histogram)
            .child(stat("H", max_name, band.high))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl(px(21.))
                    .h(px(if compact { 21. } else { 26. }))
                    .text_size(px(11.5))
                    .child(div().flex_1().text_color(p.muted).child(t!("chart.horizon.median")))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(p.measured(band.median))
                            .child(format::measured_pct(band.median)),
                    ),
            )
            .child(stat("L", min_name, band.low))
    }

    fn histogram(
        &self,
        r: &Record,
        s: Pair,
        band: &Section,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let values: Vec<_> = band.ordered.iter().map(|&q| r.rate(q)).collect();
        let i = band.ordered.iter().position(|q| *q == s).unwrap();
        let order = Rc::new(band.ordered.clone());
        let bounds = self.ladder.clone();
        let art = optics::plate(move |g, _| {
            bounds.set(g.bounds);
            let peak = values[0].abs().max(values.last().unwrap().abs()).max(1e-15);
            let n = values.len();
            let step = g.w / n as f32;
            let width = (step * 0.79).clamp(0.5, 10.);
            let mid = g.h * 0.5;
            let level = |v: f64| mid - (mid - 7.).max(0.) * (v / peak) as f32;
            g.fill(0., mid - 0.4, g.w, 0.8, p.faint.opacity(0.74));
            for (k, &v) in values.iter().enumerate() {
                let x = step * (k as f32 + 0.5);
                let y = level(v);
                let color = p.measured(v);
                g.fill(
                    x - width * 0.5,
                    mid.min(y),
                    width,
                    (y - mid).abs().max(0.75),
                    optics::gradient(
                        if v > 0. { 0. } else { 180. },
                        color.alpha(0.21),
                        color.alpha(0.88),
                    ),
                );
                g.fill(x - width * 0.5, y - 0.58, width, 1.16, color);
            }
            let x = step * (i as f32 + 0.5);
            g.fill(x - 0.6, 4., 1.2, g.h - 8., p.brass);
            g.sparkle((x, level(values[i])), 4.8, p.brass);
        });
        let find = move |this: &mut Panel, point: Point<Pixels>, cx: &mut Context<Panel>| {
            let area = this.ladder.get();
            let u = f32::from(point.x - area.left()) / f32::from(area.size.width).max(1.);
            let i = ((order.len() as f32 * u).floor() as usize).min(order.len() - 1);
            this.pick(order[i], true, cx);
        };
        let down = find.clone();
        div()
            .id("horizon-rank")
            .test_support()
            .flex_1()
            .min_h_0()
            .relative()
            .cursor(CursorStyle::ResizeLeftRight)
            .tooltip(|w, cx| Tooltip::new(t!("chart.horizon.rankInfo")).build(w, cx))
            .child(art.absolute().inset_0())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                    w.focus(&this.focus, cx);
                    down(this, e.position, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) && this.drag.is_none() {
                    find(this, e.position, cx);
                }
            }))
    }

    fn legend(&self, r: &Record, compact: bool, p: Palette) -> Div {
        let info = self.notes();
        let label = if self.planar() {
            self.axis.description().to_owned()
        } else if r.scale == 0. {
            t!("chart.horizon.constant").to_owned()
        } else {
            let n = format::measurement_decimals(r.scale).max(3);
            let scale = if n > 7 { format!("{:.2e}", r.scale) } else { format::price(r.scale, n) };
            t!("chart.horizon.scale", n = scale)
        };
        let counts = t!("chart.horizon.windows", n = r.count);
        div()
            .h(px(30.))
            .flex_shrink_0()
            .px(px(18.))
            .text_color(p.muted)
            .text_size(px(11.))
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("horizon-legend")
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_color(p.foreground).child(counts))
                    .when(r.omitted > 0, |s| {
                        s.child(
                            div().text_color(p.brass).child(t!("chart.horizon.gap", n = r.omitted)),
                        )
                    })
                    .child(Icon::new(IconName::Info).size(px(12.)))
                    .tooltip(move |w, cx| Tooltip::new(info.clone()).build(w, cx)),
            )
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(!compact, |s| {
                s.child(div().min_w_0().truncate().child(t!("chart.horizon.guide")))
            })
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let height = f32::from(w.viewport_size().height);
        let compact = f32::from(w.viewport_size().width) < 1060. || height < 620.;
        let mut body = div()
            .id("horizon")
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
            .on_key_up(cx.listener(Self::up))
            .child(optics::ground(p, (0.51, 0.43)).absolute().inset_0())
            .child(self.toolbar(compact, p, cx));
        if let (Some(r), Some(s)) = (&self.source.record, self.rejected.or(self.selected)) {
            let rail = (height * 0.205).clamp(82., 174.);
            body = body
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .pb_2()
                        .child(self.plot(r.clone(), s, p, w, cx))
                        .child(if self.rejected.is_some() {
                            self.missing(r, s, compact, p, cx)
                        } else {
                            self.value(r, s, p, compact, cx)
                        }),
                )
                .child(self.rail(r.clone(), s, p, rail, cx))
                .child(self.legend(r, compact, p));
        } else {
            body = body.child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .flex_col()
                    .child(
                        self.glass
                            .element(candlewick_prism::Glass::Mark, p, 1., (-0.38, 0.2))
                            .w(px(250.))
                            .h(px(192.)),
                    )
                    .child(div().text_color(p.muted).child(t!("chart.horizon.empty"))),
            );
        }
        ui::tabular(body)
    }
}
