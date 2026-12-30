//! A common percentage, never a common price or a shared market clock.
//! Missing highs and lows do not invalidate a positive observation at the
//! end. They do prevent an inference about the rest of the interval.

use super::super::data::{Measure, Origin};
use crate::format;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Outcome {
    Now,
    Earlier,
    Short,
    Unknown,
}

impl Outcome {
    pub const ALL: [Self; 4] = [Self::Now, Self::Earlier, Self::Short, Self::Unknown];
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Observation {
    pub target: f64,
    pub endpoint: f64,
    pub base: f64,
    pub outcome: Outcome,
}

/// Round the input gesture to a visible decimal division first. Neither
/// verdict nor price calculation passes through a rounded quote string.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rate {
    pub value: f64,
    exp: i32,
    peak: bool,
}

impl Rate {
    pub fn new(value: f64, limit: f64, bounds: (f32, f32), origin: Origin) -> Self {
        let exp = ((limit.log10() - 2.3).floor() as i32).clamp(-15, 306);
        let scale = 10f64.powi(-exp);
        let snap = |pct: f64| (pct * scale).round() / scale;
        let bottom = snap(f64::from(bounds.0) * limit);
        let top = snap(f64::from(bounds.1) * limit);
        // A zero or negative hypothetical price would not be a quote.
        let tick_above_zero = snap((1. - (100. * scale).ceil()) / scale);
        let value = snap(value).clamp(bottom.max(tick_above_zero), top);
        Self { value: if value == 0. { 0. } else { value }, exp, peak: origin == Origin::High }
    }

    pub fn increment(self) -> f64 {
        10f64.powi(self.exp)
    }

    pub fn upward(self) -> bool {
        self.value > 0. || self.value == 0. && !self.peak
    }

    pub fn caption(self) -> String {
        let n = (-self.exp).clamp(2, 7) as usize;
        if self.value != 0. && (self.exp < -7 || self.exp > 3) {
            return format!("{:+.3e}%", self.value);
        }
        format!("{}%", format::signed(self.value, n))
    }

    // Market prices enter as decimals. Preserve an exact meeting at the
    // boundary, e.g. 0.100 + 3% and a quote of 0.103. Multiplying two
    // binary approximations can otherwise move the line by one ULP. The
    // two integer significands fit in u128 for all the scale's divisions.
    fn target(self, base: f64) -> Option<f64> {
        if self.value == 0. {
            return Some(base);
        }
        let price = format!("{base:e}");
        let (mantissa, order) = price.split_once('e')?;
        let places = mantissa.split_once('.').map_or(0, |(_, digits)| digits.len() as i32);
        let units = mantissa.replace('.', "").parse::<u128>().ok()?;
        let order = order.parse::<i32>().ok()? - places;
        let n = (self.value / self.increment()).round() as i128;
        let digits = (2 - self.exp).max(0);
        let ratio = 10_i128
            .pow(digits as u32)
            .checked_add(n.checked_mul(10_i128.checked_pow((self.exp - 2).max(0) as u32)?)?)?;
        let product = units.checked_mul(u128::try_from(ratio).ok()?)?;
        format!("{product}e{}", order - digits).parse().ok()
    }

    pub fn observe(self, reading: Option<Measure>) -> Option<Observation> {
        let m = reading?;
        if !m.base.is_finite() || m.base <= 0. || !m.price.is_finite() || m.price <= 0. {
            return None;
        }
        let target =
            self.target(m.base).unwrap_or_else(|| (self.value / 100.).mul_add(m.base, m.base));
        if !(target > 0. && target.is_finite()) || (target == m.base && self.value != 0.) {
            return None;
        }
        let passed = |price: f64| if self.upward() { price >= target } else { price <= target };
        let outcome = if passed(m.price) {
            Outcome::Now
        } else if let Some(range) = m.prices {
            if passed(range.high) || passed(range.low) { Outcome::Earlier } else { Outcome::Short }
        } else {
            Outcome::Unknown
        };
        Some(Observation { target, endpoint: m.price, base: m.base, outcome })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PriceRange;

    fn reading(base: f64, price: f64, extremes: Option<(f64, f64)>) -> Option<Measure> {
        Some(Measure {
            base,
            price,
            change: format::change_pct(price, base)?,
            range: None,
            prices: extremes.and_then(|(l, h)| PriceRange::new(l, price, h)),
            observed: None,
        })
    }
    fn rate(value: f64) -> Rate {
        Rate::new(value, 4., (-1., 1.), Origin::Reference)
    }

    #[test]
    fn evidence_for_a_watchlist_is_directional_and_inclusive() {
        use Outcome::*;
        let seen = |v, q, hl| rate(v).observe(reading(100., q, hl)).unwrap().outcome;
        let both = Some((99., 101.));
        assert_eq!(seen(1., 101., None), Now);
        assert_eq!(rate(3.).target(0.100), Some(0.103));
        assert_eq!(rate(1.1).target(83_025.45), Some(83_938.729_95));
        assert_eq!(rate(-1.).target(0.29), Some(0.2871));
        assert_eq!(rate(3.).observe(reading(0.100, 0.103, None)).unwrap().outcome, Now);
        assert_eq!(
            rate(3.).observe(reading(0.100, 0.103_f64.next_down(), None)).unwrap().outcome,
            Unknown
        );
        assert_eq!(seen(1., 100.99999, None), Unknown);
        assert_eq!(seen(1., 100.99999, both), Earlier);
        assert_eq!(seen(-1., 99., None), Now);
        assert_eq!(seen(-1., 99.001, both), Earlier);
        assert_eq!(seen(-1.01, 99.001, both), Short);
        assert_eq!(seen(0., 100., None), Now);
        assert!(rate(0.).observe(None).is_none());
        assert_eq!(rate(1.).observe(reading(250., 247., None)).unwrap().target, 252.5);
    }

    #[test]
    fn the_scale_respects_drawdown_direction_and_very_small_ranges() {
        let peak = Rate::new(0., 12., (-1., 0.), Origin::High);
        assert!(!peak.upward());
        assert_eq!(
            peak.observe(reading(150., 144., Some((144., 150.)))).unwrap().outcome,
            Outcome::Now
        );
        let small = Rate::new(0.0001021, 0.0004, (-1., 1.), Origin::Reference);
        assert_eq!(small.caption(), "+0.000102%");
        let lower = Rate::new(-200., 550., (-0.5, 1.), Origin::Reference);
        assert!(lower.value > -100. && lower.value < -90.);
        assert_eq!(rate(-0.00001), rate(0.));
        assert!(rate(1.).observe(reading(f64::MAX, 2., None)).is_none());
    }
}
