//! First launch, recently added symbols and NAVs have no intraday trail.
//! Show the cross section of available watchlist changes in that space.

use super::*;
use candlewick_prism::rack::{Focus, Ray};
use gpui_kit::{Hsla, component::tooltip::Tooltip};
use optics::Align::{Center, End, Start};

pub(super) fn glass(
    p: Palette,
    coating: super::Prism,
    kind: candlewick_prism::Coating,
) -> impl IntoElement + Styled {
    use candlewick_prism::Coating;
    optics::plate(move |g, _| {
        let (w, h) = (g.w, g.h);
        coating.coat(g, p, kind);
        g.fill(14., 0., w - 28., 0.85, optics::gradient(90., p.rim.opacity(0.98), p.rim.alpha(0.)));
        g.fill(
            0.,
            14.,
            0.85,
            h - 28.,
            optics::gradient(180., p.rim.opacity(0.76), p.rim.alpha(0.)),
        );
        // Fine graduation across the top frame, away from the numbers.
        g.fill(17., 42., w - 34., 0.7, optics::gradient(90., p.border, p.border.alpha(0.)));
        g.fill(w - 149., 42., 133., 0.7, optics::gradient(90., p.border.alpha(0.), p.border));
        let sole = match kind {
            Coating::Plot { .. } | Coating::Hours => 34.,
            Coating::Dial { .. } => 42.,
            _ => layout::FOOTER,
        };
        g.fill(0., h - sole, w, sole, p.background.alpha(if p.dark { 0.11 } else { 0.19 }));
    })
}

#[derive(Clone, Copy)]
struct Dot {
    row: usize,
    gain: f32,
    ink: Hsla,
    offset: f32,
}

impl Dot {
    fn position(self, w: f32, h: f32) -> (f32, f32) {
        (Focus::output(self.gain) * w, (h * Focus::PLANE + self.offset).clamp(4., h.max(9.) - 4.))
    }
}

pub(super) struct Fan {
    limit: f64,
    dots: Vec<Dot>,
    optic: Focus,
}

impl Fan {
    pub(super) fn new(
        values: impl Iterator<Item = Option<(f64, Hsla)>>,
        selected: usize,
        limit: f64,
    ) -> Self {
        let mut dots = Vec::new();
        let lanes = values
            .enumerate()
            .map(|(row, reading)| {
                let (value, ink) = reading?;
                let gain = (value / limit) as f32;
                dots.push(Dot { row, gain, ink, offset: 0. });
                Some(Ray { gain, rgb: ui::prism::rgb(ink) })
            })
            .collect();
        dots.sort_by(|a, b| a.gain.total_cmp(&b.gain));
        for group in dots.chunk_by_mut(|a, b| b.gain - a.gain < 0.045) {
            let last = group.len() as f32 - 1.;
            let dy = (20. / last.max(1.)).min(6.);
            for (i, point) in group.iter_mut().enumerate() {
                point.offset = (i as f32 - last * 0.5) * dy;
            }
        }
        // A selected point is always the last mark laid on the scale.
        if let Some(i) = dots.iter().position(|pt| pt.row == selected) {
            let active = dots.remove(i);
            dots.push(active);
        }
        Self { limit, dots, optic: Focus { lanes, selected } }
    }

    pub(super) fn draw(
        self,
        lens: Prism,
        p: Palette,
        phase: f32,
        caption: String,
        cx: &Context<Glance>,
    ) -> impl IntoElement + Styled + use<> {
        let Self { limit, dots, optic } = self;
        let selected = optic.selected;
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let area = bounds.clone();
        let hit = dots.clone();
        let n = optic.lanes.len();
        let count = dots.len();
        let chart = optics::plate(move |g, cx| {
            area.set(g.bounds);
            let h = (g.h - 15.).max(10.);
            let y = h * Focus::PLANE;
            let x = g.w * 0.5;
            let roomy = h > 56.;
            let top = if roomy { 4. } else { 1. };
            let strip = g.rect(0., 0., g.w, h);
            let mut glass = optics::Plate { window: g.window, bounds: strip, w: g.w, h };
            if n >= 2 && count > 0 {
                lens.focus(&mut glass, optic, p, phase);
            }
            let muted = p.muted;
            let ink = if count > 0 { muted } else { p.faint };
            let left = Focus::output(-1.) * g.w;
            g.fill(left, y - 0.36, g.w - 2. * left, 0.72, p.faint);
            g.fill(x - 0.37, y - 7. - top, 0.74, 14. + top, muted);
            for i in -50_i32..=50 {
                let k = if i % 10 == 0 {
                    4.
                } else if i % 5 == 0 {
                    2.6
                } else {
                    1.1
                };
                let tick = Focus::output(i as f32 / 50.) * g.w;
                g.fill(
                    tick - 0.36,
                    y - k,
                    0.72,
                    k * 2.,
                    if i % 10 == 0 { p.faint } else { p.input },
                );
            }
            for d in dots {
                let point = d.position(g.w, h);
                if d.offset != 0. {
                    g.fill(point.0 - 0.4, point.1.min(y), 0.8, (point.1 - y).abs(), d.ink);
                }
                let r = if d.row == selected { 3.2 } else { 2.42 };
                g.bloom(point, r * 2.3, d.ink.opacity(0.64));
                g.dot(point, r + 1., p.plot);
                g.dot(point, r, d.ink);
                if d.row == selected {
                    g.arc(point, r + 2.3, (0., std::f32::consts::TAU), 1., p.brass);
                }
            }
            let below = g.h - 7.;
            if count > 0 {
                let max = format::amount(limit);
                g.numeral((1., below), format!("−{max}%"), (10.5, 68.), ink, Start, cx);
                g.numeral((g.w - 1., below), format!("+{max}%"), (10.5, 68.), ink, End, cx);
            }
            g.fit((x, below), caption, (11., g.w - 140.), ink, Center, cx);
        })
        .size_full();
        div()
            .id("quick-field")
            .test_support()
            .w_full()
            .cursor_pointer()
            .tooltip(|w, cx| Tooltip::new(t!("watch.fieldInfo")).build(w, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let b = bounds.get();
                    let width = f32::from(b.size.width);
                    let height = f32::from(b.size.height) - 15.;
                    let x = f32::from(e.position.x - b.left());
                    let y = f32::from(e.position.y - b.top());
                    let pick = hit
                        .iter()
                        .filter_map(|d| {
                            let point = d.position(width, height);
                            let dst = (point.0 - x).hypot(point.1 - y);
                            (dst < 14.).then_some((d.row, dst))
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|v| v.0);
                    let pupil = (height > 45. && y < height * 0.46)
                        .then(|| ((x / width * n as f32) as usize).min(n.saturating_sub(1)));
                    if let Some(i) = pick.or(pupil) {
                        if let Some(r) = this.rack.as_mut() {
                            r.choose_lane(i);
                            cx.notify();
                        } else {
                            this.locate(i, cx);
                        }
                    }
                }),
            )
            .child(chart)
    }
}

impl Glance {
    pub(super) fn section(&self, track: Div, p: Palette, cx: &mut Context<Self>) -> Div {
        let values = self.watch.rows.iter().map(|row| {
            if row.stale {
                return None;
            }
            let pct = self.pct(row)?;
            Some((pct, self.direction(row, Some(pct), p)))
        });
        let limit =
            ui::prism::scale_for(values.clone().flatten().map(|q| q.0.abs()).fold(0., f64::max));
        let fan = Fan::new(values, self.active(), limit);
        let count = fan.dots.len();
        let caption = if count == 0 {
            t!("watch.noTrail").to_owned()
        } else {
            t!("watch.field", count = count)
        };
        track.child(fan.draw(self.fan.clone(), p, 1., caption, cx).flex_1().min_h_0())
    }
}
