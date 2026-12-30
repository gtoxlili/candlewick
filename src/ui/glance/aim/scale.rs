//! Fixed during a drag. The reference belongs to this drawing only.
//! Commit always uses the latest eligible quote and an absolute price.

use crate::{alerts::valid_price, format, ui::prism::scale_for};

#[derive(Debug, Copy, Clone, PartialEq)]
pub(in crate::ui::glance) struct Scale {
    pub base: f64,
    pub limit: f64,
}

impl Scale {
    pub fn new(base: f64, limit: f64) -> Option<Self> {
        (valid_price(base) && valid_price(limit)).then_some(Self { base, limit })
    }

    pub fn level(self, price: f64) -> Option<f32> {
        let q = format::change_pct(price, self.base)? / self.limit;
        (valid_price(price) && q.abs() <= 1. + 1e-10).then_some(q.clamp(-1., 1.) as f32)
    }

    /// Negative prices and arithmetic overflow have no selectable level.
    pub fn at(self, y: f32) -> Option<f64> {
        let v = self.base * (1. + f64::from(y.clamp(-1., 1.)) * (self.limit / 100.));
        valid_price(v).then_some(v)
    }

    /// Expand, never shrink, while typing a target. A tick does not shift
    /// a held reference and an out-of-range marker is never put on an edge.
    pub fn include(self, price: Option<f64>) -> Self {
        let mut next = self;
        if let Some(n) = price.and_then(|p| format::change_pct(p, self.base))
            && n.abs() > self.limit * (1. + 1e-10)
        {
            let limit = scale_for(n.abs());
            next.limit = if limit.is_finite() { limit } else { n.abs() };
        }
        next
    }

    pub fn step(self, value: f64, tick: Option<u8>, sign: i32, fine: bool) -> Option<f64> {
        // "One step" means the last displayed digit. Some providers report
        // a decimal count but do not publish instrument tick rules.
        let places = format::decimals(value, tick) as i32;
        let display = 10f64.powi(-places);
        let readable = if fine {
            display
        } else {
            let distance = self.base * (self.limit / 5000.);
            10f64.powf(distance.log10().floor()).max(display)
        };
        let n = value + readable * f64::from(sign);
        (valid_price(n) && n != value).then_some(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displayed_price_round_trips_independently_of_new_quotes() {
        for base in [62314.24, 0.00000000234, 1.517, 440.] {
            for limit in [0.1, 0.25, 1.5, 5., 250.] {
                let scale = Scale::new(base, limit).unwrap();
                for y in -50..=50 {
                    let y = y as f32 / 50.;
                    if let Some(n) = scale.at(y) {
                        assert!((scale.level(n).unwrap() - y).abs() < 1e-6);
                    } else {
                        assert!(limit * f64::from(y) <= -100.);
                    }
                }
                assert_eq!(scale.at(0.), Some(base));
                assert_eq!(scale.include(Some(base * 4.)).base, base);
            }
        }
    }

    #[test]
    fn step_checks_zero_and_unrepresentable_prices() {
        let scale = Scale::new(100., 5.).unwrap();
        assert_eq!(scale.step(100., Some(2), 1, true), Some(100.01));
        assert_eq!(scale.step(0.01, Some(2), -1, true), None);
        assert_eq!(scale.step(1e100, Some(2), 1, true), None);
        assert_eq!(scale.level(106.), None);
        assert!(scale.include(Some(106.)).level(106.).is_some());
        assert!(Scale::new(-1., 0.1).is_none());
    }
}
