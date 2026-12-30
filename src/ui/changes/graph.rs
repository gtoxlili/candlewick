//! Labels stay on the same horizontal centres as the four measurements.
use super::*;
use candlewick_prism::waterfall::Waterfall;
use gpui_kit::{MouseDownEvent, MouseMoveEvent};

impl Changes {
    fn pick(&self, x: Pixels) -> Option<Effect> {
        let bounds = self.area.get();
        Waterfall::pick((x - bounds.left()).into(), bounds.size.width.into())
            .map(|i| Effect::ALL[i])
    }

    pub(super) fn graph(
        &self,
        v: &Comparison,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let active = self.hover.or(self.effect);
        let area = self.area.clone();
        let prism = self.lens.clone();
        let open = self.angle.frame(w, cx);
        let colors = Effect::ALL.map(|effect| ui::prism::rgb(ink(p, effect)));
        let flow = Waterfall::new(v.steps, colors, active.map(|k| k as usize));
        let measured = v.measured;
        let plate = optics::plate(move |g, cx| {
            area.set(g.bounds);
            let (w, h) = (g.w, g.h);
            let (_, origin, _) = flow.at(0, w, h);
            for i in 0..(w / 6.) as i32 {
                g.fill(i as f32 * 6., origin, 2., 0.6, p.input);
            }
            if let Some(a) = active {
                g.fill(
                    w * (a as usize as f32) * 0.25,
                    0.,
                    w * 0.25,
                    h,
                    optics::gradient(180., ink(p, a).alpha(0.), ink(p, a).alpha(0.055)),
                );
            }
            for i in 1..4 {
                g.fill(i as f32 * w * 0.25, h * 0.94, 0.65, h * 0.06, p.border);
            }
            prism.waterfall(g, flow, p, open);
            for (i, k) in Effect::ALL.into_iter().enumerate() {
                let (x, y0, y1) = flow.at(i, w, h);
                let tone = ink(p, k);
                let a = if active.is_none_or(|e| e == k) { 1. } else { 0.48 };
                if (y1 - y0).abs() > 1. {
                    let r = (w * 0.08375).min(h * 0.395);
                    let y = y0.min(y1);
                    let d = (y1 - y0).abs();
                    let fade = 1. - open;
                    if fade > 0. {
                        g.fill(x - r, y, 2. * r, d, tone.opacity(fade * a * 0.36));
                        g.fill(x - r, y0, 2. * r, 0.85, tone.opacity(fade * a * 0.87));
                        g.fill(x - r, y1, 2. * r, 1.2, tone.opacity(fade * a * 0.95));
                    }
                    g.fill(x - 0.6, y, 1.2, d, tone.opacity(a));
                    if d > 12. {
                        let dir = (y1 - y0).signum();
                        let mid = y1 - dir * 3.;
                        g.shape(
                            [(x - 3.4, mid - 6. * dir), (x, mid), (x + 3.4, mid - 6. * dir)],
                            tone.opacity(a),
                        );
                    }
                }
                if i < 3 && !measured {
                    g.label((x, y1), "—", 12., p.muted, optics::Align::Center, cx);
                } else {
                    g.dot((x, y0), 2.1, tone.opacity(a));
                    g.dot((x, y1), 3., tone.opacity(a));
                    g.dot((x, y1), 1.4, if p.dark { gpui_kit::white() } else { p.background });
                }
            }
        });
        let mut amounts = div().flex().h(px(54.)).items_center().flex_shrink_0();
        for (i, k) in Effect::ALL.into_iter().enumerate() {
            let title = name(k);
            let selected = self.effect == Some(k);
            let tone = ink(p, k);
            let text = if i < 3 && !measured {
                "—".into()
            } else {
                format::signed(v.steps[i], v.unit.decimals())
            };
            let size = if self.width < 740. || text.len() > 13 { 14. } else { 17. };
            let hint = ledger::formula(k);
            let full = if i < 3 && !measured {
                hint.to_owned()
            } else {
                format!("{hint}   {} {}", format::number(v.effects[i]), v.unit.code())
            };
            amounts = amounts.child(ui::tabular(
                div()
                    .id(("effect", i))
                    .test_support()
                    .cursor_pointer()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .items_center()
                    .justify_center()
                    .text_color(tone)
                    .border_b_2()
                    .border_color(if selected { tone } else { p.border })
                    .when(active == Some(k), |row| row.bg(tone.alpha(0.055)))
                    .tooltip(move |w, cx| Tooltip::new(full.clone()).build(w, cx))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        this.hover = on.then_some(k);
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.choose(k, cx);
                    }))
                    .child(div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).child(title))
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_size(px(size))
                            .font_weight(FontWeight::MEDIUM)
                            .child(text),
                    ),
            ));
        }
        let h = if w.viewport_size().height < px(650.) {
            129.
        } else {
            (f32::from(w.viewport_size().height) * 0.292).min(312.)
        };
        div()
            .mx(px(20.))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(
                div()
                    .id("changes-graph")
                    .test_support()
                    .w_full()
                    .h(px(h))
                    .cursor_pointer()
                    .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                        let next = this.pick(e.position.x);
                        if this.hover != next {
                            this.hover = next;
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over {
                            this.hover = None;
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, w, cx| {
                            w.focus(&this.focus, cx);
                            if let Some(k) = this.pick(e.position.x) {
                                this.choose(k, cx);
                            }
                        }),
                    )
                    .child(plate.size_full()),
            )
            .child(amounts)
    }
}
