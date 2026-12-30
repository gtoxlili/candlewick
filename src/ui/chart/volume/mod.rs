//! Per-candle activity shares the price projection, including calendar
//! gaps and the transition to equally spaced observations. An optional
//! anchor follows completed, consecutive observations as they arrive.

mod paint;
mod record;

use super::{
    geometry::{self, Frame, Point},
    labels,
    model_state::ChartModel,
};
use crate::{format, market::Candle};
use gpui_kit::Context;
pub(super) use paint::draw;
pub(super) use record::Lane;
use record::{Anchor, Basis, Total};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hit {
    Bar(f64),
    Empty,
}

fn active(m: &ChartModel, f: &Frame) -> bool {
    m.volume.available()
        && f.settled > 0.97
        && m.market()
            .is_some_and(|src| src.current().ready() && f64::from(src.interval()) == f.candle_width)
}

fn row_at(m: &ChartModel, f: &Frame, x: f64) -> Option<usize> {
    let c = geometry::dated(f, m.analysis().candles()).hover(x)?;
    m.analysis().index_of(c.time)
}

pub(super) fn hit(m: &ChartModel, p: Point) -> Option<Hit> {
    let f = m.frame.get()?;
    if !active(m, &f) {
        return None;
    }
    let right = f.plot_x + f.plot_w;
    let floor = f.plot_y + f.plot_h;
    if !m.volume.shown() || p.y <= floor || p.y >= f.time_axis() || p.x < f.plot_x || p.x > right {
        return None;
    }
    let bar = row_at(m, &f, p.x).and_then(|i| m.market()?.current().candles().get(i));
    Some(match bar {
        Some(b) if m.volume.metric().value(*b).is_some() => Hit::Bar(b.time),
        _ => Hit::Empty,
    })
}

fn pin(m: &mut ChartModel, time: f64, toggle: bool, cx: &mut Context<ChartModel>) {
    if m.volume.anchor.as_ref().is_some_and(|a| a.start == time) {
        if toggle {
            m.volume.clear();
            cx.notify();
        }
        return;
    }
    if let Some(bars) = m.market().map(|m| m.current().candles())
        && let Some(a) = Anchor::read(bars, time, m.volume.step)
    {
        m.volume.anchor = Some(a);
        cx.notify();
    }
}

pub(super) fn click(m: &mut ChartModel, hit: Hit, cx: &mut Context<ChartModel>) {
    if let Hit::Bar(time) = hit {
        pin(m, time, true, cx);
    }
}

pub(super) fn drag(
    m: &mut ChartModel,
    p: Point,
    previous: f64,
    cx: &mut Context<ChartModel>,
) -> f64 {
    let Some(f) = m.frame.get().filter(|f| active(m, f) && m.volume.shown()) else {
        return previous;
    };
    let time = row_at(m, &f, p.x)
        .and_then(|i| m.market()?.current().candles().get(i))
        .filter(|bar| m.volume.metric().value(**bar).is_some())
        .map(|b| b.time);
    if let Some(time) = time
        && time != previous
    {
        pin(m, time, false, cx);
        time
    } else {
        previous
    }
}

pub(super) fn key(
    m: &mut ChartModel,
    key: &str,
    repeat: bool,
    cx: &mut Context<ChartModel>,
) -> bool {
    if !m.volume.available() {
        return false;
    }
    if key == "q" {
        if !repeat {
            m.volume.cycle();
            m.complete_volume(cx);
            cx.notify();
        }
        return true;
    }
    let Some(f) = m.frame.get().filter(|f| active(m, f) && m.volume.shown()) else {
        return false;
    };
    let bars = m.market().unwrap().current().candles();
    let basis = m.volume.metric();
    let available = |b: &&Candle| basis.value(**b).is_some();
    let time = match key {
        "j" if !repeat => {
            if m.volume.clear() {
                cx.notify();
                return true;
            }
            let pointed = m
                .analysis()
                .pointer
                .filter(|p| {
                    p.x >= f.plot_x
                        && p.x <= f.plot_x + f.plot_w
                        && p.y >= f.plot_y
                        && p.y < f.time_axis()
                })
                .and_then(|p| row_at(m, &f, p.x))
                .and_then(|i| m.market()?.current().candles().get(i))
                .filter(available);
            pointed
                .or_else(|| {
                    m.visible_observations(true).iter().filter(available).max_by(|a, b| {
                        basis
                            .value(**a)
                            .unwrap()
                            .total_cmp(&basis.value(**b).unwrap())
                            .then_with(|| b.time.total_cmp(&a.time))
                    })
                })
                .map(|c| c.time)
        }
        "[" | "]" => {
            let Some(a) = &m.volume.anchor else { return false };
            let bar = if key == "[" {
                bars[..a.first].iter().rev().find(available)
            } else {
                bars[a.first + 1..].iter().find(available)
            };
            bar.map(|b| b.time)
        }
        _ => return false,
    };
    if let Some(time) = time {
        pin(m, time, false, cx);
    }
    true
}

/// A time-sensitive readout for the lower strip. Leaving the strip
/// restores the ordinary OHLC, session or linked-window readout.
pub(super) struct Report {
    pub date: String,
    pub status: &'static str,
    pub amount: String,
    pub currency: String,
    pub quantity: Option<(String, String)>,
    pub basis: String,
    pub mean: Option<String>,
    pub share: Option<String>,
}

pub(super) fn report(m: &ChartModel) -> Option<Report> {
    let p = m.analysis().pointer?;
    if m.analysis().dragging() || m.analysis().panning {
        return None;
    }
    hit(m, p)?;
    let f = m.frame.get()?;
    let i = row_at(m, &f, p.x)?;
    let spec = m.spec()?;
    let market = m.market()?;
    let s = market.current();
    let c = m.analysis().candles()[i];
    let closed = i < s.candles().len();
    let total = closed.then(|| Total::new(c)).flatten();
    let status = if !closed {
        t!("chart.activity.forming")
    } else if i >= m.volume.pending {
        t!("chart.activity.pending")
    } else if total.is_none() {
        t!("chart.activity.absent")
    } else {
        t!("chart.activity.closed")
    };
    let qty = m.volume.quantity && spec.volume_unit.is_some();
    let unit = spec.volume_unit.clone().unwrap_or_default();
    let amount = spec.turnover_unit.clone();
    let basis = m.volume.metric();
    let number = |x: Option<f64>| x.map_or_else(|| "—".to_owned(), format::number);
    Some(Report {
        date: labels::candle_label(c.time, market.interval(), spec.date_offset()),
        status,
        amount: number(total.map(|t| t.amount)),
        currency: amount.clone(),
        basis: if basis == Basis::Quantity { unit.clone() } else { amount },
        quantity: qty.then(|| (number(total.and_then(|t| t.quantity)), unit)),
        mean: qty.then(|| number(total.and_then(|t| t.mean()))),
        share: total.and_then(|s| s.buy_share(basis)).map(|v| format!("{:.2}%", v * 100.)),
    })
}
#[cfg(feature = "test-support")]
type AnchorState = (f64, Option<f64>, bool);

#[cfg(feature = "test-support")]
impl ChartModel {
    pub(in crate::ui) fn activity_reading(&self) -> Option<(bool, Option<AnchorState>)> {
        if !self.volume.shown() {
            return None;
        }
        Some((
            self.volume.metric() == Basis::Quantity,
            self.volume
                .anchor
                .as_ref()
                .map(|a| (a.start, a.through(a.end()).and_then(Total::mean), a.interrupted)),
        ))
    }
}
