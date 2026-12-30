use super::*;
use candlewick_prism::wings::{Wings, x, y};
use optics::{Align, Plate};
use std::f32::consts::TAU;

fn normalized(r: f64, extent: f64) -> f32 {
    (r / extent).clamp(-1., 1.) as f32
}
fn picked(t: f32, width: f32, bound: i32) -> i32 {
    (((t - x(0., width)) / (x(1., width) - x(0., width)).max(1.)).clamp(-1., 1.) * bound as f32)
        .round() as i32
}

struct Plot {
    wings: Arc<Wings>,
    response: Response,
    scale: f64,
    extent: f64,
    cursor: f64,
}

impl Plot {
    fn new(s: &Session, p: Palette) -> Option<Self> {
        let response = s.response.filter(|r| r.selected > 0)?;
        let extent = s.extent();
        let limits = [-extent, extent];
        let end = std::array::from_fn::<_, 2, _>(|i| {
            response.stops[i].map(|(_, stop)| stop.clamp(-extent, extent)).unwrap_or(limits[i])
        });
        let values = |r| {
            let [a, b, n] = response.curves.map(|law| law.at(r));
            [a.max(b), a.min(b), n]
        };
        let peak = end.map(values).into_iter().flatten().map(f64::abs).fold(0., f64::max);
        let scale = if peak > 0. && peak < 0.1 { peak } else { ui::prism::scale_for(peak) };
        let wings = Arc::new(Wings {
            spans: end.map(|r| normalized(r, extent).abs()),
            sections: end.map(|r| {
                (0..=128).map(|i| values(r * i as f64 / 128.).map(|v| (v / scale) as f32)).collect()
            }),
            inks: [p.up, p.down].map(ui::prism::rgb),
        });
        Some(Self { wings, response, scale, extent, cursor: s.change() })
    }

    fn grid(&self, g: &mut Plate, p: Palette, cx: &mut gpui_kit::App) {
        let (w, h) = (g.w, g.h);
        let left = x(-1., w);
        let width = x(1., w) - left;
        for level in [-1., -0.5, 0., 0.5, 1.] {
            let at = y(level, h);
            g.fill(
                left,
                at,
                width,
                0.6,
                if level == 0. { p.input } else { p.border.opacity(0.65) },
            );
            if level.abs() == 1. || (level != 0. && h > 217.) {
                let v = self.scale * f64::from(level);
                let mut text = format::number(v);
                if text.len() as f32 * 5.7 > left - 6. {
                    let compact = format::compact(v);
                    if compact.chars().count() < text.chars().count() {
                        text = compact;
                    }
                }
                if text.chars().count() as f32 * 5.3 > left - 3. {
                    text = format!("{v:.1e}");
                }
                g.fit((left - 4., at), text, (10.5, left - 4.), p.muted, Align::End, cx);
            }
        }
        for j in -20_i32..=20 {
            let u = j as f32 / 20.;
            let at = x(u, w);
            let major = j % 5 == 0;
            let height = if major { 5. } else { 2. };
            g.fill(at - 0.3, h - 18. - height, 0.6, height, p.input);
            if !major {
                continue;
            }
            let top = y(1., h);
            let base = h - 22.;
            if j != 0 && j.abs() < 20 {
                for k in 0..((base - top) / 6.) as usize {
                    g.fill(at, top + k as f32 * 6., 0.65, 1.75, p.border.opacity(0.63));
                }
            }
            if w > 680. || j % 10 == 0 {
                let r = f64::from(u) * self.extent;
                if (r - self.cursor).abs() > self.extent * 0.167 {
                    let value = r * 100.;
                    let sign = if value > 0. { "+" } else { "" };
                    g.label(
                        (at, h - 9.),
                        format!("{sign}{}%", format::amount(value)),
                        11.,
                        p.muted,
                        Align::Center,
                        cx,
                    );
                }
            }
        }
        for (i, stop) in self.response.stops.iter().enumerate() {
            let Some((_, limit)) = stop else { continue };
            if limit.abs() > self.extent {
                continue;
            }
            let dir = if i == 0 { -1. } else { 1. };
            let at = x(normalized(*limit, self.extent), w);
            let edge = x(dir, w);
            let top = y(1., h);
            let rows = y(-1., h) - top;
            g.fill(
                edge.min(at),
                top,
                (edge - at).abs(),
                rows,
                optics::gradient(
                    if i == 0 { 90. } else { 270. },
                    p.amber.alpha(0.01),
                    p.amber.alpha(0.108),
                ),
            );
            g.fill(at - 0.48, top, 0.96, rows, p.amber.opacity(0.73));
            g.shape([(at - 3.4, top), (at + 3.4, top), (at, top + 5.)], p.amber);
            let pct = format::change_signed(limit * 100.);
            let align = if i == 0 { Align::End } else { Align::Start };
            g.label((at + dir * 2., (top * 0.5).max(7.5)), pct, 10.5, p.amber, align, cx);
        }
    }

    fn section(&self, g: &mut Plate, p: Palette, r: f64, open: f32, primary: bool) {
        let (w, h) = (g.w, g.h);
        let x = x(normalized(r, self.extent), w);
        let read = self.response.read(r);
        let ink = if !primary {
            p.muted
        } else if read.is_some() {
            p.foreground
        } else {
            p.amber
        };
        let mid = y(0., h);
        if primary {
            g.fill(x - 0.48, 4., 0.96, h - 23., ink.opacity(0.56));
            g.fill(x - 0.9, h - 26., 1.8, 8., ink);
        } else {
            for i in 1..((h - 20.) / 5.) as usize {
                g.fill(x - 0.4, i as f32 * 5., 0.8, 2.5, ink.opacity(0.56));
            }
        }
        let Some(values) = read else { return };
        let [gain, loss, net] = values.map(|v| y((v / self.scale) as f32, h));
        if primary {
            for (end, tint) in [(gain, p.up), (loss, p.down)] {
                let ry = (end - mid).abs() / 2.;
                let center = (end + mid) / 2.;
                if ry > 2.5 {
                    let radius = (ry * 0.26).min(w * 0.025) * open;
                    g.fill(x - 1.05, end.min(mid), 2.1, ry * 2., tint.opacity(0.90));
                    if radius > 0.5 {
                        g.bloom((x, center), ry * 1.44, tint.opacity(0.18));
                        for k in [1., 0.79, 0.35] {
                            let points = (0..=48).map(|i| {
                                let (s, c) = (TAU * i as f32 / 48.).sin_cos();
                                (x + c * radius * k, center + s * ry * k)
                            });
                            g.stroke(points, 0.75, tint.opacity(k * open * 0.95));
                        }
                    }
                    g.fill(x - 5., end - 0.5, 10., 1., tint);
                    g.dot((x, end), 2.35, tint);
                }
            }
        }
        let radius = if primary { 4.6 } else { 3. };
        g.bloom((x, net), radius * 5., ink);
        g.dot((x, net), radius + 1.2, p.plot);
        g.dot((x, net), radius, ink);
        g.dot((x, net), radius * 0.54, if primary { p.brass } else { p.plot });
    }
}

impl Session {
    fn scrub(&mut self, x: Pixels, hold: bool, cx: &mut Context<HoldingsView>) {
        let b = self.bounds.get();
        let at = picked((x - b.left()).into(), b.size.width.into(), self.bound());
        if hold {
            self.set(at, cx);
        } else if self.hover != Some(at) {
            self.hover = Some(at);
            cx.notify();
        }
    }

    pub(super) fn graph(
        &self,
        h: f32,
        p: Palette,
        w: &Window,
        cx: &mut Context<HoldingsView>,
    ) -> Div {
        let Some(plot) = Plot::new(self, p) else {
            return div()
                .flex()
                .flex_shrink_0()
                .h(px(h * 0.68))
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .text_color(p.muted)
                .child(if self.response.is_none() {
                    t!("trial.overflow")
                } else {
                    t!("trial.empty")
                });
        };
        let aperture = self.bounds.clone();
        let prism = self.lens.clone();
        let open = self.fold.frame(w, cx);
        let canvas = optics::plate(move |g, cx| {
            aperture.set(g.bounds);
            plot.grid(g, p, cx);
            prism.wings(g, plot.wings.clone(), p.dark, open);
            if plot.cursor.abs() >= plot.extent * 0.06 {
                plot.section(g, p, -plot.cursor, open, false);
            }
            plot.section(g, p, plot.cursor, open, true);
            let at = x(normalized(plot.cursor, plot.extent), g.w);
            g.label(
                (at, g.h - 9.),
                format::change_signed(plot.cursor * 100.),
                11.5,
                p.foreground,
                Align::Center,
                cx,
            );
        });
        div().h(px(h)).flex_shrink_0().child(
            div()
                .id("trial-graph")
                .test_support()
                .size_full()
                .cursor(gpui_kit::CursorStyle::Crosshair)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, w, cx| {
                        this.with_trial(w, cx, |s, cx| s.scrub(e.position.x, true, cx));
                    }),
                )
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                    if let Some(s) = &mut this.trial {
                        s.scrub(e.position.x, e.pressed_button == Some(MouseButton::Left), cx);
                    }
                }))
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    if !*over && this.trial.as_mut().and_then(|s| s.hover.take()).is_some() {
                        cx.notify();
                    }
                }))
                .child(canvas.size_full()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_recovers_the_displayed_shock_in_basis_points() {
        for width in [388., 524.5, 736., 1178., 2016.] {
            for bound in [100, 500, 1000, 2500, 5000] {
                for i in -bound..=bound {
                    let at = x(i as f32 / bound as f32, width);
                    assert_eq!(picked(at, width, bound), i);
                }
            }
        }
    }
}
