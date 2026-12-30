use super::*;
use candlewick_prism::rewind::{price_y, time_x};
use ui::optics::{Align, Plate};

impl Viewer {
    fn point(&self, x: Pixels) -> Option<usize> {
        let State::Ready(r) = &self.state else {
            return None;
        };
        let frame = self.bounds.get();
        let x = f32::from(x - frame.left()) / f32::from(frame.size.width).max(1.);
        r.page.pick(x)
    }

    fn scrub(&mut self, i: usize, cx: &mut Context<Glance>) {
        let State::Ready(record) = &mut self.state else {
            return;
        };
        if let Some(a) = self.drag {
            if i == a {
                return;
            }
            let end = a.max(i);
            let start = a.min(i);
            if end != record.page.end || self.pinned != Some(start) {
                record.finish(end);
                self.pinned = Some(start);
                cx.notify();
            }
        } else if self.pinned.is_none() && self.hover != Some(i) && i <= record.page.end {
            self.hover = Some(i);
            cx.notify();
        }
    }
}

impl Glance {
    fn probe_down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &mut self.rewind else {
            return;
        };
        let Some(i) = view.point(e.position.x) else {
            return;
        };
        w.focus(&self.focus, cx);
        let unlock = view.pinned.is_some() || e.click_count > 1;
        view.reset();
        view.drag = Some(i);
        view.hover = Some(i);
        if !unlock {
            view.pinned = Some(i);
        }
        cx.notify();
    }

    pub(super) fn leave_plot(&mut self, hit: &bool, _: &mut Window, cx: &mut Context<Self>) {
        if !hit
            && let Some(v) = &mut self.rewind
            && v.drag.is_none()
            && (v.hover.take().is_some() || v.hole)
        {
            v.hole = false;
            cx.notify();
        }
    }

    pub(super) fn probe_move(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = &mut self.rewind else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            view.drag = None;
        }
        if let Some(i) = view.point(e.position.x) {
            view.hole = false;
            view.scrub(i, cx)
        } else if view.pinned.is_none() && !view.hole {
            view.hover = None;
            view.hole = true;
            cx.notify();
        }
    }

    fn probe_up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &mut self.rewind else {
            return;
        };
        if view.drag.is_some()
            && let Some(i) = view.point(e.position.x)
        {
            view.scrub(i, cx);
        }
        view.drag = None;
    }

    pub(super) fn history_plot(
        &self,
        r: &Record,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let view = self.rewind.as_ref().unwrap();
        let open = view.open.phase(570., w, cx);
        let flip = view.turn.frame(w, cx);
        let eye = view.eye.frame(w, cx);
        let end = r.page.end;
        let from = view.start().min(end);
        let locked = view.pinned.is_some();
        let seen = locked || view.hover.is_some();
        let pose_ready = flip == view.turn.target && open == 1.;
        let back = view.back();
        let bounds = view.bounds.clone();
        let glass = view.glass.clone();
        let row = &self.watch.rows[self.active()];
        let d = format::decimals(r.points[end].price, row.instrument.decimals);
        let caption = |i: usize| {
            if back {
                format::measured_pct(r.change(i))
            } else {
                format::price(r.points[i].price, d)
            }
        };
        let upper = if back { r.active.low } else { r.active.high };
        let lower = if back { r.active.high } else { r.active.low };
        let high = caption(upper);
        let low = caption(lower);
        let now = caption(from);
        let states: Vec<_> = if back {
            (0..=end).map(|i| format::direction(r.change(i))).collect()
        } else {
            Vec::new()
        };
        let page = r.page.clone();
        let chart = optics::plate(move |g, cx| {
            bounds.set(g.bounds);
            let (width, height) = (g.w, g.h);
            let pos = |i: usize| {
                let k = page.knots[i];
                (time_x(k.time) * width, price_y(if back { k.turned } else { k.level }) * height)
            };
            let style = if locked { p.brass } else { p.glow };
            let horizon = pos(end).1;
            for k in 0..=12 {
                let py = height * price_y(k as f32 / 12.);
                let len = if k % 3 == 0 { 5. } else { 2. };
                for x in [10., width - 10. - len] {
                    g.fill(x, py, len, 0.7, p.muted.opacity(if k % 3 == 0 { 0.61 } else { 0.33 }));
                }
            }
            if pose_ready {
                if back {
                    g.label((9., horizon - 8.), "0", 10., p.muted, Align::Start, cx);
                } else if end + 1 < page.knots.len() {
                    for (i, pt) in page.knots.iter().enumerate().skip(end + 1) {
                        if !pt.gap {
                            g.stroke([pos(i - 1), pos(i)], 0.95, p.muted.opacity(0.38));
                        }
                    }
                }
                for (i, pt) in page.knots.iter().enumerate() {
                    let (u, y) = pos(i);
                    let within = i <= end;
                    let strength = if within && (i == end || i == from) {
                        0.98
                    } else if within {
                        0.43
                    } else {
                        0.18
                    };
                    let ink = if pt.gap { p.brass } else { p.muted };
                    g.fill(
                        u - 0.36,
                        height - 4.,
                        0.72,
                        if i % 4 == 0 { 4. } else { 2.2 },
                        ink.opacity(strength),
                    );
                    if within && (pt.gap || page.knots.get(i + 1).is_some_and(|k| k.gap)) {
                        g.dot((u, y), 1.55, p.brass);
                    }
                }
            }
            glass.rewind(g, page.clone(), p, eye, flip, open);
            if !pose_ready {
                return;
            }
            // At rest the crisp front edge carries the exact change
            // colours. Split the edge at the zero plane where necessary.
            let price = if p.dark { p.foreground.opacity(0.74) } else { p.glow.opacity(0.83) };
            if back {
                let ink = |i: usize| match states[i] {
                    format::Direction::Up => p.up,
                    format::Direction::Down => p.down,
                    format::Direction::Flat => p.muted,
                };
                for (i, point) in page.knots.iter().enumerate().take(end + 1).skip(1) {
                    if point.gap {
                        continue;
                    }
                    let a = pos(i - 1);
                    let b = pos(i);
                    let (left, right) = (ink(i - 1), ink(i));
                    if (a.1 - horizon) * (b.1 - horizon) < 0. {
                        let cross = (a.0 + (horizon - a.1) * (b.0 - a.0) / (b.1 - a.1), horizon);
                        g.stroke([a, cross], 1.24, left.opacity(0.88));
                        g.stroke([cross, b], 1.24, right.opacity(0.88));
                    } else {
                        let color = if b.1 == horizon { left } else { right };
                        g.stroke([a, b], 1.24, color.opacity(0.88));
                    }
                }
            } else {
                let mut run = 0;
                for i in 0..=end {
                    if i == end || page.knots[i + 1].gap {
                        if run < i {
                            g.stroke((run..=i).map(pos), 1.06, price);
                        }
                        run = i + 1;
                    }
                }
            }
            let (u, v) = pos(from);
            let (right, zero) = pos(end);
            g.dot((right, zero), 2.6, p.brass);
            g.dot((right, zero), 1.32, p.foreground);
            let blocked = |x: f32, y: f32| seen && (u - x).abs() < 92. && (v - y).abs() < 42.;
            for (index, text, offset) in [(upper, high, -16.), (lower, low, 16.)] {
                if upper == lower && offset > 0. {
                    continue;
                }
                let (x, y) = pos(index);
                let px = x.clamp(51., (width - 51.).max(51.));
                if blocked(px, y + offset) || (index == end && back) {
                    continue;
                }
                if index != end {
                    g.dot((x, y), 1.8, p.muted);
                }
                g.numeral((px, y + offset), text, (10.5, 94.), p.muted, Align::Center, cx);
            }
            if seen {
                g.fill(u - 0.44, 6., 0.88, height - 11., style.opacity(0.78));
                g.bloom((u, v), 8.2, style.opacity(0.7));
                g.dot((u, v), 3.7, style);
                g.dot((u, v), 1.9, p.plot);
                let text_y = if v < height * 0.47 { v + 21. } else { v - 21. };
                tag(g, (u, text_y), now, style, p, cx);
            }
        });
        div().flex_1().flex().flex_col().min_h_0().child(
            div()
                .id("rewind-plot")
                .stepper(from as f64, end as f64, cx, |this, next, _, cx| {
                    this.step_record(next, false, cx)
                })
                .aria_numeric_value_step(1.)
                .aria_label(format!("{}   {}", t!("map.past"), row.instrument.pair_label()))
                .aria_value(format!(
                    "{}  →  {}   {}",
                    format::price(r.points[from].price, d),
                    format::price(r.points[end].price, d),
                    format::measured_pct(r.change(from))
                ))
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .cursor(CursorStyle::Crosshair)
                .on_mouse_down(MouseButton::Left, cx.listener(Self::probe_down))
                .on_mouse_move(cx.listener(Self::probe_move))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::probe_up))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::probe_up))
                .on_hover(cx.listener(Self::leave_plot))
                .child(chart.size_full()),
        )
    }
}

fn tag(
    g: &mut Plate,
    at: (f32, f32),
    text: String,
    ink: gpui_kit::Hsla,
    p: Palette,
    cx: &mut gpui_kit::App,
) {
    let width = (text.chars().count() as f32 * 7. + 17.).clamp(53., 155.);
    let x = at.0.clamp(width * 0.5 + 3., (g.w - width * 0.5 - 3.).max(width * 0.5 + 3.));
    g.window.paint_quad(gpui_kit::quad(
        g.rect(x - width * 0.5, at.1 - 10., width, 20.),
        px(5.),
        p.plot.opacity(0.96),
        px(0.78),
        ink.opacity(0.61),
        Default::default(),
    ));
    g.numeral((x, at.1), text, (11.5, width - 8.), ink, Align::Center, cx);
}
