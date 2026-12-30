//! Read a frozen set of closes in two directions: time to price, then
//! price to frequency. Only observations centred inside the plot enter the
//! population. The chart continues receiving updates behind the lens.

use super::{
    ChartView,
    geometry::{self, Frame},
    model_state::ChartModel,
};
use crate::{
    format,
    market::{Candle, Presentation},
    ui::{
        optics::{self, Align, Plate, Tween},
        prism::Prism,
        theme::Palette,
    },
};
use candlewick_prism::distribution::{Distribution, Print, Projection};
use gpui_kit::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement, KeyDownEvent,
    KeyUpEvent, MouseMoveEvent, ParentElement, Pixels, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window, component::tooltip::Tooltip, div, prelude::FluentBuilder as _, px,
};
use std::{cell::Cell, rc::Rc, sync::Arc};

/// Integer price ticks avoid sending a price displayed as 1.20 into the
/// band strictly below 1.20 through binary rounding of a quotient.
struct Levels {
    unit: f64,
    base: i64,
    step: i64,
    count: usize,
}

impl Levels {
    fn for_prices(low: f64, high: f64, decimals: usize, height: f64) -> Self {
        let unit = 10_f64.powi(decimals.min(307) as i32);
        // Keep tick indices within the exactly representable part of f64.
        let unit =
            unit.min(10_f64.powf((1e15 / high.abs().max(f64::MIN_POSITIVE)).log10().floor()));
        let low = (low * unit).round() as i64;
        let high = (high * unit).round() as i64;
        let target = ((height - 110.) / 30.).clamp(6., 22.);
        let raw = ((high - low) as f64 / target).max(1.);
        let magnitude = 10_i64.pow(raw.log10().floor() as u32);
        let step =
            [1, 2, 3, 5, 10].into_iter().map(|d| d * magnitude).find(|s| *s as f64 >= raw).unwrap();
        let mut base = low.div_euclid(step) * step;
        let mut count = ((high - base) / step + 1) as usize;
        if count < 5 {
            let pad = ((5 - count) / 2) as i64;
            base = (base - pad * step).max(0);
            count = 5;
        }
        Self { unit, base, step, count }
    }
    fn lower(&self, index: usize) -> f64 {
        (self.base + index as i64 * self.step) as f64 / self.unit
    }
    fn index(&self, price: f64) -> (f32, usize) {
        let delta = (price * self.unit).round() as i64 - self.base;
        ((delta as f64 / self.step as f64) as f32, (delta / self.step) as usize)
    }
}

struct Capture {
    generation: u64,
    period: u32,
    published: bool,
    data: Arc<Distribution>,
    labels: Vec<String>,
    median: String,
    width: f32,
    first: String,
    last: String,
}

impl Capture {
    fn read(m: &ChartModel) -> Option<Self> {
        let frame = m.frame.get()?;
        let market = m.market()?;
        let spec = m.spec()?;
        let published = spec.presentation == Presentation::NetAssetValue;
        let period = market.interval();
        if frame.candle_width != f64::from(period) || frame.settled < 0.98 {
            return None;
        }
        let mut closes = m.visible_observations(true).to_vec();
        closes.retain(|c| c.close > 0. && c.close.is_finite());
        let tick = m.instrument()?.decimals;
        let decimals = format::decimals(closes.last().map_or(0., |c| c.close), tick);
        let map = geometry::dated(&frame, m.analysis().candles());
        Some(Self::build(
            &closes,
            frame,
            map,
            spec.date_offset(),
            decimals,
            m.generation(),
            published,
        ))
    }

    fn build(
        bars: &[Candle],
        frame: Frame,
        map: geometry::Mapping<'_>,
        offset: i64,
        decimals: usize,
        generation: u64,
        published: bool,
    ) -> Self {
        let period = frame.candle_width as u32;
        let label = |c: &Candle| super::labels::candle_label(c.time, period, offset);
        let first = bars.first().map_or_else(String::new, label);
        let last = bars.last().map_or_else(String::new, label);
        let mut ordered: Vec<_> = bars.iter().map(|c| c.close).collect();
        ordered.sort_unstable_by(f64::total_cmp);
        let n = ordered.len();
        let low = ordered.first().copied().unwrap_or(0.);
        let high = ordered.last().copied().unwrap_or(0.);
        let bins = Levels::for_prices(low, high, decimals, frame.height);
        let median = if n == 0 {
            String::new()
        } else {
            let a = (ordered[(n - 1) / 2] * bins.unit).round() as i64;
            let b = (ordered[n / 2] * bins.unit).round() as i64;
            format::price(
                (a + b) as f64 / (bins.unit * 2.),
                decimals + usize::from((a + b) % 2 != 0),
            )
        };
        let labels: Vec<_> =
            (0..=bins.count).map(|i| format::price(bins.lower(i), decimals)).collect();
        let width = labels.iter().map(|s| s.len()).max().unwrap_or(0) as f32 * 6.8;
        let mut counts = vec![0; bins.count];
        let mut prints = Vec::with_capacity(n);
        for (i, c) in bars.iter().enumerate() {
            let timestamp = c.time + frame.candle_width * 0.5;
            let time = ((map.x(timestamp) - frame.plot_x) / frame.plot_w) as f32;
            let (price, bin) = bins.index(c.close);
            let origin =
                ((map.x(timestamp) / frame.width) as f32, (map.y(c.close) / frame.height) as f32);
            let gap = frame.spacing < 0.99
                && i > 0
                && c.time - bars[i - 1].time > frame.candle_width * 1.01;
            prints.push(Print { origin, time, price, bin, gap });
            counts[bin] += 1;
        }
        let data = Arc::new(Distribution { prints, counts });
        Self { period, generation, published, data, labels, median, width, first, last }
    }

    fn projection(&self, w: f32, h: f32) -> Projection {
        Projection::new(w, h, self.width, &self.data)
    }

    fn hit(&self, b: Bounds<Pixels>, pos: gpui_kit::Point<Pixels>) -> Option<usize> {
        let p = self.projection(b.size.width.into(), b.size.height.into());
        let (x, y) = (f32::from(pos.x - b.origin.x), f32::from(pos.y - b.origin.y));
        if x >= p.left - 5. && x < p.timeline + 8. && y >= p.top - 8. && y <= p.bottom + 8. {
            let d = |t: &Print| {
                let (a, b) = p.at(t);
                (a - x).powi(2) + (b - y).powi(2)
            };
            if let Some(t) = self.data.prints.iter().min_by(|a, b| d(a).total_cmp(&d(b)))
                && d(t) < 12. * 12.
            {
                return Some(t.bin);
            }
        }
        p.pick(y)
    }

    fn paint(
        &self,
        g: &mut Plate,
        prism: &Prism,
        selected: Option<usize>,
        p: Palette,
        phase: f32,
        cx: &mut App,
    ) {
        let text = ((phase - 0.4) * 1.8).clamp(0., 1.);
        let opacity = (phase * 5.).min(1.);
        let ink = p.foreground.opacity(text);
        let dim = p.muted.opacity(text);
        let base = p.plot.alpha(0.995 * opacity);
        let b = g.rect(0., 0., g.w, g.h);
        g.window.paint_quad(gpui_kit::quad(
            b,
            px(12.),
            base,
            px(0.),
            gpui_kit::transparent_black(),
            Default::default(),
        ));
        if self.data.prints.is_empty() {
            g.label(
                (g.w * 0.5, g.h * 0.5),
                t!("chart.bands.empty").to_owned(),
                13.,
                dim,
                Align::Center,
                cx,
            );
            return;
        }
        let pjt = self.projection(g.w, g.h);
        if let Some(i) = selected {
            g.fill(
                0.,
                pjt.y(i as f32 + 1.),
                g.w,
                pjt.pitch(),
                optics::gradient(90., p.amber.opacity(text * 0.09), p.brass.opacity(text * 0.06)),
            );
        }
        for (i, label) in self.labels.iter().enumerate() {
            let y = pjt.y(i as f32);
            let lit = selected.is_some_and(|v| v == i || v + 1 == i);
            let hue = if lit { p.brass.opacity(text) } else { dim };
            if pjt.pitch() > 15. || i % 2 == 0 || lit {
                g.label((pjt.left - 11., y), label.clone(), 10.8, hue, Align::End, cx);
            }
            g.fill(pjt.left - 4., y, 4., 0.8, hue);
            g.fill(pjt.left, y, pjt.right - pjt.left, 0.65, p.border.opacity(text));
        }
        for i in 0..=4 {
            let x = pjt.left + (pjt.timeline - pjt.left) * i as f32 / 4.;
            g.fill(x, pjt.top, 0.67, pjt.bottom - pjt.top, p.border.opacity(text));
        }
        prism.distribution(g, self.data.clone(), pjt, selected, p.dark, phase);
        // White centres give the individual observations a precise location
        // independently of density and the scale at which light was resolved.
        if self.data.prints.len() < 280 {
            for sample in &self.data.prints {
                let at = pjt.at(sample);
                let hot = selected == Some(sample.bin);
                let opacity = ((phase - 0.76) / 0.24).clamp(0., 1.);
                let power = if selected.is_none() || hot { 1. } else { 0.46 };
                let point = if hot { p.brass } else { p.foreground };
                g.dot(at, if hot { 2.1 } else { 1.35 }, point.opacity(opacity * power));
            }
        }
        for (i, &n) in self.data.counts.iter().enumerate() {
            if n > 0 {
                let y = pjt.band(i);
                let hot = selected == Some(i);
                let x = pjt.x(n) + 12.;
                g.label(
                    (x, y),
                    n.to_string(),
                    11.,
                    if hot { p.brass.opacity(text) } else { ink },
                    Align::Start,
                    cx,
                );
            }
        }
        let n = self.data.prints.len();
        let kind = if self.published {
            t!("chart.bands.publications", n = n)
        } else {
            t!("chart.bands.closes", n = n, period = super::interval_label(self.period))
        };
        let marked = selected.filter(|&i| i < pjt.bands);
        let description = marked.map_or_else(
            || t!("chart.bands.hint").to_owned(),
            |i| t!("chart.bands.band", from = self.labels[i], to = self.labels[i + 1]),
        );
        let value = marked.map_or_else(
            || t!("chart.bands.middle", price = self.median),
            |i| {
                let k = self.data.counts[i];
                t!(
                    "chart.bands.matches",
                    n = k,
                    total = n,
                    share = format!("{:.1}", k as f64 * 100. / n as f64)
                )
            },
        );
        g.label(
            (15., 16.),
            format!("{}  ·  {}", t!("chart.bands.paused"), kind),
            11.5,
            dim,
            Align::Start,
            cx,
        );
        let color = if marked.is_some() { p.brass.opacity(text) } else { ink };
        let line = if g.w < 560. { 11. } else { 13. };
        g.label((15., 38.), description, line, color, Align::Start, cx);
        g.label((g.w - 15., 38.), value, line, color, Align::End, cx);
        g.label((pjt.left, g.h - 17.), self.first.clone(), 10.5, dim, Align::Start, cx);
        if pjt.timeline - pjt.left > 157. {
            g.label((pjt.timeline, g.h - 17.), self.last.clone(), 10.5, dim, Align::End, cx);
        }
    }
}

struct Showing {
    eye: Rc<Capture>,
    change: Tween,
    prism: Prism,
    selected: Option<usize>,
    layout: Rc<Cell<Bounds<Pixels>>>,
    held: bool,
}

#[derive(Default)]
pub(super) struct Lens(Option<Showing>);
impl Lens {
    pub(super) fn visible(&self) -> bool {
        self.0.as_ref().is_some_and(|s| s.change.target > 0.)
    }
}

impl ChartView {
    fn open_bands(&mut self, held: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(show) = &mut self.bands.0 {
            if show.change.target == 1. {
                return;
            }
            show.change.to(1., 630., cx);
            show.held = held;
        } else if let Some(eye) = Capture::read(self.model.read(cx)) {
            self.bands.0 = Some(Showing {
                eye: Rc::new(eye),
                change: Tween::new(0., 1., 630., cx),
                prism: Prism::default(),
                selected: None,
                layout: Default::default(),
                held,
            });
        } else {
            return;
        }
        w.focus(&self.overlay.read(cx).focus_handle(), cx);
        cx.notify();
    }

    pub(super) fn close_bands(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(show) = &mut self.bands.0 else {
            return false;
        };
        if show.change.target > 0. {
            show.change.to(0., 380., cx);
            show.held = false;
            cx.notify();
        }
        true
    }

    pub(super) fn press(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified()
            || !self.overlay.read(cx).focus_handle().is_focused(w)
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        if matches!(key, "q" | "j" | "[" | "]")
            && self.bands.0.is_none()
            && self.model.update(cx, |m, cx| super::volume::key(m, key, event.is_held, cx))
        {
            cx.stop_propagation();
            return;
        }
        match key {
            "0" | "l"
                if self.bands.0.is_none()
                    && !event.is_held
                    && !self.model.read(cx).analysis().candles().is_empty() =>
            {
                self.model.update(cx, |m, cx| super::datum::command(m, key, cx));
            }
            "g" if self.bands.0.is_none() && !event.is_held && self.can_link_bookmark(cx) => {
                self.link_bookmark(cx)
            }
            "r" if self.bands.0.is_none() && !event.is_held => {
                self.model.update(cx, |m, cx| m.retry(cx));
            }
            "z" if self.bands.0.is_none()
                && !event.is_held
                && self.model.read(cx).spec().is_some_and(|s| s.source.is_exchange()) =>
            {
                self.open_exposure(w, cx)
            }
            "p" if self.bands.0.is_none() && !event.is_held => {
                crate::ui::holdings::registration::from_chart(&self.app, &self.model, w, cx)
            }
            "x" if self.bands.0.is_none() && !event.is_held => self.open_sheet(w, cx),
            "w" if self.bands.0.is_none() && !event.is_held => self.open_horizon(w, cx),
            "v" if self.bands.0.is_none()
                && self.model.read(cx).presentation() != Presentation::NetAssetValue =>
            {
                if !event.is_held {
                    self.open_turnover(w, cx);
                }
            }
            "s" if self.bands.0.is_none()
                && self.model.read(cx).presentation() == Presentation::Commodity =>
            {
                if !event.is_held {
                    self.open_gold(w, cx);
                }
            }
            "s" if self.bands.0.is_none() => {
                if !self.readout.update(cx, |r, cx| r.cycle_session(cx)) {
                    return;
                }
            }
            "t" if self.bands.0.is_none()
                && self.model.read(cx).presentation() != Presentation::Trading =>
            {
                self.model.update(cx, |m, cx| m.switch_dates(cx));
            }
            "space" => {
                self.open_bands(true, w, cx);
            }
            "up" | "down" if self.bands.0.is_some() => {
                let show = self.bands.0.as_mut().unwrap();
                let data = &show.eye.data;
                let size = data.counts.len();
                let up = event.keystroke.key == "up";
                show.selected = Some(if let Some(i) = show.selected {
                    if up { (i + 1).min(size - 1) } else { i.saturating_sub(1) }
                } else {
                    (0..size).max_by_key(|&i| data.counts[i]).unwrap_or(0)
                });
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn leave_temporary_bands(&mut self, cx: &mut Context<Self>) {
        if self.bands.0.as_ref().is_some_and(|s| s.held) {
            self.close_bands(cx);
        }
    }

    pub(super) fn lift(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "space" {
            self.leave_temporary_bands(cx);
        }
    }

    pub(super) fn bands_button(
        &self,
        full: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.bands.visible();
        let ink = if open { p.glow } else { p.muted };
        let title = if open { t!("chart.bands.dismiss") } else { t!("chart.bands.title") };
        div()
            .id("show-bands")
            .test_support()
            .h(px(24.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.))
            .px(px(7.))
            .rounded(px(6.))
            .text_color(ink)
            .text_size(px(11.5))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(|s| s.bg(p.fill))
            .tooltip(|w, cx| Tooltip::new(t!("chart.bands.tip")).build(w, cx))
            .on_click(cx.listener(move |this, _, w, cx| {
                if open {
                    this.close_bands(cx);
                } else {
                    this.open_bands(false, w, cx);
                }
            }))
            .child(
                optics::plate(move |g, _| {
                    for (i, length) in [8., 12., 6., 10., 4.].into_iter().enumerate() {
                        g.fill(0., 1. + i as f32 * 2.6, length, 1.35, ink);
                    }
                })
                .w(px(13.))
                .h(px(14.)),
            )
            .when(full, |s| s.child(title))
            .into_any_element()
    }

    pub(super) fn bands_layer(
        &mut self,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let show = self.bands.0.as_ref()?;
        let model = self.model.read(cx);
        let value = show.change.frame(w, cx);
        if model.generation() != show.eye.generation
            || model.market().is_none_or(|m| m.interval() != show.eye.period)
            || (show.change.target == 0. && value <= 0.001)
        {
            self.bands.0 = None;
            return None;
        }
        let eye = show.eye.clone();
        let selected = show.selected;
        let layout = show.layout.clone();
        let prism = show.prism.clone();
        Some(
            div()
                .id("price-bands")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .cursor(gpui_kit::CursorStyle::Crosshair)
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                    if let Some(show) = &mut this.bands.0 {
                        let next = show.eye.hit(show.layout.get(), e.position);
                        if next != show.selected {
                            show.selected = next;
                            cx.notify();
                        }
                    }
                }))
                .child(
                    optics::plate(move |g, cx| {
                        layout.set(g.bounds);
                        eye.paint(g, &prism, selected, p, value, cx);
                    })
                    .size_full(),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partition_is_half_open_at_the_quoted_precision() {
        for (price, d) in
            [(1.20, 2), (0.00000000120, 11), (1.2e-13, 15), (1.2e-26, 30), (120000., 0)]
        {
            let b = Levels::for_prices(price, price * 1.25, d, 420.);
            for i in 1..b.count {
                let base = b.lower(i);
                assert_eq!(b.index(base).1, i);
                assert_eq!(b.index(base - 1. / b.unit).1, i - 1);
            }
        }
    }

    #[test]
    fn an_empty_or_constant_sample_has_a_finite_scale() {
        for v in [0., 1.0e-12, 12345.] {
            let b = Levels::for_prices(v, v, 12, 380.);
            assert!(b.count >= 5);
            assert!(b.index(v).1 < b.count);
            assert!(b.lower(0).is_finite() && b.lower(b.count) > v);
        }
    }
}
