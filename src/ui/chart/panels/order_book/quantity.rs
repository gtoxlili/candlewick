//! Hold a row to compare the two sides for one fixed cumulative size.
//! This is arithmetic on displayed orders. No order path, hidden levels,
//! extrapolated prices, transaction costs or assumed fills.

use super::*;
use crate::market::Level;

#[derive(Clone, Copy, Debug)]
pub(super) struct Quantity(pub f64);

#[derive(Clone, Copy, Debug)]
pub(super) struct Cost {
    pub used: f64,
    pub mean: Option<f64>,
    pub last: usize,
    pub fraction: f32,
}

impl Quantity {
    pub fn through(book: &Book, bid: bool, i: usize) -> Option<Self> {
        if !depth::ordered(book) {
            return None;
        }
        let levels = if bid { &book.bids } else { &book.asks };
        let qty: f64 = levels.get(..=i)?.iter().map(|level| level.qty).sum();
        (qty.is_finite() && qty > 0.).then_some(Self(qty))
    }

    fn cost(self, levels: &[Level]) -> Cost {
        let mut used = 0.;
        let mut mean = 0.;
        let mut last = 0;
        for (i, level) in levels.iter().enumerate() {
            if level.qty <= 0. {
                continue;
            }
            last = i;
            let take = level.qty.min(self.0 - used);
            used += take;
            mean += (level.price - mean) * (take / used);
            // A sum and the same sum subtracted one level at a time may
            // differ by a few ulps. The tolerance scales with the quantity.
            if self.0 - used <= 32. * f64::EPSILON * self.0 {
                return Cost { used, mean: Some(mean), last, fraction: (take / level.qty) as f32 };
            }
        }
        Cost { used, mean: None, last, fraction: 1. }
    }

    pub fn both(self, book: &Book) -> Option<[Cost; 2]> {
        depth::ordered(book).then(|| [self.cost(&book.bids), self.cost(&book.asks)])
    }

    pub fn paint(
        self,
        scope: &Scope<'_>,
        unit: &str,
        g: &mut Plate,
        p: Palette,
        cx: &mut gpui_kit::App,
    ) -> Option<[Cost; 2]> {
        let d = scope.depth;
        let costs: Vec<_> = d.frames.iter().map(|f| self.both(f.books.first()?)).collect();
        let pick = costs[scope.index];
        let values = costs.iter().flatten().flatten().filter_map(|c| c.mean);
        let (lo, hi) =
            values.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        let width = g.w;
        let x = |i| 14. + (width - 28.) * (1. - d.age(i) / d.span().max(0.5));
        let y = |price| 105. - if hi > lo { 48. * ((price - lo) / (hi - lo)) as f32 } else { 24. };
        let amount = format!("{} {unit}", format_qty(self.0, scope.whole));
        let at = x(scope.index);
        let title = t!("chart.depth.weighted");
        g.label((13., 11.), title, 11., p.foreground, Align::Start, cx);
        let font = super::super::readout::fit(g.w * 0.54, &amount, 12.);
        g.label((g.w - 13., 11.), amount, font, p.brass, Align::End, cx);
        let timestamp = if scope.index == 0 {
            t!("chart.depth.hold").to_owned()
        } else {
            t!("chart.depth.frozen", time = format!("{:.1}", d.age(scope.index)))
        };
        g.label((13., 131.), timestamp, 10.5, p.brass, Align::Start, cx);
        g.label((g.w - 13., 131.), t!("chart.depth.limit"), 10., p.muted, Align::End, cx);
        for i in 0..=4 {
            let x = 14. + (g.w - 28.) * i as f32 / 4.;
            g.fill(x, 49., 0.75, 65., p.border);
        }
        g.fill(at - 0.5, 47., 1., 70., p.brass.opacity(0.75));
        for (i, reading) in costs.iter().enumerate() {
            let Some([b, a]) = reading else { continue };
            if let Some((buy, sell)) = b.mean.zip(a.mean) {
                g.fill(
                    x(i) - 1.7,
                    y(sell),
                    3.4,
                    (y(buy) - y(sell)).max(0.7),
                    optics::gradient(180., p.down.opacity(0.23), p.up.opacity(0.23)),
                );
            }
        }
        for (k, (ink, label)) in [(p.up, t!("chart.depth.bids")), (p.down, t!("chart.depth.asks"))]
            .into_iter()
            .enumerate()
        {
            let text = match pick.map(|pair| pair[k]) {
                Some(Cost { mean: Some(value), .. }) => {
                    format::price(value, (scope.decimals + 2).min(18))
                }
                Some(cost) => t!("chart.depth.visible", size = format_qty(cost.used, scope.whole)),
                None => "—".to_owned(),
            };
            let line = format!("{label}  {text}");
            let font = super::super::readout::fit(g.w * 0.5 - 18., &line, 11.5);
            if k == 0 {
                g.label((13., 32.), line, font, ink, Align::Start, cx);
            } else {
                g.label((g.w - 13., 32.), line, font, ink, Align::End, cx);
            }
            let mut prior = None;
            for (i, reading) in costs.iter().enumerate() {
                if let Some(mean) = reading.and_then(|pair| pair[k].mean) {
                    let pt = (x(i), y(mean));
                    if let Some(a) = prior
                        && d.age(i) - d.age(i - 1) <= 1.0
                    {
                        g.stroke([a, pt], 1.15, ink.opacity(0.76));
                    }
                    if i == scope.index {
                        g.bloom(pt, 9., ink.opacity(0.9));
                        g.dot(pt, 4., p.plot);
                        g.dot(pt, 3., ink);
                        g.dot(pt, 1.25, p.foreground);
                    } else {
                        g.dot(pt, 1.4, ink);
                    }
                    prior = Some(pt);
                } else {
                    // A cap at the edge marks insufficient visible size.
                    // It does not sit on the price scale or join a path.
                    if reading.is_some() {
                        g.fill(x(i) - 1.7, if k == 0 { 114. } else { 47. }, 3.4, 1.7, ink);
                    }
                    prior = None;
                }
            }
        }
        pick
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_quantity_can_stop_partway_through_a_level_or_run_out() {
        let l = |price, qty| Level { price, qty };
        let mut b =
            Book { bids: vec![l(100., 1.), l(98., 2.)], asks: vec![l(102., 2.), l(104., 4.)] };
        let q = Quantity::through(&b, true, 1).unwrap();
        assert_eq!(q.0, 3.);
        let [bids, asks] = q.both(&b).unwrap();
        assert_eq!((bids.last, bids.fraction), (1, 1.));
        assert!((bids.mean.unwrap() - 296. / 3.).abs() < 1e-12);
        assert_eq!((asks.last, asks.fraction), (1, 0.25));
        assert!((asks.mean.unwrap() - 308. / 3.).abs() < 1e-12);
        b.asks.pop();
        let short = q.both(&b).unwrap()[1];
        assert_eq!((short.mean, short.used), (None, 2.));
        b.asks[0].price = 99.;
        assert!(q.both(&b).is_none());
        assert!(Quantity::through(&b, true, 0).is_none());
    }

    #[test]
    fn small_quantities_are_not_rounded_up_to_a_complete_order() {
        let q = Quantity(1e-15);
        let cost = q.cost(&[Level { price: 0.01, qty: 0.2e-15 }]);
        assert!(cost.mean.is_none());
        assert_eq!(cost.used, 0.2e-15);
    }
}
