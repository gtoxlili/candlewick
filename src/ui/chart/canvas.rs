//! Price chart canvas.
//!
//! The canvas owns the chart's animation state. It advances that state while
//! it renders — before its own paint and before the sibling views that read
//! the frame it writes — and asks for the next frame only while something is
//! still moving. Text is shaped once per value and colour, and formatted once
//! per value, so a settled chart paints without allocating.

mod flags;
mod math;
mod reform;
mod state;
mod trace;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Instant,
};

use gpui_kit::{
    App as GpuiApp, Bounds, BoxShadow, ContentMask, Context, Entity, EntityId, Hsla,
    InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Point, Render, Rgba,
    ShapedLine, SharedString, Styled, TestSupportExt as _, TextAlign, TextRun, Window, canvas, div,
    fill, font, point, px, quad, size,
};

use super::{geometry::Frame, labels, market::visible_stats, model_state::ChartModel};
use crate::{
    format,
    ui::{
        optics::{Align, Plate},
        prefs::Mode,
        prism::Prism,
        theme::Palette,
    },
};
use state::{Input, State};

/// How far the left edge erases what it covers, in CSS pixels.
const LEFT_FADE: f64 = 20.0;
/// The least room between two price labels: one line of axis text.
const GRID_LABEL_GAP: f64 = 14.0;
/// The label cache keys text by what it shows, in one of these roles.
const LABEL_GRID: u8 = 0;
const LABEL_TIME: u8 = 1;
const LABEL_DECADE: u8 = 2;
const LABEL_BADGE: u8 = 3;
const LABEL_TEMPLATE: u8 = 4;

pub struct PriceCanvas {
    pub model: Entity<ChartModel>,
    /// Views that paint what the canvas writes into `model.frame`.
    pub frame_readers: [EntityId; 2],
    painter: Rc<RefCell<Painter>>,
    /// One next-frame callback is enough while frames are not delivered.
    tick_scheduled: bool,
}

impl PriceCanvas {
    pub fn new(model: Entity<ChartModel>, frame_readers: [EntityId; 2]) -> Self {
        Self {
            model,
            frame_readers,
            painter: Rc::new(RefCell::new(Painter::new())),
            tick_scheduled: false,
        }
    }
}

impl Render for PriceCanvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = gpui_kit::component::Theme::global(cx).is_dark();
        let palette = {
            let model = self.model.read(cx);
            Palette::current(model.app(), cx)
        };
        self.painter.borrow_mut().set_dark(dark);
        // The frame is advanced after this one is drawn, so every view that
        // paints it paints the same one: the canvas, the overlay above it, and
        // the readout.
        self.schedule_tick(window, cx);
        let painter = self.painter.clone();
        let at_paint = self.model.clone();
        let prepaint_painter = painter.clone();
        let prepaint_model = self.model.clone();
        div().id("PriceCanvas").test_support().size_full().child(
            canvas(
                move |bounds, window, cx| {
                    let mut painter = prepaint_painter.borrow_mut();
                    if painter.bounds != Some(bounds)
                        || painter.chart.series != Some(prepaint_model.read(cx).generation())
                    {
                        // The first frame, or a window that changed size: lay the
                        // chart out again here, where the size is exact, with no
                        // time passing, and let the tick after this frame keep
                        // animating from the new size.
                        painter.advance(&prepaint_model, bounds, window, cx, Some(0.0));
                    }
                },
                move |bounds, (), window, cx| {
                    let mut painter = painter.borrow_mut();
                    let model = at_paint.read(cx);
                    let Some(frame) = painter.chart.frame else {
                        let fault =
                            model.market().and_then(|m| m.current().fault()).map(|f| f.reason);
                        let cut = model.instrument().map(crate::ui::prism::identity);
                        draw_loading(&painter, bounds, palette, window, cx, fault, cut);
                        return;
                    };
                    let reserved = painter.reserve(model, cx);
                    draw(&mut painter, palette, bounds, window, cx, frame, reserved);
                    if frame.plot_x > 14.01 {
                        let mut plate =
                            Plate { window, bounds, w: frame.width as f32, h: frame.height as f32 };
                        let ticks = painter
                            .visible_grid
                            .iter()
                            .map(|tick| (tick.value, tick.pos, tick.alpha));
                        at_paint.update(cx, |model, cx| {
                            super::datum::paint(&mut plate, palette, model, frame, ticks, cx)
                        });
                    }
                },
            )
            .size_full(),
        )
    }
}

impl PriceCanvas {
    /// Ask for one tick after the current frame is drawn. Held back while one
    /// is already outstanding, so a window the platform stops drawing does not
    /// collect callbacks.
    fn schedule_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tick_scheduled {
            return;
        }
        self.tick_scheduled = true;
        let canvas = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            if let Some(canvas) = canvas.upgrade() {
                canvas.update(cx, |canvas, cx| canvas.tick(window, cx));
            }
        });
    }

    /// Advance the chart's animation by the time since the last tick, and mark
    /// what paints it for the next frame. A settled chart marks nothing, so no
    /// frame follows.
    fn tick(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.tick_scheduled = false;
        let Some(bounds) = self.painter.borrow().bounds else {
            return;
        };
        let (changed, moving) = {
            let mut painter = self.painter.borrow_mut();
            let changed = painter.advance(&self.model, bounds, window, cx, None);
            (changed, painter.chart.moving)
        };
        if changed {
            for reader in self.frame_readers {
                GpuiApp::notify(cx, reader);
            }
        }
        if changed || moving {
            cx.notify();
        }
    }
}

#[derive(Default)]
struct TextCache {
    /// The formatted text, keyed by what it shows: a settled label formats
    /// once, however often its alpha moves.
    strings: HashMap<(u8, u64, usize), SharedString>,
    /// The shaped line at one alpha step, keyed as the strings are plus the
    /// step.
    lines: HashMap<(u8, u64, usize, u8), ShapedLine>,
}

impl TextCache {
    fn clear(&mut self) {
        self.strings.clear();
        self.lines.clear();
    }

    fn evict(&mut self) {
        if self.strings.len() > 512 || self.lines.len() > 4096 {
            self.clear();
        }
    }

    /// The shaped line for `value`, or `None` when it is fully transparent.
    #[allow(clippy::too_many_arguments)]
    fn line<'a>(
        &'a mut self,
        kind: u8,
        value: f64,
        extra: usize,
        alpha: f64,
        color: Hsla,
        pixels: f32,
        window: &Window,
        text: impl FnOnce() -> String,
    ) -> Option<&'a ShapedLine> {
        let level = (alpha.clamp(0.0, 1.0) * 100.0).round() as u8;
        if level == 0 {
            return None;
        }
        let key = (kind, value.to_bits(), extra, level);
        if !self.lines.contains_key(&key) {
            self.evict();
            let text = self
                .strings
                .entry((kind, value.to_bits(), extra))
                .or_insert_with(|| SharedString::from(text()))
                .clone();
            let text_font = if cfg!(target_os = "macos") {
                font("SF Mono")
            } else {
                gpui_kit::Font {
                    features: crate::ui::tabular_features(),
                    ..window.text_style().font()
                }
            };
            let run = TextRun {
                len: text.len(),
                font: text_font,
                color: rgba(color, f64::from(level) / 100.0),
                ..Default::default()
            };
            let line = window.text_system().shape_line(text, px(pixels), &[run], None);
            self.lines.insert(key, line);
        }
        self.lines.get(&key)
    }
}

struct Painter {
    chart: State,
    identity: Prism,
    daily: Option<i64>,
    decimals: usize,
    last: Option<Instant>,
    text: TextCache,
    dark: bool,
    /// The price labels drawn this frame.
    visible_grid: Vec<state::Tick>,
    price_flags: Vec<flags::Flag>,
    /// The time labels drawn this frame: tick, text width, and the span it reads for.
    visible_times: Vec<(state::Tick, f64, f64)>,
    badge_width: f64,
    dt: f64,
    day_anchor: f64,
    axis_key: Option<(u64, usize)>,
    axis_width: f64,
    /// The element bounds the state was last advanced for; `None` until the
    /// first paint tells them.
    bounds: Option<Bounds<Pixels>>,
}

impl Painter {
    fn new() -> Self {
        Self {
            chart: State::default(),
            identity: Prism::default(),
            daily: None,
            decimals: 2,
            last: None,
            text: TextCache::default(),
            dark: false,
            visible_grid: Vec::new(),
            price_flags: Vec::new(),
            visible_times: Vec::new(),
            badge_width: 0.0,
            dt: 16.67,
            day_anchor: local_day_anchor(),
            axis_key: None,
            axis_width: 64.0,
            bounds: None,
        }
    }

    fn set_dark(&mut self, dark: bool) {
        if self.dark != dark {
            self.dark = dark;
            self.text.clear();
        }
    }

    /// Advance the chart's animation by one frame and write the geometry it
    /// will paint into the model's shared frame. Returns whether the geometry
    /// other layers paint over moved (a new frame written with only a new
    /// clock does not count). `dt` overrides the measured time (0 re-lays out
    /// a frame that only changed size).
    fn advance(
        &mut self,
        model: &Entity<ChartModel>,
        bounds: Bounds<Pixels>,
        window: &Window,
        cx: &mut GpuiApp,
        dt: Option<f64>,
    ) -> bool {
        let clock = cx.background_executor().now();
        let dt = dt.unwrap_or_else(|| {
            self.last
                .map_or(16.67, |last| clock.saturating_duration_since(last).as_secs_f64() * 1000.0)
                .min(50.0)
        });
        self.last = Some(clock);
        self.dt = dt;
        self.bounds = Some(bounds);
        let now = crate::calendar::now().as_secs_f64();
        let width = f64::from(f32::from(bounds.size.width));
        let height = f64::from(f32::from(bounds.size.height));
        let mouse = window.mouse_position();
        let mx = f64::from(f32::from(mouse.x - bounds.origin.x));
        let my = f64::from(f32::from(mouse.y - bounds.origin.y));
        let reduce_motion = cx.reduce_motion();
        let chart = &mut self.chart;
        let axis_key = &mut self.axis_key;
        let axis_width = &mut self.axis_width;
        let day_anchor = self.day_anchor;
        model.update(cx, |model, cx| {
            model.update_clock(now);
            let now = model.chart_now(now);
            let line_mode = model.mode() == Mode::Line;
            let logarithmic = model.logarithmic;
            let relative = model.datum.is_some();
            let footer = super::datum::required(model.volume.available());
            let volume = model.volume.shown();
            let tick_decimals = model.instrument().and_then(|i| i.decimals);
            let series = model.generation();
            let daily = model
                .market()
                .filter(|m| m.interval() >= 86400)
                .and_then(|_| model.spec().map(|spec| spec.date_offset()));
            if daily != self.daily || chart.series != Some(series) {
                self.text.clear();
                self.daily = daily;
                self.badge_width = 0.;
            }
            let day_anchor = daily.map_or(day_anchor, |offset| 1_704_067_200. - offset as f64);
            let dragging = model.analysis().dragging();
            let frame = model.frame.clone();
            let calendar = (model.presentation() != crate::market::Presentation::Trading)
                .then(|| model.equal_dates());
            let (market, viewport, analysis) = model.parts_mut();
            let Some(market) = market else {
                chart.advance(
                    dt,
                    Input {
                        candles: &[],
                        dates: None,
                        live: None,
                        step: 0.01,
                        series,
                        candle_width: 60.0,
                        now,
                        day_anchor,
                        width,
                        height,
                        axis_width: 64.0,
                        loading: false,
                        line_mode: false,
                        logarithmic,
                        relative,
                        volume: false,
                        hover_x: None,
                        reduce_motion,
                    },
                    &mut viewport.view,
                );
                return write_frame(&frame, chart.frame);
            };
            let data = market.chart_data();
            let price = data
                .price
                .or(data.live.map(|c| c.close))
                .or_else(|| data.candles.last().map(|c| c.close))
                .unwrap_or(1.0);
            let decimals = format::decimals(price, tick_decimals);
            self.decimals = decimals;
            let key = (price.to_bits(), decimals);
            if *axis_key != Some(key) {
                *axis_width = (24.0
                    + 6.9
                        * format::price(if price == 0.0 { 1.0 } else { price }, decimals).len()
                            as f64)
                    .max(64.0);
                *axis_key = Some(key);
            }
            let hover_x = (my >= state::TOP
                && my <= height - super::geometry::TIME_AXIS
                && !dragging
                && !viewport.dragging())
            .then_some(mx);
            let input = Input {
                candles: data.candles,
                dates: calendar.map(|dense| (analysis.candles(), dense)),
                live: data.live,
                step: 10_f64.powi(-(decimals as i32)),
                series,
                candle_width: f64::from(data.interval),
                now,
                day_anchor,
                width,
                height,
                axis_width: if data.live.is_none()
                    && data
                        .candles
                        .last()
                        .is_some_and(|c| c.origin == crate::market::HistorySource::ShanghaiGold)
                {
                    axis_width.max(88.).max(footer)
                } else {
                    axis_width.max(footer)
                },
                loading: !data.loaded && data.candles.is_empty() && data.live.is_none(),
                line_mode,
                logarithmic,
                relative,
                volume,
                hover_x,
                reduce_motion,
            };
            chart.advance(dt, input, &mut viewport.view);
            let visible = match (viewport.view.left, viewport.view.right) {
                (Some(left), Some(right)) => {
                    visible_stats(&data, left, right, right - left, viewport.view.end.is_none())
                }
                _ => None,
            };
            let changed = write_frame(&frame, chart.frame);
            model.set_visible_stats(visible, cx);
            changed
        })
    }
}

/// Keep the frame the other layers read in step with the one just written.
/// Returns whether the geometry they paint over moved: a fresh clock alone
/// does not count, or a chart that is merely ticking would repaint them.
fn write_frame(frame: &Rc<Cell<Option<Frame>>>, next: Option<Frame>) -> bool {
    let previous = frame.get();
    if previous == next {
        return false;
    }
    frame.set(next);
    match (previous, next) {
        (Some(before), Some(after)) => !before.same_geometry(&after),
        (None, None) => false,
        _ => true,
    }
}

fn local_day_anchor() -> f64 {
    let t = 1_704_110_400_i64;
    let parts = crate::calendar::local(t);
    let day_shift = if parts.year < 2024 {
        -1.0
    } else if parts.day > 1 {
        1.0
    } else {
        0.0
    };
    t as f64 - f64::from(parts.hour * 3600 + parts.minute * 60 + parts.second) - day_shift * 86400.0
}

fn rgba(color: Hsla, alpha: f64) -> Hsla {
    let mut c: Rgba = color.into();
    c.a *= alpha.clamp(0.0, 1.0) as f32;
    c.into()
}
fn mix(a: Hsla, b: Hsla, t: f64) -> Hsla {
    let a: Rgba = a.into();
    let b: Rgba = b.into();
    let t = t.clamp(0.0, 1.0) as f32;
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}
fn rect(bounds: Bounds<Pixels>, x: f64, y: f64, w: f64, h: f64) -> Bounds<Pixels> {
    Bounds::new(
        bounds.origin + point(px(x as f32), px(y as f32)),
        size(px(w.max(0.0) as f32), px(h.max(0.0) as f32)),
    )
}
fn at(bounds: Bounds<Pixels>, p: (f64, f64)) -> Point<Pixels> {
    bounds.origin + point(px(p.0 as f32), px(p.1 as f32))
}
#[allow(clippy::too_many_arguments)]
fn square(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    color: Hsla,
    radius: f64,
) {
    window.paint_quad(quad(
        rect(bounds, x, y, w, h),
        px(radius as f32),
        color,
        px(0.0),
        gpui_kit::transparent_black(),
        Default::default(),
    ));
}

/// Which format a time label takes over `span`, as `labels::axis_label`
/// chooses it: seconds, minutes, or dates. Part of the label's cache key.
fn label_kind(span: f64) -> usize {
    if span <= 300.0 {
        0
    } else if span <= 172_800.0 {
        1
    } else {
        2
    }
}

/// The share of a mark at `x` the left edge leaves visible.
fn fade_at(x: f64, plot_x: f64) -> f64 {
    ((x - plot_x) / LEFT_FADE).clamp(0.0, 1.0)
}

/// A dashed horizontal line. `fade` erases it over the first 40 px from
/// `plot_x`, one dash at a time, so nothing is allocated to erase it.
#[allow(clippy::too_many_arguments)]
fn dashed(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    x: f64,
    y: f64,
    width: f64,
    dash: f64,
    gap: f64,
    color: Hsla,
    fade: bool,
    plot_x: f64,
) {
    let mut p = 0.0;
    while p < width {
        let length = (width - p).min(dash);
        let alpha = if fade { fade_at(x + p, plot_x) } else { 1.0 };
        if alpha > 0.003 {
            window.paint_quad(fill(rect(bounds, x + p, y, length, 1.0), rgba(color, alpha)));
        }
        p += dash + gap;
    }
}

struct Ink {
    grid: Hsla,
    label: Hsla,
    time: Hsla,
}

impl Ink {
    fn new(p: Palette) -> Self {
        Self {
            grid: rgba(p.glow, if p.dark { 0.15 } else { 0.17 }),
            label: rgba(p.foreground, 0.65),
            time: rgba(p.foreground, 0.61),
        }
    }
}

fn draw(
    painter: &mut Painter,
    palette: Palette,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut GpuiApp,
    frame: Frame,
    reserved: [Option<(f64, f64)>; 2],
) {
    let decimals = painter.decimals;
    let ink = Ink::new(palette);
    let state = &painter.chart;
    let px0 = frame.plot_x;
    let py = frame.plot_y;
    let pw = frame.plot_w;
    let ph = frame.plot_h;
    painter.visible_grid.clear();
    for tick in &state.grid {
        if tick.alpha <= 0.0
            || tick.pos < py - 10.0
            || tick.pos > py + ph + 10.0
            || (frame.time_axis() > py + ph + 8. && tick.pos > py + ph - 7.)
        {
            continue;
        }
        dashed(window, bounds, px0, tick.pos, pw, 1.0, 3.0, rgba(ink.grid, tick.alpha), true, px0);
        // Labels closer than a line apart, as when the range grows fast, give
        // way to the more visible one.
        match painter.visible_grid.last_mut() {
            Some(previous) if tick.pos - previous.pos < GRID_LABEL_GAP => {
                if tick.alpha > previous.alpha {
                    *previous = *tick;
                }
            }
            _ => painter.visible_grid.push(*tick),
        }
    }
    for tick in &painter.visible_grid {
        if painter.price_flags.iter().any(|flag| (tick.pos - flag.y).abs() < 17.) {
            continue;
        }
        if state.tip.is_some()
            && (tick.pos - state.badge_y).abs() < if state.published.is_some() { 29. } else { 19. }
        {
            continue;
        }
        // A 1.25 / 1.5 tick on a log scale can have more digits than
        // exchange quotes. Its price and the adjacent return must agree.
        let decades = frame.axis.uses_decades();
        let label = || {
            if decades {
                format::number(tick.value)
            } else {
                format::measured_value(tick.value, decimals)
            }
        };
        let shaped = painter.text.line(
            if decades { LABEL_DECADE } else { LABEL_GRID },
            tick.value,
            decimals,
            tick.alpha,
            ink.label,
            11.0,
            window,
            label,
        );
        if let Some(shaped) = shaped {
            let limit = (frame.width - px0 - pw - 12.) as f32;
            if f32::from(shaped.width()) <= limit {
                let _ = shaped.paint(
                    at(bounds, (px0 + pw + 8.0, tick.pos - 7.0)),
                    px(14.0),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            } else {
                let mut g = Plate { window, bounds, w: frame.width as f32, h: frame.height as f32 };
                g.numeral(
                    ((px0 + pw + 8.) as f32, tick.pos as f32),
                    label(),
                    (11., limit),
                    rgba(ink.label, tick.alpha),
                    Align::Start,
                    cx,
                );
            }
        }
    }
    let clip = ContentMask { bounds: rect(bounds, px0 - 1.0, py, pw + 2.0, ph) };
    window.with_content_mask(Some(clip), |window| {
        if state.line_mode > 0.001 {
            trace::line(window, bounds, palette, frame, state);
        }
        if let Some(close_y) = state.close_y
            && state.line_mode < 0.99
        {
            let alpha = if state.reveal <= 0.4 {
                0.0
            } else {
                ((state.reveal - 0.4) / 0.4).clamp(0.0, 1.0)
            };
            dashed(
                window,
                bounds,
                px0,
                close_y,
                pw,
                4.0,
                4.0,
                rgba(
                    if state.published.is_some() {
                        palette.brass
                    } else {
                        mix(palette.down, palette.up, state.bull)
                    },
                    alpha * (1.0 - state.line_mode) * 0.4 * state.dim,
                ),
                true,
                px0,
            );
        }
        trace::candles(window, bounds, palette, frame, state);
        if let Some((x, y)) = state.tip
            && state.line_mode > 0.5
        {
            let alpha = state.dot_alpha * state.dim;
            if let Some((radius, ring_alpha)) = state.ring {
                let mut p = PathBuilder::stroke(px(1.5));
                p.move_to(at(bounds, (x + radius, y)));
                p.arc_to(
                    point(px(radius as f32), px(radius as f32)),
                    px(0.0),
                    false,
                    true,
                    at(bounds, (x - radius, y)),
                );
                p.arc_to(
                    point(px(radius as f32), px(radius as f32)),
                    px(0.0),
                    false,
                    true,
                    at(bounds, (x + radius, y)),
                );
                if let Ok(p) = p.build() {
                    window.paint_path(p, rgba(palette.glow, alpha * ring_alpha));
                }
            }
            let outer = palette.background;
            let shadow = BoxShadow::new(px(0.0), px(1.0), rgba(palette.glow, 0.45 * alpha))
                .blur_radius(px((6.0 * (1.0 - state.scrub)) as f32));
            window.paint_drop_shadows(
                rect(bounds, x - 6.5, y - 6.5, 13.0, 13.0),
                px(6.5).into(),
                &[shadow],
            );
            square(window, bounds, x - 6.5, y - 6.5, 13.0, 13.0, rgba(outer, alpha * 0.95), 6.5);
            square(
                window,
                bounds,
                x - 3.5,
                y - 3.5,
                7.0,
                7.0,
                rgba(
                    mix(
                        if state.published.is_some() { palette.brass } else { palette.glow },
                        outer,
                        state.scrub * 0.7,
                    ),
                    alpha,
                ),
                3.5,
            );
        }
    });
    if state.gap {
        let mut g = Plate {
            window,
            bounds,
            w: f32::from(bounds.size.width),
            h: f32::from(bounds.size.height),
        };
        g.label(
            ((px0 + pw / 2.) as f32, (py + ph / 2.) as f32),
            t!("chart.gapData").to_owned(),
            12.,
            palette.muted,
            Align::Center,
            cx,
        );
    }
    let axis_y = frame.time_axis();
    // The axis baseline fades out at the left edge like everything else.
    for step in 0..4 {
        let x = px0 + LEFT_FADE * f64::from(step) / 4.0;
        let w = LEFT_FADE / 4.0;
        window.paint_quad(fill(
            rect(bounds, x, axis_y, w, 1.0),
            rgba(ink.grid, fade_at(x + w / 2.0, px0)),
        ));
    }
    window.paint_quad(fill(rect(bounds, px0 + LEFT_FADE, axis_y, pw - LEFT_FADE, 1.0), ink.grid));
    // The time labels, merged in order with those of a picture the chart is
    // leaving. Where two would overlap, the more visible one is drawn, so a
    // handover swaps them rather than piling them up.
    painter.visible_times.clear();
    let mut current = state.times.iter().map(|tick| (*tick, state.times_span)).peekable();
    let mut ghosts = state.ghosts.iter().copied().peekable();
    let merged = std::iter::from_fn(|| match (current.peek(), ghosts.peek()) {
        (Some(a), Some(b)) if b.0.pos < a.0.pos => ghosts.next(),
        (Some(_), _) => current.next(),
        (None, _) => ghosts.next(),
    });
    for (tick, span) in merged {
        if tick.alpha <= 0.0 || tick.pos < px0 || tick.pos > px0 + pw {
            continue;
        }
        let shaped = painter.text.line(
            LABEL_TIME,
            tick.value,
            label_kind(span),
            tick.alpha,
            ink.time,
            11.0,
            window,
            || labels::axis_label(tick.value, span, painter.daily),
        );
        let Some(shaped) = shaped else { continue };
        let tw = f64::from(f32::from(shaped.width()));
        if tick.pos + tw / 2. > px0 + pw + 1. || (px0 > 20. && tick.pos - tw / 2. < px0) {
            continue;
        }
        if reserved.iter().flatten().any(|&(x, half)| (tick.pos - x).abs() <= half + tw * 0.5) {
            continue;
        }
        if let Some((previous, previous_width, previous_span)) = painter.visible_times.last_mut()
            && tick.pos - tw / 2.0 < previous.pos + *previous_width / 2.0 + 8.0
        {
            if tick.alpha > previous.alpha {
                *previous = tick;
                *previous_width = tw;
                *previous_span = span;
            }
            continue;
        }
        painter.visible_times.push((tick, tw, span));
    }
    for (tick, tw, span) in &painter.visible_times {
        window
            .paint_quad(fill(rect(bounds, tick.pos, axis_y, 1.0, 5.0), rgba(ink.grid, tick.alpha)));
        if let Some(shaped) = painter.text.line(
            LABEL_TIME,
            tick.value,
            label_kind(*span),
            tick.alpha,
            ink.time,
            11.0,
            window,
            || labels::axis_label(tick.value, *span, painter.daily),
        ) {
            let _ = shaped.paint(
                at(bounds, (tick.pos - tw / 2.0, axis_y + 7.0)),
                px(14.0),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }
    if !painter.price_flags.is_empty() {
        let mut plate = Plate { window, bounds, w: frame.width as f32, h: frame.height as f32 };
        flags::paint(&mut plate, frame, &painter.price_flags, decimals, palette, cx);
    }
    if let Some(value) = state.badge_value
        && state.tip.is_some()
        && !painter.price_flags.iter().any(|flag| {
            (state.badge_y - flag.y).abs() < if state.published.is_some() { 28. } else { 21. }
        })
    {
        let alpha = ((state.reveal - 0.25) / 0.25).clamp(0.0, 1.0) * state.dim;
        if let Some(published) = state.published {
            let width = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let mut g = Plate { window, bounds, w: width, h };
            let left = (px0 + pw) as f32 - 2.;
            let right = (width - 5.).max(left + 1.);
            let y = (state.badge_y as f32).clamp(20., (h - 21.).max(20.));
            let ink = rgba(palette.brass, alpha);
            let day = labels::axis_label(published, 86_400., painter.daily);
            let label = format!("{day}  {}", t!("chart.ohlc.close"));
            g.fill(left, y - 18., right - left, 36., rgba(palette.brass, alpha * 0.12));
            g.fill(left, y - 18., 1.2, 36., ink);
            g.shape([(left - 4., y), (left, y - 3.), (left, y + 3.)], ink);
            let x = (left + right) * 0.5;
            g.fit((x, y - 8.), label, (10., right - left - 7.), ink, Align::Center, cx);
            g.numeral(
                (x, y + 7.),
                format::price(value, decimals),
                (12., right - left - 7.),
                rgba(palette.foreground, alpha),
                Align::Center,
                cx,
            );
            return;
        }
        let color = mix(mix(palette.down, palette.up, state.bull), palette.glow, state.line_mode);
        let template_width = painter
            .text
            .line(LABEL_TEMPLATE, value, decimals, 1.0, gpui_kit::white(), 11.0, window, || {
                format::price(value, decimals)
                    .chars()
                    .map(|c| if c.is_ascii_digit() { '8' } else { c })
                    .collect()
            })
            .map_or(0.0, |line| f64::from(f32::from(line.width())));
        if painter.badge_width == 0.0 {
            painter.badge_width = template_width;
        }
        painter.badge_width = math::lerp(painter.badge_width, template_width, 0.15, painter.dt);
        if (painter.badge_width - template_width).abs() < 0.3 || cx.reduce_motion() {
            painter.badge_width = template_width;
        } else {
            window.request_animation_frame();
        }
        let bx = px0 + pw - 2.0;
        let by = state.badge_y - 11.0;
        square(window, bounds, bx, by, painter.badge_width + 20.0, 22.0, rgba(color, alpha), 5.0);
        let mut tail = PathBuilder::fill();
        tail.move_to(at(bounds, (bx - 5.0, state.badge_y)));
        tail.line_to(at(bounds, (bx + 1.0, state.badge_y - 2.5)));
        tail.line_to(at(bounds, (bx + 1.0, state.badge_y + 2.5)));
        tail.close();
        if let Ok(tail) = tail.build() {
            window.paint_path(tail, rgba(color, alpha));
        }
        if let Some(shaped) = painter.text.line(
            LABEL_BADGE,
            value,
            decimals,
            alpha,
            palette.primary_foreground,
            11.0,
            window,
            || format::price(value, decimals),
        ) {
            let _ = shaped.paint(
                at(bounds, (bx + 10.0, by + 4.0)),
                px(16.0),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }
}

fn draw_loading(
    painter: &Painter,
    bounds: Bounds<Pixels>,
    p: Palette,
    window: &mut Window,
    cx: &mut GpuiApp,
    fault: Option<super::market::recovery::Reason>,
    cut: Option<candlewick_prism::Cut>,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let height = (h * 0.52).min(136.);
    let width = (height * 1.55).min(w);
    let top = (h - height - 32.) * 0.5;
    let waiting = painter.chart.loading >= 0.5;
    if height > 45. && width > 36. {
        let bounds = rect(
            bounds,
            f64::from((w - width) / 2.),
            f64::from(top),
            f64::from(width),
            f64::from(height),
        );
        let mut g = Plate { window, bounds, w: width, h: height };
        use candlewick_prism::Glass;
        // Preserve identity between the bar and an unpopulated chart.
        // There is deliberately no price geometry before history arrives.
        let glass = cut.map_or(Glass::Mark, |cut| Glass::Quote(cut, None));
        painter.identity.paint(&mut g, glass, p, 1., candlewick_prism::sweep::REST);
    }
    let mut g = Plate { window, bounds, w, h };
    let text = if let Some(reason) = fault {
        reason.label()
    } else if waiting {
        t!("chart.waitingData")
    } else {
        t!("chart.emptyData")
    };
    g.fit(
        (w / 2., if height > 45. { top + height + 16. } else { h / 2. }),
        text.to_owned(),
        (12., w - 20.),
        if fault.is_some() { p.amber } else { p.muted },
        Align::Center,
        cx,
    );
}
