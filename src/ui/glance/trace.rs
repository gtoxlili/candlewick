//! An aligned playhead across the watchlist. Only observations made by the
//! indicated time qualify. Never jump to a future observation across a gap.

use gpui_kit::{
    Context, CursorStyle, Div, InteractiveElement as _, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, div, px,
};

use super::{
    Glance, INSET, Palette, Row, format,
    observations::{Cursor, Scale},
    optics,
};
use crate::{
    tape::Sample,
    ui::access::Measure as _,
    ui::{
        chart::labels,
        watch::{price_at, sample_at},
    },
};

pub(super) struct Capture {
    pub(super) at: u64,
    pub(super) prices: std::collections::HashMap<String, Sample>,
    pub(super) precise: bool,
    pub(super) receipt: Option<crate::tape::Stamp>,
}

impl Glance {
    pub(super) fn at(&self) -> Option<u64> {
        self.pinned.as_ref().map(|pin| pin.at).or_else(|| self.cursor.map(|c| c.at))
    }

    pub(super) fn unpin(&mut self, cx: &mut Context<Self>) {
        self.pinned = None;
        self.cursor = None;
        self.probing.to(0., 345., cx);
        cx.notify();
    }

    pub(super) fn pin(&mut self, at: u64, cx: &mut Context<Self>) {
        self.fix(Cursor::time(at), cx)
    }

    /// Freeze the actual numbers, too. Another tick in the current 5 s
    /// bucket must not silently change the value that was just pinned.
    pub(super) fn fix(&mut self, point: Cursor, cx: &mut Context<Self>) {
        let at = point.at;
        let prices = self
            .watch
            .rows
            .iter()
            .filter_map(|row| self.read_at(row, point).map(|value| (row.id.clone(), value)))
            .collect();
        self.cursor = None;
        self.pinned = Some(Capture { at, prices, precise: point.exact.is_some(), receipt: None });
        self.probing.to(1., 322., cx);
        cx.notify();
    }

    fn read_at(&self, row: &Row, point: Cursor) -> Option<Sample> {
        if let Some(mark) = point.exact
            && self.watch.rows.get(self.active()).is_some_and(|r| r.id == row.id)
        {
            return Some(mark);
        }
        sample_at(&row.samples, point.at)
    }

    pub(super) fn step(&mut self, right: bool, cx: &mut Context<Self>) {
        let Some(at) = self.at() else { return };
        let Some(row) = self.watch.rows.get(self.active()) else { return };
        let data = &row.samples;
        let position = if right {
            Some(data.partition_point(|s| s.at <= at))
        } else {
            data.partition_point(|s| s.at < at).checked_sub(1)
        };
        let Some(base) = position.and_then(|i| data.get(i)) else {
            return;
        };
        let mut next = Cursor::time(base.at);
        if self.since
            && let Some(mark) = row.since
        {
            for point in [mark.low, mark.high] {
                if point.price != mark.start.price
                    && ((right && point.at > at && point.at < next.at)
                        || (!right && point.at < at && point.at > next.at))
                {
                    next = Cursor::receipt(point);
                }
            }
        }
        self.fix(next, cx);
    }

    pub(super) fn anchor(&self, row: &Row) -> Option<Sample> {
        if let Some(pin) = &self.pinned {
            pin.prices.get(&row.id).copied()
        } else {
            self.read_at(row, self.cursor?)
        }
    }

    pub(super) fn baseline(&self, row: &Row) -> (Option<f64>, String) {
        if let Some(at) = self.at() {
            let mark = self.anchor(row);
            let time = mark.map_or(at, |s| s.at);
            let stamp = if self.pinned.as_ref().is_some_and(|pin| pin.precise) {
                format::clock_ms(time)
            } else {
                format::clock(time as f64)
            };
            return (mark.map(|s| s.price), stamp);
        }
        if self.since {
            let label = self
                .watch
                .last_look
                .map(|at| labels::candle_label(at as f64 / 1000., 1, 0))
                .unwrap_or_else(|| t!("watch.prior").into());
            (row.since.map(|mark| mark.start.price), label)
        } else {
            (row.quote.map(|q| q.open).filter(|v| *v > 0.), row.basis().to_owned())
        }
    }

    pub(super) fn direction(&self, row: &Row, pct: Option<f64>, p: Palette) -> gpui_kit::Hsla {
        if row.stale {
            p.faint
        } else if self.at().is_some() || self.since {
            pct.map_or(p.faint, |n| p.measured(n))
        } else {
            p.movement(pct)
        }
    }
    pub(super) fn print_pct(&self, v: f64) -> String {
        if self.at().is_some() || self.since {
            format::measured_pct(v)
        } else {
            format::change_signed(v)
        }
    }

    pub(super) fn pct(&self, row: &Row) -> Option<f64> {
        if self.at().is_none() {
            return row.movement(self.since);
        }
        if row.stale {
            return None;
        }
        format::change_pct(row.quote?.last, self.anchor(row)?.price)
    }

    pub(super) fn trace(&self, row: &Row, p: Palette, cx: &mut Context<Self>) -> Div {
        let data = row.samples.clone();
        let mut track = div()
            .mx(px(INSET))
            .h(px(self.space.trace - 5.))
            .mb(px(5.))
            .flex_shrink_0()
            .flex()
            .flex_col();
        if !row.has_trail() {
            if let Some(book) = super::receipt::publication(row, p) {
                return track.child(book.size_full());
            }
            if self.watch.rows.len() == 1
                && let Some(tape) = super::receipt::band(row, p)
            {
                return track.child(tape);
            }
            return self.section(track, p, cx);
        }
        let start = data[0].at;
        let end = self.watch.now.max(start + 1);
        let cursor = self.at();
        let anchor = self.anchor(row).filter(|s| s.at >= start && s.at <= end);
        let bounds = self.trace_bounds.clone();
        let since = if self.since { row.since } else { None };
        let scale = Scale::new(&data, end, since, anchor);
        let pick = data.clone();
        let activate = data.clone();
        let brief =
            anchor.is_some_and(|s| scale.marks().any(|r| s.at == r.at && s.price == r.price));
        let color = if row.stale { p.faint } else { p.glow };
        let at = cursor.unwrap_or_else(|| data.last().unwrap().at).clamp(start, end);
        // Once pinned, a missing observation stays missing. A late receipt
        // in that same bucket must not change the spoken reading either.
        let reading = if cursor.is_some() { anchor } else { data.last().copied() }.map_or_else(
            || t!("watch.noSample").to_owned(),
            |r| {
                format!(
                    "{}   {}",
                    format::clock_ms(r.at),
                    format::quote(r.price, row.instrument.decimals)
                )
            },
        );
        let diamond =
            brief || (!self.turning && cursor.is_none() && scale.marks().next().is_some());
        let hint = match self.at() {
            Some(_) if anchor.is_none() => t!("watch.noSample").to_owned(),
            Some(at) if brief => {
                t!("watch.touched", time = format::clock_ms(at))
            }
            Some(_) if self.pinned.is_some() => t!("watch.pinnedHint").into(),
            Some(at) => {
                if price_at(&data, at).is_some() {
                    t!("watch.playhead", time = format::clock(at as f64))
                } else {
                    t!("watch.noSample").to_owned()
                }
            }
            None if self.turning => t!("watch.rotate").to_owned(),
            None if scale.marks().next().is_some() => t!("watch.diamond").to_owned(),
            None => t!("watch.observedHint").to_owned(),
        };
        let line = optics::plate(move |g, _| {
            bounds.set(g.bounds);
            let (w, h) = (g.w, g.h);
            let x = |time: u64| scale.x(time, w);
            let y = |price: f64| scale.y(price, h);
            if let Some(mark) = anchor {
                let left = x(mark.at);
                let right = x(data.last().unwrap().at);
                g.fill(
                    left,
                    0.,
                    right - left,
                    h,
                    optics::gradient(90., p.brass.alpha(0.12), p.brass.alpha(0.012)),
                );
                g.fill(left, y(mark.price), right - left, 0.74, p.brass.opacity(0.43));
            }
            for i in 0..=120 {
                let n = if i % 10 == 0 {
                    5.
                } else if i % 5 == 0 {
                    3.
                } else {
                    1.5
                };
                g.fill(
                    (w - 1.) * i as f32 / 120.,
                    h - n,
                    0.65,
                    n,
                    if i % 10 == 0 { p.faint } else { p.input },
                );
            }
            let mut runs = Vec::with_capacity(data.len() + 3);
            for run in data.chunk_by(|_, b| !b.gap) {
                if run.len() == 1 {
                    g.dot((x(run[0].at), y(run[0].price)), 1., color);
                    continue;
                }
                runs.clear();
                runs.extend(run.iter().map(|obs| (x(obs.at), y(obs.price))));
                let bottom = h - 1.;
                let first = runs.first().unwrap().0;
                let last = runs.last().unwrap().0;
                let faded = color.alpha(0.);
                let fill =
                    optics::gradient(180., color.alpha(if p.dark { 0.22 } else { 0.145 }), faded);
                g.shape(runs.iter().copied().chain([(last, bottom), (first, bottom)]), fill);
                // The engraving ends at the recorded price. It has no
                // independent slope or randomly generated waveform.
                for point in runs.iter().step_by((runs.len() / 115).max(1)) {
                    g.fill(
                        point.0,
                        point.1 + 1.,
                        0.6,
                        (bottom - point.1 - 1.).max(0.),
                        optics::gradient(180., color.opacity(0.28), faded),
                    );
                }
                g.stroke(runs.iter().copied(), 4.3, color.opacity(0.09));
                g.stroke(
                    runs.iter().copied(),
                    1.35,
                    optics::gradient(90., p.violet.opacity(0.84), color),
                );
            }
            if let Some(point) = data.last() {
                let pt = (x(point.at), y(point.price));
                g.bloom(pt, 10., color.opacity(0.7));
                g.dot(pt, 2.8, color);
                g.dot(pt, 1.4, p.background);
            }
            scale.draw(g, p);
            if let Some(at) = cursor.filter(|at| *at >= start && *at <= end) {
                let pin = x(at);
                g.fill(pin, 0., 1., h, p.brass.opacity(0.78));
                if let Some(mark) = anchor {
                    g.sparkle((x(mark.at), y(mark.price)), 6., p.brass);
                }
            }
        })
        .size_full();
        track = track.child(
            div()
                .id("quick-timeline")
                .stepper((at - start) as f64, (end - start) as f64, cx, |this, next, _, cx| {
                    if this.at().is_none()
                        && let Some(pt) =
                            this.watch.rows.get(this.active()).and_then(|r| r.samples.last())
                    {
                        this.pin(pt.at, cx);
                    }
                    this.step(next, cx);
                })
                .aria_label(t!("study.local"))
                .aria_value(reading)
                .aria_description(hint.clone())
                .test_support()
                .cursor(CursorStyle::ResizeLeftRight)
                .flex_1()
                .min_h_0()
                .child(line)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        if event.click_count >= 2 {
                            this.unpin(cx);
                        } else {
                            let point =
                                scale.pick(event.position, this.trace_bounds.get(), &activate);
                            if !event.modifiers.shift {
                                this.prepare_dial(event.position, scale, point.at);
                            }
                            this.fix(point, cx);
                        }
                    }),
                )
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    let hit = scale.pick(event.position, this.trace_bounds.get(), &pick);
                    if event.pressed_button == Some(MouseButton::Left) {
                        if this.arm.is_some() || this.dial.is_some() {
                            return;
                        }
                        let row = &this.watch.rows[this.active()];
                        if this.at() != Some(hit.at) || this.anchor(row) != this.read_at(row, hit) {
                            this.fix(hit, cx);
                        }
                    } else if this.pinned.is_none() && this.cursor != Some(hit) {
                        this.probing.to(1., 322., cx);
                        this.cursor = Some(hit);
                        cx.notify();
                    }
                }))
                .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                    if !inside && this.cursor.take().is_some() {
                        this.probing.to(0., 345., cx);
                        cx.notify();
                    }
                })),
        );
        track.child(
            div()
                .h(px(15.))
                .text_color(if cursor.is_some() { p.brass } else { p.faint })
                .text_size(px(10.))
                .flex()
                .items_center()
                .justify_between()
                .child(format::clock(start as f64))
                .child(
                    div()
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap(px(4.))
                        .children(diamond.then(|| {
                            optics::plate(move |g, _| {
                                g.stroke(
                                    [(4., 0.65), (7.2, 4.), (4., 7.35), (0.8, 4.), (4., 0.65)],
                                    1.1,
                                    p.brass,
                                );
                                g.dot((4., 4.), 0.9, p.brass);
                            })
                            .size(px(8.))
                        }))
                        .child(div().min_w_0().truncate().child(hint)),
                )
                .child(format::clock(end as f64)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tape::Sample;
    #[test]
    fn a_cursor_in_a_gap_does_not_borrow_the_next_quote() {
        let samples = [
            Sample { at: 3100, price: 91., gap: false },
            Sample { at: 7600, price: 150., gap: true },
        ];
        assert_eq!(price_at(&samples, 3100), Some(91.));
        assert_eq!(price_at(&samples, 7600), Some(150.));
        for at in [310, 7550, 59900] {
            assert_eq!(price_at(&samples, at), None);
        }
    }
}
