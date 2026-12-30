use super::*;
use crate::market::TradeDirection;
use candlewick_prism::exposure::Mark;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn all(self) -> std::ops::RangeInclusive<usize> {
        self.start..=self.end
    }
}

pub(super) struct Record {
    pub rows: Vec<Pulse>,
    pub strip: Arc<Strip>,
    pub quotes: Vec<usize>,
    pub limited: bool,
}

impl Record {
    pub fn read(m: &ChartModel) -> Option<Rc<Self>> {
        let pulses = m.market()?.pulses.as_ref()?;
        let rows: Vec<_> = pulses.items().collect();
        rows.first()?;
        Some(Rc::new(Self::make(rows, pulses.limited())))
    }

    fn make(rows: Vec<Pulse>, limited: bool) -> Self {
        let mut quotes = Vec::new();
        let initial = rows[0].at;
        let strip = Arc::new(Strip(
            rows.iter()
                .enumerate()
                .map(|(i, r)| {
                    let trade = r.trade();
                    if trade.is_none() {
                        quotes.push(i);
                    }
                    Mark {
                        millis: (r.at - initial) as u32,
                        price: r.price,
                        size: trade.map(|t| t.qty),
                        side: match trade.map(|t| t.direction) {
                            Some(TradeDirection::Buy) => 1,
                            Some(TradeDirection::Sell) => -1,
                            _ => 0,
                        },
                    }
                })
                .collect(),
        ));
        Self { rows, strip, quotes, limited }
    }

    pub fn full(&self) -> Span {
        Span { start: 0, end: self.rows.len() - 1 }
    }

    /// A slice is bounded by two consecutive ticker updates. A trade at
    /// a quote's timestamp belongs to the slice that ends at that quote.
    pub fn section(&self, i: usize) -> Span {
        let k = self.quotes.partition_point(|v| *v < i);
        self.interval(if i == 0 && self.quotes.first() == Some(&0) { 1 } else { k })
    }

    fn interval(&self, k: usize) -> Span {
        let start = if k == 0 { 0 } else { self.quotes[k - 1] };
        let end = self.quotes.get(k).copied().unwrap_or(self.rows.len() - 1);
        Span { start, end }
    }

    pub fn neighbor(&self, span: Span, forward: bool) -> Span {
        let k = self.quotes.partition_point(|v| *v < span.end);
        let j = if forward { (k + 1).min(self.quotes.len()) } else { k.saturating_sub(1) };
        let next = self.interval(j);
        if next.start < next.end { next } else { span }
    }

    pub fn previous(&self, i: usize) -> Option<usize> {
        let j = self.quotes.partition_point(|v| *v < i);
        j.checked_sub(1).map(|k| self.quotes[k])
    }

    pub fn metric(&self, span: Span, key: &str) -> Option<usize> {
        span.all()
            .filter_map(|i| {
                let row = self.rows[i];
                let trade = row.trade()?;
                let value = match key {
                    "d" => (row.price - self.rows[self.previous(i)?].price).abs(),
                    "m" => trade.qty,
                    "h" => row.price,
                    "l" => -row.price,
                    _ => return None,
                };
                Some((i, value))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|p| p.0)
    }

    pub fn totals(&self, span: Span) -> (usize, Option<(f64, f64)>) {
        let mut qty = 0.;
        let mut amount = 0.;
        let mut count = 0;
        for i in span.all() {
            if let Some(fill) = self.rows[i].trade() {
                qty += fill.qty;
                amount += fill.price * fill.qty;
                count += 1;
            }
        }
        let valid = qty > 0. && qty.is_finite() && amount.is_finite() && amount > 0.;
        (count, if valid { Some((qty, amount / qty)) } else { None })
    }

    pub fn choose(&self, span: Span) -> usize {
        self.metric(span, "d").or_else(|| self.metric(span, "m")).unwrap_or(span.end)
    }

    pub fn scale(&self, span: Span) -> Scale {
        Scale::for_range(&self.strip, span.start, span.end)
    }
    pub fn nearest(
        &self,
        span: Span,
        pose: Pose,
        width: f32,
        height: f32,
        x: f32,
        y: f32,
    ) -> usize {
        let x_at = |i| pose.x(i, self.strip.0[i]) * width;
        // Find the closest time. At ties, prefer the nearest vertical
        // reading. The keys reach every message, even coincident ones.
        let mut best = span.start;
        let mut distance = f32::INFINITY;
        for i in span.all() {
            let dx = (x_at(i) - x).abs();
            let mark = self.strip.0[i];
            let dy = if y > height * 0.82 {
                mark.size.map_or(height, |size| (pose.volume(size) * height - y).abs())
            } else {
                (pose.y(mark.price) * height - y).abs()
            };
            let value = dx.hypot(dy.min(74.) * 0.32);
            if value < distance {
                distance = value;
                best = i;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{market::Trade, ui::chart::market::pulses::Kind};

    fn sample() -> Record {
        Record::make(
            [0, 1, 1, 4, 7, 8, 10, 11]
                .iter()
                .enumerate()
                .map(|(i, &at)| {
                    let price = [7., 9., 8., 13., 11., 14., 7., 5.][i];
                    let kind = if [2, 4, 6].contains(&i) {
                        Kind::Ticker
                    } else {
                        Kind::Print(Trade {
                            id: i as u64,
                            time: at as f64,
                            price,
                            qty: (19 - i) as f64,
                            direction: TradeDirection::Buy,
                            extended: false,
                        })
                    };
                    Pulse { at, price, kind }
                })
                .collect(),
            false,
        )
    }

    #[test]
    fn slices_are_adjacent_and_extremes_compare_only_to_a_past_observation() {
        let r = sample();
        assert_eq!(r.totals(r.section(3)), (1, Some((16., 13.))));
        assert_eq!(r.previous(0), None);
        assert_eq!(r.previous(1), None);
        assert_eq!(r.metric(r.section(1), "d"), None);
        assert_eq!(r.metric(r.full(), "d"), Some(3));
        assert_eq!(r.metric(r.full(), "m"), Some(0));
        assert_eq!(r.section(3), Span { start: 2, end: 4 });
        assert_eq!(r.neighbor(r.section(3), true), r.section(5));
        assert_eq!(r.neighbor(r.section(3), false), r.section(1));
        assert_eq!(r.neighbor(r.section(7), true), r.section(7));
        let pose = Pose { range: r.scale(r.full()), open: 1. };
        for (i, mark) in r.strip.0.iter().copied().enumerate() {
            assert_eq!(
                r.nearest(
                    r.full(),
                    pose,
                    500.,
                    300.,
                    500. * pose.x(i, mark),
                    300. * pose.y(mark.price)
                ),
                i
            );
        }
    }
}
