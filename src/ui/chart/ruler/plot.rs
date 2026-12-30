//! Optical calipers over the native candle projection. Only the two
//! measured closes and a level are marked. No synthetic path between them.
use super::*;
use crate::ui::{
    chart::geometry::Mapping,
    optics::{self, Plate, XY},
    theme::Palette,
};
use gpui_kit::{ContentMask, Hsla};

fn blade(g: &mut Plate, at: XY, ink: Hsla, p: Palette, t: f32) {
    let (x, y) = at;
    if x < -1. || x > g.w + 1. {
        return;
    }
    let h = g.h;
    let edge = ink.opacity(if p.dark { 0.89 } else { 0.76 });
    g.fill(x - 0.47, 0., 0.94, h, edge);
    for side in [-1., 1.] {
        let fade = ink.opacity(0.);
        g.fill(
            if side > 0. { x + 0.5 } else { x - 8.5 },
            0.,
            8.,
            h,
            optics::gradient(90. * side, ink.opacity(0.2), fade),
        );
        let tip = x + side * 5.;
        g.stroke([(tip, h - 2.), (tip, h - 6.), (x, h - 13.)], 0.92, edge);
    }
    g.shape([(x - 3.6, 0.), (x, 6.), (x + 3.6, 0.)], ink);
    g.bloom((x, h - 5.), 10., ink.opacity(0.80));
    if (0.0..=h).contains(&y) {
        g.fill(x - 11., y - 0.44, 22., 0.88, ink.opacity(0.89));
        g.dot((x, y), 4.2, p.plot);
        g.arc((x, y), 5.2, (-0.95, 4.48), 0.86, edge);
        g.dot((x, y), 3.3, ink);
        g.sparkle((x, y), 2.95, p.foreground);
        g.dot((x, y), 1.21, p.foreground);
        if t < 1. {
            let q = crate::ui::ease_out(t);
            g.arc(
                (x, y),
                6. + 16. * q,
                (-1.57 + t, 4.71 + t),
                1.33 - 0.6 * t,
                ink.opacity((1. - q) * 0.91),
            );
            g.bloom((x, y), 11. + 9. * q, ink.opacity(0.43 * (1. - q)));
        }
    }
}

fn span(g: &mut Plate, a: XY, b: XY, color: Hsla, p: Palette, t: f32) {
    let left = a.0.max(0.);
    let right = b.0.min(g.w);
    if left >= right {
        return;
    }
    let len = right - left;
    g.fill(left, 0., len, g.h, optics::gradient(90., p.brass.opacity(0.043), p.glow.opacity(0.08)));
    g.fill(left, g.h - 1.7, len, 1.7, optics::gradient(90., p.brass, p.glow));
    g.fill(
        left,
        g.h - 18.,
        len,
        16.,
        optics::gradient(180., p.glow.opacity(0.), p.glow.opacity(0.087)),
    );
    if t < 1. {
        let x = left + len * t * t * (3. - 2. * t);
        g.sparkle((x, g.h - 2.), 7., p.foreground.opacity((1. - t) * 0.96));
        g.fill(
            x - 0.4,
            g.h - 32.,
            0.8,
            31.,
            optics::gradient(180., p.glow.opacity(0.), p.glow.opacity(1. - t)),
        );
    }
    if (0.0..=g.h).contains(&a.1) {
        g.fill(left, a.1 - 0.37, len, 0.74, p.brass.opacity(0.71));
    }
    if len > 14. && (0.0..=g.w).contains(&b.0) {
        let dy = (b.1 - a.1).abs();
        let top = b.1.min(a.1).max(0.);
        let bottom = b.1.max(a.1).min(g.h);
        if dy < 4. || top >= bottom {
            return;
        }
        let x = right - 6.;
        g.fill(x - 2.6, top, 5.2, bottom - top, color.opacity(0.16));
        g.fill(x - 0.66, top, 1.32, bottom - top, color);
        for j in 0..=4 {
            let y = a.1 + (b.1 - a.1) * j as f32 * 0.25;
            if j % 4 == 0 || dy > 32. {
                let tick = if j % 4 == 0 {
                    5.
                } else if j == 2 {
                    3.65
                } else {
                    2.
                };
                if (0.0..=g.h).contains(&y) {
                    g.fill(x - tick, y - 0.54, tick * 2., 1.08, color);
                }
            }
        }
    }
}

struct Tag {
    text: String,
    x: f32,
    ink: Hsla,
}

/// Place a time label at its bar. Only intraday gaps have an unambiguous
/// position in a peer with no observation there. In equal-date mode a
/// missing date has no slot at all.
fn position(map: &Mapping, stamp: Stamp, point: Option<XY>) -> Option<f32> {
    if let Some((x, _)) = point {
        return Some(x);
    }
    (stamp.period < DAY)
        .then(|| (map.x(stamp.mark as f64 + f64::from(stamp.period) / 2.) - map.plot().x) as f32)
}

fn mark(
    g: &mut Plate,
    at: Option<f32>,
    valid: bool,
    t: Stamp,
    letter: &str,
    ink: Hsla,
) -> Option<Tag> {
    let x = at.filter(|x| (0.0..=g.w).contains(x))?;
    let time = if t.period >= DAY {
        let date = crate::calendar::civil(t.mark * i64::from(DAY));
        format!("{}/{}", date.month, date.day)
    } else {
        let d = crate::calendar::local(t.mark);
        if t.period < 60 {
            format!("{:02}:{:02}:{:02}", d.hour, d.minute, d.second)
        } else {
            format!("{:02}:{:02}", d.hour, d.minute)
        }
    };
    if !valid {
        for i in (0..g.h as usize).step_by(9) {
            g.fill(x - 0.4, i as f32, 0.8, 3., ink.opacity(0.49));
        }
        g.arc((x, g.h - 10.), 4., (0., std::f32::consts::TAU), 0.83, ink);
    }
    Some(Tag { x, text: format!("{}{}{}", letter, time, if valid { "" } else { " —" }), ink })
}

/// Both layers use the same layout. Time ticks must be removed in
/// their entirety, even if only one digit falls under a label.
fn centers(w: f32, mut ends: [Option<f32>; 2], width: f32) -> ([Option<f32>; 2], f32) {
    if w < 50. {
        return ([None, None], 0.);
    }
    let width = width.min(w * 0.47);
    let half = width * 0.5;
    for x in &mut ends {
        *x = x.filter(|v| (0.0..=w).contains(v)).map(|v| v.clamp(half, w - half));
    }
    if let [Some(a), Some(b)] = &mut ends
        && *b - *a < width + 4.
    {
        let mid = ((*a + *b) * 0.5).clamp(width + 1., w - width - 1.);
        *a = mid - half - 1.;
        *b = mid + half + 1.;
    }
    (ends, width)
}

fn tags(g: &mut Plate, p: Palette, width: f32, mut tags: [Option<Tag>; 2], cx: &mut App) {
    if g.h < 16. || g.w < 50. {
        return;
    }
    let (centers, width) =
        centers(g.w, tags.each_ref().map(|tag| tag.as_ref().map(|t| t.x)), width);
    let half = width * 0.5;
    for (tag, center) in tags.iter_mut().zip(centers) {
        if let (Some(tag), Some(x)) = (tag, center) {
            tag.x = x;
        }
    }
    let y = g.h * 0.5;
    for tag in tags.into_iter().flatten() {
        let ink = tag.ink;
        let x = tag.x;
        g.window.paint_quad(gpui_kit::quad(
            g.rect(x - half, y - 9.25, width, 18.5),
            gpui_kit::px(5.),
            p.plot.alpha(1.),
            gpui_kit::px(0.76),
            ink.opacity(0.7),
            Default::default(),
        ));
        g.fit((x, y), tag.text, (11., width - 6.), ink, optics::Align::Center, cx);
    }
}

impl Reading {
    fn width(self) -> f32 {
        if self.span.a.period < 60 { 84. } else { 65. }
    }

    pub(in crate::ui::chart) fn reservations(
        self,
        frame: Frame,
        m: &ChartModel,
    ) -> [Option<(f64, f64)>; 2] {
        if !self.compatible {
            return [None, None];
        }
        let map = crate::ui::chart::geometry::dated(&frame, m.analysis().candles());
        let x = |e: Endpoint| {
            ((map.x(e.row.time + frame.candle_width * 0.5) - frame.plot_x) as f32, 0.)
        };
        let a =
            if self.span.pair() { position(&map, self.span.a, self.first.map(x)) } else { None };
        let b = position(&map, self.span.b, self.last.map(x));
        let (centers, width) = centers(frame.plot_w as f32, [a, b], self.width());
        centers.map(|x| x.map(|v| (f64::from(v) + frame.plot_x, f64::from(width) * 0.5 + 4.)))
    }

    pub(in crate::ui::chart) fn paint(
        self,
        g: &mut Plate,
        frame: Frame,
        map: &Mapping,
        p: Palette,
        t: f32,
        cx: &mut App,
    ) {
        if !self.compatible {
            return;
        }
        let plot = map.plot();
        let bounds = g.rect(plot.x as f32, plot.y as f32, plot.w as f32, plot.h as f32);
        let at = |point: Endpoint| {
            (
                (map.x(point.row.time + frame.candle_width * 0.5) - plot.x) as f32,
                (map.y(point.row.close) - plot.y) as f32,
            )
        };
        let a = self.first.map(at);
        let b = self.last.map(at);
        let pair = self.span.pair();
        let mut notes = [None, None];
        g.window.with_content_mask(Some(ContentMask { bounds }), |w| {
            let pane = &mut Plate { bounds, window: w, w: plot.w as f32, h: plot.h as f32 };
            if pair {
                if let Some(a) = a {
                    if let (Some(b), Some(change)) = (b, self.change()) {
                        span(pane, a, b, p.measured(change), p, t);
                    }
                    blade(pane, a, p.brass, p, t);
                }
                notes[0] = mark(
                    pane,
                    position(map, self.span.a, a),
                    a.is_some(),
                    self.span.a,
                    "A  ",
                    p.brass,
                );
            }
            if let Some(b) = b {
                blade(pane, b, p.glow, p, t);
            }
            notes[1] = mark(
                pane,
                position(map, self.span.b, b),
                b.is_some(),
                self.span.b,
                if pair { "B  " } else { "" },
                p.glow,
            );
        });
        let h = (g.h - frame.time_axis() as f32).min(26.);
        let bounds = g.rect(plot.x as f32, frame.time_axis() as f32, plot.w as f32, h);
        let width = self.width();
        tags(&mut Plate { window: g.window, bounds, w: plot.w as f32, h }, p, width, notes, cx);
    }
}
