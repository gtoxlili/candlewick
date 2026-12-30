//! A fixed reading edge shared by the source statistics and the crosshair.
//! Moving the pointer never covers a bar or a drawing.

mod sessions;

use super::{price_decimals, stats};
use crate::{
    format,
    market::{Candle, Presentation, Stats},
    ui::{
        chart::{geometry, labels, model_state::ChartModel},
        optics::{self, Align, Plate},
        theme::Palette,
    },
};
use gpui_kit::{
    Context, Entity, Hsla, InteractiveElement as _, IntoElement, ParentElement, Render,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    component::tooltip::Tooltip, div,
};

pub struct Readout {
    pub model: Entity<ChartModel>,
    session: Option<(u64, usize, optics::Reveal)>,
}
impl Readout {
    pub fn new(model: Entity<ChartModel>) -> Self {
        Self { model, session: None }
    }
}

struct Field {
    title: String,
    figure: String,
    detail: String,
    ink: Hsla,
}
impl Field {
    fn new(title: impl Into<String>, figure: String, p: Palette) -> Self {
        Self { title: title.into(), figure, detail: String::new(), ink: p.foreground }
    }
    fn note(mut self, detail: String) -> Self {
        self.detail = detail;
        self
    }
    fn color(mut self, color: Hsla) -> Self {
        self.ink = color;
        self
    }
    fn pct(title: &str, v: Option<f64>, p: Palette) -> Self {
        Self::new(title, v.map_or_else(|| "—".into(), format::change_signed), p)
            .color(p.movement(v))
    }
}

#[derive(Clone, Copy)]
struct Range {
    now: Option<f32>,
    reference: Option<f32>,
}
impl Range {
    fn new(low: f64, high: f64, current: f64, reference: Option<f64>) -> Option<Self> {
        if !low.is_finite() || !high.is_finite() || high <= low {
            return None;
        }
        let ratio = |price: f64| {
            (low..=high).contains(&price).then(|| ((price - low) / (high - low)) as f32)
        };
        Some(Self { now: ratio(current), reference: reference.and_then(ratio) })
    }

    fn paint(self, g: &mut Plate, p: Palette, x: f32, y: f32, w: f32) {
        let n = (w / 4.).floor().max(1.) as usize;
        g.fill(
            x,
            y - 0.45,
            w,
            0.9,
            optics::gradient(90., p.violet.opacity(0.43), p.glow.opacity(0.62)),
        );
        for tick in 0..=n {
            let h = if tick % 5 == 0 || tick == n { 3. } else { 1.5 };
            g.fill(x + w * tick as f32 / n as f32, y - h, 0.8, h * 2., p.faint);
        }
        if let Some(r) = self.reference {
            g.fill(x + w * r - 0.63, y - 5., 1.26, 10., p.brass);
        }
        if let Some(r) = self.now {
            let at = (x + w * r, y);
            g.bloom(at, 8., p.glow.opacity(0.74));
            g.dot(at, 4.2, p.background);
            g.dot(at, 3.2, p.glow);
            g.dot(at, 1.4, p.foreground);
        }
    }
}

fn focus(m: &ChartModel) -> Option<usize> {
    let frame = m.frame.get()?;
    let a = m.analysis();
    let point = a.pointer?;
    if frame.settled < 0.98
        || !geometry::mapping(&frame).plot().contains(point)
        || a.panning
        || a.dragging()
    {
        return None;
    }
    // A stationary pointer can acquire a new observation as the dates move.
    let map = geometry::dated(&frame, a.candles());
    map.hover(point.x).and_then(|c| a.index_of(c.time))
}

fn selected(
    m: &ChartModel,
    i: usize,
    c: Candle,
    d: usize,
    p: Palette,
) -> (Vec<Field>, Option<Range>) {
    let spec = m.spec();
    let candles = m.analysis().candles();
    let secs = m.market().map_or(60, |s| s.interval());
    let label = |c: Candle| labels::candle_label(c.time, secs, spec.map_or(0, |s| s.date_offset()));
    let latest = candles.last().copied();
    let since = latest.and_then(|v| format::change_pct(v.close, c.close));
    let price = |v: f64| format::measured_value(v, d);
    let nav = m.presentation() == Presentation::NetAssetValue;
    let prior = i.checked_sub(1).map(|i| candles[i].close);
    if nav {
        let change = prior.and_then(|prev| format::change_pct(c.close, prev));
        return (
            vec![
                Field::new(t!("chart.overview.navDate"), label(c), p),
                Field::new(t!("chart.overview.unitNav"), price(c.close), p).color(p.glow),
                Field::pct(t!("chart.readout.vsPrior"), change, p),
                Field::pct(t!("chart.readout.since"), since, p)
                    .note(latest.map(label).unwrap_or_default()),
            ],
            None,
        );
    }
    let change = format::change_pct(c.close, c.open);
    let amplitude = format::change_pct(c.high, c.low);
    let open_bar =
        m.market().and_then(|m| m.current().live()).is_some_and(|last| last.time == c.time);
    let range = Range::new(c.low, c.high, c.close, Some(c.open));
    let close_label = if open_bar { t!("chart.readout.now") } else { t!("chart.ohlc.close") };
    let delta = change.map(format::change_signed).unwrap_or_else(|| "—".into());
    let swing = amplitude
        .map_or_else(String::new, |v| t!("chart.readout.range", value = format!("{v:.2}")));
    (
        vec![
            Field::new(t!("chart.ohlc.low"), price(c.low), p),
            Field::new(t!("chart.ohlc.high"), price(c.high), p),
            Field::new(t!("chart.ohlc.open"), price(c.open), p).note(swing),
            Field::new(close_label, price(c.close), p).color(p.movement(change)).note(delta),
            Field::pct(t!("chart.readout.since"), since, p)
                .note(latest.map(label).unwrap_or_default()),
        ],
        range,
    )
}

fn summary(m: &ChartModel, s: Option<Stats>, d: usize, p: Palette) -> (Vec<Field>, Option<Range>) {
    let mut items = stats::grid_items(m, s, d);
    let price_range = if m.presentation() != Presentation::NetAssetValue && items.len() >= 2 {
        items.swap(0, 1);
        s.and_then(|v| Range::new(v.low?, v.high?, v.last, v.change.map(|delta| v.last - delta)))
    } else {
        None
    };
    let mut fields: Vec<_> = items
        .into_iter()
        .map(|(k, mut v)| {
            let note = if v.len() > 14
                && let Some((number, unit)) = v.split_once(' ')
            {
                let (number, unit) = (number.to_owned(), unit.to_owned());
                v = number;
                unit
            } else {
                String::new()
            };
            Field::new(k, v, p).note(note)
        })
        .collect();
    if m.spec().is_some_and(|spec| spec.book || spec.onchain)
        && let Some((asset, currency)) = m.position()
    {
        let title =
            if asset.partial { t!("chart.readout.partial") } else { t!("chart.profile.yours") };
        let (value, detail) = match asset.value {
            Some(v) => (
                format!("{} {}", format::measured_value(v, currency.decimals()), currency.code()),
                format!("{} {}", format::number(asset.amount), asset.asset),
            ),
            None => (format::number(asset.amount), asset.asset.clone()),
        };
        fields.push(Field::new(title, value, p).note(detail).color(if asset.partial {
            p.brass
        } else {
            p.foreground
        }));
    }
    (fields, price_range)
}

pub(super) fn fit(w: f32, caption: &str, limit: f32) -> f32 {
    let units = caption
        .chars()
        .map(|c| {
            if c.is_ascii_digit() {
                0.65
            } else if c.is_ascii() {
                0.52
            } else {
                1.
            }
        })
        .sum::<f32>();
    limit.min((w / units.max(1.)).max(8.5))
}

impl Render for Readout {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let p = Palette::current(model.app(), cx);
        let stats = model.market().and_then(|market| market.stats());
        let decimals = price_decimals(model.instrument(), stats.map(|v| v.last));
        if let Some(reading) = crate::ui::chart::ruler::Reading::read(model, cx) {
            return reading.strip(self.model.clone(), decimals, p, cx).into_any_element();
        }
        let hovered = focus(model).and_then(|i| model.analysis().candles().get(i).map(|c| (i, *c)));
        let report = super::super::volume::report(model);
        if hovered.is_none()
            && report.is_none()
            && let Some(quotes) = model.market().and_then(|m| m.sessions()).filter(|s| s.extended())
        {
            return self
                .session_row(quotes, model.generation(), decimals, p, w, cx)
                .into_any_element();
        }
        let activity = report.is_some();
        let (items, range) = if let Some(r) = report {
            let mut items = vec![
                Field::new(t!("chart.activity.candle"), r.date, p).note(r.status.into()),
                Field::new(t!("chart.sheet.amount"), r.amount, p).note(r.currency),
            ];
            if let Some((value, unit)) = r.quantity {
                items.push(Field::new(t!("chart.turnover.volume"), value, p).note(unit));
            }
            if let Some(v) = r.mean {
                items.push(Field::new(t!("chart.turnover.mean"), v, p).color(p.brass));
            }
            if let Some(v) = r.share {
                items.push(Field::new(t!("chart.turnover.taker"), v, p).note(r.basis));
            }
            (items, None)
        } else {
            match hovered {
                Some((i, c)) => selected(model, i, c, decimals, p),
                None => summary(model, stats, decimals, p),
            }
        };
        let hot = hovered.is_some() || activity;
        let help = if activity {
            t!("chart.activity.guide")
        } else if range.is_some() {
            t!("chart.readout.extremes")
        } else {
            t!("chart.readout.instant")
        };
        let hover = items
            .iter()
            .map(|field| format!("{}  {}  {}", field.title, field.figure, field.detail))
            .collect::<Vec<_>>()
            .join("\n");
        div()
            .id(if hot { "chart-inspection" } else { "chart-summary" })
            .role(gpui_kit::Role::Label)
            .aria_value(hover.clone())
            .aria_description(help)
            .test_support()
            .size_full()
            .tooltip(move |w, cx| Tooltip::new(format!("{hover}\n\n{help}")).build(w, cx))
            .child(
                optics::plate(move |g, cx| {
                    if items.is_empty() {
                        return;
                    }
                    let width = g.w / items.len() as f32;
                    let pad = (width * 0.073).clamp(5., 12.);
                    let range =
                        range.filter(|_| items.first().is_some_and(|f| f.detail.is_empty()));
                    let font = items
                        .iter()
                        .map(|f| fit(width - 2. * pad, &f.figure, 13.5))
                        .fold(13.5, f32::min);
                    let y = g.h * 0.5;
                    for (i, item) in items.iter().enumerate() {
                        let x = i as f32 * width;
                        if i > 0 && (i != 1 || range.is_none()) {
                            g.fill(x, 8., 0.7, g.h - 16., p.border);
                        }
                        let room = width - 2. * pad;
                        g.fit(
                            (x + pad, y - 17.),
                            item.title.clone(),
                            (11., room),
                            p.muted,
                            Align::Start,
                            cx,
                        );
                        g.numeral(
                            (x + pad, y + 1.),
                            item.figure.clone(),
                            (font, room),
                            item.ink,
                            Align::Start,
                            cx,
                        );
                        if !item.detail.is_empty() {
                            g.numeral(
                                (x + pad, y + 18.),
                                item.detail.clone(),
                                (10.5, room),
                                p.muted,
                                Align::Start,
                                cx,
                            );
                        }
                    }
                    if let Some(range) = range {
                        range.paint(g, p, pad, y + 18., 2. * width - 2. * pad);
                    }
                })
                .size_full(),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_reference_outside_the_source_range_is_not_clipped_onto_an_extreme() {
        let scale = Range::new(1e-10, 2e-10, 1.5e-10, Some(2.05e-10)).unwrap();
        assert_eq!(scale.now, Some(0.5));
        assert_eq!(scale.reference, None);
        assert!(Range::new(1., 1., 1., None).is_none());
    }
}
