use super::*;
use crate::ui::{
    optics::{self, Align, Plate},
    theme::Palette,
};
use gpui_kit::{App, Bounds, ContentMask, Hsla, Pixels, Window};

/// Keep extreme offscreen points out of tessellation without changing
/// the angle at which the weighted price enters the visible range.
fn clipped(a: (f32, f64), b: (f32, f64), top: f64, bottom: f64) -> (f32, f32) {
    let y = a.1.clamp(top, bottom);
    let x = if y != a.1 && a.1 != b.1 {
        let t = ((y - a.1) / (b.1 - a.1)).clamp(0., 1.);
        a.0 + (b.0 - a.0) * t as f32
    } else {
        a.0
    };
    (x, y as f32)
}

struct Field<'a> {
    bars: &'a [Candle],
    closed: usize,
    first: usize,
    end: usize,
    frame: Frame,
    map: geometry::Mapping<'a>,
    peak: Option<f64>,
    width: f32,
    pending: usize,
    step: Option<u32>,
    unit: &'a str,
    spot: bool,
    basis: Basis,
    anchor: Option<&'a Anchor>,
    current: Option<usize>,
    in_strip: bool,
    offset: i64,
    tick: Option<u8>,
}

impl<'a> Field<'a> {
    fn read(m: &'a ChartModel, frame: Frame) -> Option<Self> {
        let spec = m.spec()?;
        let origin = m.market()?.current();
        let bars = m.analysis().candles();
        let closed = origin.candles().len().min(bars.len());
        let w = frame.candle_width;
        let basis = m.volume.metric();
        let map = geometry::dated(&frame, bars);
        let width = (0.7 * map.pitch(w)).max(1.);
        let first = bars.partition_point(|c| map.x(c.time + w * 0.5) + width * 0.5 < frame.plot_x);
        let end = bars.partition_point(|c| {
            map.x(c.time + w * 0.5) - width * 0.5 <= frame.plot_x + frame.plot_w
        });
        if first > end {
            return None;
        }
        let peak = bars
            .get(first..end.min(closed))
            .unwrap_or_default()
            .iter()
            .filter_map(|b| basis.value(*b))
            .reduce(f64::max);
        let pointer = m.analysis().pointer.filter(|p| {
            !m.analysis().panning
                && !m.analysis().dragging()
                && p.y >= frame.plot_y
                && p.y < frame.time_axis()
                && p.x >= frame.plot_x
                && p.x <= frame.plot_x + frame.plot_w
        });
        let current = pointer.and_then(|p| row_at(m, &frame, p.x));
        let unit = match basis {
            Basis::Quantity => spec.volume_unit.as_deref()?,
            _ => &spec.turnover_unit,
        };
        Some(Self {
            first,
            end,
            frame,
            map,
            bars,
            closed,
            peak,
            width: width as f32,
            pending: m.volume.pending,
            step: m.volume.step,
            unit,
            spot: m.volume.quantity,
            basis,
            anchor: m.volume.anchor.as_ref(),
            current,
            in_strip: pointer.is_some_and(|p| p.y > frame.plot_y + frame.plot_h),
            offset: spec.date_offset(),
            tick: m.instrument().and_then(|item| item.decimals),
        })
    }

    fn center(&self, i: usize) -> f32 {
        self.map.x(self.bars[i].time + self.frame.candle_width * 0.5) as f32
    }
    fn date(&self, i: usize) -> String {
        labels::candle_label(self.bars[i].time, self.frame.candle_width as u32, self.offset)
    }
    fn price(&self, q: f64) -> String {
        format::measured_value(q, format::decimals(q, self.tick))
    }
    fn unit_name(&self) -> &'static str {
        match self.basis {
            Basis::Quantity => t!("chart.turnover.volume"),
            _ => t!("chart.sheet.amount"),
        }
    }

    /// Use only the measured part up to the pointer. If the pointer is
    /// outside the anchored range, keep the last confirmed endpoint.
    fn endpoint(&self, a: &Anchor) -> usize {
        self.current.filter(|&i| a.through(i).is_some()).unwrap_or_else(|| a.end())
    }

    fn scale(&self, g: &mut Plate, p: Palette, cx: &mut App) {
        let plot = self.map.plot();
        let bottom = self.frame.time_axis() as f32;
        let top = plot.bottom() as f32;
        let left = plot.right() as f32;
        let x = left + (g.w - left) * 0.5;
        let width = g.w - left - 7.;
        if bottom - top > 36. {
            g.numeral(
                (x, top + 13.),
                self.peak.map_or_else(|| "—".to_owned(), format::compact),
                (10.5, width),
                p.muted,
                Align::Center,
                cx,
            );
            g.fit(
                (x, bottom - 12.),
                self.unit.to_owned(),
                (10., width),
                p.muted,
                Align::Center,
                cx,
            );
        }
    }

    fn line(&self, g: &mut Plate, p: Palette) {
        let Some(anchor) = self.anchor else { return };
        let plot = self.map.plot();
        let top = plot.y as f32;
        let bottom = plot.bottom() as f32;
        let start = self.center(anchor.first);
        let through = self.endpoint(anchor);
        let end = self.center(through);
        if (plot.x..=plot.right()).contains(&f64::from(start)) {
            g.fill(
                start - 0.52,
                top,
                1.04,
                bottom - top,
                optics::gradient(180., p.brass.alpha(0.), p.brass.opacity(0.73)),
            );
        }
        if !self.spot || start > end {
            return;
        }
        // Keep one segment beyond the mask. Panning should not move the
        // mathematical origin, or create a spur at the visible edge.
        let mut first = anchor.first.max(self.first.saturating_sub(1));
        let limit = (self.end + 1).min(through + 1);
        if first >= limit {
            return;
        }
        while first < limit && anchor.through(first).and_then(Total::mean).is_none() {
            first += 1;
        }
        let mut points = Vec::with_capacity(limit - first);
        let bounds = (plot.y - 12., plot.bottom() + 12.);
        let edge = |a, b| clipped(a, b, bounds.0, bounds.1);
        let mut previous = None;
        for i in first..limit {
            let Some(v) = anchor.through(i).and_then(Total::mean) else { break };
            let y = self.map.y(v);
            if !y.is_finite() {
                break;
            }
            let current = (self.center(i), y);
            if let Some(old) = previous.replace(current) {
                let a = edge(old, current);
                if points.last() != Some(&a) {
                    points.push(a);
                }
                points.push(edge(current, old));
            }
        }
        if points.len() >= 2 {
            g.stroke(points.iter().copied(), 4.8, p.plot.opacity(0.57));
            g.stroke(points.iter().copied(), 2.9, p.brass.opacity(0.23));
            g.stroke(points.iter().copied(), 1.3, p.brass);
        }
        let dot = |i| {
            let y = self.map.y(anchor.through(i).and_then(Total::mean)?) as f32;
            (top..=bottom).contains(&y).then(|| (self.center(i), y))
        };
        if first == anchor.first
            && let Some(pt) = dot(first)
        {
            g.dot(pt, 4.65, p.plot);
            g.dot(pt, 3.9, p.brass);
            g.dot(pt, 2.3, p.plot);
        }
        if limit > through
            && let Some(pt) = dot(through)
        {
            g.bloom(pt, 10., p.brass.opacity(0.82));
            g.dot(pt, 4., p.plot);
            g.dot(pt, 2.87, p.brass);
            g.dot(pt, 1.33, gpui_kit::white());
        }
    }

    fn bars(&self, g: &mut Plate, p: Palette) {
        let plot = self.map.plot();
        let y = plot.bottom() as f32;
        let floor = self.frame.time_axis() as f32 - 2.;
        let clear = if floor - y >= 58. { 23. } else { 20. };
        let space = floor - y - clear;
        if space < 5. {
            return;
        }
        let width = self.width;
        let cursor = self.current;
        let mut anchor_end = None;
        if let Some(a) = self.anchor {
            let end = self.endpoint(a);
            anchor_end = Some((a.first, end));
            let first = self.center(a.first);
            let last = self.center(end);
            g.fill(
                first - width * 0.5,
                y + 1.,
                last - first + width,
                floor - y,
                p.brass.opacity(0.065),
            );
            g.fill(first - width * 0.5, floor + 0.5, last - first + width, 1.25, p.brass);
        }
        for i in self.first..self.end {
            let x = self.center(i);
            let c = self.bars[i];
            let hot = cursor == Some(i);
            let picked = anchor_end.is_some_and(|(a, b)| i >= a && i <= b);
            let alpha = if hot {
                1.
            } else if self.anchor.is_some() && !picked {
                0.34
            } else {
                0.79
            };
            if hot {
                g.fill(x - width * 0.71, y, 1.42 * width, floor - y, p.glow.opacity(0.135));
            }
            if i >= self.closed {
                // A bar in progress has neither a final amount nor zero.
                let size = width.clamp(2., 7.);
                for n in 0..3 {
                    g.fill(
                        x - size * 0.5,
                        floor - n as f32 * 3. - 1.,
                        size,
                        1.,
                        p.glow.opacity(0.86 - 0.21 * n as f32),
                    );
                }
                continue;
            }
            let Some(value) = self.basis.value(c) else {
                if i >= self.pending {
                    let len = width.clamp(1., 8.);
                    for dy in [1., 4.] {
                        g.fill(x - len * 0.5, floor - dy, len, 1., p.brass.opacity(0.82));
                    }
                } else {
                    g.fill(x - width * 0.36, floor - 4., width * 0.72, 1., p.faint);
                }
                continue;
            };
            if value == 0. {
                g.dot((x, floor), 1.1, p.muted);
                continue;
            }
            let h = space * (value / self.peak.unwrap_or(value)) as f32;
            let left = x - width * 0.5;
            let block = |g: &mut Plate, bottom: f32, h: f32, ink: Hsla| {
                if h <= 0. {
                    return;
                }
                let opacity = alpha * h.min(1.);
                g.fill(
                    left,
                    bottom - h,
                    width,
                    h,
                    optics::gradient(
                        180.,
                        ink.opacity(opacity * 0.84),
                        ink.opacity(opacity * 0.31),
                    ),
                );
                g.fill(left, bottom - h, width, h.min(0.83), ink.opacity(opacity));
            };
            if let Some(buy) = self.basis.bought(c) {
                let split = h * (buy / value).clamp(0., 1.) as f32;
                block(g, floor, split, p.up);
                block(g, floor - split, h - split, p.down);
            } else {
                block(g, floor, h, p.glow);
            }
            if hot || self.anchor.as_ref().is_some_and(|a| a.first == i) {
                let color = if hot { p.glow } else { p.brass };
                g.dot((x, floor - h), 3.3, p.plot);
                g.dot((x, floor - h), 2.2, color);
            }
        }
    }

    fn caption(&self, g: &mut Plate, p: Palette, cx: &mut App) {
        let rect = self.map.plot();
        let width = rect.w as f32;
        let x = rect.x as f32;
        let y = rect.bottom() as f32 + 10.;
        let name = self.unit_name();
        let (start, info, accent) = if let Some(a) = self.anchor {
            let end = self.endpoint(a);
            let total = a.through(end).unwrap();
            let label = format!("{} → {}", self.date(a.first), self.date(end));
            let value = match self.basis {
                Basis::Quantity => total.quantity,
                _ => Some(total.amount),
            };
            let sum = value.map_or_else(|| "—".into(), format::compact);
            let mean = total
                .mean()
                .filter(|_| self.spot)
                .map(|v| format!("   {}  {}", t!("chart.turnover.mean"), self.price(v)))
                .unwrap_or_default();
            let cutoff = if a.interrupted && end == a.end() {
                let next = self.bars[end + 1];
                let adjacent =
                    self.step.is_none_or(|s| self.bars[end].time + f64::from(s) == next.time);
                let status = if adjacent
                    && end + 1 >= self.pending
                    && next.origin == self.bars[end].origin
                {
                    t!("chart.activity.pending")
                } else {
                    t!("chart.activity.stopped")
                };
                format!("  ·  {status}")
            } else if self.spot && total.quantity.is_none() {
                format!("  ·  {}", t!("chart.activity.missingQty"))
            } else {
                String::new()
            };
            (label, format!("Σ  {sum} {}{mean}{cutoff}", self.unit), p.brass)
        } else if let Some(i) = self.current {
            let state = if i >= self.closed {
                t!("chart.activity.forming").into()
            } else if i >= self.pending {
                t!("chart.activity.pending").into()
            } else if let Some(n) = self.basis.value(self.bars[i]) {
                let share = Total::new(self.bars[i])
                    .and_then(|t| t.buy_share(self.basis))
                    .map(|f| format!("   {} {:.1}%", t!("chart.turnover.taker"), f * 100.))
                    .unwrap_or_default();
                format!("{} {}{share}", format::number(n), self.unit)
            } else {
                t!("chart.activity.absent").into()
            };
            (format!("{name}   {}", self.date(i)), state, p.glow)
        } else {
            let start = format!("{name}   {}", self.unit);
            let mut msg = t!("chart.activity.pick").to_owned();
            if width > 355.
                && self
                    .bars
                    .get(self.first..self.end.min(self.closed))
                    .is_some_and(|v| v.iter().any(|c| c.taker().is_some()))
            {
                let extra = format!("{}   ·   {msg}", t!("chart.activity.split"));
                if optics::text_width(g.window, start.clone(), 10.5)
                    + optics::text_width(g.window, extra.clone(), 10.)
                    + 22.
                    <= width
                {
                    msg = extra;
                }
            }
            (start, msg, p.muted)
        };
        let room = if self.anchor.is_some() { width * 0.42 } else { width * 0.34 };
        let alpha =
            ((self.frame.time_axis() as f32 - rect.bottom() as f32 - 25.) / 14.).clamp(0., 1.);
        let accent = accent.opacity(alpha);
        let used = g.fit((x + 3., y), start, (10.5, room), accent, Align::Start, cx);
        g.fit((x + width - 3., y), info, (10.5, width - used - 20.), accent, Align::End, cx);
    }
}

pub(in crate::ui::chart) fn draw(
    m: &ChartModel,
    frame: Frame,
    bounds: Bounds<Pixels>,
    p: Palette,
    w: &mut Window,
    cx: &mut App,
) {
    if !m.volume.available()
        || frame.time_axis() - frame.plot_y - frame.plot_h < 12.
        || !m.market().is_some_and(|s| f64::from(s.interval()) == frame.candle_width)
    {
        return;
    }
    let Some(field) = Field::read(m, frame) else { return };
    let mut g = Plate { window: w, bounds, w: frame.width as f32, h: frame.height as f32 };
    field.scale(&mut g, p, cx);
    let plot = field.map.plot();
    let bottom = plot.bottom() as f32;
    let height = frame.time_axis() as f32 - bottom;
    let x = plot.x as f32;
    let width = plot.w as f32;
    g.fill(x, bottom, width, 0.7, p.border);
    let crop = g.rect(x, plot.y as f32, width, frame.time_axis() as f32 - plot.y as f32);
    g.window.with_content_mask(Some(ContentMask { bounds: crop }), |window| {
        let mut g = Plate { window, bounds, w: frame.width as f32, h: frame.height as f32 };
        field.bars(&mut g, p);
        if let Some(i) = field.current {
            let cx = field.center(i);
            g.fill(cx - 0.43, bottom, 0.86, height, p.glow.opacity(0.41));
            if field.in_strip {
                let top = plot.y as f32;
                g.fill(cx - 0.43, top, 0.86, bottom - top, p.glow.opacity(0.52));
                let value = field.bars[i].close;
                let y = field.map.y(value) as f32;
                g.dot((cx, y), 3.7, p.plot);
                g.dot((cx, y), 2.5, p.glow);
            }
        }
    });
    let crop = g.rect(x, plot.y as f32, width, plot.h as f32);
    g.window.with_content_mask(Some(ContentMask { bounds: crop }), |window| {
        let mut g = Plate { window, bounds, w: frame.width as f32, h: frame.height as f32 };
        field.line(&mut g, p);
    });
    if height >= 25. {
        field.caption(&mut g, p, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offscreen_average_enters_at_the_real_x_coordinate() {
        let a = (10., -900.);
        let b = (20., 100.);
        assert_eq!(clipped(a, b, 0., 50.), (19., 0.));
        assert_eq!(clipped(b, a, 0., 50.), (19.5, 50.));
        assert_eq!(clipped(b, a, 0., 150.), (20., 100.));
    }
}
