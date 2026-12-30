//! One distance per alert. Use a linear neighbourhood at zero and compress
//! the extremes. The guide, face and hit testing share the same transform.

use super::*;
use candlewick_prism::{
    Glass,
    signals::{self, Field, Gate},
};
use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent};
use optics::Align;
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub(super) struct Scale {
    step: f64,
    limit: f64,
}
impl Scale {
    fn new(furthest: f64) -> Self {
        let limit = ui::prism::scale_for(furthest);
        Self { step: (limit * 0.09).clamp(0.01, 1.), limit }
    }

    fn position(self, amount: f64) -> f32 {
        ((amount / self.step).asinh() / (self.limit / self.step).asinh()) as f32
    }

    fn price(self, normalized: f32, base: f64) -> f64 {
        let pct = ((self.limit / self.step).asinh() * f64::from(normalized.clamp(-1., 1.))).sinh()
            * self.step;
        base * (1. + pct / 100.)
    }

    fn ruler(self, g: &mut optics::Plate, p: Palette, cx: &mut gpui_kit::App) {
        let mid = g.w * 0.5;
        let base = g.h - 19.;
        let mut ticks = Vec::new();
        let start = self.step.log10().floor() as i32;
        let end = self.limit.log10().ceil().min(302.) as i32;
        for power in start..=end {
            for factor in [1., 2., 3., 4., 5., 6., 7., 8., 9.] {
                let val = factor * 10_f64.powi(power);
                if val >= self.limit {
                    break;
                }
                ticks.push((val, matches!(factor, 1. | 2. | 5.)));
            }
        }
        let lane = if self.limit < 100. { 55. } else { 72. };
        g.fill(signals::x_at(g.w, -1.), base, g.w * 0.884, 0.6, p.border);
        for dir in [1., -1.] {
            let bound = signals::x_at(g.w, dir);
            let mut last = mid;
            for &(value, major) in &ticks {
                let x = signals::x_at(g.w, self.position(value) * dir);
                let h = if major { 5. } else { 2.4 };
                g.fill(x, base - h, 0.7, h, if major { p.faint } else { p.input });
                if !major || (x - last).abs() < lane || (x - bound).abs() < lane {
                    continue;
                }
                self.label(g, p, cx, dir, x, value);
                last = x;
            }
            self.label(g, p, cx, dir, bound, self.limit);
            g.fill(bound, base - 6., 0.7, 6., p.faint);
        }
        g.fill(mid - 0.5, base - 10., 1., 10., p.brass);
        g.label((mid, base + 10.), "0%", 11., p.brass, Align::Center, cx);
    }

    fn label(
        self,
        g: &mut optics::Plate,
        p: Palette,
        cx: &mut gpui_kit::App,
        dir: f32,
        x: f32,
        value: f64,
    ) {
        let sign = if dir > 0. { "+" } else { "−" };
        let num = if value >= 10000. { format!("{value:.1e}") } else { format::amount(value) };
        g.label((x, g.h - 9.), format!("{sign}{num}%"), 10., p.muted, Align::Center, cx);
    }
}

fn locate(bounds: Bounds<Pixels>, positions: &[(usize, f32)], x: Pixels) -> Option<usize> {
    let local = f32::from(x - bounds.left());
    let width = f32::from(bounds.size.width);
    positions
        .iter()
        .filter_map(|&(index, t)| {
            let dx = (signals::x_at(width, t) - local).abs();
            (dx < (width * 0.026).clamp(13., 26.)).then_some((index, dx))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

impl Monitor {
    fn aim(&mut self, x: Pixels, w: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = &self.creation else { return };
        let Some((base, scale)) = entry.anchor else { return };
        let bounds = self.layout.get();
        let coord =
            (f32::from(x - bounds.left()) / f32::from(bounds.size.width).max(1.) - 0.5) / 0.442;
        let price = scale.price(coord, base);
        entry.editor.update(cx, |editor, cx| editor.suggest_price(price, w, cx));
    }

    pub(super) fn dial(&self, entry: &Creation, p: Palette, h: f32, cx: &mut Context<Self>) -> Div {
        let editor = entry.editor.read(cx);
        let panel = div().mx(px(21.)).relative().mb_2().flex_shrink_0().h(px(h));
        let Some(base) = entry.anchor.map(|(base, _)| base).or(editor.last) else {
            return panel.child(self.glass.element(Glass::Bell, p, 1., (0.11, -0.25)).size_full());
        };
        let pct = editor.target(cx).and_then(|n| format::change_pct(n, base));
        let scale = entry
            .anchor
            .map(|(_, s)| s)
            .unwrap_or_else(|| Scale::new(pct.unwrap_or_default().abs().max(20.)));
        let layout = self.layout.clone();
        let glass = self.glass.clone();
        let meter = optics::plate(move |g, cx| {
            layout.set(g.bounds);
            let mut field = Field { gates: vec![], focus: None };
            let y = g.h * 0.48;
            let cursor = pct.map(|distance| {
                let x = scale.position(distance);
                let ink = p.movement(Some(distance));
                field.gates.push(Gate { x, rgb: ui::prism::rgb(ink) });
                field.focus = Some(0);
                (signals::x_at(g.w, x), ink)
            });
            g.fill(signals::x_at(g.w, -1.), y, g.w * 0.884, 0.7, p.input);
            g.fill(g.w * 0.5, 5., 0.9, g.h - 25., p.brass.opacity(0.72));
            glass.signals(g, field, p.dark, 1.);
            scale.ruler(g, p, cx);
            if let Some((x, ink)) = cursor {
                g.fill(x - 0.5, 3., 1., g.h - 25., ink.opacity(0.73));
                g.arc((x, y), 6., (0., TAU), 1., ink);
                g.dot((x, y), 3., ink);
            }
        })
        .size_full();
        let price = format::quote(base, editor.instrument.decimals);
        panel
            .child(
                div()
                    .id("alert-dial")
                    .test_support()
                    .size_full()
                    .cursor(gpui_kit::CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, w, cx| {
                            if let Some(entry) = &mut this.creation {
                                entry.anchor = Some((base, scale));
                            }
                            this.aim(event.position.x, w, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, w, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            this.aim(event.position.x, w, cx);
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
                    .child(meter),
            )
            .child(ui::tabular(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(t!("monitor.fixed", price = price)),
            ))
    }

    fn release(&mut self, _: &gpui_kit::MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = &mut self.creation {
            entry.anchor = None;
            cx.notify();
        }
    }

    pub(super) fn scope(&self, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let selected = self.selected().unwrap_or(0);
        let current = &self.active[selected];
        let targets: Vec<_> = self
            .active
            .iter()
            .enumerate()
            .filter_map(|(index, row)| row.gap().map(|v| (index, v)))
            .collect();
        let missing = self.active.iter().filter(|row| row.current.is_none()).count();
        let heading = if self.pinned.is_some() || self.hover.is_some() || current.gap().is_none() {
            t!("monitor.active")
        } else {
            t!("monitor.nearest")
        };
        let color = current.ink(p);
        let title = current.alert.instrument.quote_label();
        let gap = current.gap().map(editor::gap).unwrap_or_else(|| "—".into());
        let h = f32::from(w.viewport_size().height);
        let compact = h < 678.;
        let head = div()
            .h(px(if compact { 55. } else { 64. }))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(18.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().text_size(px(11.)).text_color(p.muted).child(heading))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .text_size(px(if compact { 17. } else { 20. }))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(title),
                            )
                            .child(ui::tabular(
                                div().whitespace_nowrap().text_color(color).child(current.target()),
                            )),
                    ),
            )
            .when(missing > 0 && self.width > 750., |s| {
                s.child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.amber)
                        .child(t!("monitor.unpriced", count = missing)),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_color(p.muted)
                            .text_size(px(11.))
                            .child(t!("monitor.distance"))
                            .child(
                                div()
                                    .id("alert-scale-note")
                                    .test_support()
                                    .flex()
                                    .items_center()
                                    .tooltip(|w, cx| Tooltip::new(t!("monitor.hint")).build(w, cx))
                                    .child(Icon::new(IconName::Info).size(px(12.))),
                            ),
                    )
                    .child(ui::tabular(
                        div()
                            .text_size(px(if compact { 20. } else { 24. }))
                            .text_color(color)
                            .child(gap),
                    )),
            );
        let panel = div().flex_shrink_0().mx(px(22.)).mb_2().flex().flex_col().child(head);
        if targets.is_empty() {
            return panel
                .child(div().py_4().text_color(p.amber).text_size(px(12.)).child(current.stamp()));
        }
        let scale = Scale::new(targets.iter().fold(0_f64, |extreme, (_, v)| extreme.max(v.abs())));
        let order =
            targets.iter().map(|&(index, v)| (index, scale.position(v))).collect::<Vec<_>>();
        let focus = order.iter().position(|&(index, _)| index == selected);
        let gates = order
            .iter()
            .map(|&(index, x)| Gate { x, rgb: ui::prism::rgb(self.active[index].ink(p)) })
            .collect();
        let field = Field { gates, focus };
        let hover = order.clone();
        let layout = self.layout.clone();
        let glass = self.glass.clone();
        let progress = self.intro.phase(590., w, cx);
        let map = optics::plate(move |g, cx| {
            layout.set(g.bounds);
            let y = g.h * 0.48;
            g.fill(signals::x_at(g.w, -1.), y, g.w * 0.884, 0.75, p.input);
            g.fill(g.w * 0.5, 5., 0.8, g.h - 28., p.brass.opacity(0.57));
            let stops = field.gates.clone();
            glass.signals(g, field, p.dark, progress);
            for (index, gate) in stops.iter().enumerate() {
                let x = signals::x_at(g.w, gate.x);
                let ink = if gate.x > 0. { p.up } else { p.down };
                let active = Some(index) == focus;
                let r = if active { 4.25 } else { 2.45 };
                g.dot((x, y), r, ink);
                g.dot((x, y), r * 0.53, p.background);
                if active {
                    g.arc((x, y), 7.5, (0., TAU), 0.84, ink);
                    g.fill(x - 0.5, 9., 1., g.h - 28., ink.opacity(0.67));
                    g.shape([(x, g.h - 21.), (x - 3.5, g.h - 26.), (x + 3.5, g.h - 26.)], ink);
                }
            }
            scale.ruler(g, p, cx);
        })
        .size_full();
        panel.child(
            div()
                .id("alert-scope")
                .test_support()
                .w_full()
                .h(px((h * 0.295).clamp(150., 300.)))
                .cursor(gpui_kit::CursorStyle::Crosshair)
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    let id = locate(this.layout.get(), &hover, event.position.x)
                        .and_then(|index| this.active.get(index))
                        .map(|r| r.alert.id.clone());
                    if id != this.hover {
                        this.hover = id;
                        cx.notify();
                    }
                }))
                .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                    if !inside && this.hover.take().is_some() {
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, w, cx| {
                        if let Some(index) = locate(this.layout.get(), &order, event.position.x) {
                            this.choose(index, w, cx);
                        } else {
                            this.pinned = None;
                            cx.notify();
                        }
                    }),
                )
                .child(map),
        )
    }

    pub(super) fn silence(&self, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let title = if self.archive {
            t!("monitor.empty")
        } else if self.fired.is_empty() {
            t!("monitor.first")
        } else {
            t!("monitor.caughtUp")
        };
        let phase = self.intro.phase(695., w, cx);
        let glass = self.glass.element(Glass::Bell, p, phase, (0.21, -0.244));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(div().flex_1().min_h_0().w(px(488.)).max_h(px(326.)).child(glass.size_full()))
            .child(div().text_size(px(20.)).font_weight(FontWeight::MEDIUM).child(title))
            .child(div().mt_2().text_size(px(12.)).text_color(p.muted).child(t!("monitor.away")))
            .child(div().h(px(60.)))
    }

    /// This is a local clock, pointed at the instant the crossing was
    /// recorded. A NAV's source date is shown separately in the ledger.
    pub(super) fn record(&self, p: Palette) -> Div {
        let row = &self.fired[self.selected().unwrap_or(0)];
        let hit = row.alert.triggered.unwrap();
        let time = crate::calendar::local((hit.fired_at / 1000.) as i64);
        let ink = row.ink(p);
        let clock = optics::plate(move |g, _| {
            let c = (g.w / 2., g.h / 2.);
            let r = g.h * 0.42;
            g.bloom(c, r * 0.61, ink.alpha(0.41));
            g.dot(c, r - 2., p.panel);
            g.arc(
                c,
                r - 10.,
                (-TAU * 0.25, TAU * ((time.minute as f32 + time.second as f32 / 60.) / 60. - 0.25)),
                1.,
                ink.opacity(0.58),
            );
            g.arc(c, r, (0., TAU), 0.8, p.input);
            for tick in 0..60 {
                let a = tick as f32 / 60. * TAU;
                let major = tick % 5 == 0;
                g.stroke(
                    [
                        optics::polar(c, r - 1., a),
                        optics::polar(c, r - if major { 6. } else { 3. }, a),
                    ],
                    if major { 1.1 } else { 0.65 },
                    if major { p.muted } else { p.faint },
                );
            }
            let minute = (time.minute as f32 + time.second as f32 / 60.) / 60.;
            let hour = ((time.hour % 12) as f32 + minute) / 12.;
            for (angle, length, thick, ink) in [
                (minute, 0.78, 1.55, p.foreground),
                (hour, 0.52, 2.2, p.foreground),
                (time.second as f32 / 60., 0.91, 0.9, ink),
            ] {
                g.stroke([c, optics::polar(c, r * length, (angle - 0.25) * TAU)], thick, ink);
            }
            g.dot(c, 2.35, ink);
        });
        let date = format!(
            "{:04}-{:02}-{:02}  {}",
            time.year,
            time.month,
            time.day,
            format::clock(hit.fired_at)
        );
        div()
            .mx(px(21.))
            .h(px(124.))
            .flex_shrink_0()
            .flex()
            .gap(px(18.))
            .items_center()
            .child(clock.size(px(110.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .child(t!("monitor.recorded", time = date)),
                    )
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(row.alert.instrument.quote_label()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap_1()
                    .child(
                        div().text_size(px(11.)).text_color(p.muted).child(t!("monitor.observed")),
                    )
                    .child(ui::tabular(
                        div().text_size(px(21.)).text_color(ink).child(row.price()),
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_scale_has_a_single_center_and_preserves_distance_order() {
        for max in [0.082, 3.19, 73., 1e7] {
            let scale = Scale::new(max);
            assert_eq!(scale.position(0.), 0.);
            let angle = scale.position(-0.02);
            assert!((scale.price(angle, 100.) - 99.98).abs() < 0.0001);
            assert_eq!(scale.position(-max), -scale.position(max));
            assert!(scale.position(max) <= 1.);
            assert!(scale.position(0.1 * max) < scale.position(0.9 * max));
        }
    }
}
