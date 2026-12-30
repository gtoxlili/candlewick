//! Index of the complete watchlist, even when only one row fits below.
//! Order is spatial memory. Neither price updates nor a jump reorders it.
use super::*;
use gpui_kit::component::tooltip::Tooltip;

#[derive(Clone, Copy)]
struct Mark {
    change: f64,
    extremes: Option<(f64, f64)>,
}

impl Mark {
    fn extent(self) -> f64 {
        let (low, high) = self.extremes.unwrap_or_default();
        self.change.abs().max(low.abs()).max(high.abs())
    }
}

fn greatest(marks: &[Option<Mark>]) -> Option<(usize, f64)> {
    // Stable first tie, no artificial winner on an entirely flat list.
    let mut pick = None;
    let mut largest = 0.;
    for (i, &entry) in marks.iter().enumerate() {
        if let Some(mark) = entry
            && mark.extent() > largest
        {
            largest = mark.extent();
            pick = Some((i, largest));
        }
    }
    pick
}

fn slot(t: f32, n: usize) -> usize {
    ((t * n as f32).floor() as usize).min(n.saturating_sub(1))
}

impl Glance {
    pub(super) fn excursions(&self) -> bool {
        self.since && self.at().is_none()
    }

    fn marks(&self) -> Vec<Option<Mark>> {
        let excursions = self.excursions();
        self.watch
            .rows
            .iter()
            .map(|row| {
                if row.stale {
                    return None;
                }
                let change = self.pct(row)?;
                let extremes = if excursions { row.since_range() } else { None };
                Some(Mark { change, extremes })
            })
            .collect()
    }

    pub(super) fn locate(&mut self, index: usize, cx: &mut Context<Self>) {
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        self.select(index, cx);
        cx.notify();
    }

    pub(super) fn jump(&mut self, cx: &mut Context<Self>) {
        if let Some((index, _)) = greatest(&self.marks()) {
            // Keyboard discovery while hovering a historical price uses
            // the same instant after the scroll as it did before.
            if let Some(pointer) = self.cursor {
                self.fix(pointer, cx);
            }
            self.locate(index, cx);
        }
    }

    pub(super) fn strip(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let marks = self.marks();
        let n = marks.len();
        let largest = greatest(&marks);
        let scale = ui::prism::scale_for(largest.map_or(0., |v| v.1));
        let active = self.active();
        let hit = self.strip_bounds.clone();
        let drawing = hit.clone();
        let hint = if self.excursions() { t!("watch.stripSince") } else { t!("watch.strip") };
        let pull = self.can_pull();
        let hint = if pull { format!("{}\n{}", hint, t!("rack.pull")) } else { hint.to_owned() };
        let precise = self.since || self.at().is_some();
        let figure = optics::plate(move |g, _| {
            drawing.set(g.bounds);
            let mid = g.h * 0.5;
            let stride = g.w / n as f32;
            let height = mid - 4.;
            let d = (stride * 0.51).clamp(1.1, 5.8);
            let y = |v: f64| mid - (v / scale) as f32 * height;
            g.fill(0., mid - 0.45, g.w, 0.9, p.faint.opacity(0.57));
            for (i, mark) in marks.into_iter().enumerate() {
                let x = stride * (i as f32 + 0.5);
                if i != 0 && stride > 5.5 {
                    g.fill(x - stride * 0.5 - 0.28, mid - 3., 0.56, 6., p.faint.opacity(0.33));
                }
                if i == active {
                    g.fill(
                        x - stride * 0.46,
                        2.,
                        stride * 0.92,
                        g.h - 4.,
                        optics::gradient(180., p.glow.alpha(0.02), p.glow.alpha(0.134)),
                    );
                    let s = (stride * 0.4).min(3.);
                    g.shape([(x - s, g.h), (x, g.h - s), (x + s, g.h)], p.glow);
                }
                let Some(mark) = mark else {
                    g.dot((x, mid), 1.8, p.background);
                    g.arc((x, mid), 1.5, (0., std::f32::consts::TAU), 0.9, p.faint);
                    continue;
                };
                let tone =
                    if precise { p.measured(mark.change) } else { p.movement(Some(mark.change)) };
                if let Some((low, high)) = mark.extremes {
                    g.fill(x - 0.45, y(high), 0.9, y(low) - y(high), p.muted.opacity(0.88));
                    for edge in [low, high] {
                        if (y(edge) - mid).abs() > 1. {
                            g.fill(x - d * 0.42, y(edge) - 0.45, d * 0.84, 0.9, p.muted);
                        }
                    }
                }
                let end = y(mark.change);
                g.fill(
                    x - d * 0.5,
                    mid.min(end),
                    d,
                    (mid - end).abs(),
                    optics::gradient(90., tone.opacity(0.95), tone.opacity(0.49)),
                );
                if d > 3.9 && (mid - end).abs() >= 2. {
                    g.fill(x - d * 0.5, mid.min(end), 0.8, (mid - end).abs(), tone);
                }
                g.fill(x - d * 0.5, end - 0.6, d, 1.2, tone);
                if let Some((winner, _)) = largest
                    && i == winner
                {
                    // A glint identifies exactly where B will land, at
                    // the furthest observed point rather than today's close.
                    let (low, high) = mark.extremes.unwrap_or_default();
                    let peak = if mark.change.abs() >= low.abs().max(high.abs()) {
                        mark.change
                    } else if low.abs() > high.abs() {
                        low
                    } else {
                        high
                    };
                    g.bloom((x, y(peak)), 5.8, p.brass.opacity(0.77));
                    g.dot((x, y(peak)), d.clamp(1.15, 1.72), p.brass);
                }
            }
        })
        .size_full();
        let index = move |x: Pixels| {
            let area = hit.get();
            slot(f32::from(x - area.left()) / f32::from(area.size.width).max(1.), n)
        };
        let down = index.clone();
        div().flex_1().min_w_0().flex().mx_2().items_center().justify_center().child(
            div()
                .id("quick-strip")
                .stepper(active as f64, n.saturating_sub(1) as f64, cx, |this, next, _, cx| {
                    let i = this.active();
                    if !this.watch.rows.is_empty() {
                        this.locate(
                            if next {
                                (i + 1).min(this.watch.rows.len() - 1)
                            } else {
                                i.saturating_sub(1)
                            },
                            cx,
                        );
                    }
                })
                .aria_label(t!("workspace.watchlist"))
                .aria_value(self.watch.rows[active].instrument.quote_label())
                .aria_description(hint.clone())
                .aria_numeric_value_step(1.)
                .aria_keyshortcuts(if pull { "ArrowUp ArrowDown W" } else { "ArrowUp ArrowDown" })
                .test_support()
                .w_full()
                .max_w(px((n as f32 * 13.5).clamp(55., 193.)))
                .h(px(28.))
                .cursor(CursorStyle::ResizeLeftRight)
                .child(figure)
                .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                        let i = down(e.position.x);
                        if pull {
                            this.grip =
                                Some(rack::Grip::new(e.position.x, this.strip_bounds.get(), i));
                        }
                        this.locate(i, cx);
                    }),
                )
                .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button == Some(MouseButton::Left) && this.rack.is_none() {
                        let row = index(e.position.x);
                        if this.grip.is_some() {
                            this.grip =
                                Some(rack::Grip::new(e.position.x, this.strip_bounds.get(), row));
                        }
                        if row != this.active() {
                            this.locate(row, cx);
                        }
                    }
                })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_round_trip_counts_but_not_a_missing_observation() {
        let a = Mark { change: 0., extremes: Some((-5., 2.)) };
        let b = Mark { change: 4., extremes: None };
        assert_eq!(greatest(&[None, Some(b), Some(a)]), Some((2, 5.)));
        assert_eq!(greatest(&[Some(b), Some(b)]), Some((0, 4.)));
        assert_eq!(greatest(&[None, Some(Mark { change: 0., extremes: None })]), None);
        for i in 0..30 {
            assert_eq!(slot((i as f32 + 0.5) / 30., 30), i);
        }
        assert_eq!(slot(1., 30), 29);
    }
}
