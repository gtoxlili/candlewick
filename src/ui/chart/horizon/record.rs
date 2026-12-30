//! Price changes between two recorded closes. The length of a window is
//! an index difference, so ten NAVs give nine adjacent comparisons.
//! Intraday and continuous series additionally require every time slot.
//! No open, interpolation, FX conversion, or reinvestment enters a rate.
use super::axis::{Axis, Line};
use crate::{format, market::Candle};
use candlewick_prism::horizon::{Field, Pair};
use std::sync::Arc;

// Trading zoom is bounded to 360 bars and the calendar overview to a
// year. Refuse an oversized transient frame rather than silently resample.
const LIMIT: usize = 512;

pub(super) struct Record {
    pub bars: Vec<Candle>,
    pub relief: Arc<Field>,
    pub omitted: usize,
    pub count: usize,
    pub longest: usize,
    pub scale: f64,
    pub runs: Vec<usize>,
}

pub(super) struct Section {
    pub low: Pair,
    pub high: Pair,
    pub median: f64,
    pub counts: [usize; 3],
    pub above: usize,
    pub tied: usize,
    pub ordered: Vec<Pair>,
}
impl Section {
    pub fn len(&self) -> usize {
        self.ordered.len()
    }
}

impl Record {
    pub fn read(bars: &[Candle], step: Option<u32>) -> Option<Self> {
        let n = bars.len();
        if !(2..=LIMIT).contains(&n)
            || bars.iter().any(|c| {
                !c.time.is_finite()
                    || c.time <= 0.
                    || c.time.fract() != 0.
                    || c.close <= 0.
                    || !c.close.is_finite()
            })
        {
            return None;
        }
        let mut runs = Vec::with_capacity(n);
        let mut run = 0;
        let mut longest = 0;
        let mut count = 0;
        let mut max = 0_f64;
        let mut min = bars[0].close;
        let mut peak = min;
        for (i, bar) in bars.iter().enumerate() {
            if i > 0 {
                let elapsed = bar.time - bars[i - 1].time;
                if elapsed <= 0. {
                    return None;
                }
                if step.is_some_and(|secs| elapsed != f64::from(secs)) {
                    run = i;
                    min = bar.close;
                    peak = min;
                }
            }
            runs.push(run);
            let length = i - run;
            longest = longest.max(length);
            count += length;
            // For a fixed end the ratio is monotonic in the initial
            // close. Two running extrema therefore bound all windows.
            max = max
                .max(format::change_pct(bar.close, min)?.abs())
                .max(format::change_pct(bar.close, peak)?.abs());
            min = min.min(bar.close);
            peak = peak.max(bar.close);
        }
        if count == 0 {
            return None;
        }
        let omitted = n * (n - 1) / 2 - count;
        let scale = max;
        let relief = Arc::new(Field::new(n, |p| {
            if runs[p.from] != runs[p.to] {
                return None;
            }
            let value = format::change_pct(bars[p.to].close, bars[p.from].close)?;
            Some(if scale == 0. { 0. } else { (value / scale).clamp(-1., 1.) as f32 })
        }));
        Some(Self { bars: bars.to_vec(), relief, omitted, count, longest, scale, runs })
    }
    pub fn valid(&self, p: Pair) -> bool {
        self.relief.height(p).is_some()
    }

    pub fn rate(&self, p: Pair) -> f64 {
        // Never use a quantized screen ordinate for a price calculation.
        format::change_pct(self.bars[p.to].close, self.bars[p.from].close)
            .expect("validated closes")
    }
    pub fn cut(&self, line: Line) -> impl DoubleEndedIterator<Item = Pair> + '_ {
        line.pairs(self.bars.len()).filter(|p| self.valid(*p))
    }

    pub fn matching(&self, (a, b): (f64, f64)) -> Option<Pair> {
        let from = self.bars.iter().position(|p| p.time == a)?;
        let to = self.bars.iter().position(|p| p.time == b)?;
        (from < to).then_some(Pair { from, to })
    }

    pub fn choose(&self, preferred: Option<Pair>) -> Pair {
        if let Some(p) = preferred.filter(|&p| self.valid(p)) {
            return p;
        }
        // A recent comparison with enough neighbours to judge it. No
        // cherry-picking by sign, size or volatility.
        let span = self.bars.len().div_ceil(5).min(self.longest);
        self.cut(Line::Span(span)).next_back().expect("non-empty row")
    }

    pub fn move_by(&self, p: Pair, axis: Axis, right: bool) -> Pair {
        let line = axis.through(p);
        let mut row = self.cut(line);
        if right {
            row.find(|next| line.index(*next) > line.index(p))
        } else {
            row.rfind(|prev| line.index(*prev) < line.index(p))
        }
        .unwrap_or(p)
    }

    pub fn resize(&self, p: Pair, axis: Axis, longer: bool) -> Pair {
        match axis {
            Axis::From => return self.move_by(p, axis, longer),
            Axis::To => return self.move_by(p, axis, !longer),
            Axis::Span => (),
        }
        let next = if longer {
            (p.span() + 1).min(self.longest)
        } else {
            p.span().saturating_sub(1).max(1)
        };
        // Changing length stays on this run. Jumping to another run
        // could change both dates under the reader's hands.
        self.cut(Line::Span(next))
            .filter(|q| self.runs[q.from] == self.runs[p.from])
            .min_by_key(|q| q.to.abs_diff(p.to))
            .unwrap_or(p)
    }

    pub fn section(&self, p: Pair, axis: Axis) -> Section {
        let mut low = p;
        let mut high = p;
        let mut counts = [0; 3];
        let mut above = 0;
        let mut tied = 0;
        let reference = self.rate(p);
        let line = axis.through(p);
        let mut values = Vec::with_capacity(self.bars.len());
        for q in self.cut(line) {
            let value = self.rate(q);
            values.push(q);
            let signed = if value > 0. {
                0
            } else if value < 0. {
                2
            } else {
                1
            };
            counts[signed] += 1;
            above += usize::from(value > reference);
            tied += usize::from(value == reference);
            if value < self.rate(low) {
                low = q;
            }
            if value > self.rate(high) {
                high = q;
            }
        }
        values.sort_by(|a, b| self.rate(*a).total_cmp(&self.rate(*b)));
        let k = values.len() / 2;
        let median = if values.len().is_multiple_of(2) {
            self.rate(values[k]) * 0.5 + self.rate(values[k - 1]) * 0.5
        } else {
            self.rate(values[k])
        };
        Section { low, high, median, counts, above, tied, ordered: values }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bar(t: i32, close: f64) -> Candle {
        Candle {
            time: f64::from(t + 1) * 60.,
            open: close,
            high: close,
            low: close,
            close,
            turnover: Default::default(),
            origin: Default::default(),
        }
    }

    #[test]
    fn no_crossing_a_missing_minute_or_inventing_a_trading_day() {
        let rows = [bar(0, 10.), bar(1, 11.), bar(4, 12.), bar(5, 10.), bar(6, 10.)];
        let fixed = Record::read(&rows, Some(60)).unwrap();
        assert_eq!((fixed.count, fixed.omitted, fixed.longest), (4, 6, 2));
        let c = Pair { from: 0, to: 1 };
        let p = fixed.choose(fixed.matching((60., 120.)));
        assert_eq!(p, c);
        assert_eq!(fixed.rate(p), 10.);
        assert_eq!(fixed.section(p, Axis::Span).counts, [1, 1, 1]);
        assert_eq!(fixed.move_by(c, Axis::Span, true), Pair { from: 2, to: 3 });
        assert_eq!(fixed.resize(p, Axis::Span, true), p);
        assert_eq!(fixed.section(p, Axis::Span).median, 0.);
        let last = Pair { from: 2, to: 4 };
        assert_eq!(fixed.section(last, Axis::From).len(), 2);
        assert_eq!(fixed.section(last, Axis::To).len(), 2);
        assert_eq!(fixed.section(last, Axis::To).above, 1);
        assert_eq!(fixed.move_by(last, Axis::To, false), last);
        assert_eq!(fixed.move_by(last, Axis::From, false), Pair { from: 2, to: 3 });
        assert_eq!(fixed.resize(last, Axis::To, false), Pair { from: 3, to: 4 });
        assert_ne!(fixed.choose(fixed.matching((60., 300.))), Pair { from: 0, to: 2 });
        let nav = Record::read(&rows, None).unwrap();
        assert_eq!((nav.count, nav.omitted, nav.longest), (10, 0, 4));
        assert!(nav.valid(Pair { from: 0, to: 2 }));
        assert_eq!(nav.section(c, Axis::Span).counts, [2, 1, 1]);
        assert_eq!(nav.section(c, Axis::Span).above, 0);
    }

    #[test]
    fn degenerate_and_ambiguous_inputs_are_not_ranked() {
        for bad in [0., -5., f64::NAN, f64::INFINITY] {
            assert!(Record::read(&[bar(0, 1.), bar(1, bad)], None).is_none());
        }
        assert!(Record::read(&[bar(0, 1.), bar(0, 2.)], None).is_none());
        assert!(Record::read(&[bar(1, 1.), bar(0, 2.)], None).is_none());
        assert!(Record::read(&[bar(1, 1.), bar(4, 2.)], Some(60)).is_none());
        let rows: Vec<_> = (0..7).map(|i| bar(i, 40.)).collect();
        let data = Record::read(&rows, None).unwrap();
        for length in 1..rows.len() {
            let p = data.cut(Line::Span(length)).next().unwrap();
            let s = data.section(p, Axis::Span);
            assert_eq!(s.counts, [0, rows.len() - length, 0]);
            assert_eq!(s.tied, s.len());
            assert_eq!(s.above, 0);
            assert_eq!(data.relief.height(p), Some(0.));
        }
    }
}
