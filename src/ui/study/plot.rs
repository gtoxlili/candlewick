//! Shared pointer, price and time geometry for the relief and flat readings.

use candlewick_prism::relief::{Projection, Relief};
use gpui_kit::{
    App, Context, CursorStyle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, Point, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window, div,
};
use std::sync::Arc;

use super::{MarketView, Period, color};
use crate::{
    format,
    ui::{
        optics::{self, Align, Plate},
        prism::Prism,
        theme::Palette,
    },
};

struct Frame {
    first: i64,
    last: i64,
    anchor: i64,
    reading: Option<i64>,
    dates: super::Clock,
    mix: f32,
    period: Period,
    spread: f32,
    extent: f64,
    planes: Arc<Relief>,
    names: Vec<(usize, String)>,
    values: Vec<Option<String>>,
}

impl Frame {
    fn fraction(&self, t: i64) -> f32 {
        if self.mix > 0.
            && let Ok(i) = self.dates.0.binary_search(&t)
        {
            self.dates.x(i, self.mix)
        } else {
            ((t - self.first) as f64 / (self.last - self.first) as f64) as f32
        }
    }

    fn paint(&self, glass: &Prism, g: &mut Plate, p: Palette, cx: &mut App) {
        let space = Projection::new(g.w, g.h, self.spread, self.planes.lines.len());
        let mut labels = Vec::new();
        let open = self.spread;
        let flat = 1. - open;
        // Light graduations always refer to the same signed percentage range.
        if flat > 0. {
            for i in -4i32..=4 {
                let level = i as f32 / 4.;
                let a = space.at(0., level, 0.5);
                let b = space.at(1., level, 0.5);
                g.stroke(
                    [a, b],
                    if i == 0 { 1. } else { 0.55 },
                    if i == 0 { p.faint.opacity(flat) } else { p.border.opacity(flat) },
                );
                if i % 2 == 0 || g.h > 330. {
                    let pct = f64::from(level) * self.extent;
                    let label =
                        if i == 0 { "0".to_string() } else { format!("{}%", format::amount(pct)) };
                    g.label((a.0 - 8., a.1), label, 10., p.muted.opacity(flat), Align::End, cx);
                }
            }
        }
        self.time_axis(g, space, p, cx);
        glass.relief(g, self.planes.clone(), p.dark, self.spread);

        // Crisp GPU paths on top of the projected volume remain fully
        // legible on a renderer without mutable-texture support.
        for (i, line) in self.planes.lines.iter().enumerate() {
            let (slot, name) = &self.names[i];
            let ink = color(*slot, p);
            let lane = space.lane(i);
            let start = space.at(0., 0., lane);
            let end = space.at(1., 0., lane);
            if open > 0. {
                g.stroke([start, end], 0.8, ink.opacity(0.44 * open));
                g.fit(
                    (start.0 - 9., start.1),
                    name.clone(),
                    (11., 57.),
                    ink.opacity(open * open),
                    Align::End,
                    cx,
                );
                let lo = space.at(0., -1., lane);
                let hi = space.at(0., 1., lane);
                let alpha = if i == 0 { 1. } else { 0.55 };
                g.stroke([lo, hi], 0.75, ink.opacity(alpha * 0.33 * open));
                for tick in -5..=5 {
                    let a = space.at(0., tick as f32 / 5., lane);
                    let w = if tick % 5 == 0 { 6. } else { 2.5 };
                    g.fill(a.0 - w, a.1, w, 0.7, ink.opacity(alpha * 0.6 * open));
                }
            }
            if !line.light.is_empty() {
                for (j, (point, light)) in line.points.iter().zip(&line.light).enumerate() {
                    let spot = space.at(point.x, point.y, lane);
                    if j > 0 && !point.gap && light.edge > 0. {
                        let prev = line.points[j - 1];
                        g.stroke(
                            [space.at(prev.x, prev.y, lane), spot],
                            1.35 - 0.24 * open,
                            ink.opacity(light.edge * if p.dark { 0.69 } else { 0.92 }),
                        );
                    }
                    if light.point > 0. {
                        g.dot(spot, 1.35, ink.opacity(light.point * 0.87));
                    }
                }
            } else {
                for run in line.points.chunk_by(|_, b| !b.gap) {
                    let positions = run.iter().map(|pt| space.at(pt.x, pt.y, lane));
                    if run.len() > 1 {
                        g.stroke(
                            positions,
                            1.35 - 0.24 * open,
                            ink.opacity(if p.dark { 0.69 } else { 0.92 }),
                        );
                        if self.period.daily() {
                            for (index, obs) in run.iter().enumerate() {
                                let pos = space.at(obs.x, obs.y, lane);
                                let end = index == 0 || index + 1 == run.len();
                                g.dot(
                                    pos,
                                    if end { 1.65 } else { 1.1 },
                                    ink.opacity(if end { 0.96 } else { 0.73 }),
                                );
                            }
                        }
                    } else if let Some(pt) = run.first() {
                        g.dot(space.at(pt.x, pt.y, lane), 1.55, ink);
                    }
                }
            }
            if let Some(last) = line.points.last() {
                let tip = space.at(last.x, last.y, lane);
                if self.reading.is_none() {
                    labels.push((i, tip));
                }
                g.dot(tip, 3.2, ink);
                g.dot(tip, 1.4, if p.dark { gpui_kit::white() } else { p.background });
            }
        }

        if open > 0.0 {
            let left = space.at(0., 1., space.lane(0));
            g.label(
                (left.0 + 2., (left.1 - 8.).max(7.5)),
                format!("±{}%", format::amount(self.extent)),
                10.,
                p.muted.opacity(open),
                Align::Start,
                cx,
            );
        }
        let t = self.fraction(self.anchor);
        if self.anchor != self.first || self.reading.is_some() {
            let a = space.at(t, 0., space.lane(0));
            let b = space.at(t, 0., space.lane(self.planes.lines.len() - 1));
            g.stroke([a, b], 1., p.brass.opacity(0.78));
            for i in 0..self.planes.lines.len() {
                let lane = space.lane(i);
                let pos = space.at(t, 0., lane);
                g.stroke(
                    [space.at(t, -1., lane), space.at(t, 1., lane)],
                    0.8,
                    p.brass.opacity(0.51),
                );
                g.dot(pos, 4.1, p.brass);
                g.dot(pos, 2.65, p.background);
                g.dot(pos, 1.5, p.brass);
            }
        }
        if let Some(reading) = self.reading {
            let t = self.fraction(reading);
            let a = space.at(t, 0., space.lane(0));
            let b = space.at(t, 0., space.lane(self.planes.lines.len() - 1));
            let cone = |pt: (f32, f32), d: f32| (pt.0 + d, pt.1);
            if open > 0. {
                g.shape(
                    [cone(a, -5.), cone(a, 5.), cone(b, 5.), cone(b, -5.)],
                    p.glow.alpha(0.11 * open),
                );
                g.stroke([a, b], 1., p.foreground.opacity(0.68));
            }
            for (i, line) in self.planes.lines.iter().enumerate() {
                let lane = space.lane(i);
                let ink = color(self.names[i].0, p);
                let Some(obs) = line.points.iter().find(|pt| pt.x == t) else { continue };
                let node = space.at(t, obs.y, lane);
                g.stroke(
                    [space.at(t, -1., lane), space.at(t, 1., lane)],
                    0.65,
                    p.foreground.opacity(0.45),
                );
                g.bloom(node, 13., ink.opacity(0.76));
                g.dot(node, 4.25, p.background);
                g.dot(node, 2.8, ink);
                g.dot(node, 1.35, p.background);
                labels.push((i, node));
            }
        }

        let positions = optics::layout_labels(
            &labels.iter().map(|(_, pt)| pt.1).collect::<Vec<_>>(),
            12.,
            g.h - 34.,
            17.,
        );
        for ((i, pt), y) in labels.into_iter().zip(positions) {
            let Some(value) = self.values[i].as_ref() else { continue };
            let ink = color(self.names[i].0, p);
            let x = g.w - 60.;
            let start = (pt.0 + 5., pt.1);
            let stop = (x - 5., y);
            let elbow = (start.0 + 9.).min(stop.0 - 5.);
            let alpha = if self.reading.is_some() { 0.26 } else { 0.5 };
            g.stroke([start, (elbow, pt.1), (stop.0 - 4., y), stop], 0.8, ink.opacity(alpha));
            let size = if value.len() > 9 { 9. } else { 11. };
            g.label((x, y), value.clone(), size, ink, Align::Start, cx);
        }
    }

    fn time_axis(&self, g: &mut Plate, space: Projection, p: Palette, cx: &mut App) {
        let origin = space.at(0., 0., 0.5).0;
        let length = space.at(1., 0., 0.5).0 - origin;
        let bottom = g.h - 19.;
        let span = self.last - self.first;
        let spacing = if self.period == Period::Day { 92. } else { 79. };
        let target = span as f32 * spacing / length.max(1.);
        let step = match self.period {
            Period::Local => [5, 10, 15, 30, 60, 120, 300, 600, 900, 1200, 1800, 3600]
                .into_iter()
                .find(|&t| t as f32 >= target)
                .unwrap_or(3600),
            Period::Day => [900, 1800, 3600, 7200, 10800, 14400, 21600, 43200]
                .into_iter()
                .find(|&t| t as f32 >= target)
                .unwrap_or(43200),
            Period::Month | Period::Quarter => [1, 2, 3, 5, 7, 10, 14, 21, 30]
                .into_iter()
                .map(|d| d * 86400)
                .find(|&t| t as f32 >= target)
                .unwrap_or(30 * 86400),
        };
        let minor = if matches!(self.period, Period::Month | Period::Quarter) {
            86400
        } else {
            (step / 10).max(1)
        };
        let mut stamp = self.first.div_euclid(minor) * minor;
        let cursor = self.reading.map(|time| space.at(self.fraction(time), 0., 0.5).0);
        while stamp <= self.last && self.mix < 0.01 {
            if stamp >= self.first {
                let x = space.at(self.fraction(stamp), 0., 0.5).0;
                let major = stamp % step == 0;
                let height = if major { 6. } else { 2.2 };
                g.fill(x, bottom - height, 0.8, height, if major { p.faint } else { p.input });
                if major && cursor.is_none_or(|at| (x - at).abs() > spacing * 0.92) {
                    g.label(
                        (x, bottom + 10.),
                        self.period.stamp(stamp),
                        10.,
                        p.muted,
                        Align::Center,
                        cx,
                    );
                }
            }
            stamp += minor;
        }
        // Only dates shared by all measured layers can be chosen as an
        // origin. Mark them separately from the regular calendar ticks.
        let count = self.dates.0.len();
        let stride = ((count.saturating_sub(1)) as f32 * (spacing + 10.) / length.max(1.))
            .ceil()
            .max(1.) as usize;
        let mut last_label = f32::NEG_INFINITY;
        for (i, &time) in self.dates.0.iter().enumerate() {
            let x = space.at(self.fraction(time), 0., 0.5).0;
            if self.mix >= 0.01
                && i % stride == 0
                && x - last_label > spacing - 4.
                && cursor.is_none_or(|at| (x - at).abs() > spacing * 0.92)
            {
                g.label(
                    (x, bottom + 10.),
                    self.period.stamp(time),
                    10.,
                    p.muted,
                    Align::Center,
                    cx,
                );
                last_label = x;
            }
            let pinned = self.anchor == time;
            g.dot(
                (x, bottom - 8.5),
                if pinned { 1.65 } else { 0.9 },
                if pinned { p.brass } else { p.glow.opacity(0.66) },
            );
        }
        if let Some((x, time)) = cursor.zip(self.reading) {
            g.fill(x - 0.5, bottom - 7., 1., 7., p.glow);
            g.label((x, bottom + 10.), self.period.stamp(time), 11., p.glow, Align::Center, cx);
        }
    }
}

impl MarketView {
    fn pick(
        &self,
        pos: Point<Pixels>,
        held: Option<f32>,
        cx: &gpui_kit::App,
    ) -> Option<(f32, i64)> {
        let rect = self.layout.get();
        let spread = self.shift.sample(cx);
        let space = Projection::new(
            f32::from(rect.size.width),
            f32::from(rect.size.height),
            spread,
            self.study.glass.lines.len(),
        );
        let (x, y) = (f32::from(pos.x - rect.left()), f32::from(pos.y - rect.top()));
        self.study.clock.interval()?;
        let phase = if self.history.period.daily() { self.dates.sample(cx) } else { 0. };
        let mix = super::Clock::alignment(phase);
        let at = |lane| self.study.clock.pick(space.time(x, lane), mix);
        if let Some(lane) = held {
            return Some((lane, at(lane)?));
        }
        let mut lane = space.lane_at(y);
        let mut distance = 12.;
        for (i, line) in self.study.planes(phase).lines.iter().enumerate() {
            let z = space.lane(i);
            let t = space.time(x, z);
            let index = line.points.partition_point(|p| p.x < t);
            let candidates =
                &line.points[index.saturating_sub(1)..(index + 1).min(line.points.len())];
            for pt in candidates {
                let spot = space.at(pt.x, pt.y, z);
                let d = (spot.0 - x).hypot(spot.1 - y);
                if d < distance {
                    distance = d;
                    lane = z;
                }
            }
        }
        Some((lane, at(lane)?))
    }

    fn point_at(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let held = event.pressed_button == Some(MouseButton::Left);
        let at = self.pick(event.position, held.then_some(self.drag_lane), cx).map(|(_, at)| at);
        if self.hover != at {
            self.hover = at;
            if event.pressed_button == Some(MouseButton::Left) {
                self.set_basis(at, cx);
            }
            cx.notify();
        }
    }

    fn pin(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        let Some((lane, time)) = self.pick(event.position, None, cx) else { return };
        self.drag_lane = lane;
        let at = Some(time);
        self.highlight = false;
        self.hover = at;
        self.set_basis(if event.click_count > 1 { None } else { at }, cx);
        cx.notify();
    }

    pub(super) fn plot(
        &self,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let study = &self.study;
        let (first, last) = study.clock.interval().unwrap();
        let anchor = study.anchor().unwrap();
        let reading = self.reading();
        let names = self.names();
        let values = names
            .iter()
            .map(|&(i, _)| {
                let series = &study.layers[i].series;
                let change =
                    format::change_pct(series.at(reading.unwrap_or(last))?, series.at(anchor)?)?;
                Some(format::measured_pct(change))
            })
            .collect();
        let phase = if self.history.period.daily() { self.dates.frame(w, cx) } else { 0. };
        let mix = super::Clock::alignment(phase);
        let frame = Frame {
            first,
            last,
            anchor,
            reading,
            values,
            dates: if self.history.period.daily() {
                study.clock.clone()
            } else {
                Default::default()
            },
            mix,
            period: self.history.period,
            spread: self.shift.frame(w, cx),
            extent: study.extent,
            planes: study.planes(phase),
            names,
        };
        let layout = self.layout.clone();
        let glass = self.projection.clone();
        div()
            .id("comparison-plot")
            .test_support()
            .size_full()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pin))
            .on_mouse_move(cx.listener(Self::point_at))
            .on_hover(cx.listener(|this, hover: &bool, _, cx| {
                if !*hover && this.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .child(
                optics::plate(move |g, cx| {
                    layout.set(g.bounds);
                    frame.paint(&glass, g, p, cx);
                })
                .size_full(),
            )
    }
}
