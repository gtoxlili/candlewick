//! Glass, ink and time selection all use the same projection. While
//! scrubbing, only the hairline and its readouts need a repaint.
use super::*;
use crate::ui::optics::Align;

impl Reader {
    pub(super) fn projection(
        &self,
        h: f32,
        p: Palette,
        w: &Window,
        cx: &mut Context<Glance>,
    ) -> impl IntoElement + use<> {
        let r = &self.roll;
        let lens = self.glass.clone();
        let ribbon = r.ribbon.clone();
        let t = self.opening.phase(593., w, cx);
        let amount = ui::ease_out(t);
        let q = r.selected();
        let time = r.range.fraction(q.at.ms);
        let y = r.level(q);
        let bounds = self.bounds.clone();
        let price = |i: usize| r.track().price(r.items()[i].price);
        let high = price(r.max);
        let low = price(r.min);
        let point = t!("minute.point", i = r.index + 1, n = r.items().len());
        let a = optics::plate(move |g, cx| {
            bounds.set(g.bounds);
            let axis = Frame::new(g.w, g.h, amount);
            lens.minute(g, ribbon, p.dark, amount);
            let x = axis.x(time);
            let y = axis.y(y);
            let top = g.h * 0.21;
            let bottom = g.h * 0.831;
            let side = (g.w * 0.5 - axis.clearance()).max(axis.x(0.));
            let inner = g.w - 2. * side;
            let factor = ((inner - 137.) / 54.).clamp(0., 1.);
            let label = p.muted.opacity(factor);
            if factor > 0. {
                g.fit(
                    (side + 4., g.h * 0.098),
                    format!("↑  {high}"),
                    (11., inner * 0.45),
                    label,
                    Align::Start,
                    cx,
                );
                g.fit(
                    (g.w - side - 4., g.h * 0.098),
                    format!("↓  {low}"),
                    (11., inner * 0.45),
                    label,
                    Align::End,
                    cx,
                );
                g.fit(
                    (g.w * 0.5, g.h * 0.929),
                    point,
                    (10.5, inner - 10.),
                    label,
                    Align::Center,
                    cx,
                );
            }
            let opening = (amount - (time - 0.5).abs() * 2. + 0.05) * 20.;
            if opening <= 0. {
                return;
            }
            let tone = p.brass.opacity(opening.min(1.));
            let pt = (x, y);
            g.fill(x - 3., top, 6., bottom - top, tone.opacity(0.11));
            g.fill(x - 0.5, top, 1., bottom - top, tone);
            for (edge, d) in [(top, 1.), (bottom, -1.)] {
                g.shape([(x - 3.7, edge), (x, edge + 4.9 * d), (x + 3.7, edge)], tone);
            }
            g.bloom(pt, 9., tone);
            g.dot(pt, 4.4, p.plot.opacity(0.94));
            g.arc(pt, 4.35, (0., std::f32::consts::TAU), 1.2, tone);
            g.sparkle(pt, 4.16, tone);
        });
        div()
            .id("minute-tape")
            .stepper(r.index as f64, (r.items().len() - 1) as f64, cx, |this, next, _, cx| {
                if let Some(view) = &mut this.minute {
                    let r = &mut view.roll;
                    r.move_to(if next { r.index + 1 } else { r.index.saturating_sub(1) });
                    cx.notify();
                }
            })
            .aria_label(format!("{} {}", t!("minute.title"), r.track().name()))
            .aria_value(format!(
                "{}   {}   {}",
                t!("minute.point", i = r.index + 1, n = r.items().len()),
                format::clock_ms(q.at.ms),
                r.track().price(q.price)
            ))
            .aria_numeric_value_step(1.)
            .test_support()
            .h(px(h))
            .w_full()
            .flex_shrink_0()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    w.focus(&this.focus, cx);
                    if let Some(m) = &mut this.minute {
                        m.hand = Some(Grip {
                            y: f32::from(e.position.y),
                            magnification: m.roll.range.magnification,
                        });
                        m.slide(e.position);
                        if e.click_count >= 2 {
                            m.roll.zoom((m.roll.range.magnification * 2.).min(64.));
                        }
                        cx.notify()
                    }
                }),
            )
            .child(a.size_full())
    }
}
