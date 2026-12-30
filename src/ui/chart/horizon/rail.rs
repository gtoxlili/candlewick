//! Two aligned rulers. Endpoints on the original series above, changes
//! over the selected number of observations below the same midpoint.
use super::*;

#[derive(Clone, Copy)]
struct Rail {
    left: f32,
    step: f32,
    middle: f32,
    n: usize,
}
impl Rail {
    fn new(w: f32, h: f32, n: usize) -> Self {
        let label = if w < 740. { 72. } else { 102. };
        let right = if w < 740. { 21. } else { 32. };
        Self {
            left: label,
            step: (w - label - right).max(1.) / n as f32,
            middle: (h - 15.) * 0.5,
            n,
        }
    }
    fn x(self, i: usize) -> f32 {
        self.left + (i as f32 + 0.5) * self.step
    }
    /// When a single endpoint is fixed, each result sits directly
    /// under the other quote. For equal spans use the midpoint.
    fn map(self, p: Pair, line: Line) -> f32 {
        match line {
            Line::From(_) => self.x(p.to),
            Line::Span(_) => (self.x(p.from) + self.x(p.to)) * 0.5,
            Line::To(_) => self.x(p.from),
        }
    }
    fn nearest(self, x: f32, line: Line) -> Pair {
        line.nearest(self.n, x, |q| self.map(q, line))
    }
    fn index(self, x: f32) -> usize {
        let q = ((x - self.left) / self.step).floor();
        (q as usize).min(self.n - 1)
    }
}

struct RailView {
    quote: Rc<Record>,
    pair: Pair,
    line: Line,
    label: [String; 2],
    period: u32,
    offset: i64,
}

impl RailView {
    fn time(&self, i: usize) -> String {
        let t = self.quote.bars[i].time;
        if self.period >= 86_400 {
            let c = crate::calendar::civil(t as i64 + self.offset);
            return format!("{}/{}", c.month, c.day);
        }
        let day = crate::calendar::local(t as i64);
        if self.period >= 3600 {
            format!("{}/{} {:02}:{:02}", day.month, day.day, day.hour, day.minute)
        } else if self.period >= 60 {
            format!("{:02}:{:02}", day.hour, day.minute)
        } else {
            format!("{:02}:{:02}:{:02}", day.hour, day.minute, day.second)
        }
    }

    fn draw(&self, g: &mut Plate, p: Palette, cx: &mut gpui_kit::App) {
        let r = &self.quote;
        let n = r.bars.len();
        let rail = Rail::new(g.w, g.h, n);
        let mid = rail.middle;
        let col = rail.left - 12.;
        let valid = r.valid(self.pair);
        let w = g.w;
        let shade = if p.dark { 0.26 } else { 0.16 };
        let width = (rail.step * 0.68).clamp(0.8, 11.);
        let a = rail.x(self.pair.from);
        let b = rail.x(self.pair.to);
        let center = rail.map(self.pair, self.line);
        let (low, high) = r
            .bars
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q.close), h.max(q.close)));
        let y = |v: f64| {
            if high > low {
                5. + (mid - 12.) * ((high - v) / (high - low)) as f32
            } else {
                mid * 0.5
            }
        };
        let bottom = 2. * mid;
        let z = 1.5 * mid;
        let max = r.cut(self.line).map(|q| r.rate(q).abs()).fold(0., f64::max).max(1e-16);
        let spread = |v: f64| z - (v / max) as f32 * (0.5 * mid - 7.);
        let tone = p.brass;
        let point = |index: usize| (rail.x(index), y(r.bars[index].close));
        let axis = |g: &mut Plate, at: f32, ink: gpui_kit::Hsla| {
            g.fill(rail.x(0), at, rail.x(n - 1) - rail.x(0), 0.86, ink);
        };
        axis(g, mid, p.border);
        if valid {
            axis(g, z, p.faint.opacity(0.41));
        }
        g.fill(
            a,
            1.,
            b - a,
            mid - 1.,
            optics::gradient(180., tone.alpha(0.02), tone.alpha(shade * 0.78)),
        );
        g.shape([(a, mid), (b, mid), (center, z)], tone.alpha(shade * 0.35));
        g.stroke([(a, mid), (center, z), (b, mid)], 0.88, tone.opacity(0.63));
        let steps = ((g.w - rail.left) / 95.).floor().clamp(3., 10.) as usize;
        let steps = steps.min(n - 1);
        for s in 0..=steps {
            let i = (s * (n - 1) + steps / 2) / steps;
            let x = rail.x(i);
            g.fill(x - 0.38, 3., 0.76, bottom - 4., p.border);
            let label = self.time(i);
            let center = x.clamp(39., w - 38.);
            g.fit((center, bottom + 7.), label, (10.5, 75.), p.muted, Align::Center, cx);
        }
        let indices: Vec<_> = (0..n).collect();
        for run in indices.chunk_by(|a, b| r.runs[*a] == r.runs[*b]) {
            if run[0] > 0 {
                let x = rail.x(run[0]) - rail.step * 0.5;
                let ink = if run[0] > self.pair.from && run[0] <= self.pair.to {
                    tone
                } else {
                    p.muted.opacity(0.69)
                };
                for k in [-1.8, 1.8] {
                    g.stroke([(x + k - 1.7, mid + 3.4), (x + k + 1.7, mid - 3.4)], 1.25, ink);
                }
                g.fill(x - 0.5, 1., 1., mid - 7., ink.opacity(0.6));
            }
            if run.len() > 1 {
                g.stroke(run.iter().copied().map(point), 3.3, p.glow.alpha(0.147));
                g.stroke(run.iter().copied().map(point), 1.25, p.glow.opacity(0.86));
            } else {
                g.dot(point(run[0]), 1.82, p.glow);
            }
        }
        if valid {
            g.stroke((self.pair.from..=self.pair.to).map(point), 1.85, tone);
        }
        for (i, tone) in [(self.pair.from, p.brass), (self.pair.to, p.glow)] {
            let pt = point(i);
            g.fill(pt.0 - 0.48, pt.1, 0.96, mid - pt.1, tone);
            g.bloom(pt, 7., tone.opacity(0.76));
            g.dot(pt, 3.4, tone);
            g.dot(pt, 1.7, p.plot);
        }
        if valid {
            for q in r.cut(self.line) {
                let delta = r.rate(q);
                let x = rail.map(q, self.line);
                let edge = spread(delta);
                let ink = if q == self.pair { tone } else { p.measured(delta) };
                g.fill(
                    x - width * 0.5,
                    z.min(edge),
                    width,
                    (z - edge).abs().max(1.),
                    ink.opacity(if q == self.pair { 1. } else { 0.73 }),
                );
                g.fill(x - width * 0.5, edge - 0.6, width, 1.2, ink);
            }
            let tip = spread(r.rate(self.pair));
            g.fill(center - 0.53, mid, 1.06, bottom - mid, tone.opacity(0.76));
            g.sparkle((center, tip), 4.8, tone);
        } else {
            g.fit(
                (center.clamp(rail.left + 76., (g.w - 87.).max(rail.left + 76.)), z + 6.),
                t!("chart.horizon.incomplete"),
                (11.5, 146.),
                tone,
                Align::Center,
                cx,
            );
        }
        for (i, header) in self.label.iter().enumerate() {
            g.fit(
                (col, mid * (0.5 + i as f32)),
                header.clone(),
                (11., col - 4.),
                p.muted,
                Align::End,
                cx,
            );
        }
    }
}

impl Panel {
    fn rail_hit(&self, pos: Point<Pixels>) -> Option<(Rail, f32, f32)> {
        let r = self.source.record.as_ref()?;
        let b = self.strip.get();
        let rail = Rail::new(f32::from(b.size.width), f32::from(b.size.height), r.bars.len());
        Some((rail, f32::from(pos.x - b.left()), f32::from(pos.y - b.top())))
    }
    fn rail_down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        let (Some((rail, x, y)), Some(p)) =
            (self.rail_hit(e.position), self.rejected.or(self.selected))
        else {
            return;
        };
        if x < rail.left {
            return;
        }
        if y < rail.middle {
            let i = rail.index(x);
            // Drag an existing end, or start a fresh pair elsewhere.
            let a = if i == p.to {
                p.from
            } else if i == p.from {
                p.to
            } else {
                i
            };
            self.drag = Some(Drag::Start(a));
            self.locked = true;
            cx.notify();
        } else {
            let line = self.axis.through(p);
            self.drag = Some(Drag::Strip(line));
            self.pick(rail.nearest(x, line), true, cx);
        }
    }
    fn rail_moved(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((rail, x, y)) = self.rail_hit(e.position) else {
            return;
        };
        if e.pressed_button == Some(MouseButton::Left) {
            match self.drag {
                Some(Drag::Start(a)) => {
                    let b = rail.index(x);
                    self.pick(Pair { from: a.min(b), to: b.max(a) }, true, cx);
                }
                Some(Drag::Strip(line)) => self.pick(rail.nearest(x, line), true, cx),
                _ => (),
            }
        } else if !self.locked
            && y >= rail.middle
            && x >= rail.left
            && let Some(p) = self.selected
        {
            self.pick(rail.nearest(x, self.axis.through(p)), false, cx);
        }
    }

    pub(super) fn rail(
        &self,
        r: Rc<Record>,
        pair: Pair,
        p: Palette,
        h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = RailView {
            quote: r,
            pair,
            line: self.axis.through(pair),
            period: self.source.interval,
            offset: self.source.offset,
            label: [
                if self.source.nav() { t!("rewind.nav") } else { t!("rewind.price") }.into(),
                if self.rejected.is_some() {
                    "—".into()
                } else {
                    match self.axis {
                        Axis::Span => self.source.length(pair.span()),
                        Axis::From => "A →".into(),
                        Axis::To => "→ B".into(),
                    }
                },
            ],
        };
        let bounds = self.strip.clone();
        div()
            .id("horizon-rail")
            .test_support()
            .w_full()
            .h(px(h))
            .flex_shrink_0()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::rail_down))
            .on_mouse_move(cx.listener(Self::rail_moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::up_button))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::up_button))
            .child(
                optics::plate(move |g, cx| {
                    bounds.set(g.bounds);
                    view.draw(g, p, cx)
                })
                .size_full(),
            )
    }
}
