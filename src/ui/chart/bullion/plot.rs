use super::*;
use candlewick_prism::bullion::END;

fn guide(g: &mut Plate, x: f32, a: f32, b: f32, ink: Hsla) {
    let (start, end) = (a.min(b), a.max(b));
    for i in 0..((end - start) / 5.).ceil() as usize {
        let y = start + i as f32 * 5.;
        g.fill(x - 0.4, y, 0.8, (end - y).min(2.4), ink);
    }
}

impl Table {
    fn draw(&self, g: &mut Plate, c: Cursor, pose: Pose, p: Palette, cx: &mut gpui_kit::App) {
        let n = self.rows.len();
        let wh = (g.w, g.h);
        let selected = Plane::new(wh, n, c.row, pose);
        let bright = if c.day { p.brass } else { p.glow };
        for (i, pair) in self.rows.iter().enumerate() {
            let plane = Plane::new(wh, n, i, pose);
            if plane.alpha < 0.03 {
                continue;
            }
            let ink = if i == c.row { p.foreground } else { p.muted.opacity(plane.alpha) };
            let size = if i == c.row { 12. } else { 11. };
            let padded = if g.w < 650. { 4. } else { 10. };
            for (j, session) in pair.0.iter().enumerate() {
                let day = j == 1;
                let x = plane.x(day, if day { END } else { 0 });
                let base = plane.floor;
                let text = session.as_ref().map_or_else(|| "—".into(), |s| date(s.start));
                let inset = (0.0925 * g.w - padded).max(3.);
                let sx = if day { g.w - inset } else { inset };
                let end = if day { sx - 4. } else { sx + 4. };
                if (end - x).abs() > 6. {
                    g.fill(x.min(end), base, (end - x).abs(), 0.7, ink.opacity(0.32));
                }
                let limit = if day { g.w - sx } else { sx };
                let align = if day { Align::Start } else { Align::End };
                g.fit((sx, base), text, (size, limit.max(1.)), ink, align, cx);
                if i == c.row {
                    let marker = if day { p.brass } else { p.glow };
                    g.dot((x, base), 2.4, marker);
                    g.bloom((x, base), 7., marker);
                }
            }
            if i != c.row {
                let other = Cursor { row: i, ..c };
                if let Some((tx, ty)) = self.tip(plane, other) {
                    let y = if pose.elevation > 0.18 { ty } else { plane.floor };
                    g.dot((tx, y), 2.2, p.plot.opacity(plane.alpha));
                    g.dot((tx, y), 1.5, bright.opacity(plane.alpha));
                }
            }
        }
        let sole = pose.isolate;
        if !self.view.layers[c.row].points.is_empty() && sole > 0.998 && pose.elevation > 0.94 {
            let ink = p.muted.opacity((sole - 0.53) / 0.47);
            let area = selected.x(false, 0) - 6.;
            for j in 1..=4 {
                let ratio = j as f64 / 4.;
                let y = selected.floor - selected.rise * ratio as f32;
                let (low, high) = self.detail[c.row];
                let price = low + (high - low) * ratio;
                g.fit((area, y), format::price(price, 2), (10.5, area), ink, Align::End, cx);
            }
            for d in [false, true] {
                for i in [0, 120, 240, 390] {
                    let x = selected.x(d, i);
                    let start = if d { 540 } else { 1200 };
                    let t = (start + i) % 1440;
                    let text = format!("{:02}:{:02}", t / 60, t % 60);
                    let align = if i == 0 {
                        Align::Start
                    } else if i == 390 {
                        Align::End
                    } else {
                        Align::Center
                    };
                    g.label((x, g.h - 11.), text, 10.5, ink, align, cx);
                    g.fill(x - 0.3, g.h - 22., 0.6, 4., ink);
                }
            }
        }
        let x = selected.x(c.day, c.minute);
        let base = selected.floor;
        let y = base - selected.rise;
        let depth = selected.depth;
        let angle = pose.elevation;
        let y_from = y - depth * (1. - angle);
        let y_to = base + depth;
        guide(g, x, y_from, y_to, bright.opacity(0.75));
        let left = selected.x(c.day, 0);
        let right = selected.x(c.day, END);
        let tip = self.tip(selected, c);
        if let Some((_, ty)) = tip
            && let Some(m) = self.rows[c.row].at(c)
        {
            let echo = base + depth * (m.turnover / self.maximum).sqrt() as f32;
            let h = ty - (echo - base) * (1. - angle);
            if angle > 0.1 {
                let line = bright.opacity(0.53 * angle);
                g.stroke([(left, ty), (right, ty)], 0.63, line);
            }
            g.fill(x - 0.56, h, 1.12, (echo - h).max(0.9), bright);
            g.bloom((x, h), 13., bright);
            g.dot((x, h), 4.3, p.background);
            g.dot((x, h), 3.3, bright);
            g.dot((x, h), 1.66, p.plot);
            g.dot((x, echo), 1.95, bright);
        } else {
            g.dot((x, base), 3.2, p.muted);
            g.dot((x, base), 2.2, p.plot);
        }
    }
}
impl Panel {
    pub(super) fn field(
        &self,
        table: Rc<Table>,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let texture = self.texture.clone();
        let geometry = self.area.clone();
        let c = self.cursor(&table);
        let compare = self.compare.frame(w, cx);
        let pose = Pose {
            selected: c.row,
            compare: (compare > 0.).then_some((c.day, c.minute, compare)),
            elevation: self.plane.frame(w, cx),
            isolate: self.front.frame(w, cx),
        };
        div()
            .id("gold-field")
            .test_support()
            .w_full()
            .flex_1()
            .min_h_0()
            .cursor(gpui_kit::CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.pressed = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.pressed = false))
            .child(
                optics::plate(move |g, cx| {
                    geometry.set(Some((g.bounds, pose)));
                    texture.bullion(g, table.view.clone(), pose, p.dark);
                    if compare > 0. {
                        let plane = Plane::new((g.w, g.h), table.rows.len(), c.row, pose);
                        let x = plane.x(c.day, c.minute);
                        let ink = if c.day { p.brass } else { p.glow };
                        let from = plane.x(c.day, 0);
                        let intensity =
                            compare * (1. - pose.elevation).powi(2) * (1. - pose.isolate);
                        g.fill(from, 0., x - from, g.h, ink.alpha(0.052 * intensity));
                        g.fill(x - 0.5, 0., 1., g.h, ink.opacity(0.72 * intensity));
                        g.bloom((x, 2.), 7., ink.opacity(intensity));
                    }
                    table.draw(g, c, pose, p, cx);
                })
                .size_full(),
            )
    }
}
