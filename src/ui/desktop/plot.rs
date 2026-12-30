use super::*;
use crate::ui::access::Measure as _;
use optics::{Align, Plate};

/// The rail through the observation times is linear. Depth only affects
/// the fine underside of the sheet, never its measuring edge or hit tests.
#[derive(Clone, Copy)]
struct Scale {
    start: u64,
    span: u64,
    low: f64,
    high: f64,
    width: f32,
    height: f32,
}
impl Scale {
    fn new(data: &Trace, width: f32, height: f32) -> Self {
        let start = data.points[0].at;
        let span = data.points.last().unwrap().at.saturating_sub(start);
        Self {
            start,
            span,
            low: data.points[data.low].price,
            high: data.points[data.high].price,
            width,
            height,
        }
    }

    fn x(self, at: u64) -> f32 {
        let t = at.saturating_sub(self.start) as f32 / self.span.max(1) as f32;
        6. + (self.width - 12.).max(1.) * t.clamp(0., 1.)
    }
    fn point(self, s: &Sample) -> (f32, f32) {
        let t = if self.high == self.low {
            0.5
        } else {
            ((self.high - s.price) / (self.high - self.low)) as f32
        };
        (self.x(s.at), 7. + (self.height - 21.).max(1.) * t)
    }

    fn read(self, data: &Trace, x: f32) -> Option<Sample> {
        let index = data.points.partition_point(|s| self.x(s.at) < x);
        let left = index.checked_sub(1).and_then(|i| data.points.get(i));
        let right = data.points.get(index);
        if let (Some(a), Some(b)) = (left, right)
            && b.gap
            && x - self.x(a.at) > 3.
            && self.x(b.at) - x > 3.
        {
            return None;
        }
        [left, right]
            .into_iter()
            .flatten()
            .min_by(|a, b| (self.x(a.at) - x).abs().total_cmp(&(self.x(b.at) - x).abs()))
            .copied()
    }
}

impl Desk {
    fn inspect(&self, x: Pixels) -> Option<Sample> {
        let b = self.bounds.get();
        let data = self.trace.as_ref()?;
        Scale::new(data, b.size.width.into(), b.size.height.into())
            .read(data, (x - b.left()).into())
    }
    pub(super) fn plot(
        &self,
        p: Palette,
        selected: Option<Sample>,
        phase: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let data = self.trace.clone();
        let bounds = self.bounds.clone();
        let nav = self.nav;
        let waiting = self.awaiting_nav();
        let revision = self.start.nav_date.is_some()
            && self.start.nav_date == self.quote.and_then(|q| q.time.source);
        let previous = self.start.anchor.price;
        let self_decimals = self.start.item.decimals;
        let latest = self.state.price;
        let stale = self.state.stale;
        let linked = self.link.is_some();
        let lost = self.state.lost;
        let art = optics::plate(move |g, cx| {
            bounds.set(g.bounds);
            let mid = g.h * 0.5;
            if let Some(data) = data {
                draw(&data, p, selected, phase, stale, linked, g);
            } else if nav {
                let tone = if stale || waiting { p.faint } else { p.glow };
                // Two dated observations. No interpolated prices or
                // repeated polling marks between publication dates.
                for (x, tone, new) in [(28., p.brass, false), (g.w - 28., tone, true)] {
                    let hollow = new && waiting;
                    if !hollow {
                        g.bloom((x, mid), 21., tone.opacity(0.46));
                    }
                    for i in 0..60 {
                        let t = i as f32 / 60. * std::f32::consts::TAU;
                        let (sn, cs) = t.sin_cos();
                        let xy = |r| (x + cs * r, mid + sn * r * 0.73);
                        let major = i % 10 == 0;
                        g.stroke(
                            [xy(22.), xy(if major { 26. } else { 23.6 })],
                            0.72,
                            tone.opacity(if major { 0.79 } else { 0.39 }),
                        );
                    }
                    for i in 0..9 {
                        let u = i as f32 / 8.;
                        let v = 0.62 + 0.38 * (std::f32::consts::PI * u).sin();
                        let amp = 0.65 + 0.35 * ui::ease_out(phase);
                        let points = (0..=44).map(|j| {
                            let (sn, cs) = (j as f32 * std::f32::consts::TAU / 44.).sin_cos();
                            (x + cs * 17.8 * v * amp, mid + (u - 0.5) * 18. + sn * 7. * v)
                        });
                        if !hollow || i == 0 || i == 8 {
                            g.stroke(
                                points,
                                if i == 0 || i == 8 { 1. } else { 0.78 },
                                tone.opacity(
                                    (0.15 + 0.52 * (u * 2. - 1.).abs().powi(3))
                                        * if hollow { 0.66 } else { 1. },
                                ),
                            );
                        }
                    }
                    if !hollow {
                        g.sparkle((x, mid), 9., tone);
                        g.fill(x - 0.55, mid - 12., 1.1, 24., tone);
                    }
                }
                let caption = if waiting {
                    t!("chart.overview.navDate")
                } else if revision {
                    t!("desk.revised")
                } else {
                    t!("desk.published")
                };
                g.fit(
                    (g.w * 0.5, mid - 7.),
                    caption,
                    (11.5, g.w - 120.),
                    if waiting { p.muted } else { tone },
                    Align::Center,
                    cx,
                );
                if let Some(last) = latest.filter(|_| !waiting) {
                    let amount = format::measured_delta(
                        last - previous,
                        format::decimals(last, self_decimals),
                    );
                    g.fit(
                        (g.w * 0.5, mid + 9.),
                        amount,
                        (12., g.w - 124.),
                        if stale { p.faint } else { p.measured(last - previous) },
                        Align::Center,
                        cx,
                    );
                } else {
                    for i in 0..15 {
                        g.dot((g.w * 0.5 - 35. + 5. * i as f32, mid + 8.), 0.76, p.input);
                    }
                }
            } else {
                g.sparkle((6., mid), 7., p.brass);
                for i in 1..=72 {
                    let x = 6. + (g.w - 12.) * i as f32 / 72.;
                    let h = if i % 6 == 0 { 7. } else { 3. };
                    g.fill(x, mid - h * 0.5, 0.7, h, p.input);
                }
                if !lost {
                    g.fit(
                        (g.w * 0.5, mid - 13.),
                        t!("watch.awaitNext"),
                        (11., g.w - 42.),
                        p.muted,
                        Align::Center,
                        cx,
                    );
                }
            }
        })
        .size_full();
        div()
            .id("desk-timeline")
            .when_some(self.trace.as_ref().filter(|_| !linked), |el, trace| {
                let sample = selected.unwrap_or_else(|| *trace.points.last().unwrap());
                let idx = trace.points.partition_point(|s| s.at < sample.at);
                el.stepper(idx as f64, (trace.points.len() - 1) as f64, cx, Self::step)
                    .aria_numeric_value_step(1.)
                    .aria_label(t!("study.local"))
                    .aria_value(format!("{}  {}", stamp(sample.at), self.price(sample.price)))
                    .aria_description(t!("desk.sync"))
                    .aria_keyshortcuts("ArrowLeft ArrowRight")
            })
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .when(self.trace.is_some(), |s| s.cursor(gpui_kit::CursorStyle::ResizeLeftRight))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                let point = this.inspect(e.position.x);
                if e.pressed_button == Some(MouseButton::Left)
                    && this.held.is_some()
                    && !e.modifiers.shift
                    && point.is_some()
                    && this.held != point
                {
                    this.held = point;
                    cx.notify();
                }
                // Keep a live pointer independent from the user's pin. A
                // temporary link on the same window must not overwrite it.
                if this.hover != point {
                    this.hover = point;
                    if this.held.is_none() {
                        cx.notify();
                    }
                }
                this.relay(e.modifiers.shift, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    w.focus(&this.focus, cx);
                    this.hover = this.inspect(e.position.x);
                    if !e.modifiers.shift {
                        if this.held.is_some() {
                            this.held = None;
                            this.hover = None;
                        } else {
                            this.held = this.hover;
                        }
                    }
                    this.relay(e.modifiers.shift, cx);
                    cx.notify();
                }),
            )
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.relay(false, cx);
                    if this.hover.take().is_some() && this.held.is_none() {
                        cx.notify();
                    }
                }
            }))
            .child(art)
    }
}

fn draw(
    data: &Trace,
    p: Palette,
    selected: Option<Sample>,
    phase: f32,
    stale: bool,
    linked: bool,
    g: &mut Plate,
) {
    let scale = Scale::new(data, g.w, g.h);
    let start = scale.point(if linked {
        selected.as_ref().unwrap_or(&data.points[0])
    } else {
        &data.points[0]
    });
    let end = scale.point(data.points.last().unwrap());
    let ink = if stale { p.faint } else { p.glow };
    let edge = if stale { p.faint } else { p.violet };
    let a = ui::ease_out(phase);
    for i in 0..=72 {
        let x = 6. + (g.w - 12.) * i as f32 / 72.;
        if i % 2 == 0 && !linked {
            g.fill(x, start.1, 2., 0.76, p.brass.opacity(0.52));
        }
        let major = i % 6 == 0;
        let h = if major { 4. } else { 1.9 };
        g.fill(x, g.h - h, 0.6, h, if major { p.faint } else { p.input });
    }
    let mut line = Vec::with_capacity(data.points.len());
    let pivot = if linked { selected.map_or(f32::INFINITY, |_| start.0) } else { 0. };
    for part in data.points.chunk_by(|_, s| !s.gap) {
        line.clear();
        line.extend(part.iter().map(|pt| scale.point(pt)));
        // A peer can lend us a time which falls inside a folded
        // bucket. Bend the visible line through the recovered reading.
        // A break splits parts, so no vertex ever fills a known gap.
        if let Some(pt) = selected.filter(|s| linked && !s.gap) {
            let i = part.partition_point(|p| p.at < pt.at);
            if i > 0 && i < part.len() && part[i].at != pt.at {
                line.insert(i, scale.point(&pt));
            }
        }
        let split = line.partition_point(|&(x, _)| x < pivot);
        if split > 0 {
            let last = (split + 1).min(line.len());
            surface(&line[..last], edge.opacity(0.43), ink.opacity(0.38), a * 0.79, g);
        }
        if split < line.len() {
            surface(&line[split..], edge, ink, a, g);
        }
    }
    if !linked {
        g.sparkle(start, 6., p.brass);
    } else if selected.is_some() {
        g.bloom(start, 17., p.brass.opacity(0.50));
        g.fill(
            start.0,
            g.h - 1.,
            g.w - start.0 - 6.,
            0.75,
            optics::gradient(90., p.brass.opacity(0.61), p.brass.alpha(0.04)),
        );
    }
    let ink = if linked && selected.is_none() { ink.opacity(0.43) } else { ink };
    g.bloom(end, 9., ink);
    g.dot(end, 2.9, ink);
    g.dot(end, 1.3, p.background);
    if let Some(point) = selected {
        let (x, y) = scale.point(&point);
        g.fill(x - 0.4, 0., 0.8, g.h, p.brass);
        let origin = if linked { x } else { 0. };
        g.fill(origin, y - 0.35, g.w - origin, 0.7, p.brass.opacity(0.38));
        g.sparkle((x, y), 7., p.brass);
        g.dot((x, y), 2.1, p.brass);
    }
}

/// Dim only the old observations. Split at a measured vertex so the
/// backdrop, the gap breaks and the axis ticks stay completely untouched.
fn surface(
    line: &[(f32, f32)],
    edge: gpui_kit::Hsla,
    ink: gpui_kit::Hsla,
    alpha: f32,
    g: &mut Plate,
) {
    if line.len() == 1 {
        g.dot(line[0], 1.6, ink);
        return;
    }
    let floor = g.h - 7.;
    for j in (1..=7).rev() {
        let depth = j as f32 / 7.;
        let layer = line.iter().map(|(x, y)| (*x + depth * 3.4, *y + (floor - *y) * depth * 0.84));
        g.stroke(
            layer,
            0.62,
            optics::gradient(90., edge.opacity(0.16 * alpha), ink.opacity(0.27 * alpha)),
        );
    }
    for &(x, y) in line.iter().step_by((line.len() / 93).max(1)) {
        let d = (g.h - y - 7.) * 0.84;
        g.stroke([(x, y), (x + 3.4, y + d)], 0.7, ink.opacity(0.21 * alpha));
    }
    g.stroke(line.iter().copied(), 4., ink.opacity(0.15 * alpha));
    g.stroke(line.iter().copied(), 1.42, optics::gradient(90., edge, ink));
}
