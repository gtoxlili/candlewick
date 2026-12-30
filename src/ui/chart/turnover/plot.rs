use super::*;
use gpui_kit::Point;

#[derive(Clone, Copy)]
pub(super) struct Scale {
    left: f32,
    width: f32,
    upper: f32,
    lower: f32,
    base: f32,
    mix: f32,
}

impl Scale {
    fn new(w: f32, h: f32, mix: f32) -> Self {
        let base = (h - 24.).max(64.);
        let area = (base - 32.).max(30.);
        Self {
            left: 17.,
            width: (w - if w > 735. { 126. } else { 108. }).max(1.),
            upper: 32. + area * 0.54,
            lower: 32. + area * 0.82,
            base,
            mix,
        }
    }
    fn x(self, r: &Record, i: usize, y: f32) -> f32 {
        let u = match &r.axis {
            Some(axis) => axis.edge(i, self.mix, y),
            None => i as f32 / r.rows.len() as f32,
        };
        self.left + self.width * u
    }
    fn pick(self, r: &Record, x: f32, y: f32) -> usize {
        let x = ((x - self.left) / self.width).clamp(0., 1.);
        let v = (y - self.upper) / (self.lower - self.upper);
        r.axis.as_ref().map_or_else(
            || ((x * r.rows.len() as f32) as usize).min(r.rows.len() - 1),
            |a| a.pick(x, v, self.mix),
        )
    }
    fn track(self, r: &Record, i: usize) -> impl DoubleEndedIterator<Item = (f32, f32)> + use<'_> {
        (0..=40).map(move |j| {
            let u = j as f32 / 40.;
            (self.x(r, i, u), self.upper + (self.lower - self.upper) * u)
        })
    }
    fn selection(self, g: &mut Plate, r: &Record, s: Span, ink: Hsla) {
        let a = s.first;
        let b = s.last + 1;
        let l = self.x(r, a, 0.);
        let right = self.x(r, b, 0.);
        let from = self.x(r, a, 1.);
        let to = self.x(r, b, 1.);
        g.fill(
            l,
            21.,
            right - l,
            self.upper - 21.,
            optics::gradient(180., ink.alpha(0.055), ink.alpha(0.14)),
        );
        g.fill(from, self.lower, to - from, self.base - self.lower, ink.opacity(0.12));
        if r.axis.is_some() {
            g.shape(self.track(r, a).chain(self.track(r, b).rev()), ink.opacity(0.18));
        }
        for i in [a, b] {
            let x = self.x(r, i, 0.);
            g.fill(x - 0.4, 21., 0.8, self.upper - 21., ink.opacity(0.63));
            if r.axis.is_some() {
                g.stroke(self.track(r, i), 1.25, ink.opacity(0.9));
                g.bloom((x, self.upper), 7., ink.opacity(0.61));
            }
            let x = self.x(r, i, 1.);
            g.fill(x - 0.4, self.lower, 0.8, self.base - self.lower, ink.opacity(0.72));
        }
        for (x, y, w) in [(l, 20., right - l), (from, self.base, to - from)] {
            g.fill(x, y, w.max(1.), 1.55, ink);
        }
    }
}

struct Painting {
    book: Rc<Record>,
    selection: Option<Span>,
    frozen: bool,
    texture: Prism,
    price_decimals: usize,
    interval: u32,
    offset: i64,
    unit: String,
    p: Palette,
}
impl Painting {
    fn clock(&self, i: usize) -> String {
        let rows = &self.book.rows;
        let t = rows[i].time;
        let span = rows.last().unwrap().time - rows[0].time;
        if self.interval >= 86400 {
            let at = crate::calendar::civil(t as i64 + self.offset);
            if span > 86400. * 320. {
                format!("{}/{}/{}", at.year, at.month, at.day)
            } else {
                format!("{}/{}", at.month, at.day)
            }
        } else {
            labels::candle_label(t, self.interval, 0)
        }
    }
    fn draw(&self, g: &mut Plate, s: Scale, cx: &mut gpui_kit::App) {
        let p = self.p;
        let r = &self.book;
        let n = r.rows.len();
        let selection = self.selection;
        let active = selection.map_or(r.whole, |block| r.reading(block));
        let right = s.left + s.width;
        let price_height = s.upper - 56.;
        let y = |price: f64| {
            let span = r.whole.high - r.whole.low;
            let t = if span > 0. { (r.whole.high - price) / span } else { 0.5 };
            36. + t as f32 * price_height
        };
        let edge = |g: &mut Plate, at, label: String, ink, cx: &mut gpui_kit::App| {
            g.fit((right + 11., at), label, (11., g.w - right - 17.), ink, Align::Start, cx);
        };
        let value = |v| format::price(v, self.price_decimals);
        if let Some(axis) = &r.axis {
            let h = s.lower - s.upper;
            let bounds = g.rect(s.left, s.upper, s.width, h);
            let mut field = Plate { bounds, window: g.window, w: s.width, h };
            self.texture.turnover(&mut field, axis.clone(), p.dark, s.mix);
        } else {
            let reason = if r.whole.amount == Some(0.) {
                t!("chart.turnover.zero")
            } else {
                t!("chart.turnover.incomplete")
            };
            g.fit(
                (s.left + s.width * 0.5, (s.lower + s.upper) * 0.5),
                reason,
                (12., s.width - 8.),
                p.muted,
                Align::Center,
                cx,
            );
        }
        if let Some(block) = selection {
            s.selection(g, r, block, if self.frozen { p.glow } else { p.foreground });
        }
        // The upper rule may be read as percentages only after unfolding.
        if s.mix >= 0.999 {
            for i in 0..=20 {
                let x = s.left + s.width * i as f32 / 20.;
                let major = i % 5 == 0;
                let h = if major { 6. } else { 2.5 };
                g.fill(x - 0.42, 21. - h, 0.84, h, if major { p.muted } else { p.faint });
                if major {
                    let align = if i == 20 {
                        Align::End
                    } else if i == 0 {
                        Align::Start
                    } else {
                        Align::Center
                    };
                    g.label((x, 8.), format!("{}%", i * 5), 10.5, p.muted, align, cx);
                    g.fill(x - 0.4, 23., 0.8, s.upper - 23., p.border);
                }
            }
        } else if s.mix == 0. {
            for i in (0..n).step_by(n.div_ceil(180)) {
                let x = s.x(r, i, 0.);
                g.fill(x, 18., 0.7, 3., p.faint);
            }
        }
        let title =
            if s.mix == 0. { t!("chart.turnover.equal") } else { t!("chart.turnover.axis") };
        edge(g, 10., title.into(), p.glow, cx);
        let count = if r.whole.high == r.whole.low {
            0
        } else if price_height > 125. {
            4
        } else {
            2
        };
        for i in 0..=count {
            let rate = r.whole.high
                - (r.whole.high - r.whole.low) * f64::from(i) / f64::from(count.max(1));
            let yy = y(rate);
            g.fill(s.left, yy, s.width, 0.7, p.border);
            edge(g, yy, value(rate), p.muted, cx);
        }
        let base = s.base;
        let available = (base - s.lower - 7.).max(4.);
        let maximum = r.top.and_then(|i| r.rows[i].turnover.amount());
        for line in [s.upper, s.lower, base] {
            g.fill(s.left, line, s.width, 0.82, p.input);
        }
        for (i, c) in r.rows.iter().enumerate() {
            let on = selection.is_none_or(|s| s.has(i));
            let fade = if on { 1. } else { 0.48 };
            // No minimum notional width. A zero-turnover bar is still
            // present on the lower ruler, and in the equal-interval view.
            let a = s.x(r, i, 0.);
            let b = s.x(r, i + 1, 0.);
            let width = b - a;
            let center = (a + b) * 0.5;
            let share =
                r.axis.as_ref().map_or(p.muted, |v| if v.above_mean(i) { p.brass } else { p.glow });
            if width > 0.0001 {
                let ink = if c.close > c.open {
                    p.up
                } else if c.close < c.open {
                    p.down
                } else {
                    p.muted
                };
                let high = y(c.high);
                let low = y(c.low);
                let body = y(c.open.max(c.close));
                let hem = y(c.open.min(c.close));
                let wick = width.min(1.09);
                let strength = ink.opacity(fade);
                let depth = (hem - body).max(1.);
                // The full support of the solid is the exact notional
                // interval. Neither a fixed gutter nor a minimum bar width
                // can turn a small transaction into a larger one.
                let body_width = width * 0.946;
                let x = center - body_width * 0.5;
                let edge = (body_width * 0.085).min(0.81);
                let close = y(c.close);
                let key = if on && selection.is_some() { 0.22 } else { 0.056 };
                g.fill(
                    x,
                    hem,
                    body_width,
                    s.upper - hem,
                    optics::gradient(180., strength.alpha(0.), strength.opacity(key)),
                );
                g.fill(center - wick * 0.5, high, wick, body - high, strength);
                g.fill(center - wick * 0.5, hem, wick, low - hem, strength);
                if body_width > 5. && depth >= 4. {
                    g.fill(
                        x,
                        body,
                        body_width,
                        depth,
                        optics::gradient(155., strength.opacity(0.73), strength.opacity(0.22)),
                    );
                    g.fill(
                        x,
                        body,
                        body_width * 0.54,
                        depth,
                        optics::gradient(
                            90.,
                            p.foreground.opacity(0.12 * fade),
                            strength.alpha(0.),
                        ),
                    );
                    g.fill(x, body, edge, depth, strength.opacity(0.86));
                    g.fill(x + body_width - edge, body, edge, depth, strength.opacity(0.69));
                    g.fill(x, body, body_width, 0.77, strength.opacity(0.69));
                    g.fill(x, hem - 0.77, body_width, 0.77, strength.opacity(0.69));
                    g.fill(x, close - 0.55, body_width, 1.1, strength);
                    if body_width > 16. {
                        g.fill(
                            x + 1.,
                            body + 1.,
                            body_width - 2.,
                            depth - 2.,
                            optics::gradient(180., strength.opacity(0.28), strength.alpha(0.)),
                        );
                        let rail = depth.min(8.) * 0.49;
                        for edge in [x, x + body_width - 1.4] {
                            g.fill(edge, body, 1.4, rail, strength);
                            g.fill(edge, hem - rail, 1.4, rail, strength);
                        }
                        g.dot((center, close), 1.55, strength);
                        g.bloom((center, close), 9., strength.opacity(0.38));
                    }
                } else {
                    g.fill(x, body, body_width, depth, strength.opacity(0.93));
                }
                if on && selection.is_some() {
                    g.fill(center - 0.45, low, 0.9, s.upper - low, strength.opacity(0.51));
                    g.dot((center, s.upper), 1.6, strength);
                }
                g.fill(a, s.upper - 1., width, 1.35, share.opacity(0.61 * fade));
            }
            let a = s.x(r, i, 1.);
            let b = s.x(r, i + 1, 1.);
            let center = (a + b) * 0.5;
            let w = (b - a) - (0.13 * (b - a)).min(1.95);
            let x = center - w * 0.5;
            if r.gap_at(i) {
                g.fill(a - 1., s.lower + 1., 2., base - s.lower - 1., p.amber.opacity(0.93));
            }
            match c.turnover.amount() {
                Some(0.) => g.fill(x, base - 1., w, 1., p.muted.opacity(fade)),
                Some(amount) => {
                    let h = (amount / maximum.unwrap_or(amount)) as f32 * available;
                    let ink = share.opacity(fade);
                    g.fill(
                        x,
                        base - h,
                        w,
                        h,
                        optics::gradient(180., ink.opacity(0.76), ink.opacity(0.23)),
                    );
                    g.fill(x, base - h, w, h.min(1.2), ink);
                    if on && selection.is_some() {
                        g.fill(center - 0.33, s.lower, 0.66, base - h - s.lower, ink.opacity(0.49));
                    }
                }
                None => {
                    let r = (w * 0.38).min(4.);
                    for d in [-1., 1.] {
                        g.stroke(
                            [(center - d * r, base - 6. - r), (center + d * r, base - 6. + r)],
                            1.,
                            p.amber,
                        );
                    }
                }
            }
        }
        if let Some(rate) = active.vwap() {
            let v = y(rate);
            let block = selection.unwrap_or_else(|| r.all());
            let l = s.x(r, block.first, 0.);
            let end = s.x(r, block.last + 1, 0.);
            let mut x = l;
            while x < end {
                let dash = (end - x).min(5.5);
                g.fill(x, v - 0.94, dash, 1.88, p.background.opacity(0.73));
                g.fill(x, v - 0.48, dash, 0.96, p.violet);
                x += 9.;
            }
            g.dot((end, v), 2.2, p.violet);
        }
        let slots = ((s.width / 118.).floor() as usize + 1).clamp(2, 9).min(n);
        for tick in 0..slots {
            let i = tick * (n - 1) / (slots - 1).max(1);
            let x = (s.x(r, i, 1.) + s.x(r, i + 1, 1.)) * 0.5;
            let (x_label, alignment) = if tick == 0 {
                (s.left, Align::Start)
            } else if tick == slots - 1 {
                (right, Align::End)
            } else {
                (x, Align::Center)
            };
            g.fill(x, base + 1., 0.8, 3., p.faint);
            g.fit(
                (x_label, base + 12.),
                self.clock(i),
                (10.5, s.width / slots as f32 - 5.),
                p.muted,
                alignment,
                cx,
            );
        }
        let mid = (s.lower + s.upper) * 0.5;
        if r.axis.is_some() {
            for (text, ink, dy) in [
                (t!("chart.turnover.above"), p.brass, -10.),
                (t!("chart.turnover.below"), p.glow, 10.),
            ] {
                g.fill(right + 8., mid + dy - 3., 2.3, 7., ink);
                g.fit(
                    (right + 15., mid + dy),
                    text,
                    (10.5, g.w - right - 21.),
                    ink,
                    Align::Start,
                    cx,
                );
            }
        }
        edge(g, s.lower + 9., self.unit.clone(), p.muted, cx);
        if let Some(max) = maximum {
            edge(g, (s.lower + 25.).min(base - 2.), format::compact(max), p.foreground, cx);
        }
        edge(g, base + 12., t!("chart.turnover.equal").into(), p.muted, cx);
    }
}

impl Panel {
    fn hit(&self, point: Point<Pixels>) -> Option<usize> {
        let (bounds, geometry) = self.pose.get()?;
        let x = f32::from(point.x - bounds.left());
        let y = f32::from(point.y - bounds.top());
        if !self.pressed && (x < geometry.left || x > geometry.left + geometry.width) {
            return None;
        }
        Some(geometry.pick(&self.record, x, y))
    }
    fn down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        let Some(i) = self.hit(e.position) else {
            return;
        };
        if e.click_count >= 2 {
            self.pin(i, i, cx);
            self.locate(cx);
            return;
        }
        let anchor = if e.modifiers.shift { self.from.unwrap_or(i) } else { i };
        self.pin(anchor, i, cx);
        self.pressed = true;
    }
    fn moved(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.pressed = false;
        }
        let i = self.hit(e.position);
        if self.pressed {
            if let Some(i) = i
                && self.to != Some(i)
            {
                self.to = Some(i);
                cx.notify();
            }
        } else if self.hover != i && self.from.is_none() {
            self.hover = i;
            cx.notify();
        }
    }
    pub(super) fn plot(
        &self,
        p: Palette,
        mix: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let pose = self.pose.clone();
        let art = Painting {
            book: self.record.clone(),
            selection: self.current(),
            frozen: self.from.is_some(),
            texture: self.bridge.clone(),
            price_decimals: format::decimals(
                self.record.whole.close,
                self.source.instrument.decimals,
            ),
            interval: self.source.interval,
            offset: self.source.offset,
            unit: self.source.unit.clone(),
            p,
        };
        div()
            .id("turnover-plot")
            .test_support()
            .flex_1()
            .min_h_0()
            .relative()
            .cursor(gpui_kit::CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| this.clear(cx)))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.pressed = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.pressed = false))
            .on_hover(cx.listener(|this, active: &bool, _, cx| {
                if !active && this.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .child(
                optics::plate(move |g, cx| {
                    let scale = Scale::new(g.w, g.h, mix);
                    pose.set(Some((g.bounds, scale)));
                    art.draw(g, scale, cx);
                })
                .absolute()
                .inset_0(),
            )
    }
}
