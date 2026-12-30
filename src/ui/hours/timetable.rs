//! Exchange-local spans, placed on one elapsed clock. A schedule never
//! borrows its date or its daylight offset from the adjacent row.
use super::*;
use optics::Plate;

#[derive(Clone, Copy)]
struct Layout {
    axis: Axis,
    small: bool,
    column: f32,
    row: f32,
    ruler: f32,
}

impl Layout {
    fn new(width: f32, small: bool, short: bool, axis: Axis) -> Self {
        let (column, row, ruler) = if small {
            (131., if short { 31. } else { 39. }, 20.)
        } else if width < 705. {
            (158., if short { 33. } else { 46. }, 25.)
        } else {
            (218., if short { 34. } else { 50. }, 26.)
        };
        Self { column, row, ruler, axis, small }
    }
    fn chart(self, w: f32) -> (f32, f32) {
        (self.column, (w - self.column - 12.).max(1.))
    }
    fn x(self, at: i64, w: f32) -> f32 {
        let (x, width) = self.chart(w);
        x + self.axis.fraction(at) * width
    }
    fn find(self, x: f32, w: f32) -> i64 {
        let (start, width) = self.chart(w);
        self.axis.at((x - start) / width)
    }
    fn height(self) -> f32 {
        self.ruler + self.row * 4. + 4.
    }

    fn band(self, g: &mut Plate, cy: f32, band: Band, chosen: bool, p: Palette) {
        let (a, b) = (self.x(band.start, g.w), self.x(band.end, g.w));
        let length = b - a;
        if length <= 0. {
            return;
        }
        let tone = color(p, band.phase);
        let height = if self.small {
            8.
        } else if chosen {
            17.
        } else {
            12.
        };
        let y = cy - height * 0.5;
        let active = if chosen { 1. } else { 0.78 };
        let k = if p.dark { 1. } else { 1.27 };
        let finish = if band.random_end { self.x(band.end - 120, g.w).max(a) } else { b };
        let span = finish - a;
        let step = if self.small { 3. } else { 4. };
        if span > 0. {
            g.fill(
                a,
                y,
                span,
                height,
                optics::gradient(
                    180.,
                    tone.alpha(0.46 * active * k),
                    tone.alpha(0.075 * active * k),
                ),
            );
            for j in 1..(span / step).ceil() as i32 {
                let x = a + j as f32 * step;
                if x + 0.5 > finish {
                    break;
                }
                g.fill(x, y + 0.5, 0.53, height - 1., tone.opacity(0.24 * active));
            }
            g.fill(a, y, span, 0.94, tone.opacity(active));
            g.fill(a, y + height - 0.72, span, 0.72, tone.opacity(0.41 * active));
        }
        if band.random_end {
            // The final two minutes of the HK closing auction can end at
            // any moment. Keep the last end as a hollow upper bound.
            g.fill(finish, y, b - finish, height, tone.alpha(0.21));
            for i in 0..(height / 2.5) as usize {
                g.fill(b - 0.6, y + i as f32 * 2.5, 0.6, 1.1, tone);
            }
        } else if band.end <= self.axis.to {
            g.fill(b - 0.54, y - 1., 0.74, height + 2., tone.opacity(active));
        }
        if band.start >= self.axis.from {
            g.fill(a - 0.16, y - 2., 0.82, height + 4., tone.opacity(active));
            if chosen {
                g.bloom((a, y), 5., tone);
            }
        }
    }

    fn paint(
        self,
        g: &mut Plate,
        shown: i64,
        now: i64,
        selected: Venue,
        p: Palette,
        cx: &mut gpui_kit::App,
    ) {
        let axis = self.axis;
        let (left, width) = self.chart(g.w);
        let end = left + width;
        let rail = self.height() - 3.;
        let (w, h) = (g.w, g.h);
        let divisions = if width < 345. {
            4
        } else if width < 700. {
            6
        } else {
            8
        };
        let hours = (axis.to - axis.from) / 3600;
        let x = self.x(shown, w);
        for delta in 0..=hours {
            let at = axis.from + delta * 3600;
            let screen = self.x(at, w);
            let full = delta % (24 / divisions) == 0;
            let long = full || delta == hours;
            let color = if long { p.input } else { p.border };
            g.fill(
                screen,
                self.ruler - 3.,
                0.56,
                rail - self.ruler + 3.,
                color.opacity(if long { 0.56 } else { 0.31 }),
            );
            g.fill(screen, self.ruler - 5., 0.6, if long { 5. } else { 3. }, color);
            if full && delta < hours && end - screen >= 30. && (screen - x).abs() > 36. {
                let text = hm(axis.zone.local(at));
                g.label((screen, self.ruler * 0.42), text, 10., p.muted, Align::Center, cx);
            }
        }
        let zone = match axis.zone {
            Zone::Local => t!("hours.local"),
            Zone::Market(_) => t!("hours.venue"),
            Zone::Utc => "UTC",
        };
        let zone = if axis.zone == Zone::Utc {
            zone.to_owned()
        } else {
            format!("{zone}   ·   {}", offset(axis.zone.offset(shown)))
        };
        g.fit((7., self.ruler * 0.43), zone, (10.5, left - 32.), p.muted, Align::Start, cx);
        for (i, v) in Venue::ALL.into_iter().enumerate() {
            let cy = self.ruler + (i as f32 + 0.5) * self.row;
            let chosen = selected == v;
            let reading = v.at(shown);
            let active = matches!(reading.state, State::Session(_));
            let color = tone(p, reading.state, shown);
            if chosen {
                g.fill(
                    0.,
                    cy - self.row * 0.5,
                    w,
                    self.row,
                    optics::gradient(90., p.glow.alpha(0.098), p.glow.alpha(0.019)),
                );
                g.fill(0., cy - self.row * 0.33, 1.7, self.row * 0.66, p.glow);
            }
            let font = if self.small { 11.5 } else { 12. };
            let here = axis.zone.local(shown);
            let there = v.local(shown);
            let other_date = if !here.same_date(there) {
                Some(format!("{}/{}", there.month, there.day))
            } else {
                None
            };
            let time = hm(there);
            let ink = if chosen { p.glow } else { p.foreground };
            if self.column >= 200. {
                g.fit((10., cy - 8.), v.name(), (13., self.column - 75.), ink, Align::Start, cx);
                g.fit(
                    (10., cy + 8.),
                    reading.label(v, shown),
                    (11., self.column - 74.),
                    color,
                    Align::Start,
                    cx,
                );
                if let Some(d) = other_date {
                    g.label((left - 16., cy - 7.), time, 12., p.muted, Align::End, cx);
                    g.label((left - 16., cy + 7.), d, 10.5, p.brass, Align::End, cx);
                } else {
                    g.label((left - 16., cy), time, 13., p.muted, Align::End, cx);
                }
            } else {
                let name_width =
                    if other_date.is_some() { self.column - 50. } else { self.column - 14. };
                g.fit((7., cy - 7.), v.name(), (font, name_width), ink, Align::Start, cx);
                if let Some(d) = other_date {
                    g.label((left - 9., cy - 7.), d, 10., p.brass, Align::End, cx);
                }
                g.label((7., cy + 7.), time, 10.5, p.muted, Align::Start, cx);
                g.fit(
                    (left - 9., cy + 7.),
                    reading.label(v, shown),
                    (10.5, left - 52.),
                    color,
                    Align::End,
                    cx,
                );
            }
            g.fill(left, cy, width, 0.62, p.input);
            for band in v.between(axis.from, axis.to) {
                self.band(g, cy, band, chosen, p);
            }
            if active {
                g.bloom((x, cy), if self.small { 9. } else { 15. }, color);
            }
            g.dot((x, cy), if active { 3.4 } else { 2.3 }, if active { color } else { p.muted });
            g.dot((x, cy), if active { 1.68 } else { 1.25 }, p.plot);
            g.fill(7., cy + self.row * 0.5, w - 12., 0.6, p.border.opacity(0.67));
        }
        let line = p.brass;
        if shown != now && (axis.from..axis.to).contains(&now) {
            let other = self.x(now, w);
            for i in 0..((h - self.ruler) / 5.) as usize {
                g.fill(other, self.ruler + i as f32 * 5., 0.82, 2., p.faint);
            }
        }
        g.fill(x - 0.43, self.ruler - 3., 0.86, rail - self.ruler + 3., line);
        g.shape([(x - 3., self.ruler - 3.), (x, self.ruler + 1.), (x + 3., self.ruler - 3.)], line);
        g.label(
            (x.min(w - 19.), self.ruler * 0.39),
            hm(axis.zone.local(shown)),
            11.,
            line,
            Align::Center,
            cx,
        );
    }
}

impl Hours {
    fn layout(&self, w: &Window) -> Layout {
        let short = w.viewport_size().height < px(if self.small { 450. } else { 648. });
        Layout::new(self.width, self.small, short, self.axis)
    }
    pub(super) fn on_line(&mut self, x: Pixels, w: &Window, cx: &mut Context<Self>) {
        let b = self.lines.get();
        let layout = self.layout(w);
        let at = layout.find((x - b.left()).into(), b.size.width.into());
        self.set(at, cx);
    }

    fn press_line(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let b = self.lines.get();
        let layout = self.layout(w);
        w.focus(&self.focus, cx);
        let x = f32::from(event.position.x - b.left());
        let y = f32::from(event.position.y - b.top()) - layout.ruler;
        if y < 0. && x < layout.column {
            self.zone(cx);
            return;
        }
        let row = Venue::ALL.get((y / layout.row) as usize).copied().filter(|_| y >= 0.);
        if x >= layout.column {
            // Hold the axis under the pointer until release. An earlier or
            // later midnight must never move the drag to another instant.
            let pending = row.filter(|&v| {
                matches!(layout.axis.zone, Zone::Market(_))
                    && v.zone() != self.venue.zone()
                    && Axis::containing(Zone::Market(v), self.shown).from != layout.axis.from
            });
            self.drag = Some(Drag::Time(pending));
            self.on_line(event.position.x, w, cx);
            if pending.is_some() {
                return;
            }
        }
        if let Some(v) = row {
            self.choose(v, cx);
        }
    }

    pub(super) fn lines(
        &self,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + Styled + use<> {
        let b = self.lines.clone();
        let layout = self.layout(w);
        let venue = self.venue;
        let (now, at) = (self.now, self.shown);
        div()
            .id("hours-timeline")
            .test_support()
            .h(px(layout.height()))
            .flex_shrink_0()
            .mx(px(if self.small { 12. } else { 19. }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_line))
            .cursor_pointer()
            .child(
                optics::plate(move |g, cx| {
                    b.set(g.bounds);
                    layout.paint(g, at, now, venue, p, cx);
                })
                .size_full(),
            )
    }
}
