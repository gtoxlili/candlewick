use super::*;
use crate::ui::optics::Align;
use candlewick_prism::{Glass, Reading};
use gpui_kit::Hsla;

fn value(n: Option<f64>, decimals: Option<u8>) -> String {
    n.map_or_else(|| "—".into(), |v| format::measured_value(v, format::decimals(v, decimals)))
}

impl Glance {
    fn aim_instrument(
        &self,
        entry: &Dial,
        markers: &[f64],
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let scale = entry.scale(cx);
        let edit = entry.editor.read(cx);
        let tick = edit.instrument.decimals;
        let size = self.space;
        let row = &self.watch.rows[self.active()];
        let target = edit.target(cx);
        let last = edit.last;
        let live = last.and_then(|v| scale.level(v)).map(|last| {
            let color = p.glow;
            Reading { last, range: None, color: ui::prism::rgb(color) }
        });
        let target_position = target.and_then(|q| scale.level(q));
        let pose = entry.opening.phase(425., w, cx);
        let angles = self.angles;
        let gauge = Gauge { glass: Glass::Quote(row.cut, live), extent: Some(scale.limit) };
        let lens = self.lens.clone();
        let shape = target_position.map_or(gauge.glass, |y| Glass::Level(row.cut, live, y, pose));
        let positions = markers.iter().filter_map(|&v| scale.level(v)).collect::<Vec<_>>();
        let head = scale.at(1.);
        let foot = scale.at(-1.);
        let gauge_bounds = self.gauge_bounds.clone();
        let view = div()
            .absolute()
            .right_0()
            .h_full()
            .w(px(size.object))
            .child(optics::plate(move |g, _| lens.paint(g, shape, p, 1., angles)).size_full())
            .child(gauge.sight(p, 1.).absolute().inset_0())
            .child(
                optics::plate(move |g, cx| {
                    gauge_bounds.set(g.bounds);
                    let axis = Reading::axis(g.w, g.h);
                    let x = g.w - 21.;
                    let mid = g.h * 0.5;
                    for (reading, sign) in [(head, -1.), (foot, 1.)] {
                        g.numeral(
                            (x + 8., mid + sign * (axis + 14.)),
                            value(reading, tick),
                            (10.5, g.w * 0.40),
                            p.muted,
                            Align::End,
                            cx,
                        );
                    }
                    if live.is_none() {
                        g.fill(x, mid - axis, 0.8, axis * 2., p.border);
                    }
                    if foot.is_none() {
                        let zero = mid + axis * (100. / scale.limit) as f32;
                        g.fill(x - 5., zero, 12., 1., p.faint);
                        g.fill(x - 4., zero, 10., mid + axis - zero, p.background.opacity(0.65));
                    }
                    for level in positions {
                        let y = mid - level * axis;
                        g.dot((x + 9., y), 2.8, p.brass);
                        g.dot((x + 9., y), 1.4, p.background);
                    }
                    if let Some(level) = target_position {
                        let y = mid - axis * level;
                        let amber = p.brass;
                        g.fill(g.w * 0.5, y - 0.4, g.w * 0.5 - 20., 0.9, amber.opacity(0.88));
                        g.bloom((x, y), 12., amber.alpha(0.5));
                        g.dot((x, y), 5.7, amber);
                        g.dot((x, y), 4.3, p.background);
                        for n in -1..=1 {
                            g.fill(x - 2.15, y + n as f32 * 1.8 - 0.42, 4.3, 0.85, amber);
                        }
                    }
                })
                .absolute()
                .inset_0(),
            );
        let amount = target.map_or_else(|| "—".into(), |n| format::threshold(n, tick));
        let relation = target.zip(last).and_then(|(a, b)| format::change_pct(a, b));
        let ink = relation.map_or(p.muted, |v| p.measured(v));
        let delta = target.zip(last).map_or_else(
            || "—".into(),
            |(a, b)| {
                // A typed threshold may be finer than the publication's
                // precision. Include those places in the visible distance.
                let places =
                    |v: f64| v.to_string().split_once('.').map_or(0, |(_, digits)| digits.len());
                let precision = format::decimals(b, tick).max(places(a)).max(places(b));
                if precision <= 12 {
                    format::measured_delta(a - b, precision)
                } else {
                    format::signed_number(a - b)
                }
            },
        );
        let short = size.compact();
        let label = |title: &'static str, content: String, color: Hsla| {
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .w_full()
                .child(
                    div().text_color(p.muted).text_size(px(11.)).whitespace_nowrap().child(title),
                )
                .child(optics::numeric_line(content, color, 12., Align::Start).min_w_0().flex_1())
        };
        let left = div()
            .absolute()
            .left(px(INSET))
            .top_0()
            .h_full()
            .w(px(size.leading - 6.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(if short { 2. } else { 5. }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(IconName::Bell).size(px(14.)).text_color(p.brass))
                    .child(
                        div().text_size(px(12.)).text_color(p.brass).child(t!("monitor.threshold")),
                    )
                    .child(
                        div()
                            .text_color(p.muted)
                            .text_size(px(11.))
                            .child(row.instrument.quote.clone()),
                    ),
            )
            .child(optics::numeric_line(
                amount,
                p.foreground,
                if short { 26. } else { 32. },
                Align::Start,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        optics::numeric_line(
                            relation.map_or_else(|| "—".into(), format::measured_pct),
                            ink,
                            14.,
                            Align::Start,
                        )
                        .w(px(77.))
                        .flex_shrink_0(),
                    )
                    .child(optics::numeric_line(delta, ink, 12., Align::Start).min_w_0().flex_1()),
            )
            .child(
                div()
                    .h(px(1.))
                    .my(px(if short { 1. } else { 5. }))
                    .bg(optics::gradient(90., p.input, p.border)),
            )
            .child(label(t!("aim.base"), value(Some(scale.base), tick), p.muted))
            .child(label(t!("monitor.price"), value(last, tick), p.glow));
        div()
            .id("aim-instrument")
            .test_support()
            .w_full()
            .h(px(size.lens))
            .relative()
            .flex_shrink_0()
            .child(view)
            .child(left)
            .child(
                div()
                    .id("aim-face")
                    .test_support()
                    .absolute()
                    .right_0()
                    .h_full()
                    .w(px(size.width - size.leading - INSET))
                    .cursor(CursorStyle::ResizeUpDown)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                            if let Some(aim) = &mut this.aim {
                                w.focus(&this.focus, cx);
                                aim.hand = Some((scale, this.gauge_bounds.get()));
                                aim.drag(e.position, w, cx);
                                cx.notify();
                            }
                        }),
                    ),
            )
    }

    fn aim_toolbar(&self, entry: &Dial, p: Palette, cx: &mut Context<Self>) -> Div {
        let scale = entry.scale(cx);
        let zoom = |id: &'static str, icon: IconName, step: i32, tip: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .tooltip(tip)
                .accessibility_label(tip)
                .on_click(cx.listener(move |this, _, w, cx| this.zoom_aim(step, w, cx)))
        };
        let width = self.space.width;
        let limit = if scale.limit >= 1e5 {
            format!("{:.1e}", scale.limit)
        } else {
            format::amount(scale.limit)
        };
        div()
            .mx(px(INSET - 3.))
            .h(px(36.))
            .flex_shrink_0()
            .border_b_1()
            .border_t_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap(px(4.))
            .text_size(px(11.))
            .text_color(p.muted)
            .child(zoom("aim-less", IconName::Minus, 1, t!("aim.wider")))
            .child(div().text_color(p.foreground).child(format!("±{limit}%")))
            .child(zoom("aim-more", IconName::Plus, -1, t!("aim.narrower")))
            .child(zoom("aim-center", IconName::Crosshair, 0, t!("aim.reset")))
            .child(div().flex_1())
            .when(width > 392., |d| {
                d.child(Icon::new(IconName::ChevronsUpDown).size(px(13.)).text_color(p.brass))
            })
            .child(div().min_w_0().truncate().child(t!("aim.drag")))
    }

    pub(in crate::ui::glance) fn aim_face(
        &self,
        entry: &Dial,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = &self.watch.rows[self.active()];
        let header = div()
            .h(px(layout::HEADER))
            .flex_shrink_0()
            .flex()
            .items_center()
            .mx(px(INSET - 6.))
            .gap(px(7.))
            .child(
                Button::new("aim-back")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .tooltip(t!("map.back"))
                    .accessibility_label(t!("map.back"))
                    .on_click(cx.listener(|this, _, w, cx| this.end_aim(w, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(row.instrument.pair_label()),
            )
            .child(
                Button::new("aim-map")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Keyboard)
                    .tooltip(t!("map.open"))
                    .accessibility_label(t!("map.open"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.keymap.toggle(w, cx)
                    })),
            )
            .child(
                Button::new("aim-list")
                    .ghost()
                    .small()
                    .icon(IconName::BellRing)
                    .label(t!("watch.alarm"))
                    .accessibility_label(t!("watch.alarm"))
                    .on_click(cx.listener(|this, e: &ClickEvent, w, cx| {
                        this.open(Route::Alerts, e.modifiers().secondary(cx), w)
                    })),
            );
        let room = self.space.height - layout::HEADER - self.space.lens - 36.;
        let shown = room > 251.;
        let readings = self.pending(&entry.id);
        let problem = readings.as_ref().err().map(ToString::to_string);
        let mut targets = readings.unwrap_or_default();
        let count = targets.len();
        let editor = entry.editor.read(cx);
        let target = editor.target(cx);
        let now = editor.last;
        let price = now.unwrap_or(entry.reference.base);
        targets.sort_by(|a, b| (a - price).abs().total_cmp(&(b - price).abs()));
        let tick = row.instrument.decimals;
        let thresholds = row.live_range().filter(|_| now.is_some()).map(|r| {
            let slot = |level: f64, id: &'static str, title: &'static str| {
                div()
                    .id(id)
                    .test_support()
                    .cursor_pointer()
                    .flex_1()
                    .min_w_0()
                    .rounded(px(4.))
                    .gap_1()
                    .px_1()
                    .h(px(23.))
                    .flex()
                    .items_center()
                    .hover(move |s| s.bg(p.fill_strong))
                    .child(
                        div()
                            .text_color(p.muted)
                            .text_size(px(11.))
                            .whitespace_nowrap()
                            .child(title),
                    )
                    .child(
                        optics::numeric_line(
                            format::threshold(level, tick),
                            p.foreground,
                            12.,
                            Align::End,
                        )
                        .min_w_0()
                        .flex_1(),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| this.exact_target(level, w, cx)))
            };
            div()
                .mx(px(INSET))
                .pt(px(5.))
                .flex_shrink_0()
                .flex()
                .gap(px(13.))
                .items_center()
                .child(
                    div().text_color(p.muted).text_size(px(11.)).child(watch::range_caption(row)),
                )
                .child(slot(r.low, "aim-low", t!("breadth.lowPrice")))
                .child(slot(r.high, "aim-high", t!("breadth.highPrice")))
        });
        let mut panel = div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(self.aim_instrument(entry, &targets, p, w, cx))
            .child(self.aim_toolbar(entry, p, cx))
            .children(thresholds)
            .child(div().px(px(INSET)).pt(px(10.)).flex_shrink_0().child(entry.editor.clone()));
        if shown {
            panel = panel.child(trace::chart(row, target, now, p, cx));
        } else {
            panel = panel.child(div().flex_1().min_h_0());
        }
        let footer = div()
            .h(px(39.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(p.border)
            .px(px(INSET - 2.))
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(11.))
            .text_color(p.muted)
            .when_else(
                count == 0,
                |s| {
                    s.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .when(problem.is_some(), |b| b.text_color(p.amber))
                            .child(problem.unwrap_or_else(|| t!("aim.noMarks").to_owned())),
                    )
                },
                |s| {
                    s.child(
                        div().whitespace_nowrap().child(format!("{}  {count}", t!("aim.marks"))),
                    )
                    .children(targets.into_iter().take(2).map(move |q| {
                        let label = format::threshold(q, tick);
                        optics::numeric_line(label, p.brass, 11., Align::Start).flex_1().min_w_0()
                    }))
                },
            )
            .child(div().flex_1())
            .child(div().whitespace_nowrap().child(row.instrument.provider.name()));
        panel.child(footer)
    }
}
