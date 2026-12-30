use super::*;
use gpui_kit::component::{Disableable as _, tooltip::Tooltip};

const PRICE: f32 = 49.;
const OPTIONS: f32 = 32.;
const CAPTION: f32 = 21.;
const PAIR: f32 = 66.;
const EARLIER: f32 = 58.;
const NOTES: f32 = 34.;

impl Viewer {
    pub(in crate::ui::glance) fn coating(&self, space: layout::Space) -> candlewick_prism::Coating {
        let top = layout::HEADER + PRICE + OPTIONS + CAPTION;
        let bottom = space.height - PAIR - EARLIER - NOTES;
        candlewick_prism::Coating::Plot { top, bottom }
    }
}

fn clock(row: &Row, span: Span) -> &'static str {
    if row.class == AssetClass::Fund {
        return t!("rewind.nav");
    }
    match span {
        Span::Day => t!("rewind.quarter"),
        Span::Week => t!("rewind.hour"),
        Span::Month | Span::Quarter => t!("rewind.daily"),
        Span::Observations(_) if row.instrument.provider == ProviderId::Longbridge => {
            t!("rewind.regular")
        }
        Span::Observations(_)
            if row.instrument.provider == ProviderId::Ths && row.class == AssetClass::Stock =>
        {
            t!("rewind.adjusted")
        }
        Span::Observations(_) => t!("rewind.dates"),
    }
}

fn heading(row: &Row) -> String {
    if matches!(row.class, AssetClass::Fund | AssetClass::Gold) {
        row.name.clone()
    } else {
        row.instrument.pair_label()
    }
}

impl Glance {
    fn history_title(
        &self,
        row: &Row,
        print: ticker::Print,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let i = self.active();
        let title = heading(row);
        let old = row.stale;
        let status = if row.quote.is_none() {
            t!("watch.waiting").to_owned()
        } else if old {
            format!("{}  ·  {}", t!("watch.old"), row.stamp())
        } else {
            row.stamp()
        };
        let source = if let Some(session) = row.session {
            format!("{} · {session}", row.instrument.provider.name())
        } else {
            row.instrument.provider.name().to_owned()
        };
        let price_size = (239. / row.price.len().max(1) as f32).clamp(13., 26.);
        let enter = |this: &mut Self, e: &ClickEvent, w: &mut Window, cx: &mut Context<Self>| {
            if let Some(row) = this.watch.rows.get(this.active()) {
                this.open(this.chart_route(row), e.modifiers().secondary(cx), w);
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(11.))
                    .h(px(layout::HEADER))
                    .gap_1()
                    .child(
                        Button::new("rewind-back")
                            .ghost()
                            .small()
                            .icon(IconName::ArrowLeft)
                            .tooltip(t!("watch.panel"))
                            .accessibility_label(t!("watch.panel"))
                            .on_click(cx.listener(|this, _, w, cx| this.return_to_quotes(w, cx))),
                    )
                    .child(
                        div()
                            .id("rewind-name")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title)
                            .cursor_pointer()
                            .tooltip(|w, cx| Tooltip::new(t!("rewind.full")).build(w, cx))
                            .on_click(cx.listener(enter)),
                    )
                    .child(
                        Button::new("rewind-prev")
                            .ghost()
                            .small()
                            .icon(IconName::ChevronLeft)
                            .tooltip(t!("rewind.prior"))
                            .accessibility_label(t!("rewind.prior"))
                            .disabled(i == 0)
                            .on_click(cx.listener(|this, _, _, cx| this.adjacent(false, cx))),
                    )
                    .child(
                        Button::new("rewind-next")
                            .ghost()
                            .small()
                            .icon(IconName::ChevronRight)
                            .tooltip(t!("rewind.next"))
                            .accessibility_label(t!("rewind.next"))
                            .disabled(i + 1 >= self.watch.rows.len())
                            .on_click(cx.listener(|this, _, _, cx| this.adjacent(true, cx))),
                    )
                    .child(div().mx_1().h(px(13.)).w(px(1.)).bg(p.border))
                    .child(
                        Button::new("rewind-full")
                            .ghost()
                            .small()
                            .icon(IconName::ArrowUpRight)
                            .tooltip(t!("rewind.full"))
                            .accessibility_label(t!("rewind.full"))
                            .on_click(cx.listener(enter)),
                    ),
            )
            .child(
                div()
                    .h(px(PRICE))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(INSET))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(price_size))
                                    .text_color(if old { p.muted } else { p.foreground })
                                    .truncate()
                                    .child(print.text),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(row.instrument.quote.clone()),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .min_w_0()
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .child(div().truncate().child(source))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(if old { p.amber } else { p.muted })
                                    .child(status),
                            ),
                    ),
            )
    }

    fn history_options(&self, view: &Viewer, row: &Row, p: Palette, cx: &mut Context<Self>) -> Div {
        let active = view.span;
        let back = view.back();
        let flip = if back { t!("rewind.front") } else { t!("rewind.flip") };
        let ready = matches!(view.state, State::Ready(_));
        let mut panel =
            div().h(px(OPTIONS)).flex_shrink_0().px(px(12.)).flex().items_center().gap(px(1.));
        for (i, &span) in Span::options(row.class).iter().enumerate() {
            let text = span.title();
            panel = panel.child(
                Button::new(("rewind-span", i))
                    .ghost()
                    .small()
                    .label(text.clone())
                    .accessibility_label(text)
                    .when(active == span, |s| s.text_color(p.glow).bg(p.glow.opacity(0.12)))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        if active != span {
                            this.load_record(span, false, cx);
                        }
                    })),
            );
        }
        panel
            .child(div().flex_1())
            .child(
                Button::new("rewind-refresh")
                    .ghost()
                    .small()
                    .icon(IconName::RefreshCw)
                    .tooltip(t!("rewind.refresh"))
                    .accessibility_label(t!("rewind.refresh"))
                    .disabled(matches!(view.state, State::Waiting | State::Disconnected))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.load_record(active, true, cx);
                    })),
            )
            .child(
                Button::new("rewind-flip")
                    .ghost()
                    .small()
                    .icon(IconName::Layers)
                    .label(flip)
                    .tooltip(t!("rewind.method"))
                    .accessibility_label(flip)
                    .disabled(!ready)
                    .when(back, |s| s.text_color(p.brass).bg(p.brass.opacity(0.13)))
                    .on_click(cx.listener(|this, _, w, cx| {
                        if let Some(v) = &mut this.rewind {
                            w.focus(&this.focus, cx);
                            v.flipped = !v.flipped;
                            v.flip(cx);
                        }
                    })),
            )
    }

    fn pair(
        &self,
        view: &Viewer,
        r: &Record,
        row: &Row,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        if view.hole && view.pinned.is_none() {
            return div().h(px(PAIR)).flex_shrink_0().flex().items_center().justify_center().child(
                div()
                    .id("rewind-hole")
                    .test_support()
                    .text_size(px(12.))
                    .text_color(p.brass)
                    .child(t!("rewind.hole")),
            );
        }
        let to = r.page.end;
        let from = view.start().min(to);
        let quote = |i: usize| {
            let price = r.points[i].price;
            format::quote(price, row.instrument.decimals)
        };
        let movement = r.change(from);
        let ink = p.measured(movement);
        let column = |i: usize, right: bool| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .when(right, |s| s.items_end())
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .truncate()
                        .child(r.span.stamp(r.points[i].time)),
                )
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(15.))
                        .truncate()
                        .child(quote(i)),
                )
        };
        let pinned = view.pinned.is_some();
        div()
            .h(px(PAIR))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(INSET))
            .gap_2()
            .child(column(from, false))
            .child(
                div()
                    .id("rewind-range")
                    .test_support()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .when(pinned, |el| {
                        el.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                            if let Some(view) = &mut this.rewind {
                                view.reset();
                                cx.notify();
                            }
                        }))
                    })
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(if pinned { p.brass } else { p.muted })
                            .child(if pinned { t!("rewind.restore") } else { t!("rewind.tag") }),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(15.))
                            .text_color(ink)
                            .child(format::measured_pct(movement)),
                    ),
            )
            .child(column(to, true))
    }

    fn earlier(&self, r: &Record, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut caption = div()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(11.))
            .text_color(p.muted)
            .child(t!("rewind.counts"))
            .child(Icon::new(IconName::Info).size(px(11.)))
            .child(div().flex_1());
        for (value, name, ink) in [
            (r.counts[0], t!("breadth.rising"), p.up),
            (r.counts[1], t!("breadth.falling"), p.down),
            (r.counts[2], t!("breadth.flat"), p.muted),
        ] {
            if value != 0 {
                caption = caption.child(div().text_color(ink).child(format!("{name}  {value}")));
            }
        }
        let tick: Vec<_> = (0..r.page.end).map(|i| r.change(i)).collect();
        let max = tick.iter().fold(0f64, |m, v| m.max(v.abs())).max(f64::MIN_POSITIVE);
        let view = self.rewind.as_ref().unwrap();
        let chosen = if view.hole && view.pinned.is_none() { None } else { Some(view.start()) };
        let page = r.page.clone();
        let strip = optics::plate(move |g, _| {
            let w = g.w - 10.;
            let x = |i: usize| 5. + page.knots[i].time * w;
            let h = g.h;
            let y = h * 0.5;
            let width = (w * 0.69 / (page.knots.len() as f32 - 1.)).clamp(0.8, 6.);
            g.fill(0., y - 0.41, g.w, 0.82, p.border);
            for (i, pct) in tick.iter().enumerate() {
                let rise = y * (*pct / max) as f32;
                let ink = p.measured(*pct);
                let amp = rise.abs().max(1.);
                let yy = if rise < 0. { y } else { y - amp };
                g.fill(x(i) - width * 0.5, yy, width, amp, ink.opacity(0.82));
                if Some(i) == chosen {
                    g.dot((x(i), y - rise), 1.6, p.foreground);
                }
            }
            if let Some(chosen) = chosen {
                g.fill(x(chosen) - 0.46, 0., 0.92, h, p.foreground.opacity(0.88));
            }
            g.fill(x(page.end) - 0.46, 0., 0.92, h, p.brass);
        });
        div()
            .id("rewind-counts")
            .flex_shrink_0()
            .h(px(EARLIER))
            .px(px(INSET))
            .flex()
            .flex_col()
            .gap_1()
            .tooltip(|w, cx| Tooltip::new(t!("rewind.countTip")).build(w, cx))
            .on_mouse_move(cx.listener(Self::probe_move))
            .on_hover(cx.listener(Self::leave_plot))
            .child(caption)
            .child(
                div()
                    .id("rewind-ticks")
                    .test_support()
                    .h(px(28.))
                    .w_full()
                    .flex()
                    .items_center()
                    .child(strip.size_full()),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(v) = &mut this.rewind {
                    v.flipped = !v.flipped;
                    v.flip(cx);
                }
            }))
            .cursor_pointer()
    }

    fn notes(&self, r: &Record, row: &Row, p: Palette) -> impl IntoElement + use<> {
        let class = row.class;
        let n = r.points.len();
        let caption = if r.missing > 0 {
            t!("rewind.gap", n = r.missing)
        } else if class == AssetClass::Fund {
            t!("rewind.navs", n = n)
        } else {
            t!("rewind.complete", n = n)
        };
        let basis = if r.points[0].origin == crate::market::HistorySource::ShanghaiGold {
            t!("chart.sge.published")
        } else {
            clock(row, r.span)
        };
        let hint = if class == AssetClass::Token {
            format!("{}\n{}", t!("rewind.pool"), t!("rewind.method"))
        } else {
            t!("rewind.method").to_owned()
        };
        div()
            .id("rewind-notes")
            .test_support()
            .flex()
            .items_center()
            .justify_between()
            .px(px(INSET))
            .flex_shrink_0()
            .h(px(NOTES))
            .border_t_1()
            .border_color(p.border)
            .text_size(px(10.5))
            .text_color(p.muted)
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .child(div().min_w_0().truncate().child(basis))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_color(if r.missing > 0 { p.amber } else { p.muted })
                    .child(caption)
                    .child(Icon::new(IconName::Info).size(px(11.))),
            )
    }

    pub(in crate::ui::glance) fn view_history(
        &mut self,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let i = self.active();
        let print = self.print(p, w, cx);
        let view = self.rewind.as_mut().unwrap();
        let mut yaw = 0.5;
        if let State::Ready(data) = &view.state
            && let Some(index) = view.pinned.or(view.hover)
        {
            yaw = data.page.knots[index.min(data.page.end)].time;
        }
        // The illuminated section follows the hand. The quote and its
        // pointer are always immediate, including while changing direction.
        view.eye.to(yaw, 142., cx);
        let view = self.rewind.as_ref().unwrap();
        let row = &self.watch.rows[i];
        let body = ui::tabular(
            div()
                .id("rewind")
                .test_support()
                .size_full()
                .min_h_0()
                .flex()
                .flex_col()
                .child(self.history_title(row, print, p, cx))
                .child(self.history_options(view, row, p, cx)),
        );
        let inner = if let State::Ready(r) = &view.state {
            let face = if view.back() {
                t!("rewind.flip")
            } else if row.class == AssetClass::Fund {
                t!("rewind.nav")
            } else {
                t!("rewind.price")
            };
            body.child(
                div()
                    .id(if view.back() { "rewind-returns" } else { "rewind-prices" })
                    .test_support()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(CAPTION))
                            .px(px(INSET))
                            .text_color(if view.back() { p.brass } else { p.muted })
                            .text_size(px(11.))
                            .child(face)
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_color(p.muted)
                                    .text_size(px(10.5))
                                    .child(t!("rewind.drag")),
                            ),
                    )
                    .child(self.history_plot(r, p, w, cx)),
            )
            .child(self.pair(view, r, row, p, cx))
            .child(self.earlier(r, p, cx))
            .child(self.notes(r, row, p))
        } else {
            let loading = matches!(view.state, State::Waiting);
            let label = match view.state {
                State::Waiting => t!("rewind.loading").to_owned(),
                State::Unavailable(reason) => reason.label(),
                State::Disconnected => closes::disconnected(row.instrument.provider),
                _ => t!("rewind.empty").to_owned(),
            };
            let active = view.span;
            let gauge = Gauge::quote(row.cut, None, None, p);
            let phase = view.open.phase(610., w, cx);
            body.child(
                div()
                    .id(if loading { "rewind-loading" } else { "rewind-failed" })
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(view.glass.element(gauge.glass, p, phase, REST).w(px(301.)).h(px(211.)))
                    .child(div().text_color(p.muted).child(label))
                    .when(view.disconnected(), |v| {
                        v.child(
                            div().id("quick-reconnect").test_support().child(
                                Button::new("rewind-source")
                                    .ghost()
                                    .small()
                                    .label(closes::source_action())
                                    .icon(if crate::app::PREVIEW {
                                        IconName::Search
                                    } else {
                                        IconName::Settings
                                    })
                                    .on_click(cx.listener(|this, _, w, _| {
                                        if closes::open_source(&this.app).is_ok() {
                                            w.remove_window();
                                        }
                                    })),
                            ),
                        )
                    })
                    .when(!loading && !view.disconnected(), |v| {
                        v.child(
                            Button::new("rewind-retry")
                                .ghost()
                                .small()
                                .label(t!("rewind.refresh"))
                                .icon(IconName::RefreshCw)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.load_record(active, true, cx)
                                })),
                        )
                    }),
            )
        };
        div().flex_1().min_h_0().child(inner)
    }
}
