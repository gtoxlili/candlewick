use super::super::local::Track;
use super::*;
use crate::{format::clock_ms, ui::optics::Align};
use gpui_kit::component::{Disableable as _, tooltip::Tooltip};

impl Reader {
    fn heading(&self, p: Palette, cx: &mut Context<Glance>) -> Div {
        let item = &self.record.track().row.instrument;
        let text = format!(
            "{}   ·   {}\n{}",
            item.provider.name(),
            t!("minute.at", time = clock_ms(self.record.clock.b)),
            t!("dial.notes")
        );
        let route = self.route();
        div()
            .h(px(layout::HEADER))
            .flex_none()
            .px(px(9.))
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("dial-exit")
                    .small()
                    .ghost()
                    .icon(IconName::ArrowLeft)
                    .accessibility_label(t!("map.back"))
                    .tooltip(format!("{}    I", t!("map.back")))
                    .on_click(cx.listener(|this, _, w, cx| this.exit_dial(false, w, cx))),
            )
            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(t!("dial.title")))
            .child(
                Button::new("dial-info")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Info)
                    .accessibility_label(t!("dial.notes"))
                    .tooltip(text),
            )
            .child(
                div()
                    .id("dial-chart")
                    .role(Role::Button)
                    .aria_label(self.record.track().name())
                    .aria_description(t!("map.openChart"))
                    .aria_keyshortcuts("Enter")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .px(px(5.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_color(p.glow)
                    .cursor_pointer()
                    .hover(move |s| s.text_color(p.foreground))
                    .tooltip(|w, cx| {
                        Tooltip::new(format!("{}   ↵", t!("map.openChart"))).build(w, cx)
                    })
                    .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                        this.open(route.clone(), event.modifiers().secondary(cx), w)
                    }))
                    .child(div().min_w_0().truncate().child(self.record.track().name()))
                    .child(Icon::new(IconName::ArrowUpRight).size(px(11.))),
            )
            .child(
                Button::new("dial-refresh")
                    .ghost()
                    .small()
                    .icon(IconName::RefreshCw)
                    .accessibility_label(t!("scan.update"))
                    .tooltip(format!("{}    R", t!("scan.update")))
                    .on_click(cx.listener(|this, _, _, cx| this.reset_dial(cx))),
            )
            .child(
                Button::new("dial-keys")
                    .ghost()
                    .small()
                    .icon(IconName::Keyboard)
                    .tooltip(t!("map.open"))
                    .accessibility_label(t!("map.open"))
                    .on_click(cx.listener(|this, _, w, cx| this.keymap.toggle(w, cx))),
            )
    }

    fn figures(&self, p: Palette) -> impl IntoElement + Styled + use<> {
        let track = self.record.track();
        let read = self.record.read();
        let data = [read.a, read.t].map(|pt| {
            let time = pt.map_or_else(|| "—".into(), |p| clock_ms(p.at));
            (time, track.price(pt))
        });
        let q = read.pct();
        let delta = q.map_or_else(|| "—".into(), format::measured_pct);
        let missing = if self.record.track().row.class == AssetClass::Fund {
            Some(t!("dial.nav"))
        } else if read.a.is_none() || read.t.is_none() {
            Some(t!("watch.noSample"))
        } else if read.gap {
            Some(t!("minute.gap"))
        } else {
            None
        };
        let unit = track.row.instrument.quote.clone();
        optics::plate(move |g, cx| {
            let left = INSET;
            let width = g.w - left - 1.;
            let top = (g.h * 0.155).max(17.);
            let gap = g.h * 0.292;
            let foot = g.h - 14.;
            let compact = g.h < 185.;
            let color = q.map_or(p.faint, |v| p.measured(v));
            g.numeral(
                (left, top),
                delta,
                (if compact { 23. } else { 29. }, width),
                color,
                Align::Start,
                cx,
            );
            for (i, (time, price)) in data.into_iter().enumerate() {
                let ink = if i == 0 { p.brass } else { p.glow };
                let y = top + (i + 1) as f32 * gap - 10.;
                let mark = if i == 0 { "A" } else { "T" };
                g.label((left, y), mark, 11., ink, Align::Start, cx);
                g.fit((left + 17., y), time, (11.5, width - 17.), p.muted, Align::Start, cx);
                g.numeral(
                    (left, y + if compact { 17. } else { 21. }),
                    price,
                    (if compact { 16. } else { 19. }, width),
                    p.foreground,
                    Align::Start,
                    cx,
                );
            }
            let label = missing.map_or(unit, |s| s.to_owned());
            g.fit(
                (left, foot),
                label,
                (11., width),
                if missing.is_some() { p.brass } else { p.muted },
                Align::Start,
                cx,
            );
        })
    }

    fn face(
        &self,
        p: Palette,
        w: &Window,
        cx: &mut Context<Glance>,
    ) -> impl IntoElement + Styled + use<> {
        let open = self.opening.phase(436., w, cx);
        let b = self.bounds.clone();
        let glass = self.glass.clone();
        let rec = &self.record;
        let band = rec.band.clone();
        let hand = rec.hand();
        let read = rec.read();
        let item = rec.track();
        let limit = rec.limit.map(format::amount);
        let turning = matches!(self.drag, Some(Drag::Rim { .. }));
        let face = optics::plate(move |g, cx| {
            b.set(g.bounds);
            let frame = Frame::new(g.w, g.h, open);
            glass.dial(g, band, hand, p.dark, open);
            let Some(label) = limit else {
                return;
            };
            let right = g.w - 12.;
            let upper = frame.at(1.).1;
            let lower = frame.at(-1.).1;
            let size = (lower - upper) * 0.5;
            for j in -10i32..=10 {
                let y = frame.at(j as f32 * 0.1).1;
                let width = if j % 5 == 0 { 6. } else { 2.6 };
                g.fill(right - width, y, width, 0.84, if j % 5 == 0 { p.muted } else { p.faint });
            }
            if let Some(pt) = hand.sample {
                let (x, y) = frame.at(pt.y);
                let ink = if pt.x < hand.time { p.brass } else { p.glow };
                g.fill(
                    x,
                    y - 0.42,
                    right - x,
                    0.84,
                    optics::gradient(90., ink.opacity(0.22), ink.opacity(0.91)),
                );
                g.shape([(right - 5., y), (right, y - 2.7), (right, y + 2.7)], ink);
            }
            let y = frame.at(0.).1;
            for (value, sign) in [(y - size - 10., "+"), (y + size + 10., "−")] {
                g.fit(
                    (right + 2., value),
                    format!("{sign}{label}%"),
                    (10.5, g.w * 0.17 - 6.),
                    p.muted,
                    Align::End,
                    cx,
                );
            }
        })
        .size_full();
        div()
            .id("dial-face")
            .stepper(
                (rec.t - rec.span.a) as f64,
                (rec.span.b - rec.span.a) as f64,
                cx,
                |this, next, _, cx| {
                    if let Some(d) = &mut this.dial {
                        d.record.step(next);
                        cx.notify();
                    }
                },
            )
            .aria_label(format!("{}  {}", t!("dial.title"), item.name()))
            .aria_value(format!(
                "{}   A {}  T {}  {}",
                t!("dial.cursor", time = clock_ms(rec.t)),
                item.price(read.a),
                item.price(read.t),
                read.pct().map_or_else(|| "—".into(), format::measured_pct)
            ))
            .aria_description(t!("dial.use"))
            .test_support()
            .cursor(if turning { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .on_scroll(cx.listener(Glance::wind))
            .on_pinch(cx.listener(Glance::magnify))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    if let Some(d) = &mut this.dial {
                        d.drag = Some(Drag::Rim {
                            at: d.record.span.fraction(d.record.t),
                            origin: e.position,
                        });
                        cx.notify();
                    }
                }),
            )
            .child(face)
    }

    fn rail(&self, space: layout::Space, p: Palette, cx: &mut Context<Glance>) -> Div {
        let bounds = self.strip.clone();
        let r = &self.record;
        let data = r.track().points.clone();
        let (clock, span, at) = (r.clock, r.span, r.t);
        let read = r.read();
        let active = self.drag.is_some();
        let line = optics::plate(move |g, _| {
            bounds.set(g.bounds);
            let (w, h) = (g.w, g.h);
            let x = |time| 3. + (w - 8.) * clock.fraction(time);
            let a = x(span.a);
            let b = x(span.b);
            let t = x(at);
            let (low, high) = data
                .iter()
                .filter(|pt| (clock.a..=clock.b).contains(&pt.at))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), pt| {
                    (low.min(pt.price), high.max(pt.price))
                });
            let y = |value| {
                if high > low {
                    4. + (h - 11.) * ((high - value) / (high - low)) as f32
                } else {
                    h * 0.5
                }
            };
            g.fill(
                a,
                0.,
                b - a,
                g.h,
                optics::gradient(90., p.brass.alpha(0.12), p.glow.alpha(0.11)),
            );
            g.fill(a, g.h - 1., b - a, 0.85, optics::gradient(90., p.brass, p.glow));
            for j in 0..=120 {
                let k = if j % 10 == 0 { 4. } else { 1.6 };
                g.fill(
                    3. + (g.w - 8.) * j as f32 / 120.,
                    g.h - k,
                    0.72,
                    k,
                    if j % 10 == 0 { p.faint } else { p.input },
                );
            }
            let mut path = Vec::new();
            for seq in
                data.chunk_by(|a, b| !b.gap && b.at.saturating_sub(a.at) <= crate::tape::STEP * 2)
            {
                path.clear();
                for pt in seq.iter().filter(|pt| (clock.a..=clock.b).contains(&pt.at)) {
                    path.push((x(pt.at), y(pt.price)));
                }
                if let [pt] = path.as_slice() {
                    g.dot(*pt, 1.35, p.muted);
                }
                if path.len() >= 2 {
                    g.stroke(path.iter().copied(), 4.6, p.glow.opacity(0.081));
                    g.stroke(path.iter().copied(), 1.2, p.muted);
                }
            }
            for (x, ink) in [(a, p.brass), (b, p.glow)] {
                g.fill(x - 0.64, 0., 1.28, g.h, ink);
                g.fill(x - 2.56, g.h * 0.5 - 6.4, 5.12, 12.8, p.plot);
                g.fill(x - 1.69, g.h * 0.5 - 5.6, 3.38, 11.2, ink);
            }
            let color = if active { p.glow } else { p.foreground };
            g.fill(t - 0.52, 0., 1.04, g.h, color.opacity(0.88));
            if let Some(pt) = read.t
                && pt.at >= clock.a
            {
                let pos = (x(pt.at), y(pt.price));
                g.bloom(pos, 9., color.opacity(0.68));
                g.dot(pos, 3.78, p.plot);
                g.dot(pos, 2.65, color);
            }
        })
        .size_full();
        let note = |time, ink| div().text_color(ink).child(format::clock(time as f64));
        div()
            .h(px(space.trace - 5.))
            .mb(px(5.))
            .mx(px(INSET))
            .flex_none()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("dial-rail")
                    .role(Role::Image)
                    .aria_label(format!(
                        "{}   {}  –  {}",
                        t!("dial.snapshot"),
                        clock_ms(span.a),
                        clock_ms(span.b)
                    ))
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .cursor(CursorStyle::ResizeLeftRight)
                    .child(line)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            if let Some(d) = &mut this.dial {
                                d.down(e.position);
                                cx.notify();
                            }
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(15.))
                    .flex_none()
                    .text_size(px(10.5))
                    .child(note(span.a, p.brass))
                    .child(div().text_color(p.muted).child(t!("dial.cursor", time = clock_ms(at))))
                    .child(note(span.b, p.glow)),
            )
    }

    pub(in crate::ui::glance) fn draw(
        &self,
        space: layout::Space,
        p: Palette,
        w: &Window,
        cx: &mut Context<Glance>,
    ) -> Div {
        let row = self.record.active;
        let (a, t) = (self.record.span.a, self.record.t);
        let available =
            space.height - layout::FRAME - layout::HEADER - space.lens - space.trace - 27. - 42.;
        let count = (available / 37.).floor().max(1.).min(self.record.tracks.len() as f32);
        // Round once, upwards, in device pixels. A fractional scale
        // must not expose the next track's first glyph under the footer.
        let scale = w.scale_factor();
        let height = ((available / count * scale).ceil() / scale).clamp(36., 56.);
        let table = div()
            .id("dial-tracks")
            .role(Role::List)
            .aria_label(t!("dial.snapshot"))
            .mx_2()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .children(
                self.record
                    .tracks
                    .iter()
                    .enumerate()
                    .map(|(i, track)| track.line(i, i == row, (a, t), height, p, cx)),
            );
        let lead = (space.leading - 45.).max(121.);
        let cols = optics::plate(move |g, cx| {
            let place = columns(g.w);
            for (i, text) in
                [t!("dial.snapshot"), t!("dial.receiptA"), t!("dial.receiptT"), t!("dial.change")]
                    .into_iter()
                    .enumerate()
            {
                let (x, width, align) = place[i];
                let ink = [p.muted, p.brass, p.glow, p.muted][i];
                g.fit((x, 14.), text, (11., width), ink, align, cx);
            }
            g.fill(12., 26., g.w - 24., 0.76, p.border);
        })
        .h(px(27.))
        .mx_2()
        .flex_shrink_0();
        ui::tabular(
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(self.heading(p, cx))
                .child(
                    div()
                        .h(px(space.lens))
                        .flex_none()
                        .flex()
                        .child(self.figures(p).h_full().w(px(lead)))
                        .child(self.face(p, w, cx).h_full().flex_1()),
                )
                .child(self.rail(space, p, cx))
                .child(cols)
                .child(table)
                .child(
                    div()
                        .h(px(42.))
                        .px(px(13.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(if self.unavailable { p.brass } else { p.muted })
                                .child(if self.unavailable {
                                    t!("dial.missing")
                                } else {
                                    t!("dial.use")
                                }),
                        )
                        .child(
                            Button::new("dial-pin")
                                .ghost()
                                .small()
                                .icon(IconName::Pin)
                                .label(t!("dial.pin"))
                                .disabled(!self.can_pin())
                                .tooltip(format!("{}   G", t!("dial.pin")))
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.exit_dial(true, w, cx)),
                                ),
                        ),
                ),
        )
    }
}

fn columns(w: f32) -> [(f32, f32, Align); 4] {
    let right = w - 10.;
    let value = (w * 0.223).clamp(64., 100.);
    let t = right - (w * 0.21).clamp(68., 91.);
    let a = t - value - 9.;
    [
        (11., a - value - 19., Align::Start),
        (a, value, Align::End),
        (t, value, Align::End),
        (right, right - t - 8., Align::End),
    ]
}

impl Track {
    fn line(
        &self,
        i: usize,
        active: bool,
        (a, t): (u64, u64),
        height: f32,
        p: Palette,
        cx: &mut Context<Glance>,
    ) -> AnyElement {
        let read = self.read(a, t);
        let name = self.row.name.clone();
        let source = self.row.instrument.provider.name();
        let q = read.pct();
        let delta = q.map_or_else(|| "—".into(), format::measured_pct);
        let note = if self.row.class == AssetClass::Fund {
            t!("dial.nav")
        } else if read.gap {
            t!("minute.gap")
        } else {
            source
        };
        let stamps = [read.a, read.t].map(|sample| {
            (self.price(sample), sample.map_or_else(|| "—".into(), |s| format::clock(s.at as f64)))
        });
        let stamp =
            |v: Option<crate::tape::Sample>| v.map_or_else(|| "—".into(), |s| clock_ms(s.at));
        let detail = format!(
            "{}    {source}\nA    {}   {}\nT    {}   {}",
            self.name(),
            stamp(read.a),
            stamps[0].0,
            stamp(read.t),
            stamps[1].0
        );
        let spoken = format!("{detail}\n{note}   {delta}");
        let text = optics::plate(move |g, cx| {
            let cols = columns(g.w);
            let (x, w, align) = cols[0];
            let mid = g.h * 0.5;
            g.fit((x, mid - 8.), name, (12.5, w), p.foreground, align, cx);
            g.fit(
                (x, mid + 8.),
                note,
                (10.5, w),
                if read.gap { p.brass } else { p.muted },
                align,
                cx,
            );
            for (j, (price, time)) in stamps.into_iter().enumerate() {
                let (x, w, align) = cols[j + 1];
                g.numeral((x, mid - 8.), price, (12.5, w), p.foreground, align, cx);
                g.fit((x, mid + 8.), time, (10.5, w), p.muted, align, cx);
            }
            let (x, w, align) = cols[3];
            g.numeral((x, mid), delta, (13., w), q.map_or(p.faint, |v| p.measured(v)), align, cx);
        })
        .size_full();
        div()
            .id(("dial-row", i))
            .role(Role::Button)
            .aria_label(spoken)
            .when(active, |s| s.aria_active_descendant())
            .test_support()
            .flex_none()
            .h(px(height))
            .rounded(px(7.))
            .when(active, |s| s.bg(p.glow.alpha(0.094)))
            .hover(move |s| s.bg(p.fill_strong))
            .cursor_pointer()
            .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.select_track(i, cx)))
            .child(text)
            .into_any_element()
    }
}
