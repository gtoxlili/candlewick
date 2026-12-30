use super::*;

impl Recap {
    fn pick(&self, pos: Point<Pixels>) -> Option<Pointer> {
        let (bounds, space) = self.area.get()?;
        let line = self.lines.get(self.active)?;
        let xy = pos - bounds.origin;
        let u = space.pick(xy.x.into(), xy.y.into())?;
        let span = self.visits.intervals.get(self.index)?;
        let ms = span.to - span.from;
        let time = span.from + (u as f64 * ms as f64).round() as u64;
        let snap =
            (2.5 * ms as f64 / f32::from(bounds.size.width).max(1.) as f64).min(2_500.) as u64;
        Some(line.pick(time, snap))
    }

    fn moved(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.cursor.pinned() && !e.dragging() {
            return;
        }
        if let Some(pt) = self.pick(e.position) {
            self.point(if e.dragging() { Cursor::Pinned(pt) } else { Cursor::Hover(pt) }, cx);
        } else if !self.cursor.pinned() {
            self.point(Cursor::Free, cx);
        }
    }

    fn pin(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        if let Some(pt) = self.pick(e.position) {
            self.point(Cursor::Pinned(pt), cx);
        } else if let Some((bounds, space)) = self.area.get() {
            let delta = e.position - bounds.origin;
            let (x, y) = space.core(0.);
            if (f32::from(delta.x) - x).abs() < 27. && (f32::from(delta.y) - y).abs() < 74. {
                self.toggle(cx);
            } else {
                self.point(Cursor::Free, cx);
            }
        }
    }

    pub(super) fn dial(
        &self,
        p: Palette,
        open: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let prism = self.prism.clone();
        let data = self.drawing.as_ref().unwrap().clone();
        let selected = &self.lines[self.active];
        let span = &self.visits.intervals[self.index];
        let from = span.from;
        let to = span.to;
        let area = self.area.clone();
        let cursor = self.cursor;
        let gain = selected.scale;
        let chart = optics::plate(move |g, cx| {
            let space = prism.orbit(g, data.clone(), p.dark, open);
            area.set(Some((g.bounds, space)));
            let size = g.w.min(g.h);
            let text = if size < 420. { 10.5 } else { 11.5 };
            let opacity = (1. - (4. * open * (1. - open)).sqrt()).max(0.);
            let label = p.muted.opacity(opacity);
            let axis = if gain < 0.000001 {
                format!("{gain:.1e}%")
            } else {
                format!("{}%", format::amount(gain))
            };
            // Labels follow the gauge, never the unmeasured halo.
            if open < 0.5 {
                let (zero_x, zero_y) = space.core(0.);
                let (_, top) = space.core(1.);
                let (_, bottom) = space.core(-1.);
                g.label((zero_x, top - 11.), format!("+{axis}"), text, label, Align::Center, cx);
                g.label((zero_x, bottom + 10.), format!("−{axis}"), text, label, Align::Center, cx);
                g.label(
                    (zero_x - (size * 0.068).clamp(21., 48.), zero_y),
                    "0",
                    text,
                    label,
                    Align::End,
                    cx,
                );
            } else {
                for (r, rate) in
                    [(1., format!("+{axis}")), (0., "0".into()), (-1., format!("−{axis}"))]
                {
                    let (x, y) = space.at(0., r);
                    g.label(
                        (x - 9., y),
                        rate,
                        if axis.len() > 5 { 9.5 } else { text },
                        label,
                        Align::End,
                        cx,
                    );
                }
            }
            let intervals = if size < 420. || (to - from < 4_000 && g.w < 690.) { 2 } else { 4 };
            for i in 0..=intervals {
                let u = i as f32 / intervals as f32;
                let time = from + ((to - from) as f64 * u as f64).round() as u64;
                let (x, y) = space.at(u, if open < 0.5 { 1.36 } else { -1.19 });
                let (base_x, base_y) = space.at(u, 0.);
                let width = if to - from < 4_000 { 42. } else { 28. };
                let padding = if open < 0.5 && (i == 1 || i == 3) && intervals == 4 {
                    width + 5.
                } else {
                    16.
                };
                let normal = (x - base_x, y - base_y);
                let length = normal.0.hypot(normal.1).max(0.01);
                let pos = (
                    (x + padding * normal.0 / length).clamp(width, (g.w - width).max(width)),
                    (y + 9. * normal.1 / length).clamp(11., (g.h - 11.).max(11.)),
                );
                let time = if to - from < 4_000 {
                    format::clock_ms(time)
                } else {
                    format::clock(time as f64)
                };
                g.label(
                    pos,
                    time,
                    if open >= 0.5 { text - 0.5 } else { text },
                    label,
                    Align::Center,
                    cx,
                );
            }
            for (index, s) in data.path.iter().enumerate() {
                let pos = space.at(s.x, s.y);
                let ink = p.measured(s.y.into());
                let end = index + 1 == data.path.len();
                let focus = end || index == data.high || index == data.low || index == 0;
                let radius = if focus { 2.25 } else { 1.36 };
                if s.gap || data.path.get(index + 1).is_some_and(|n| n.gap) || focus {
                    g.dot(pos, radius + 0.8, p.background);
                    g.dot(pos, radius, ink);
                    if focus {
                        g.dot(pos, 0.93, p.foreground);
                    }
                }
            }
            if let Some(at) = cursor.reading() {
                let u = (at.time - from) as f32 / (to - from) as f32;
                let ink = if cursor.pinned() { p.brass } else { p.foreground };
                g.stroke([space.at(u, -1.18), space.at(u, 1.22)], 0.9, ink.opacity(0.8));
                g.dot(space.at(u, 1.24), 2.25, ink);
                if let Some(s) = at.index.and_then(|i| data.path.get(i)) {
                    let pos = space.at(s.x, s.y);
                    g.bloom(pos, 12., ink.alpha(0.75));
                    g.dot(pos, 5., p.background);
                    g.dot(pos, 3.7, ink);
                    g.dot(pos, 2., p.plot);
                    let (x, y) = space.core(s.y);
                    g.fill(x - 15., y - 0.5, 30., 1., ink);
                    g.dot((x - 15., y), 2., ink);
                }
            }
        });
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("recap-dial")
                    .test_support()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .cursor(gpui_kit::CursorStyle::Crosshair)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::pin))
                    .on_mouse_move(cx.listener(Self::moved))
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over && !this.cursor.pinned() {
                            this.point(Cursor::Free, cx);
                        }
                    }))
                    .child(chart.size_full()),
            )
            .child(
                div()
                    .h(px(38.))
                    .flex_shrink_0()
                    .flex()
                    .justify_center()
                    .items_center()
                    .gap_2()
                    .text_color(p.muted)
                    .text_size(px(11.5))
                    .when(self.cursor.pinned(), |s| {
                        s.child(
                            Button::new("recap-release")
                                .xsmall()
                                .ghost()
                                .icon(IconName::PinOff)
                                .label(t!("watch.pinnedHint"))
                                .text_color(p.brass)
                                .on_click(cx.listener(|this, _, w, cx| {
                                    w.focus(&this.focus, cx);
                                    this.point(Cursor::Free, cx);
                                })),
                        )
                    })
                    .when(!self.cursor.pinned(), |s| {
                        s.child(Icon::new(IconName::Crosshair).size(px(12.))).child(
                            if self.width < 809. {
                                t!("recap.smallHint")
                            } else {
                                t!("recap.hint")
                            },
                        )
                    }),
            )
    }
}
