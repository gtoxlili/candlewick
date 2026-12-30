use super::*;
use crate::format::clock_ms as clock;
use crate::{tape::Receipt, ui::optics::Align};
use gpui_kit::component::tooltip::Tooltip;

const TITLE: f32 = 42.;
const PAIR: f32 = 56.;
const RAIL: f32 = 32.;
const CAPTION: f32 = 26.;
const ROW: f32 = 43.;
const FOOT: f32 = 37.;

impl Glance {
    pub(in crate::ui::glance) fn minute_button(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .id("quick-minute")
            .role(Role::Button)
            .aria_label(t!("minute.title"))
            .aria_description(t!("minute.pull"))
            .aria_keyshortcuts("Z")
            .test_support()
            .h(px(19.))
            .rounded(px(5.))
            .flex()
            .flex_shrink_0()
            .gap(px(4.))
            .px(px(5.))
            .items_center()
            .text_color(p.muted)
            .text_size(px(10.))
            .hover(move |s| s.bg(p.fill_strong))
            .tooltip(|w, cx| Tooltip::new(format!("{}   Z", t!("minute.pull"))).build(w, cx))
            .child(
                optics::plate(move |g, _| {
                    g.fill(1., 3., 13., 8., p.glow.opacity(0.12));
                    for y in [3., 10.] {
                        g.fill(1., y, 13., 0.86, p.muted);
                    }
                    for x in [0.5, 13.] {
                        g.fill(x, 1., 1.8, 12., p.glow);
                        g.dot((x + 0.9, 1.5), 1.4, p.brass);
                        g.dot((x + 0.9, 12.), 1.4, p.brass);
                    }
                    for (i, h) in [1.8, 3., 4., 2.2].into_iter().enumerate() {
                        g.fill(4. + 2.2 * i as f32, 9. - h, 0.87, h, p.glow);
                    }
                })
                .w(px(16.))
                .h(px(14.)),
            )
            .child("Z")
            .on_click(cx.listener(|this, _, w, cx| {
                cx.stop_propagation();
                this.begin_minute(w, cx);
            }))
    }
}

impl Reader {
    pub(in crate::ui::glance) fn coating(&self, space: layout::Space) -> candlewick_prism::Coating {
        let top = TITLE + PAIR;
        candlewick_prism::Coating::Plot { top, bottom: top + self.height(space) }
    }

    pub(super) fn height(&self, space: layout::Space) -> f32 {
        let offered = space.height - layout::FRAME - TITLE - PAIR - RAIL - CAPTION - FOOT;
        let count = ((offered - 154.) / ROW).floor().clamp(1., self.roll.tracks.len() as f32);
        (offered - count * ROW).clamp(125., 247.)
    }
    fn header(&self, p: Palette, cx: &mut Context<Glance>) -> Div {
        let name = self.roll.track().name();
        let at = clock(self.roll.last().at.ms);
        let label = t!("minute.at", time = at);
        let detail = format!(
            "{}\n{}\n{}",
            self.roll.track().instrument.provider.name(),
            label,
            t!("minute.notes")
        );
        div()
            .h(px(TITLE))
            .flex_shrink_0()
            .px(px(9.))
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("minute-exit")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .tooltip(format!("{}    Z", t!("map.back")))
                    .accessibility_label(t!("map.back"))
                    .on_click(cx.listener(|this, _, w, cx| this.end_minute(false, w, cx))),
            )
            .child(div().font_weight(FontWeight::MEDIUM).child(t!("minute.title")))
            .child(
                Button::new("minute-notes")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Info)
                    .accessibility_label(t!("minute.title"))
                    .tooltip(detail),
            )
            .child(div().ml(px(4.)).flex_1().min_w_0().truncate().text_color(p.glow).child(name))
            .child(
                Button::new("minute-refresh")
                    .ghost()
                    .small()
                    .icon(IconName::RefreshCw)
                    .tooltip(format!("{}    R", t!("scan.update")))
                    .accessibility_label(t!("scan.update"))
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_minute(cx))),
            )
            .child(
                Button::new("minute-keys")
                    .ghost()
                    .small()
                    .icon(IconName::Keyboard)
                    .tooltip(t!("map.open"))
                    .accessibility_label(t!("map.open"))
                    .on_click(cx.listener(|this, _, w, cx| this.keymap.toggle(w, cx))),
            )
    }
    fn reading(&self, p: Palette) -> impl IntoElement + use<> {
        let r = &self.roll;
        let a = r.selected();
        let b = r.last();
        let set = r.track();
        let price = [set.price(a.price), set.price(b.price)];
        let clock = [clock(a.at.ms), clock(b.at.ms)];
        let pct = set.read(a.at, b.at).change();
        let change = pct.map_or_else(|| "—".into(), format::measured_pct);
        let delta = format::measured_delta(
            b.price - a.price,
            format::decimals(b.price, set.instrument.decimals),
        );
        let ink = pct.map_or(p.muted, |v| p.measured(v));
        optics::plate(move |g, cx| {
            let w = g.w;
            let col = w * 0.312;
            for i in 0..2 {
                let (mark, x, tone, align) = if i == 0 {
                    ("A", 0., p.brass, Align::Start)
                } else {
                    ("B", w, p.glow, Align::End)
                };
                g.fit((x, 15.), format!("{mark}  {}", clock[i]), (11.5, col), tone, align, cx);
                g.fit((x, 38.), price[i].clone(), (19.5, col - 1.), p.foreground, align, cx);
            }
            let room = w - col * 2. - 6.;
            g.fit((w * 0.5, 16.), delta, (11., room), ink, Align::Center, cx);
            g.fit((w * 0.5, 38.), change, (21., room), ink, Align::Center, cx);
        })
        .mx(px(INSET))
        .h(px(PAIR))
        .flex_shrink_0()
    }

    fn bar(&self, p: Palette, cx: &mut Context<Glance>) -> Div {
        let range = self.roll.range;
        let zoom = range.magnification;
        let text = if zoom == 1. { "1×".into() } else { format!("{zoom:.1}×") };
        let button = |plus: bool| {
            Button::new(if plus { "minute-in" } else { "minute-out" })
                .ghost()
                .small()
                .icon(if plus { IconName::Plus } else { IconName::Minus })
                .accessibility_label(t!("minute.zoom"))
                .tooltip(format!("{}    [  ]", t!("minute.zoom")))
                .on_click(cx.listener(move |this, _, _, cx| this.zoom_minute(plus, cx)))
        };
        div()
            .flex()
            .h(px(RAIL))
            .flex_shrink_0()
            .items_center()
            .px(px(16.))
            .gap_1()
            .text_size(px(11.))
            .child(div().flex_1().child(clock(range.start.round() as u64)).text_color(p.muted))
            .child(button(false))
            .child(
                div()
                    .id("minute-scale")
                    .role(Role::Button)
                    .aria_label(t!("minute.all"))
                    .aria_value(text.clone())
                    .test_support()
                    .w(px(44.))
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(if zoom > 1. { p.brass } else { p.foreground })
                    .hover(move |s| s.bg(p.fill))
                    .tooltip(|w, cx| {
                        Tooltip::new(format!(
                            "{}    {}",
                            t!("minute.all"),
                            crate::ui::keymap::cap("space")
                        ))
                        .build(w, cx)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(m) = &mut this.minute {
                            m.roll.zoom(1.);
                            cx.notify();
                        }
                    }))
                    .child(text),
            )
            .child(button(true))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_end()
                    .child(clock(range.end().round() as u64))
                    .text_color(p.muted),
            )
    }
    fn list_header(&self, p: Palette, cx: &mut Context<Glance>) -> Div {
        let r = &self.roll;
        let count = r.items().len();
        let n = if r.track().values.limited {
            t!("minute.limited", n = count)
        } else {
            t!("minute.count", n = count)
        };
        let point = t!("minute.point", i = r.index + 1, n = count);
        let interrupted = r.track().read(r.selected().at, r.last().at).interrupted;
        div()
            .flex()
            .gap_2()
            .px(px(INSET))
            .h(px(CAPTION))
            .items_center()
            .flex_shrink_0()
            .text_size(px(11.5))
            .child(
                div()
                    .id("minute-explain")
                    .flex()
                    .gap_1()
                    .items_center()
                    .child(t!("minute.aligned"))
                    .child(Icon::new(IconName::Info).size(px(12.)).text_color(p.muted))
                    .tooltip(|w, cx| Tooltip::new(t!("minute.alignInfo")).build(w, cx)),
            )
            .when_some(r.common, |s, (i, n)| {
                s.child(
                    div()
                        .id("minute-common")
                        .role(Role::Button)
                        .aria_label(t!("minute.shared"))
                        .aria_description(t!("minute.sharedHint"))
                        .test_support()
                        .px_2()
                        .h(px(21.))
                        .rounded(px(5.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .text_color(if i == r.index { p.brass } else { p.glow })
                        .bg(p.fill)
                        .hover(move |s| s.bg(p.fill_strong))
                        .child(t!("minute.common", n = n))
                        .child(div().text_size(px(9.5)).text_color(p.muted).child("C"))
                        .tooltip(|w, cx| Tooltip::new(t!("minute.sharedHint")).build(w, cx))
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            if let Some(m) = &mut this.minute {
                                m.roll.align();
                                cx.notify();
                            }
                        })),
                )
            })
            .child(div().flex_1())
            .when(interrupted, |s| s.child(div().text_color(p.amber).child(t!("minute.gap"))))
            .child(
                div()
                    .id("minute-count")
                    .text_color(if r.track().values.limited { p.amber } else { p.muted })
                    .tooltip(move |w, cx| Tooltip::new(point.clone()).build(w, cx))
                    .child(n),
            )
    }
    fn line(&self, i: usize, p: Palette, cx: &mut Context<Glance>) -> AnyElement {
        let r = &self.roll;
        let track = &r.tracks[i];
        let read = track.read(r.selected().at, r.last().at);
        let change = read.change();
        let active = i == r.active;
        let col = |q: Option<Receipt>, tone| {
            let price = q.map(|v| track.price(v.price)).unwrap_or_else(|| "—".into());
            let stamp = q.map(|v| clock(v.at.ms)).unwrap_or_default();
            div().flex_1().min_w_0().h_full().child(
                optics::plate(move |g, cx| {
                    g.fit((g.w, 13.), price, (12.5, g.w), p.foreground, Align::End, cx);
                    g.fit((g.w, 30.), stamp, (10., g.w), tone, Align::End, cx);
                })
                .size_full(),
            )
        };
        let name = track.instrument.row_label().0;
        let hint = format!("{}  ·  {}", track.name(), track.instrument.provider.name());
        div()
            .id(SharedString::from(format!("minute-track-{i}")))
            .role(Role::Button)
            .aria_label(hint.clone())
            .aria_description(format!(
                "A {}  B {}  {}",
                read.a.map_or_else(
                    || "—".into(),
                    |q| format!("{} {}", clock(q.at.ms), track.price(q.price))
                ),
                read.b.map_or_else(
                    || "—".into(),
                    |q| format!("{} {}", clock(q.at.ms), track.price(q.price))
                ),
                change.map_or_else(|| "—".into(), format::measured_pct)
            ))
            .when(active, |s| s.aria_active_descendant())
            .test_support()
            .rounded(px(6.))
            .px(px(10.))
            .flex()
            .h(px(ROW))
            .items_center()
            .gap(px(8.))
            .flex_shrink_0()
            .cursor_pointer()
            .when_else(active, |s| s.bg(p.glow.alpha(0.089)), |s| s.hover(move |el| el.bg(p.fill)))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(p.muted)
                            .truncate()
                            .child(track.instrument.provider.name()),
                    ),
            )
            .child(col(read.a, p.brass))
            .child(col(read.b, p.glow))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(
                        div()
                            .text_color(change.map_or(p.faint, |v| p.measured(v)))
                            .text_size(px(12.5))
                            .child(change.map_or_else(|| "—".into(), format::measured_pct)),
                    )
                    .when(read.interrupted, |s| {
                        s.child(
                            div().text_color(p.brass).text_size(px(10.)).child(t!("minute.gap")),
                        )
                    }),
            )
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.move_minute(i, cx)))
            .into_any_element()
    }
    pub(in crate::ui::glance) fn draw(
        &self,
        space: layout::Space,
        p: Palette,
        w: &Window,
        cx: &mut Context<Glance>,
    ) -> Div {
        let list = div()
            .id("minute-list")
            .mx_2()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .children((0..self.roll.tracks.len()).map(|i| self.line(i, p, cx)));
        ui::tabular(
            div()
                .flex()
                .flex_col()
                .size_full()
                .child(self.header(p, cx))
                .child(self.reading(p))
                .child(self.projection(self.height(space), p, w, cx))
                .child(self.bar(p, cx))
                .child(self.list_header(p, cx))
                .child(list)
                .child(
                    div()
                        .h(px(FOOT))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .flex_shrink_0()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .when(self.missing, |s| s.text_color(p.brass))
                                .child(if self.missing {
                                    t!("minute.stopped")
                                } else {
                                    t!("minute.scrub")
                                }),
                        )
                        .child(
                            Button::new("minute-pin")
                                .small()
                                .ghost()
                                .icon(IconName::Pin)
                                .label(t!("minute.hold"))
                                .text_color(p.glow)
                                .tooltip(format!(
                                    "{}    {}",
                                    t!("minute.hold"),
                                    crate::ui::keymap::cap("enter")
                                ))
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.end_minute(true, w, cx)),
                                ),
                        ),
                ),
        )
    }
}
