//! Project actual delivered ladders. Each one is centred at its own
//! midpoint to keep a moving best bid/ask in register. The front plane
//! alone carries absolute prices. Both sides use one cumulative size scale.

use crate::{
    format,
    market::{Book, Level},
    ui::{
        chart::market::depth::Depth,
        optics::{Align, Plate, gradient},
        theme::Palette,
    },
};
use gpui_kit::{App, Hsla};

use super::{bid_share, format_qty};

const EDGE: f32 = 13.;
pub(super) const HEIGHT: f32 = 146.;

pub(super) fn ordered(book: &Book) -> bool {
    let levels = |side: &[Level], bid| {
        side.iter().all(|l| l.price > 0. && l.price.is_finite() && l.qty.is_finite() && l.qty >= 0.)
            && side
                .windows(2)
                .all(|w| if bid { w[0].price > w[1].price } else { w[0].price < w[1].price })
    };
    levels(&book.bids, true)
        && levels(&book.asks, false)
        && book.asks.first().zip(book.bids.first()).is_none_or(|(a, b)| a.price >= b.price)
}

pub(crate) fn spread(book: &Book) -> Option<f64> {
    let distance = book.asks.first()?.price - book.bids.first()?.price;
    (distance.is_finite() && distance >= 0.).then_some(distance)
}

fn midpoint(book: &Book) -> Option<f64> {
    match (book.bids.first(), book.asks.first()) {
        (Some(bid), Some(ask)) => Some((bid.price + ask.price) * 0.5),
        (Some(side), None) | (None, Some(side)) => Some(side.price),
        _ => None,
    }
}

fn sum(side: &[Level]) -> f64 {
    side.iter().map(|level| level.qty).sum()
}

#[derive(Clone, Copy)]
struct Projection {
    width: f32,
    extent: f64,
    scale: f64,
    age: f32,
    mid: f64,
    history: bool,
}

impl Projection {
    fn x(self, value: f64) -> f32 {
        self.width * 0.5
            + ((value - self.mid) / self.extent) as f32
                * (self.width * 0.5 - EDGE)
                * (1. - self.age * 0.17)
    }
    fn y(self, value: f64) -> f32 {
        114. - self.age * 37.
            - (value / self.scale) as f32
                * if self.history { 50. } else { 79. }
                * (1. - self.age * 0.17)
    }

    fn stairs(self, g: &mut Plate, levels: &[Level], ink: Hsla) {
        let Some(first) = levels.first() else { return };
        let mut points = Vec::with_capacity(levels.len() * 2 + 1);
        let mut total = 0.;
        let y0 = self.y(0.);
        for level in levels {
            let x = self.x(level.price);
            let prev = self.y(total);
            total += level.qty;
            let y = self.y(total);
            points.push((x, prev));
            points.push((x, y));
            if self.age == 0. {
                g.fill(
                    x - 0.36,
                    y,
                    0.72,
                    y0 - y,
                    gradient(180., ink.opacity(0.42), ink.opacity(0.055)),
                );
                if prev - y > 2. {
                    g.dot((x, y), 1., ink);
                }
            }
        }
        if self.age == 0. {
            let end = points.last().copied().unwrap();
            g.shape(
                points.iter().copied().chain([(end.0, y0)]),
                gradient(180., ink.opacity(0.32), ink.opacity(0.04)),
            );
            g.stroke(points.iter().copied(), 4., ink.opacity(0.12));
            g.stroke(points, 1.25, ink);
            g.fill(self.x(first.price) - 0.6, y0 - 2., 1.2, 4., ink);
            g.bloom(end, 9., ink.opacity(0.4));
            g.dot(end, 1.8, ink);
        } else {
            g.stroke(points, 0.78, ink.opacity(0.27 - self.age * 0.19));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Probe {
    Level { bid: bool, index: usize },
    Cursor(f32),
}

type Pick = (bool, usize);

fn pick(book: &Book, pointer: Option<Probe>, projection: Projection) -> Option<Pick> {
    match pointer? {
        Probe::Level { bid, index } => {
            let side = if bid { &book.bids } else { &book.asks };
            side.get(index).map(|_| (bid, index))
        }
        Probe::Cursor(x) => {
            let mut best = None;
            let mut d = f32::INFINITY;
            for (bid, levels) in [(true, &book.bids), (false, &book.asks)] {
                for (index, level) in levels.iter().enumerate() {
                    let delta = (projection.x(level.price) - x).abs();
                    if delta < d {
                        d = delta;
                        best = Some((bid, index));
                    }
                }
            }
            best
        }
    }
}

pub(super) struct Scope<'a> {
    pub depth: &'a Depth,
    pub index: usize,
    pub step: usize,
    pub decimals: usize,
    pub whole: bool,
    pub held: bool,
    pub probe: Option<Probe>,
}

impl Scope<'_> {
    /// The side rows and the graph refer to the very same snapshot, including
    /// when new observations arrive while the pointer holds an earlier one.
    pub fn paint(&self, g: &mut Plate, p: Palette, cx: &mut App) -> Option<Pick> {
        let frame = self.depth.frames.get(self.index)?;
        let book = frame.books.get(self.step)?;
        let (bids, asks) = bid_share(book)?.labels();
        let mid = midpoint(book)?;
        let mut extent = 0_f64;
        let mut scale = 0_f64;
        let history = self.depth.span() > 0. && !book.asks.is_empty() && !book.bids.is_empty();
        let span = self.depth.span().max(1.);
        let planes = self.depth.frames.iter().enumerate().filter_map(|(i, f)| {
            let b = f.books.get(self.step)?;
            let age = (self.depth.age(i) - self.depth.age(self.index)) / span;
            if i != self.index
                && (!history || !ordered(b) || b.bids.is_empty() || b.asks.is_empty())
            {
                return None;
            }
            Some((age, midpoint(b)?, b))
        });
        // Keep both scales fixed throughout a review, even as later
        // shots disappear in front of the selected observation.
        for (_, center, b) in planes.clone() {
            for side in [&b.asks, &b.bids] {
                scale = scale.max(sum(side));
                if let Some(end) = side.last() {
                    extent = extent.max((end.price - center).abs());
                }
            }
        }
        if extent <= 0. || scale <= 0. || !scale.is_finite() {
            return None;
        }
        let space = Projection { width: g.w, extent, scale, mid, age: 0., history };
        let focus = pick(book, self.probe, space);
        g.label((EDGE, 11.), t!("chart.bid", share = bids), 11., p.up, Align::Start, cx);
        g.label((g.w - EDGE, 11.), t!("chart.ask", share = asks), 11., p.down, Align::End, cx);
        let weighing =
            self.step == 0 && matches!(self.probe, Some(Probe::Level { .. })) && focus.is_some();
        let label = if weighing {
            t!("chart.depth.weigh").to_owned()
        } else if self.held && self.index == 0 {
            t!("chart.depth.hold").to_owned()
        } else if self.held {
            t!("chart.depth.frozen", time = format!("{:.1}", self.depth.age(self.index)))
        } else {
            t!("chart.depth.levels", bids = book.bids.len(), asks = book.asks.len())
        };
        g.label(
            (g.w * 0.5, 11.),
            label,
            10.,
            if self.held || weighing { p.brass } else { p.muted },
            Align::Center,
            cx,
        );
        let base = space.y(0.);
        let center = g.w * 0.5;
        for k in 0..=8 {
            let x = EDGE + (g.w - 2. * EDGE) * k as f32 / 8.;
            let far = center + (x - center) * 0.83;
            if history {
                g.stroke([(x, base), (far, base - 37.)], 0.6, p.border);
            }
            g.fill(x, base - 1., 0.7, 4., p.faint);
        }
        if history {
            for k in 1..=4 {
                let phase = k as f32 * 0.25;
                let x = EDGE + (center - EDGE) * phase * 0.17;
                g.fill(x, base - phase * 37., g.w - x * 2., 0.55, p.border);
            }
        }
        g.fill(EDGE, base, g.w - 2. * EDGE, 0.7, p.faint);
        for (age, mid, b) in planes.rev().filter(|(age, _, _)| *age >= 0.) {
            let layer = Projection { age, mid, ..space };
            layer.stairs(g, &b.bids, p.up);
            layer.stairs(g, &b.asks, p.down);
        }
        if let Some((bid, i)) = focus {
            let (side, ink) = if bid { (&book.bids, p.up) } else { (&book.asks, p.down) };
            let price = side[i].price;
            let total = sum(&side[..=i]);
            let x = space.x(price);
            let y = space.y(total);
            g.fill(x - 0.5, 25., 1., base - 25., ink.opacity(0.58));
            g.fill(EDGE, y, g.w - EDGE * 2., 0.65, ink.opacity(0.56));
            g.bloom((x, y), 10., ink);
            g.dot((x, y), 3.1, p.background);
            g.dot((x, y), 1.9, ink);
            g.label((EDGE, 131.), format::price(price, self.decimals), 11., ink, Align::Start, cx);
            g.label(
                (g.w - EDGE, 131.),
                format!("{}  {}", t!("chart.total"), format_qty(total, self.whole)),
                11.,
                ink,
                Align::End,
                cx,
            );
        } else {
            let spread = frame.books.first().and_then(spread);
            if let Some(value) = spread {
                g.label(
                    (EDGE, 131.),
                    t!("chart.spread", value = format::price(value, self.decimals)),
                    10.5,
                    p.muted,
                    Align::Start,
                    cx,
                );
            }
            if self.depth.span() >= 0.3 {
                let text = t!("chart.depth.drag", time = format!("{:.1}", self.depth.span()));
                g.label((g.w - EDGE, 131.), text, 10.5, p.muted, Align::End, cx);
            }
        }
        focus
    }
}

#[cfg(test)]
mod tests {
    use super::super::{deepest, totals};
    use super::*;
    #[test]
    fn no_fictional_spreads_or_shares_on_a_crossed_or_out_of_order_book() {
        let l = |price| Level { price, qty: 1. };
        let mut b = Book { bids: vec![l(99.), l(97.)], asks: vec![l(100.), l(107.)] };
        assert_eq!(spread(&b), Some(1.));
        let projection =
            Projection { width: 226., extent: 10., scale: 2., mid: 99.5, age: 0., history: false };
        assert_eq!(pick(&b, Some(Probe::Cursor(87.)), projection), Some((true, 1)));
        assert_eq!(pick(&b, Some(Probe::Cursor(186.)), projection), Some((false, 1)));
        b.asks[0].price = 98.;
        assert_eq!(spread(&b), None);
        assert_eq!(bid_share(&b), None);
        b.asks[0].price = 110.;
        assert!(!ordered(&b));
        b.bids.clear();
        assert_eq!(spread(&b), None);
    }

    #[test]
    fn size_scale_is_shared_across_sides() {
        let a = totals(&[Level { price: 0.1, qty: 2.3 }]);
        let b = totals(&[Level { price: 0.2, qty: 0.2 }]);
        let size = deepest(&a, &b);
        let space =
            Projection { width: 300., extent: 1., scale: size, age: 0., mid: 0., history: false };
        assert_eq!(space.y(0.) - space.y(a[0]), 79.);
        assert!((space.y(0.) - space.y(b[0]) - 79. * 0.2 / 2.3).abs() < 0.001);
    }
}
