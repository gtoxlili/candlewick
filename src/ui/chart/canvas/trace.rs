//! A close line within its observed high/low envelope. Every illuminated
//! vertical corresponds to one observation. A break in the time scale
//! interrupts the stroke as well as its high/low envelope.

use gpui_kit::{
    Bounds, ContentMask, Path, PathBuilder, Pixels, Window, fill, px, quad, transparent_black,
};

use super::{Frame, Palette, State, at, fade_at, mix, rect, rgba, square};
use crate::ui::optics::gradient;

type Area = Bounds<Pixels>;

fn curve(bounds: Area, s: &State, weight: f32) -> Option<Path> {
    let mut path = PathBuilder::stroke(px(weight));
    path.move_to(at(bounds, *s.points.first()?));
    let mut gaps = s.breaks.iter().copied().peekable();
    for (i, [a, b, end]) in s.controls.iter().enumerate() {
        if gaps.next_if_eq(&(i + 1)).is_some() {
            path.move_to(at(bounds, *end));
        } else {
            path.cubic_bezier_to(at(bounds, *end), at(bounds, *a), at(bounds, *b));
        }
    }
    path.build().ok()
}

pub(super) fn line(window: &mut Window, bounds: Area, p: Palette, f: Frame, s: &State) {
    let alpha = s.line_mode * s.reveal * s.dim;
    let split = s.hover_x.unwrap_or(f.plot_x + f.plot_w).clamp(f.plot_x, f.plot_x + f.plot_w);
    let shadow = 1. - 0.57 * s.scrub;
    let dx = s
        .points
        .first()
        .zip(s.points.last())
        .filter(|_| s.points.len() > 1 && f.spacing > 0.)
        .map_or_else(
            || f.plot_w * f.candle_width / (f.right - f.left),
            |(a, b)| (b.0 - a.0) / (s.points.len() - 1) as f64,
        );
    let projected = f.settled * alpha;
    let dense = dx < 3.;
    let mut gaps = s.breaks.iter().copied().peekable();
    let mut prev = None;
    for (i, (&(x, y), range)) in s.points.iter().zip(&s.ranges).enumerate() {
        let local = projected * fade_at(x, f.plot_x) * if x > split { shadow } else { 1. };
        let start = gaps.next_if_eq(&i).is_some();
        let isolated =
            (start || i == 0) && (gaps.peek() == Some(&(i + 1)) || i + 1 == s.points.len());
        let hi = range.high.max(f.plot_y);
        let lo = range.low.min(f.plot_y + f.plot_h);
        // The facets are interpolated edges between consecutive ranges,
        // never between sessions, weekend valuations or missing quotes.
        if !start
            && !dense
            && let Some((last_x, last_hi, last_lo)) = prev
            && lo - hi + last_lo - last_hi > 1.
            && x - last_x > 0.5
        {
            let mut facet = PathBuilder::fill();
            facet.move_to(at(bounds, (last_x, last_hi)));
            facet.line_to(at(bounds, (x, hi)));
            facet.line_to(at(bounds, (x, lo)));
            facet.line_to(at(bounds, (last_x, last_lo)));
            facet.close();
            if let Ok(area) = facet.build() {
                window.paint_path(
                    area,
                    gradient(173., rgba(p.glow, 0.165 * local), rgba(p.violet, 0.062 * local)),
                );
            }
        }
        prev = Some((x, hi, lo));
        if local < 0.001 {
            continue;
        }
        if lo - hi > 0.4 {
            let peak = if dense { 0.21 } else { 0.46 };
            window.paint_quad(fill(
                rect(bounds, x - 0.45, hi, 0.9, lo - hi),
                gradient(180., rgba(p.glow, peak * local), rgba(p.violet, peak * local)),
            ));
            if dx > 7. {
                square(
                    window,
                    bounds,
                    x - 1.05,
                    hi - 1.05,
                    2.1,
                    2.1,
                    rgba(p.glow, 0.72 * local),
                    1.05,
                );
                square(
                    window,
                    bounds,
                    x - 1.05,
                    lo - 1.05,
                    2.1,
                    2.1,
                    rgba(p.violet, 0.75 * local),
                    1.05,
                );
            }
        }
        if isolated || (dx > 6. && (lo - hi < 0.4 || dx > 16.)) {
            let r = if isolated { 2.5 } else { 2.05 };
            square(
                window,
                bounds,
                x - r - 1.2,
                y - r - 1.2,
                2. * r + 2.4,
                2. * r + 2.4,
                rgba(p.glow, 0.21 * local),
                r + 1.2,
            );
            square(window, bounds, x - r, y - r, 2. * r, 2. * r, rgba(p.glow, local), r);
        }
    }
    if s.points.len() < 2 {
        return;
    }
    let left = f.plot_x - 1.;
    let right = f.plot_x + f.plot_w + 1.;
    let paint = |window: &mut Window, path: Path, k: f64| {
        let tint = |alpha| gradient(107., rgba(p.violet, alpha), rgba(p.glow, alpha));
        if s.hover_x.is_none() || s.scrub <= 0. {
            window.paint_path(path, tint(k));
        } else {
            for (a, b, gain) in [(left, split, 1.), (split, right, shadow)] {
                window.with_content_mask(
                    Some(ContentMask { bounds: rect(bounds, a, f.plot_y, b - a, f.plot_h) }),
                    |w| {
                        w.paint_path(path.clone(), tint(k * gain));
                    },
                );
            }
        }
    };
    if !dense && let Some(halo) = curve(bounds, s, 6.) {
        paint(window, halo, alpha * if p.dark { 0.11 } else { 0.065 });
    }
    if let Some(wire) = curve(bounds, s, if dense { 1.22 } else { 1.9 }) {
        paint(window, wire, alpha);
    }
}

pub(super) fn candles(window: &mut Window, bounds: Area, p: Palette, frame: Frame, s: &State) {
    if s.line_mode >= 1. {
        return;
    }
    for c in &s.candles {
        let ink = mix(mix(p.down, p.up, c.bull), p.glow, s.line_mode);
        let alpha = c.alpha * fade_at(c.x, frame.plot_x) * s.dim;
        if alpha <= 0. {
            continue;
        }
        let top = c.open.min(c.close);
        let bottom = c.open.max(c.close);
        let height = (bottom - top).max(1.);
        let x = c.x - c.width / 2.;
        let edge = c.wick / 2.;
        for (a, b) in [(c.high, top), (bottom, c.low)] {
            if b - a > 0.45 {
                square(window, bounds, c.x - edge, a, c.wick, b - a, rgba(ink, alpha * 0.89), edge);
            }
        }
        let body = rect(bounds, x, top, c.width, height);
        if c.live {
            let shadow = gpui_kit::BoxShadow::new(px(0.), px(0.), rgba(ink, alpha * 0.42))
                .blur_radius(px(8.));
            window.paint_drop_shadows(body, px(1.).into(), &[shadow]);
        }
        if height < 2.8 || c.width < 3.5 {
            window.paint_quad(fill(body, rgba(ink, alpha)));
        } else {
            let specular = if p.dark { mix(ink, p.foreground, 0.24) } else { ink };
            let r = (c.width * 0.18).min(1.4);
            window.paint_quad(quad(
                body,
                px(r as f32),
                gradient(
                    118.,
                    rgba(specular, alpha),
                    rgba(ink, alpha * if c.live { 1. } else { 0.54 }),
                ),
                px(0.63),
                rgba(ink, alpha * 0.95),
                Default::default(),
            ));
            if c.width > 6. && height > 6. {
                let cut = rect(bounds, x + 0.73, top + 1., 0.7, height - 2.);
                window.paint_quad(fill(
                    cut,
                    gradient(180., rgba(p.rim, alpha * 2.3), transparent_black()),
                ));
            }
        }
    }
}
