use gpui_kit::{
    App, Bounds, ContentMask, Hsla, PathBuilder, Pixels, Point as GpPoint, ShapedLine, TextAlign,
    TextRun, Window, fill, point, px, quad, size,
};
use std::collections::HashMap;
use std::ops::Range;

use super::super::{
    analysis::Analysis,
    geometry::{self, Frame, Mapping, Point},
    model::{Anchor, Drawing, DrawingKind, FIB_LEVELS},
};
use crate::{format, ui::theme::Palette};

#[derive(Default)]
pub struct TextCache {
    lines: HashMap<(String, u32, u32), ShapedLine>,
}

impl TextCache {
    fn line(&mut self, text: String, color: Hsla, font_size: f32, window: &Window) -> ShapedLine {
        let key = (text, u32::from(color.to_rgb()), font_size.to_bits());
        if let Some(line) = self.lines.get(&key) {
            return line.clone();
        }
        if self.lines.len() > 512 {
            self.lines.clear();
        }
        let run = TextRun {
            len: key.0.len(),
            font: gpui_kit::Font {
                features: crate::ui::tabular_features(),
                ..window.text_style().font()
            },
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            window.text_system().shape_line(key.0.clone().into(), px(font_size), &[run], None);
        self.lines.insert(key, line.clone());
        line
    }
}

struct Painter<'a> {
    window: &'a mut Window,
    cx: &'a mut App,
    cache: &'a mut TextCache,
    origin: GpPoint<Pixels>,
    clip: geometry::Rect,
    palette: Palette,
    decimals: usize,
    interval: f64,
    day_offset: i64,
}

pub struct PaintOptions<'a> {
    pub link: Option<(super::super::ruler::Reading, f32)>,
    pub located: Option<(f64, f64)>,
    pub decline: Option<super::super::panels::profile::Decline>,
    pub marks: &'a [(f64, crate::alerts::Direction)],
    pub palette: Palette,
    pub interval: f64,
    pub decimals: usize,
    pub day_offset: i64,
    pub panning: bool,
    /// The registered unit cost, drawn as a line of its own.
    pub cost: Option<f64>,
}

impl Painter<'_> {
    fn p(&self, x: f64, y: f64) -> GpPoint<Pixels> {
        point(self.origin.x + px(x as f32), self.origin.y + px(y as f32))
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Hsla) {
        let right = (x + w).min(self.clip.right());
        let bottom = (y + h).min(self.clip.bottom());
        let x = x.max(self.clip.x);
        let y = y.max(self.clip.y);
        let (w, h) = (right - x, bottom - y);
        if w > 0. && h > 0. {
            self.window.paint_quad(fill(
                Bounds::new(self.p(x, y), size(px(w as f32), px(h as f32))),
                color,
            ));
        }
    }
    fn rounded(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f32, color: Hsla) {
        if w > 0.
            && h > 0.
            && x + w >= self.clip.x
            && x <= self.clip.right()
            && y + h >= self.clip.y
            && y <= self.clip.bottom()
        {
            self.window.paint_quad(quad(
                Bounds::new(self.p(x, y), size(px(w as f32), px(h as f32))),
                px(radius),
                color,
                px(0.),
                color,
                Default::default(),
            ));
        }
    }
    fn line(&mut self, a: Point, b: Point, color: Hsla, width: f32, dashed: bool) {
        let Some((a, b)) = self.clip.clip(a, b) else { return };
        let mut path = PathBuilder::stroke(px(width));
        if dashed {
            path = path.dash_array(&[px(3.), px(3.)]);
        }
        path.move_to(self.p(a.x, a.y));
        path.line_to(self.p(b.x, b.y));
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }
    fn text(&mut self, text: String, x: f64, y: f64, color: Hsla, font_size: f32) -> f64 {
        let line = self.cache.line(text, color, font_size, self.window);
        let width = f32::from(line.width) as f64;
        let _ = line.paint(
            self.p(x, y),
            px(font_size + 3.),
            TextAlign::Left,
            None,
            self.window,
            self.cx,
        );
        width
    }
    fn tag(&mut self, text: String, x: f64, y: f64, color: Hsla) {
        let line = self.cache.line(text, self.palette.background, 11., self.window);
        let width = f32::from(line.width) as f64 + 12.;
        self.rounded(x, y - 9., width, 18., 5., color);
        let _ = line.paint(
            self.p(x + 6., y - 7.),
            px(14.),
            TextAlign::Left,
            None,
            self.window,
            self.cx,
        );
    }
    fn drawing(&mut self, d: &Drawing, map: &Mapping, selected: bool, lit: bool, draft: bool) {
        let color = if selected { self.palette.glow } else { self.palette.violet };
        let plot = map.plot();
        let pos = |a: Anchor| Point { x: map.x(a.time), y: map.y(a.price) };
        match d {
            Drawing::Level { price, .. } => self.line(
                Point { x: plot.x, y: map.y(*price) },
                Point { x: plot.right(), y: map.y(*price) },
                color,
                if lit { 1.5 } else { 1. },
                draft,
            ),
            Drawing::Trend { a, b, .. } => {
                self.line(pos(*a), pos(*b), color, if lit { 1.5 } else { 1. }, draft)
            }
            Drawing::Fib { a, b, .. } => {
                let (pa, pb) = (pos(*a), pos(*b));
                let (x0, x1) = geometry::fib_span(pa, pb, plot);
                let prices = geometry::fib_values(a.price, b.price);
                let ys = prices.map(|price| map.y(price));
                for i in 1..ys.len() {
                    let mut band = color;
                    band.a = 0.035 + 0.012 * i as f32;
                    self.rect(x0, ys[i - 1].min(ys[i]), x1 - x0, (ys[i] - ys[i - 1]).abs(), band);
                }
                let mut swing = color;
                swing.a = 0.35;
                self.line(pa, pb, swing, 1., true);
                let mut previous = None;
                for (i, level) in FIB_LEVELS.iter().enumerate() {
                    let mut c = color;
                    c.a = if i == 0 || i == 6 { 0.85 } else { 0.55 };
                    self.line(Point { x: x0, y: ys[i] }, Point { x: x1, y: ys[i] }, c, 1., false);
                    if !(plot.y + 12. ..=plot.bottom()).contains(&ys[i])
                        || previous.is_some_and(|v: f64| (ys[i] - v).abs() < 13.)
                        || x0 > x1 - 50.
                    {
                        continue;
                    }
                    previous = Some(ys[i]);
                    let label =
                        format!("{}  {}", level, format::measured_value(prices[i], self.decimals));
                    self.text(label, x0.max(plot.x) + 6., ys[i] - 15., color, 10.);
                }
            }
            Drawing::Measure { a, b, .. } => {
                let r = geometry::measure_box(pos(*a), pos(*b));
                let color = if b.price >= a.price { self.palette.up } else { self.palette.down };
                let mut bg = color;
                bg.a = if lit { 0.12 } else { 0.09 };
                self.rect(r.x, r.y, r.w, r.h, bg);
                let mut border = color;
                border.a = 0.6;
                for (p, q) in [
                    (Point { x: r.x, y: r.y }, Point { x: r.right(), y: r.y }),
                    (Point { x: r.right(), y: r.y }, Point { x: r.right(), y: r.bottom() }),
                    (Point { x: r.right(), y: r.bottom() }, Point { x: r.x, y: r.bottom() }),
                    (Point { x: r.x, y: r.bottom() }, Point { x: r.x, y: r.y }),
                ] {
                    self.line(p, q, border, 1., false);
                }
                let change = b.price - a.price;
                let pct = format::change_pct(b.price, a.price)
                    .map_or_else(|| "—".into(), format::measured_pct);
                let bars = ((b.time - a.time).abs() / self.interval).round();
                let one = format!("{pct}  {}", format::measured_delta(change, self.decimals));
                let count = bars as u64;
                let label = if count == 1 {
                    t!("chart.barsOne", count = count).to_string()
                } else {
                    t!("chart.bars", count = count).to_string()
                };
                let two = format!("{} · {}", label, format::duration((b.time - a.time).abs()));
                let one_width =
                    f32::from(self.cache.line(one.clone(), color, 11., self.window).width) as f64;
                let two_width = f32::from(
                    self.cache.line(two.clone(), self.palette.muted, 11., self.window).width,
                ) as f64;
                let w = (one_width.max(two_width) + 20.).min(plot.w);
                let x = (r.x + r.w / 2. - w / 2.).max(plot.x + 4.).min(plot.right() - w - 4.);
                let y = if r.y - 52. >= plot.y { r.y - 52. } else { r.bottom() + 8. };
                self.rounded(x, y, w, 44., 8., self.palette.popover);
                self.text(one, x + (w - one_width) / 2., y + 5., color, 11.);
                self.text(two, x + (w - two_width) / 2., y + 21., self.palette.muted, 11.);
            }
        }
    }
    fn series(
        &mut self,
        values: &[f64],
        candles: &[crate::market::Candle],
        range: Range<usize>,
        map: &Mapping,
        style: (Hsla, f32, bool),
    ) {
        let (color, width, dashed) = style;
        let mut path = PathBuilder::stroke(px(width));
        if dashed {
            path = path.dash_array(&[px(2.), px(4.)]);
        }
        let mut previous = None;
        let mut pen = None;
        for i in range.start..range.end.min(values.len()) {
            if !values[i].is_finite() {
                previous = None;
                continue;
            }
            let next =
                Point { x: map.x(candles[i].time + self.interval / 2.), y: map.y(values[i]) };
            if let Some(prev) = previous.replace(next)
                && let Some((a, b)) = self.clip.clip(prev, next)
            {
                if Some(a) != pen {
                    path.move_to(self.p(a.x, a.y));
                }
                path.line_to(self.p(b.x, b.y));
                pen = Some(b);
            }
        }
        if pen.is_some()
            && let Ok(path) = path.build()
        {
            self.window.paint_path(path, color);
        }
    }
}

pub fn paint(
    bounds: Bounds<Pixels>,
    frame: Frame,
    analysis: &Analysis,
    options: PaintOptions<'_>,
    cache: &mut TextCache,
    window: &mut Window,
    cx: &mut App,
) {
    let PaintOptions {
        link,
        palette,
        interval,
        decimals,
        day_offset,
        panning,
        cost,
        marks,
        decline,
        located,
    } = options;
    let map = geometry::dated(&frame, analysis.candles());
    let plot = map.plot();
    if plot.w <= 0. || plot.h <= 0. {
        return;
    }
    let mut p = Painter {
        window,
        cx,
        cache,
        origin: bounds.origin,
        clip: geometry::Rect { x: 0., y: 0., w: frame.width, h: frame.height },
        palette,
        decimals,
        interval,
        day_offset,
    };
    let clip = Bounds::new(p.p(plot.x, plot.y), size(px(plot.w as f32), px(plot.h as f32)));
    p.window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
        let mut p = Painter {
            window,
            cx: p.cx,
            cache: p.cache,
            origin: p.origin,
            clip: plot,
            palette,
            decimals,
            interval,
            day_offset,
        };
        let candles = analysis.candles();
        if let Some((start, end)) = located
            && start <= frame.right
            && end + interval >= frame.left
            && analysis.index_of(start).is_some()
            && analysis.index_of(end).is_some()
        {
            let a = map.x(start);
            let b = map.x(end + interval);
            let ink = palette.glow;
            p.rect(a, plot.y, b - a, plot.h, ink.opacity(0.069));
            p.rect(a, plot.y, b - a, 1.6, ink.opacity(0.85));
            for x in [a, b] {
                p.rect(x - 0.35, plot.y, 0.7, plot.h, ink.opacity(0.42));
                p.rect(x - 0.8, plot.y, 1.6, 10., ink);
            }
        }
        let from = candles.partition_point(|c| c.time + interval < frame.left).saturating_sub(1);
        let to =
            (candles.partition_point(|c| c.time <= frame.right + interval) + 1).min(candles.len());
        for series in &analysis.series {
            let color = match series.spec.id.as_str() {
                "ma1" => palette.violet,
                "ma2" => palette.amber,
                "ma3" => palette.mint,
                "boll" => palette.glow,
                _ => palette.foreground,
            };
            if let (Some(upper), Some(lower)) = (&series.upper, &series.lower) {
                let mut path = PathBuilder::fill();
                let mut started = false;
                for i in from..to.min(upper.len()) {
                    if upper[i].is_finite() && lower[i].is_finite() {
                        let v = p.p(map.x(candles[i].time + interval / 2.), map.y(upper[i]));
                        if started {
                            path.line_to(v);
                        } else {
                            path.move_to(v);
                            started = true;
                        }
                    }
                }
                for i in (from..to.min(lower.len()).min(upper.len())).rev() {
                    if upper[i].is_finite() && lower[i].is_finite() {
                        path.line_to(p.p(map.x(candles[i].time + interval / 2.), map.y(lower[i])));
                    }
                }
                if started && let Ok(path) = path.build() {
                    let mut c = color;
                    c.a = 0.07;
                    p.window.paint_path(path, c);
                }
                let mut c = color;
                c.a = 0.55;
                p.series(upper, candles, from..to, &map, (c, 1., false));
                p.series(lower, candles, from..to, &map, (c, 1., false));
            }
            p.series(
                &series.values,
                candles,
                from..to,
                &map,
                (color, 1.25, series.upper.is_some()),
            );
        }
        for drawing in &analysis.drawings {
            let selected = analysis.selected.as_deref() == Some(drawing.id());
            let lit = selected || analysis.hovered.as_ref().is_some_and(|h| h.id == drawing.id());
            p.drawing(drawing, &map, selected, lit, false);
        }
        if let (Some(draft), Some(snapped)) = (&analysis.draft, analysis.snapped)
            && let Some(a) = draft.points.first().copied()
        {
            let b = snapped;
            let id = String::new();
            let d = match draft.kind {
                DrawingKind::Level => Drawing::Level { id, price: a.price },
                DrawingKind::Trend => Drawing::Trend { id, a, b },
                DrawingKind::Fib => Drawing::Fib { id, a, b },
                DrawingKind::Measure => Drawing::Measure { id, a, b },
            };
            p.drawing(&d, &map, true, true, true);
        }
    });
    if let Some(d) = decline.filter(|d| d.percentage > 0.) {
        let xy = |c: crate::market::Candle| Point {
            x: map.x(c.time + interval / 2.),
            y: map.y(c.close),
        };
        let a = xy(d.peak);
        let b = xy(d.trough);
        let end = d.recovery.map_or(plot.right(), |c| xy(c).x);
        let cool = palette.glow;
        let warm = palette.brass;
        p.rect(a.x, plot.y, b.x - a.x, plot.h, warm.opacity(0.09));
        p.rect(b.x, plot.y, end - b.x, plot.h, cool.opacity(0.045));
        p.line(a, Point { x: end, y: a.y }, cool.opacity(0.82), 1.1, true);
        p.line(Point { x: b.x, y: a.y }, b, warm.opacity(0.94), 1.2, true);
        let mut highlight = |pt: Point, color: Hsla| {
            p.rounded(pt.x - 5., pt.y - 5., 10., 10., 5., palette.background);
            p.rounded(pt.x - 3.2, pt.y - 3.2, 6.4, 6.4, 3.2, color);
        };
        highlight(a, cool);
        highlight(b, warm);
        if let Some(c) = d.recovery {
            highlight(xy(c), cool);
        }
        let label = format!("−{:.2}%", d.percentage);
        let width = f64::from(f32::from(
            p.cache.line(label.clone(), palette.background, 11., p.window).width,
        )) + 12.;
        p.tag(label, (b.x + 5.).min(plot.right() - width), (a.y + b.y) * 0.5, warm);
    }
    // Amber flags use the left rail. The quote and the cursor own the
    // right axis. Nearby alerts still mark their price, but only one gets
    // a caption. In a cluster, favour the one under the crosshair.
    let mut previous = plot.y - 14.;
    let hover = analysis
        .pointer
        .filter(|&pt| plot.contains(pt))
        .and_then(|pt| {
            marks
                .iter()
                .map(|(v, _)| (*v, (map.y(*v) - pt.y).abs()))
                .filter(|(_, delta)| *delta < 6.)
                .min_by(|a, b| a.1.total_cmp(&b.1))
        })
        .map(|a| a.0);
    for &(price, direction) in marks {
        let y = map.y(price);
        if !(plot.y..=plot.bottom()).contains(&y) {
            continue;
        }
        let hot = hover == Some(price);
        let up = direction == crate::alerts::Direction::Above;
        let sign = if up { -1. } else { 1. };
        let ink = palette.brass;
        let x = plot.x + 1.;
        p.line(
            Point { x, y },
            Point { x: plot.right(), y },
            ink.opacity(if hot { 0.68 } else { 0.27 }),
            0.86,
            true,
        );
        p.line(Point { x: x - 5., y }, Point { x, y: y + sign * 4. }, ink, 1.1, false);
        p.line(Point { x, y: y + sign * 4. }, Point { x: x + 5., y }, ink, 1.1, false);
        if !hot
            && (y - previous < 16.
                || hover.is_some_and(|v| (map.y(v) - y).abs() < 16.)
                || cost.is_some_and(|v| (map.y(v) - y).abs() < 19.)
                || (!analysis.series.is_empty() && y < plot.y + 17.))
        {
            continue;
        }
        let text = format::threshold(price, u8::try_from(decimals).ok());
        let caption = p.cache.line(text.clone(), ink, 10.5, p.window);
        let w = f32::from(caption.width) as f64 + 8.;
        p.rounded(x + 7., y - 8., w, 16., 3., palette.plot.alpha(if hot { 1. } else { 0.87 }));
        p.text(text, x + 11., y - 7., ink, 10.5);
        previous = y;
    }
    if let Some(cost) = cost {
        let y = map.y(cost);
        if (plot.y..=plot.bottom()).contains(&y) {
            let color = palette.mint;
            p.line(
                Point { x: plot.x, y },
                Point { x: plot.right(), y },
                color.alpha(0.7),
                1.,
                true,
            );
            if hover.is_none_or(|v| (map.y(v) - y).abs() >= 19.) {
                p.text(t!("chart.costBasis").to_owned(), plot.x + 6., y - 15., color, 10.);
            }
        }
    }
    if let Some(selected) = &analysis.selected
        && let Some(d) = analysis.drawings.iter().find(|d| d.id() == selected)
        && let Drawing::Trend { a, b, .. }
        | Drawing::Fib { a, b, .. }
        | Drawing::Measure { a, b, .. } = d
    {
        for a in [a, b] {
            p.rounded(map.x(a.time) - 4.5, map.y(a.price) - 4.5, 9., 9., 4.5, palette.glow);
            p.rounded(map.x(a.time) - 3., map.y(a.price) - 3., 6., 6., 3., palette.background);
        }
    }
    if let Some((reading, phase)) = link {
        let mut plate = crate::ui::optics::Plate {
            window: p.window,
            bounds,
            w: f32::from(bounds.size.width),
            h: f32::from(bounds.size.height),
        };
        reading.paint(&mut plate, frame, &map, palette, phase, p.cx);
    } else if !panning
        && !analysis.dragging()
        && let (Some(pointer), Some(snapped)) = (analysis.pointer, analysis.snapped)
        && plot.contains(pointer)
    {
        let x = frame.hover.map_or(pointer.x, |c| map.x(c.time + interval / 2.));
        let y = map.y(snapped.price);
        let mut color = palette.foreground;
        color.a = 0.3;
        p.line(Point { x, y: plot.y }, Point { x, y: plot.bottom() }, color, 1., true);
        p.line(Point { x: plot.x, y }, Point { x: plot.right(), y }, color, 1., true);
        if geometry::snapped_to_candle(&frame, snapped) {
            p.rounded(x - 3., y - 3., 6., 6., 3., palette.foreground);
        }
        if let Some(c) = frame.hover {
            let text = super::super::labels::candle_label(c.time, interval as u32, p.day_offset);
            let line = p.cache.line(text.clone(), palette.background, 11., p.window);
            let w = f32::from(line.width) as f64 + 12.;
            let left = (x - w / 2.).max(plot.x).min(plot.right() - w);
            p.tag(text, left, frame.time_axis() + 14., palette.foreground);
        }
    }
    let index = match link {
        Some((reading, _)) => reading.selected().and_then(|time| analysis.index_of(time)),
        None => frame.hover.and_then(|c| analysis.index_of(c.time)),
    };
    if link.is_some() && index.is_none() {
        return;
    }
    let mut x = plot.x + 6.;
    let mut y = plot.y + 2.;
    // Share the toolbar's colour assignment. Wrap readings on narrow
    // windows before they meet the price axis.
    if !analysis.series.is_empty() {
        for reading in analysis.values_at(index) {
            let color = super::super::toolbar::indicator_color(reading.spec, palette);
            let value = reading
                .value
                .map_or_else(|| "—".to_owned(), |v| format::measured_value(v, decimals));
            let text = format!("{} {}", reading.spec.label(), value);
            let width =
                f64::from(f32::from(p.cache.line(text.clone(), color, 11., p.window).width));
            if x + width + 15. > plot.right() && x > plot.x + 6. {
                x = plot.x + 6.;
                y += 17.;
            }
            p.rounded(x - 3., y - 1., width + 15., 16., 4., palette.plot.alpha(0.81));
            p.rect(x, y + 5., 5., 5., color);
            p.text(text, x + 9., y, color, 11.);
            x += width + 20.;
        }
    }
}
