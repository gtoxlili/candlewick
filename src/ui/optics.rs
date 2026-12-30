//! Drawing primitives shared by the little window and the full desk.
//!
//! Coordinates are logical pixels in a local plate. The plate is drawn onto
//! the current GPUI scene; we never generate a bitmap for a changing price.

mod numeral;

use std::time::Instant;

use gpui_kit::{
    App, Background, Bounds, BoxShadow, ContentMask, Hsla, IntoElement, PathBuilder, Pixels, Point,
    Styled, Window, canvas, fill, linear_color_stop, linear_gradient, point, px, quad, size,
    transparent_black,
};

pub fn text_width(window: &Window, text: impl Into<gpui_kit::SharedString>, size: f32) -> f32 {
    let text = text.into();
    let run = gpui_kit::TextRun {
        len: text.len(),
        font: gpui_kit::Font {
            features: crate::ui::tabular_features(),
            ..window.text_style().font()
        },
        color: gpui_kit::white(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().shape_line(text, px(size), &[run], None).width)
}

/// All motion uses the same time source as a GPUI test's frame clock. A
/// finished reveal makes no further frame requests.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Reveal(Instant);

impl Reveal {
    pub fn start(cx: &App) -> Self {
        Self(cx.background_executor().now())
    }

    /// Input handlers may sample a moving pose, but have no current view
    /// in GPUI's render stack. They must not request an animation frame.
    pub fn sample(self, ms: f32, cx: &App) -> f32 {
        if cx.reduce_motion() {
            return 1.;
        }
        let elapsed = cx.background_executor().now().saturating_duration_since(self.0);
        (elapsed.as_secs_f32() * 1000. / ms).min(1.)
    }

    pub fn phase(self, ms: f32, window: &Window, cx: &App) -> f32 {
        let t = self.sample(ms, cx);
        if t < 1. {
            window.request_animation_frame();
        }
        t
    }
}

#[derive(Clone, Copy)]
pub struct Tween {
    from: f32,
    pub target: f32,
    duration: f32,
    started: Reveal,
}

impl Tween {
    pub fn new(from: f32, target: f32, duration: f32, cx: &App) -> Self {
        Self { from, target, duration, started: Reveal::start(cx) }
    }
    pub fn fixed(value: f32, cx: &App) -> Self {
        Self::new(value, value, 1., cx)
    }
    fn at(self, t: f32) -> f32 {
        self.from + (self.target - self.from) * t * t * (3. - 2. * t)
    }
    pub fn sample(self, cx: &App) -> f32 {
        self.at(self.started.sample(self.duration, cx))
    }
    pub fn frame(self, w: &Window, cx: &App) -> f32 {
        if self.from == self.target {
            return self.target;
        }
        self.at(self.started.phase(self.duration, w, cx))
    }
    pub fn to(&mut self, target: f32, duration: f32, cx: &App) {
        if self.target != target {
            *self = Self::new(self.sample(cx), target, duration, cx);
        }
    }
}

pub fn gradient(degrees: f32, a: Hsla, b: Hsla) -> Background {
    linear_gradient(degrees, linear_color_stop(a, 0.), linear_color_stop(b, 1.))
}

pub type XY = (f32, f32);

pub struct Plate<'a> {
    pub window: &'a mut Window,
    pub bounds: Bounds<Pixels>,
    pub w: f32,
    pub h: f32,
}

pub fn plate(paint: impl FnOnce(&mut Plate, &mut App) + 'static) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w > 0. && h > 0. {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    paint(&mut Plate { window, bounds, w, h }, cx);
                });
            }
        },
    )
}

impl Plate<'_> {
    pub fn at(&self, (x, y): XY) -> Point<Pixels> {
        self.bounds.origin + point(px(x), px(y))
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(self.at((x, y)), size(px(w.max(0.)), px(h.max(0.))))
    }

    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, color: impl Into<Background>) {
        if w > 0. && h > 0. {
            self.window.paint_quad(fill(self.rect(x, y, w, h), color));
        }
    }

    pub fn dot(&mut self, (x, y): XY, r: f32, color: Hsla) {
        self.window.paint_quad(quad(
            self.rect(x - r, y - r, r * 2., r * 2.),
            px(r),
            color,
            px(0.),
            transparent_black(),
            Default::default(),
        ));
    }

    pub fn bloom(&mut self, (x, y): XY, radius: f32, color: Hsla) {
        let r = radius * 0.55;
        self.window.paint_drop_shadows(
            self.rect(x - r, y - r, r * 2., r * 2.),
            px(r).into(),
            &[BoxShadow::new(px(0.), px(0.), color).blur_radius(px(radius))],
        );
    }

    pub fn stroke(
        &mut self,
        points: impl IntoIterator<Item = XY>,
        width: f32,
        color: impl Into<Background>,
    ) {
        let mut points = points.into_iter();
        let Some(first) = points.next() else { return };
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(self.at(first));
        for pos in points {
            path.line_to(self.at(pos));
        }
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    pub fn shape(&mut self, points: impl IntoIterator<Item = XY>, color: impl Into<Background>) {
        let mut points = points.into_iter();
        let Some(first) = points.next() else { return };
        let mut path = PathBuilder::fill();
        path.move_to(self.at(first));
        for pos in points {
            path.line_to(self.at(pos));
        }
        path.close();
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    pub fn arc(&mut self, center: XY, radius: f32, angles: XY, width: f32, color: Hsla) {
        let n = ((angles.1 - angles.0).abs() * radius * 0.36).ceil().clamp(4., 150.) as i32;
        self.stroke(
            (0..=n).map(|i| {
                let angle = angles.0 + (angles.1 - angles.0) * i as f32 / n as f32;
                polar(center, radius, angle)
            }),
            width,
            color,
        );
    }

    pub fn sparkle(&mut self, (x, y): XY, r: f32, color: Hsla) {
        self.bloom((x, y), r * 1.4, color.opacity(0.54));
        let d = r * 0.14;
        self.shape(
            [
                (x - r * 1.25, y),
                (x - d, y - d),
                (x, y - r),
                (x + d, y - d),
                (x + r * 1.25, y),
                (x + d, y + d),
                (x, y + r),
                (x - d, y + d),
            ],
            color,
        );
    }
}

pub fn polar((x, y): XY, radius: f32, angle: f32) -> XY {
    let (s, c) = angle.sin_cos();
    (x + radius * c, y + radius * s)
}

/// Small-size drawing of the open loop and wick. Keep the aperture open
/// down to the size of a native menu glyph.
pub fn mark(size: f32, p: super::theme::Palette) -> impl IntoElement + Styled {
    plate(move |g, _| {
        let s = g.h;
        let c = (s * 0.5, s * 0.5);
        for i in 0..4 {
            let a = i as f32 / 3.;
            let color = super::mix_color(p.glow, p.violet, f64::from(a));
            g.stroke(
                (0..=40).map(|k| {
                    let theta = 0.64 + k as f32 / 40. * 4.99;
                    let r = s * (0.362 + 0.066 * (theta * 1.52 + 0.4).cos() * (a * 2. - 1.));
                    polar(c, r, theta + a * 0.08)
                }),
                (s * 0.047).max(0.75),
                color,
            );
        }
        g.fill(c.0 - s * 0.031, c.1 - s * 0.214, (s * 0.062).max(1.), s * 0.45, p.brass);
        g.fill(c.0 - s * 0.078, c.1 - s * 0.091, s * 0.156, s * 0.22, p.brass);
        g.sparkle(
            (c.0, c.1 - s * 0.107),
            s * 0.104,
            if p.dark { gpui_kit::white() } else { p.amber },
        );
    })
    .size(px(size))
}

/// Edge-light from two sides, and a fine etched field around a focal point.
/// It is deliberately stationary, so a traveling point can only be a price
/// or the user's pointer.
pub fn ground(p: super::theme::Palette, center: XY) -> impl IntoElement + Styled {
    plate(move |g, _| {
        let (x, y) = (g.w * center.0, g.h * center.1);
        let r = g.w.min(g.h).min(690.);
        g.bloom((x, y), r * 0.47, p.glow.alpha(if p.dark { 0.16 } else { 0.14 }));
        g.bloom(
            (x - r * 0.26, y + r * 0.32),
            r * 0.42,
            p.violet.alpha(if p.dark { 0.11 } else { 0.08 }),
        );
        g.fill(0., 0., g.w, 1., gradient(90., p.rim, p.rim.alpha(0.)));
        g.fill(0., 0., 1., g.h, gradient(180., p.rim.opacity(0.55), p.rim.alpha(0.)));
    })
}

#[derive(Clone, Copy)]
pub enum Align {
    Start,
    Center,
    End,
}

/// A single numeric column, using the exact inner width after flex layout.
pub fn numeric_line(text: String, ink: Hsla, size: f32, align: Align) -> impl IntoElement + Styled {
    plate(move |g, cx| {
        let x = match align {
            Align::Start => 0.,
            Align::Center => g.w * 0.5,
            Align::End => g.w,
        };
        g.numeral((x, g.h * 0.5), text, (size, g.w), ink, align, cx);
    })
    .w_full()
    .h(px(size + 5.))
}

enum Overflow {
    Ellipsis,
    Measurement,
}

impl Plate<'_> {
    pub fn label(
        &mut self,
        at: XY,
        text: impl Into<gpui_kit::SharedString>,
        font_size: f32,
        ink: Hsla,
        align: Align,
        cx: &mut App,
    ) -> f32 {
        self.fit(at, text, (font_size, f32::INFINITY), ink, align, cx)
    }

    /// Measure with the window's real fallback fonts and tabular digits.
    /// Reserve the ellipsis only for a line that actually needs it.
    pub fn fit(
        &mut self,
        at: XY,
        text: impl Into<gpui_kit::SharedString>,
        (size, limit): (f32, f32),
        ink: Hsla,
        align: Align,
        cx: &mut App,
    ) -> f32 {
        self.typeset(at, text.into(), (size, limit, Overflow::Ellipsis), ink, align, cx)
    }

    /// Keep the order of magnitude visible even in the last narrow column.
    pub fn numeral(
        &mut self,
        at: XY,
        text: impl Into<gpui_kit::SharedString>,
        (size, limit): (f32, f32),
        ink: Hsla,
        align: Align,
        cx: &mut App,
    ) -> f32 {
        self.typeset(at, text.into(), (size, limit, Overflow::Measurement), ink, align, cx)
    }

    fn typeset(
        &mut self,
        at: XY,
        text: gpui_kit::SharedString,
        (mut font_size, limit, overflow): (f32, f32, Overflow),
        ink: Hsla,
        align: Align,
        cx: &mut App,
    ) -> f32 {
        let shape = |word: gpui_kit::SharedString, size: f32| {
            let run = gpui_kit::TextRun {
                len: word.len(),
                font: gpui_kit::Font {
                    features: crate::ui::tabular_features(),
                    ..self.window.text_style().font()
                },
                color: ink,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            self.window.text_system().shape_line(word, px(size), &[run], None)
        };
        let mut line = shape(text.clone(), font_size);
        if limit > 0. && line.width > px(limit) {
            // Optical sizing and fallback glyph advances are not quite
            // linear. Remeasure after fitting: a fractional overrun must
            // not turn the last digit of a price into an ellipsis.
            for _ in 0..2 {
                if font_size <= 9.5 || line.width <= px(limit) {
                    break;
                }
                font_size = (font_size * (limit - 0.75) / f32::from(line.width)).max(9.5);
                line = shape(text.clone(), font_size);
            }
            if line.width > px(limit) && font_size > 9.5 {
                font_size = 9.5;
                line = shape(text.clone(), font_size);
            }
            if line.width > px(limit + 0.2) && matches!(overflow, Overflow::Measurement) {
                let shorter = numeral::shorter(&text, |candidate| {
                    shape(candidate.to_owned().into(), font_size).width <= px(limit)
                });
                // Too narrow even for scientific notation. Hide it rather
                // than showing a partial amount.
                let Some(shorter) = shorter else { return 0. };
                line = shape(shorter.into(), font_size);
            } else if line.width > px(limit + 0.2) {
                let ellipsis = shape("…".into(), font_size);
                if ellipsis.width > px(limit) {
                    return 0.;
                }
                let end = line.index_for_x(px(limit) - ellipsis.width).unwrap_or(0);
                if let Some(head) = text.get(..end) {
                    line = shape(format!("{head}…").into(), font_size);
                }
            }
        }
        let width = f32::from(line.width);
        let x = at.0
            - match align {
                Align::Start => 0.,
                Align::Center => width * 0.5,
                Align::End => width,
            };
        let height = font_size + 3.;
        #[cfg(feature = "test-support")]
        {
            let rect = Bounds::new(self.at((x, at.1 - height * 0.5)), size(line.width, px(height)));
            super::testing::studio::capture::label(
                self.window,
                &line,
                rect,
                font_size,
                line.text != text,
            );
        }
        let _ = line.paint(
            self.at((x, at.1 - height * 0.5)),
            px(height),
            gpui_kit::TextAlign::Left,
            None,
            self.window,
            cx,
        );
        width
    }
}

/// Fit the centres of a column of labels, preserving their order, with
/// minimum squared displacement. Removing the separation transforms the
/// problem to isotonic regression. Pool neighbouring groups that overlap.
pub fn layout_labels(heights: &[f32], min: f32, max: f32, space: f32) -> Vec<f32> {
    if heights.is_empty() {
        return Vec::new();
    }
    let mut order: Vec<_> = (0..heights.len()).collect();
    order.sort_by(|&i, &j| heights[i].total_cmp(&heights[j]));
    let intervals = (heights.len() - 1) as f32;
    let gap = space.min((max - min).max(0.) / intervals.max(1.));
    let mut groups: Vec<(f32, usize)> = Vec::with_capacity(heights.len());
    for (rank, &i) in order.iter().enumerate() {
        let mut y = heights[i] - rank as f32 * gap;
        let mut count = 1;
        while let Some(&(prev, n)) = groups.last() {
            if prev <= y {
                break;
            }
            groups.pop();
            y = (prev * n as f32 + y * count as f32) / (n + count) as f32;
            count += n;
        }
        groups.push((y, count));
    }
    let mut out = vec![0.; heights.len()];
    let mut rank = 0;
    for (y, n) in groups {
        let base = y.clamp(min, (max - gap * intervals).max(min));
        for _ in 0..n {
            out[order[rank]] = base + gap * rank as f32;
            rank += 1;
        }
    }
    out
}

/// Pocket-sized versions use the very same cut as the full instrument.
/// At this scale a deliberate outline survives where a mesh would not.
pub fn emblem(
    cut: candlewick_prism::Cut,
    p: super::theme::Palette,
    size: f32,
) -> impl IntoElement + Styled {
    use candlewick_prism::{Form::*, Profile::*};
    use std::f32::consts::{PI, TAU};
    let tint = match cut.form() {
        Exchange => match cut.profile() {
            Hourglass => p.glow,
            Doublet => p.violet,
            Fins => p.mint,
            _ => p.glow,
        },
        Metal => p.brass,
        Equity => p.mint,
        Fund => p.series[5],
        Index => p.series[2],
        Pool => p.series[5],
        Basket => p.violet,
    };
    plate(move |g, _| {
        let c = (g.w * 0.5, g.h * 0.5);
        let r = g.h * 0.421;
        let v = |x: f32, y: f32| (c.0 + x * r, c.1 + y * r);
        let dot = |g: &mut Plate| g.dot(c, 1.31, tint);
        g.bloom(c, r * 1.15, tint.opacity(0.22));
        match cut.form() {
            Exchange if cut.profile() == Hourglass => {
                for s in [-1., 1.] {
                    let lip = |t: f32| v(t, s * (0.746 + 0.104 * t - 0.19 * (1. - t * t)));
                    let contour = (0..=16).map(|i| lip(i as f32 / 8. - 1.));
                    let a = lip(-1.);
                    let b = lip(1.);
                    g.shape([a, b, v(0., s * 0.057)], tint.opacity(0.146));
                    g.stroke(contour, 1.09, tint);
                    g.stroke(
                        [a, v(-0.33, s * 0.09), v(0.03, -s * 0.05), v(0.47, s * 0.21), b],
                        1.,
                        tint,
                    );
                    g.stroke(
                        (0..=16).map(|i| {
                            let t = i as f32 / 8. - 1.;
                            v(t, s * (0.746 + 0.104 * t + 0.20 * (1. - t * t)))
                        }),
                        1.,
                        p.brass,
                    );
                }
                dot(g);
            }
            Exchange if cut.profile() == Doublet => {
                for s in [-1., 1.] {
                    let a = v(0., s);
                    let b = v(-0.83, 0.17 * s);
                    let d = v(0.83, 0.17 * s);
                    let edge = v(0., 0.35 * s);
                    g.shape([a, b, edge], tint.opacity(0.25));
                    g.stroke([b, a, d, edge, b], 1., tint);
                    g.stroke([a, edge], 0.8, p.glow);
                }
                dot(g);
            }
            Exchange if cut.profile() == Fins => {
                for i in 0..3 {
                    let y = (i as f32 - 1.) * 0.56;
                    let ink = [p.mint, p.glow, p.violet][i];
                    let shape = [
                        v(-0.88, y - 0.21),
                        v(0.36, y - 0.29),
                        v(0.90, y + 0.18),
                        v(-0.47, y + 0.27),
                    ];
                    g.shape(shape, ink.opacity(0.27));
                    g.stroke(shape.into_iter().chain([shape[0]]), 0.92, ink);
                }
            }
            Exchange | Index | Pool => {
                let n = if cut.form() == Index { 3 } else { 2 };
                for i in 0..n {
                    let angle = i as f32 * PI / n as f32 - 0.58;
                    let (sa, ca) = angle.sin_cos();
                    let ink = if i == 0 { p.glow } else { tint };
                    let radius =
                        if cut.form() == Exchange && cut.profile() == Flute { 0.29 } else { 0.53 };
                    let ring = |phase: f32| {
                        let (a, b) = phase.sin_cos();
                        v(b * ca - a * sa * radius, b * sa + a * ca * radius)
                    };
                    g.stroke((0..=32).map(|i| ring(i as f32 * TAU / 32.)), 0.92, ink);
                    if cut.form() == Pool {
                        g.dot(ring(0.32 + 2.4 * i as f32), 1.78, ink);
                    }
                }
                dot(g);
            }
            Metal => {
                let pt = |i: usize| polar(c, r, TAU * i as f32 / 6. - 0.28);
                g.stroke((0..=6).map(pt), 1., tint);
                for i in 0..3 {
                    let a = pt(i * 2);
                    g.stroke([a, c], 0.93, tint);
                    g.dot(a, 1.4, tint);
                    g.stroke([a, pt(i * 2 + 2)], 0.81, tint.opacity(0.75));
                }
                dot(g);
            }
            Equity => {
                let tape = |u: f32, t: f32| v((u * 5. * PI).sin() * 0.87, 1.65 * u - 0.85 + t);
                for d in [-0.14, 0.13] {
                    g.stroke((0..=72).map(|i| tape(i as f32 / 72., d)), 0.96, tint);
                }
                g.stroke([v(0., -0.98), v(0., 0.96)], 0.8, p.glow);
                dot(g);
            }
            Fund => {
                for (high, wide) in [(-0.62, -0.96), (-0.98, -0.06), (-0.67, 0.89)] {
                    g.stroke(
                        (0..=32).map(|i| {
                            let t = i as f32 * TAU / 32.;
                            let h = 0.5 + 0.5 * t.cos();
                            v(
                                wide * h + 0.26 * t.sin(),
                                0.89 + (high - 0.89) * h + wide * 0.19 * t.sin(),
                            )
                        }),
                        1.,
                        tint,
                    );
                    g.dot(v(wide, high), 1.2, p.brass);
                }
            }
            Basket => {
                for i in 0..3 {
                    let y = (i as f32 - 1.) * 0.44;
                    let points =
                        [v(0., y - 0.44), v(1., y), v(0., y + 0.44), v(-1., y), v(0., y - 0.44)];
                    g.shape(points, tint.opacity(0.11));
                    g.stroke(points, 1., if i == 1 { p.glow } else { tint });
                }
            }
        }
    })
    .size(px(size))
}
