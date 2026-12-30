use super::*;
use crate::format::clock_ms;
use gpui_kit::{Orientation, component::Disableable as _};
use optics::{
    Align::{Center, End, Start},
    Plate,
};

const PAD: f32 = TOP - layout::HEADER - 1.;
const FOOT: f32 = 34.;

struct Slice {
    label: String,
    symbol: String,
    pct: Option<f64>,
}

fn counts(lanes: &[Slice]) -> [usize; 4] {
    let mut counts = [0; 4];
    for lane in lanes {
        counts[match lane.pct {
            Some(v) if v > 0. => 0,
            Some(v) if v < 0. => 1,
            Some(_) => 2,
            None => 3,
        }] += 1;
    }
    counts
}

impl Reader {
    fn heading(&self, p: Palette, cx: &mut Context<Glance>) -> Div {
        let stamp = format::clock(self.record.clock.b as f64);
        div()
            .h(px(layout::HEADER))
            .flex_none()
            .px(px(9.))
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("rack-exit")
                    .small()
                    .ghost()
                    .icon(IconName::ArrowLeft)
                    .accessibility_label(t!("map.back"))
                    .tooltip(format!("{}    W", t!("map.back")))
                    .on_click(cx.listener(|this, _, w, cx| this.leave_rack(false, w, cx))),
            )
            .child(div().font_weight(FontWeight::MEDIUM).child(t!("rack.title")))
            .child(
                Button::new("rack-info")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Info)
                    .accessibility_label(t!("rack.help"))
                    .tooltip(t!("rack.help")),
            )
            .child(
                div().flex_1().min_w_0().child(
                    optics::plate(move |g, cx| {
                        let line = format!("{}  {stamp}", t!("dial.snapshot"));
                        let text = if optics::text_width(g.window, line.clone(), 10.5) < g.w - 5. {
                            line
                        } else {
                            stamp
                        };
                        g.fit((g.w - 3., g.h * 0.5), text, (10.5, g.w - 4.), p.muted, End, cx);
                    })
                    .h(px(21.))
                    .w_full(),
                ),
            )
            .child(
                Button::new("rack-refresh")
                    .small()
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .disabled(self.busy())
                    .accessibility_label(t!("scan.update"))
                    .tooltip(format!("{}    R", t!("scan.update")))
                    .on_click(cx.listener(|this, _, w, cx| this.reset_rack(w, cx))),
            )
            .child(
                Button::new("rack-keys")
                    .small()
                    .ghost()
                    .icon(IconName::Keyboard)
                    .accessibility_label(t!("map.open"))
                    .tooltip(t!("map.open"))
                    .on_click(cx.listener(|this, _, w, cx| this.keymap.toggle(w, cx))),
            )
    }

    fn screen(
        &self,
        layout: Layout,
        p: Palette,
        phase: f32,
        cx: &mut Context<Glance>,
    ) -> impl IntoElement + use<> {
        let r = &self.record;
        let clock = r.clock;
        let at = self.at;
        let limit = r.limit;
        let selected = self.active;
        let lens = self.lens.clone();
        let data = r.bank.clone();
        let pointer = self.pointer;
        let lanes: Vec<_> = r
            .tracks
            .iter()
            .enumerate()
            .map(|(i, item)| Slice {
                label: item
                    .row
                    .instrument
                    .compact_label(r.tracks.iter().map(|v| &v.row.instrument)),
                symbol: if item.row.show_source {
                    item.row.instrument.source_label()
                } else {
                    item.row.instrument.base.clone()
                },
                pct: r.read(i, at).pct(),
            })
            .collect();
        let [up, down, flat, none] = counts(&lanes);
        let changes = t!("rack.count", up = up, down = down, flat = flat, none = none);
        let reading = lanes[selected].pct.map(format::measured_pct).unwrap_or_else(|| "—".into());
        let name = self.data().name();
        let tip = format!("{}   ±{}%", t!("rack.reading"), format::amount(limit));
        let axis = optics::plate(move |g, cx| {
            let height = layout.bottom - TOP;
            let end = PAD + height;
            let w = layout.width;
            let stride = w / lanes.len() as f32;
            let y = PAD + layout.scale.y(clock.fraction(at));
            let mid = |i| LEFT + layout.scale.x(i, 0.);
            let left = mid(selected) - stride * 0.5;
            let golden = p.brass;
            let bounds = g.rect(LEFT, PAD, w, height);
            let mut bank = Plate { window: g.window, bounds, w, h: height };
            lens.rack(&mut bank, data, p, phase);
            g.fill(
                left,
                PAD,
                stride,
                height,
                optics::gradient(180., p.glow.alpha(0.025), p.glow.alpha(0.128)),
            );
            g.fill(left, end + 19., stride, 1., p.glow);
            let left_w = (g.w * 0.48).max(149.);
            g.fit((14., 12.), tip, (11., left_w - 14.), p.muted, Start, cx);
            let pitch = ((g.w - left_w - 4.) * 0.25).min(46.);
            for (i, (prefix, n, color)) in [
                ("↑", up, p.up),
                ("↓", down, p.down),
                ("=", flat, p.foreground),
                ("—", none, p.muted),
            ]
            .into_iter()
            .enumerate()
            {
                let x = g.w - 12. - (3 - i) as f32 * pitch;
                g.fit((x, 12.), format!("{prefix} {n}"), (11.5, pitch - 2.), color, End, cx);
            }
            for i in 0..=40 {
                let v = i as f32 / 40.;
                let y0 = PAD + v * height;
                let major = i % 10 == 0;
                let length = if major {
                    5.
                } else if i % 5 == 0 {
                    3.
                } else {
                    1.6
                };
                g.fill(
                    LEFT - 1. - length,
                    y0 - 0.35,
                    length,
                    0.7,
                    if major { p.muted } else { p.faint },
                );
                if major {
                    g.fill(LEFT, y0 - 0.33, w, 0.66, p.border);
                    if (y0 - y).abs() >= 15. {
                        g.fit(
                            (LEFT - 8., y0),
                            format::clock(clock.at(v) as f64),
                            (10., LEFT - 13.),
                            p.muted,
                            End,
                            cx,
                        );
                    }
                }
            }
            g.fill(LEFT, y - 5., w, 5., optics::gradient(0., golden.alpha(0.16), golden.alpha(0.)));
            g.fill(LEFT, y - 0.5, w, 1., golden.opacity(0.72));
            g.fit((LEFT - 8., y), format::clock(at as f64), (11., LEFT - 12.), golden, End, cx);
            g.shape([(LEFT - 5., y - 3.), (LEFT, y), (LEFT - 5., y + 3.)], golden);
            for (i, row) in lanes.into_iter().enumerate() {
                let c = mid(i);
                let active = selected == i;
                let tint = if active { p.glow } else { p.muted };
                if active || stride >= 16. {
                    let title = if stride > 31.
                        && optics::text_width(g.window, row.label.clone(), 9.5) <= stride - 2.
                    {
                        row.label
                    } else if !row.symbol.is_empty()
                        && optics::text_width(g.window, row.symbol.clone(), 9.5) <= stride - 2.
                    {
                        row.symbol
                    } else {
                        format!("{:02}", i + 1)
                    };
                    g.fit(
                        (c, end + 12.),
                        title,
                        (if active { 12. } else { 10.5 }, stride.max(16.) - 2.),
                        tint,
                        Center,
                        cx,
                    );
                } else {
                    g.fill(c - 0.45, end + 4., 0.9, 3., tint);
                }
                let radius = (stride * 0.12).clamp(1.3, 3.1);
                if stride > 20. || active {
                    let r = stride * 0.47;
                    let h = (r * 0.19).clamp(2.7, 6.3).min((end - y + 2.8).max(2.8));
                    let tint = if active { golden } else { p.glow };
                    let edge = |k: f32, x: f32| {
                        (0..=32).map(move |j| {
                            let (sin, cos) = (std::f32::consts::TAU * j as f32 / 32.).sin_cos();
                            (c + cos * r * x, y + sin * h + k)
                        })
                    };
                    g.stroke(edge(0., 1.), 0.78, tint.opacity(if active { 0.93 } else { 0.51 }));
                    g.stroke(edge(2.2, 0.975), 0.68, tint.opacity(if active { 0.67 } else { 0.3 }));
                    for x in [c - r, c + r] {
                        g.fill(x - 0.5, y - 2., 1., 5., tint);
                    }
                }
                if let Some(v) = row.pct {
                    let tone = p.measured(v);
                    let x = LEFT + layout.scale.x(i, (v / limit) as f32);
                    g.fill(c.min(x), y - 1., (c - x).abs(), 2., tone);
                    g.dot((x, y), radius + 1., p.plot);
                    g.bloom((x, y), radius * 2.25, tone.opacity(0.81));
                    g.dot((x, y), radius, tone);
                    if active {
                        g.arc((x, y), radius + 2.7, (0., std::f32::consts::TAU), 1., golden);
                    }
                } else {
                    g.dot((c, y), radius + 1., p.plot);
                    g.arc((c, y), radius, (0., std::f32::consts::TAU), 0.9, p.faint);
                }
            }
            if let Some(x) = pointer {
                let x = LEFT + x;
                g.fill(x.min(mid(selected)), y - 0.55, (x - mid(selected)).abs(), 1.1, golden);
                g.shape([(x - 3., y - 9.), (x + 3., y - 9.), (x, y - 5.)], golden);
            }
        })
        .size_full();
        div()
            .id("rack-axis")
            .stepper((at - clock.a) as f64, (clock.b - clock.a) as f64, cx, |this, next, _, cx| {
                if let Some(r) = this.rack.as_mut() {
                    r.step(next);
                    cx.notify();
                }
            })
            .aria_orientation(Orientation::Vertical)
            .aria_keyshortcuts("ArrowUp ArrowDown")
            .aria_label(t!("rack.reading"))
            .aria_value(format!("{name}, {}, {reading}, {changes}", clock_ms(at)))
            .aria_description(t!("rack.help"))
            .test_support()
            .cursor(CursorStyle::Crosshair)
            .h(px(layout.bottom - layout::HEADER - 1. + 21.))
            .flex_none()
            .child(axis)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    if let Some(r) = this.rack.as_mut() {
                        r.touching = true;
                        r.pick(this.space, e.position);
                        cx.notify();
                    }
                }),
            )
    }

    fn reading(&self, fan: bool, p: Palette, cx: &mut Context<Glance>) -> impl IntoElement + use<> {
        let lane = self.data();
        let read = self.record.read(self.active, self.at);
        let held = read.a.zip(read.b).is_some_and(|(a, b)| a.at >= b.at);
        let pct = read.pct();
        let detail = if lane.row.class == AssetClass::Fund {
            Some(t!("dial.nav"))
        } else if lane.row.stale {
            Some(t!("watch.old"))
        } else if held {
            Some(t!("rack.waiting"))
        } else if pct.is_none() {
            Some(t!("watch.noSample"))
        } else {
            None
        };
        let title = lane.name();
        let item = &lane.row.instrument;
        let provider = item.provider.name();
        let unit = item.quote.clone();
        let delta = pct.map_or_else(|| detail.unwrap_or("—").to_owned(), format::measured_pct);
        let points = [read.a, read.b]
            .map(|q| (q.map(|v| clock_ms(v.at)).unwrap_or_else(|| "—".to_owned()), lane.price(q)));
        let desc = format!(
            "{} {}  {}  {}  {}  {delta}",
            title, points[0].0, points[0].1, points[1].0, points[1].1
        );
        let i = self.active;
        let n = self.record.tracks.len();
        let stamp = clock_ms(self.at);
        let amount = read.a.zip(read.b).filter(|_| pct.is_some()).map(|(a, b)| {
            let value =
                format::measured_delta(b.price - a.price, format::decimals(b.price, item.decimals));
            format!("{value} {unit}")
        });
        let separate = !item.provider.is_exchange() && !unit.is_empty();
        let plate = optics::plate(move |g, cx| {
            let h = g.h;
            let compact = h < 110.;
            let line = if compact { 14. } else { 22. };
            let j = if compact { line + 25. } else { line + 34. };
            let x = g.w * 0.5;
            let col = x - INSET - 9.;
            let font = if compact { 16. } else { 19. };
            let item = if compact && separate { format!("{title}  ·  {unit}") } else { title };
            g.fit((INSET, line), item, (font, x - 4.), p.foreground, Start, cx);
            if let Some(v) = pct {
                g.numeral((g.w - INSET, line), delta, (font + 1., col), p.measured(v), End, cx);
            } else {
                g.fit((g.w - INSET, line), delta, (12., col), p.faint, End, cx);
            }
            for (k, (time, value)) in points.into_iter().enumerate() {
                let (pos, align, label, ink) = if k == 0 {
                    (INSET, Start, t!("rack.at"), p.brass)
                } else {
                    (g.w - INSET, End, t!("rack.close"), p.glow)
                };
                g.fit((pos, j), format!("{label}  {time}"), (11., col), ink, align, cx);
                g.numeral(
                    (pos, j + 19.),
                    value,
                    (if compact { 14. } else { 17. }, col),
                    p.foreground,
                    align,
                    cx,
                );
            }
            g.label((x, j + 16.), "→", 14., p.muted, Center, cx);
            if !compact {
                g.fit(
                    (INSET, j + 44.),
                    format!("{provider}  ·  {unit}"),
                    (11., col),
                    p.muted,
                    Start,
                    cx,
                );
                if fan {
                    if let Some(amount) = amount {
                        g.numeral((g.w - INSET, j + 44.), amount, (11.5, col), p.muted, End, cx);
                    }
                } else {
                    g.fit(
                        (g.w - INSET, j + 44.),
                        format!("T   {stamp}"),
                        (11., col),
                        p.muted,
                        End,
                        cx,
                    );
                }
            }
        })
        .size_full();
        div()
            .id("rack-data")
            .stepper(i as f64, (n - 1) as f64, cx, |this, next, _, cx| {
                if let Some(r) = this.rack.as_mut() {
                    r.choose(next);
                    cx.notify();
                }
            })
            .aria_keyshortcuts("ArrowLeft ArrowRight")
            .aria_label(t!("map.choose"))
            .aria_value(desc)
            .test_support()
            .flex_1()
            .min_h_0()
            .child(plate)
    }

    pub(in crate::ui::glance) fn draw(
        &self,
        space: layout::Space,
        p: Palette,
        w: &Window,
        cx: &mut Context<Glance>,
    ) -> Div {
        let phase = self.entered.phase(335., w, cx);
        let layout = self.layout(space);
        let room = space.height - layout.bottom - FOOT - 22.;
        let lens_height = if room >= 187. {
            room - 114.
        } else if room >= 132. {
            room - 81.
        } else {
            0.
        };
        let any = self.any();
        let label = if self.cancel {
            t!("rack.cancel")
        } else if !any {
            t!("rack.empty")
        } else if self.pulling.is_some() {
            t!("rack.hold")
        } else {
            t!("rack.choose")
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.heading(p, cx))
            .child(self.screen(layout, p, phase, cx))
            .child(self.reading(lens_height > 0., p, cx))
            .when(lens_height > 0., |s| {
                let values = (0..self.record.tracks.len())
                    .map(|i| self.record.read(i, self.at).pct().map(|v| (v, p.measured(v))));
                let fan = field::Fan::new(values, self.active, self.record.limit);
                let t = format!("T  {}", clock_ms(self.at));
                s.child(
                    div()
                        .h(px(lens_height))
                        .flex_none()
                        .px(px(INSET))
                        .pb(px(5.))
                        .child(fan.draw(self.focus.clone(), p, phase, t, cx).h_full()),
                )
            })
            .child(
                div()
                    .h(px(FOOT))
                    .flex_none()
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(if self.busy() { p.brass } else { p.muted })
                            .text_size(px(11.))
                            .child(label),
                    )
                    .when(self.pulling.is_none(), |s| {
                        s.child(
                            Button::new("rack-pin")
                                .small()
                                .ghost()
                                .icon(IconName::Pin)
                                .disabled(!any)
                                .label(t!("rack.use"))
                                .tooltip(format!("{}    ↵", t!("rack.use")))
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.leave_rack(true, w, cx)),
                                ),
                        )
                    }),
            )
    }
}
