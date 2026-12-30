//! A reversible projection of a calendar onto equally spaced published
//! observations. Original times, price records, viewport boundaries and
//! gesture anchors always remain in epoch seconds.
//!
//! The same projection is used for the chart, the interactive overlay,
//! maximum drawdown and the point of origin in the distribution lens.

use crate::market::Candle;

/// The start of a trailing window is the last published value on or
/// before the target date. A truncated page cannot stand in for it.
pub(super) fn reference(candles: &[Candle], days: u32) -> Option<Candle> {
    let since = candles.last()?.time - f64::from(days) * 86_400.;
    let count = candles.partition_point(|candle| candle.time <= since);
    Some(candles[count.checked_sub(1)?])
}

/// Include both endpoint observations as full slots. A weekend at the
/// starting end can add days, but never changes the price comparison.
pub(super) fn span(candles: &[Candle], days: u32) -> f64 {
    let time = reference(candles, days)
        .zip(candles.last())
        .map_or(f64::from(days) * 86_400., |(first, last)| last.time - first.time);
    time + 86_400.
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Dates<'a> {
    candles: &'a [Candle],
    width: f64,
    mix: f64,
}

impl<'a> Dates<'a> {
    pub fn new(candles: &'a [Candle], width: f64, mix: f64) -> Self {
        Self { candles, width, mix: if candles.len() >= 2 { mix.clamp(0., 1.) } else { 0. } }
    }

    pub fn equal(self) -> bool {
        self.mix >= 1. - 1e-9
    }

    fn center(self, index: usize) -> f64 {
        self.candles[index].time + self.width * 0.5
    }

    fn slot(self, index: usize) -> f64 {
        let t = self.center(index);
        let dense = self.center(0) + index as f64 * self.width;
        t + (dense - t) * self.mix
    }

    /// Outside history use the ordinary clock. Inside use the distance
    /// between successive observation centres. This also maps fractions of
    /// an interval while the axis is in motion.
    fn convert(self, t: f64, inverse: bool) -> f64 {
        if self.mix <= 0. {
            return t;
        }
        let a = |i| if inverse { self.slot(i) } else { self.center(i) };
        let b = |i| if inverse { self.center(i) } else { self.slot(i) };
        let n = self.candles.len();
        if t <= a(0) {
            return t;
        }
        if t >= a(n - 1) {
            return b(n - 1) + (t - a(n - 1));
        }
        let mut lo = 0;
        let mut hi = n - 1;
        while hi - lo > 1 {
            let i = (hi + lo) / 2;
            if a(i) <= t {
                lo = i;
            } else {
                hi = i;
            }
        }
        b(lo) + (t - a(lo)) / (a(hi) - a(lo)) * (b(hi) - b(lo))
    }

    #[inline]
    pub fn project(self, time: f64) -> f64 {
        self.convert(time, false)
    }
    #[inline]
    pub fn time(self, x: f64) -> f64 {
        self.convert(x, true)
    }

    /// Calendar gaps do not acquire a price. Equidistant mode gives
    /// exactly one slot to each actual observation, without adding dates.
    pub fn hover(self, time: f64) -> Option<Candle> {
        let i = self.candles.partition_point(|c| c.time + self.width * 0.5 <= time);
        let t = self.project(time);
        for index in [i, i.wrapping_sub(1)] {
            if let Some(bar) = self.candles.get(index) {
                let dx = t - self.slot(index);
                if dx >= -0.5 * self.width && dx < 0.5 * self.width {
                    return Some(*bar);
                }
            }
        }
        None
    }

    /// In equal spacing the ticks must be actual observation dates too.
    pub fn ticks(self, left: f64, right: f64, plot_width: f64, mut emit: impl FnMut(f64)) {
        let n = self.candles.len();
        let from = self.candles.partition_point(|c| c.time + self.width < left);
        let end = self.candles.partition_point(|c| c.time <= right);
        let count = end.saturating_sub(from);
        let labels = (plot_width / 86.).floor().max(1.) as usize;
        let step = count.div_ceil(labels).max(1);
        // Count from the newest observation so prepending history doesn't
        // change every tick.
        for index in (from..end).rev().skip((step - (n - end) % step) % step).step_by(step) {
            emit(self.center(index));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bars() -> [Candle; 5] {
        [0., 1., 4., 5., 11.].map(|day| Candle {
            time: day * 86400.,
            open: day + 1.,
            high: day + 1.,
            low: day + 1.,
            close: day + 1.,
            turnover: Default::default(),
            origin: Default::default(),
        })
    }
    #[test]
    fn the_selected_range_and_the_return_have_one_reference_including_over_a_break() {
        let data = bars();
        let first = reference(&data, 7).unwrap();
        let target = reference(&data, 4).unwrap();
        assert_eq!(target.time, 5. * 86_400.);
        assert_eq!(first.time, 4. * 86_400.);
        for days in 1..=11 {
            let anchor = reference(&data, days).unwrap();
            let left = data.last().unwrap().time + 86_400. - span(&data, days);
            assert_eq!(anchor.time, left);
        }
        assert!(reference(&data, 12).is_none());
        assert_eq!(span(&data, 12), 13. * 86_400.);
    }
    #[test]
    fn forward_and_inverse_agree_during_a_fold_even_over_a_long_break() {
        let data = bars();
        for i in 0..=25 {
            let axis = Dates::new(&data, 86400., f64::from(i) / 25.);
            for j in -10..=240 {
                let time = f64::from(j) * 5600.;
                let next = axis.project(time);
                assert!((axis.time(next) - time).abs() < 1e-8);
                assert!(next < axis.project(time + 1.));
            }
            for c in &data {
                assert_eq!(axis.hover(c.time + 43200.).unwrap().time, c.time);
            }
        }
    }
    #[test]
    fn dates_do_not_move_between_slots_or_appear_on_undated_holidays() {
        let data = bars();
        let native = Dates::new(&data, 86400., 0.);
        let dense = Dates::new(&data, 86400., 1.);
        assert!(native.hover(3. * 86400.).is_none());
        for (i, c) in data.iter().enumerate() {
            assert_eq!(dense.project(c.time + 43200.), (i as f64 + 0.5) * 86400.);
        }
        let mut ticks = vec![];
        dense.ticks(0., 1e6, 600., |time| ticks.push(time - 43200.));
        assert_eq!(ticks, data.iter().rev().map(|c| c.time).collect::<Vec<_>>());
    }
}
