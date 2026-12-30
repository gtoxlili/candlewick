//! Reversible price projection shared by candles, indicators, drawings,
//! the pointer and the printed scale. The input domain is *unpadded*:
//! linear padding can extend below zero even when every quote is positive.
//! Keep the room around the marks constant in screen space.
const MARGIN: f64 = 0.12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PriceAxis {
    low: f64,
    high: f64,
    bend: f64,
    /// ln(high / low) times the motion progress.
    gain: f64,
    width: f64,
    margin: f64,
}

impl PriceAxis {
    pub fn fitted((low, high): (f64, f64), bend: f64) -> Self {
        let bend = if low > 0. && high > low { bend.clamp(0., 1.) } else { 0. };
        let gain = if bend == 0. { 0. } else { ratio(high, low) * bend };
        Self { low, high, bend, gain, width: gain.exp_m1(), margin: MARGIN }
    }

    /// An already laid out frame used for replaying legacy pen gestures.
    #[cfg(any(test, feature = "test-support"))]
    pub fn linear(min: f64, max: f64) -> Self {
        Self { margin: 0., ..Self::fitted((min, max), 0.) }
    }

    pub fn domain(self) -> (f64, f64) {
        (self.low, self.high)
    }

    pub fn limits(self) -> (f64, f64) {
        (self.price(0.), self.price(1.))
    }

    /// Translate a whole drawing in the scale being shown. Equal
    /// screen shifts preserve differences on the linear axis and ratios
    /// on the log axis. Even an in-flight switch has an inverse.
    pub fn translate(self, price: f64, from: f64, to: f64) -> f64 {
        if from == to {
            return price;
        }
        if self.gain == 0. {
            return (price + (to - from)).clamp(f64::MIN, f64::MAX);
        }
        if self.bend == 1. && price <= 0. {
            return price;
        }
        self.price(self.fraction(price) + (self.fraction(to) - self.fraction(from)))
    }

    pub fn uses_decades(self) -> bool {
        self.bend >= 0.55 && self.gain >= 1.05
    }

    /// A regular decimal grid remains easy to read in a tight range.
    /// Once it would collect at the high end, use the same succession
    /// of nice numbers in every decade instead. Bound the work even
    /// when a history spans hundreds of decades.
    pub fn decade_grid(self, height: f64, mut visit: impl FnMut(f64)) -> bool {
        if !self.uses_decades() {
            return false;
        }
        let (floor, ceiling) = self.limits();
        let floor = if floor > 0. { floor } else { self.low };
        let px = height * std::f64::consts::LN_10 / (self.gain * (1. + 2. * self.margin));
        let stride = (33. / px.max(0.1)).ceil().max(1.) as i32;
        let ticks: &[f64] = if px >= 685. {
            &[1., 1.2, 1.4, 1.6, 1.8, 2., 2.5, 3., 3.5, 4., 5., 6., 7., 8., 9.]
        } else if px >= 401. {
            &[1., 1.25, 1.5, 2., 2.5, 3., 4., 5., 6., 8.]
        } else if px >= 251. {
            &[1., 1.5, 2., 3., 5., 7.]
        } else if px >= 129. {
            &[1., 2., 5.]
        } else if px >= 78. {
            &[1., 3.]
        } else {
            &[1.]
        };
        let first = floor.log10().floor() as i32;
        let last = ceiling.log10().floor() as i32;
        for i in (first.div_euclid(stride)..=last.div_euclid(stride)).map(|d| d * stride) {
            let unit = 10_f64.powf(f64::from(i));
            for &tick in ticks {
                let price = unit * tick;
                if price >= floor && price <= ceiling && price.is_finite() {
                    visit(price);
                }
            }
        }
        true
    }

    pub fn agrees(self, other: Self, height: f64) -> bool {
        self == other
            || (self.bend == other.bend
                && [self.low, self.high]
                    .into_iter()
                    .all(|p| ((self.fraction(p) - other.fraction(p)) * height).abs() < 0.05))
    }

    /// One family of maps throughout a scale change. In the middle of
    /// the motion the effective logarithmic origin is still below zero.
    /// p = (price-low)/(high-low), u = log(1 + p * expm1(g)) / g.
    pub fn fraction(self, price: f64) -> f64 {
        let d = price - self.low;
        let span = self.high - self.low;
        let q = if self.gain == 0. {
            d / if span > 0. { span } else { 1e-9 }
        } else if self.bend == 1. {
            if price <= 0. {
                return -1.;
            }
            ratio(price, self.low) / self.gain
        } else if d == 0. {
            0.
        } else if self.gain < 610. || d < 0. {
            let scaled = d / span * self.width;
            if scaled <= -1. {
                return -1.;
            }
            scaled.ln_1p() / self.gain
        } else {
            // Multiplying two extremely different magnitudes may
            // overflow even when their log is small.
            let x = self.gain + ratio(d, span);
            (x.max(0.) + (-x.abs()).exp().ln_1p()) / self.gain
        };
        (q + self.margin) / (1. + 2. * self.margin)
    }

    pub fn price(self, fraction: f64) -> f64 {
        let q = (1. + 2. * self.margin) * fraction - self.margin;
        let span = self.high - self.low;
        let value = if self.gain == 0. {
            self.low + q * if span > 0. { span } else { 1e-9 }
        } else if self.bend == 1. {
            let exponent = self.gain * q;
            if exponent.abs() <= 0.5 {
                self.low + self.low * exponent.exp_m1()
            } else if self.gain * (q - 1.).abs() <= 0.5 {
                self.high + self.high * (self.gain * (q - 1.)).exp_m1()
            } else {
                (self.low.ln() + exponent).exp().max(f64::from_bits(1))
            }
        } else if self.gain < 610. {
            self.low + span * ((q * self.gain).exp_m1() / self.width)
        } else {
            let v = q * self.gain;
            self.low
                + if v > 40. {
                    (span.ln() + v - self.gain).exp()
                } else {
                    (span.ln() - self.gain).exp() * v.exp_m1()
                }
        };
        value.clamp(f64::MIN, f64::MAX)
    }
}

/// Avoid loss of small quote differences from subtracting large logs,
/// and avoid forming the quotient itself for extreme ratios.
fn ratio(value: f64, base: f64) -> f64 {
    let d = value - base;
    if d.abs() <= base * 0.5 { (d / base).ln_1p() } else { value.ln() - base.ln() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_returns_travel_identical_distances_on_the_log_axis() {
        for low in [4e-30, 0.125, 20., 800_000., 1e84] {
            let axis = PriceAxis::fitted((low, low * 16.), 1.);
            let f = |n| axis.fraction(low * n);
            assert!(((f(4.) - f(2.)) - (f(16.) - f(8.))).abs() < 2e-13);
            assert!((f(4.) - 0.5).abs() < 1e-13);
            assert!(axis.limits().0 > 0.);
            assert!(axis.fraction(0.) < 0.);
            assert!(axis.fraction(-low) < 0.);
        }
    }

    #[test]
    fn pointer_inverts_the_scale_at_each_step_of_the_transition() {
        for (a, b) in
            [(83_400., 84_150.), (9e-27, 4e-19), (3., 3.00000001), (0.001, 1_000_000.), (0.8, 800.)]
        {
            let mut last = 0.;
            for phase in 0..=72 {
                let axis = PriceAxis::fitted((a, b), phase as f64 / 72.);
                let pivot = axis.fraction(0.5 * (a + b));
                assert!(pivot + 1e-13 >= last);
                last = pivot;
                for step in 0..=100 {
                    let u = f64::from(step) / 100.;
                    let v = axis.price(u);
                    let t = axis.fraction(v);
                    assert!(
                        (t - u).abs() < 2e-7,
                        "{a}..{b} phase {phase} at {u} price {v} got {t}"
                    );
                }
            }
        }
    }

    #[test]
    fn log_price_remains_invertible_over_many_orders_of_magnitude() {
        let axis = PriceAxis::fitted((1e-200, 1e200), 1.);
        for v in [1e-210, 1e-200, 1e-90, 0.1, 1., 1e12, 1e150, 1e200] {
            let p = axis.fraction(v);
            assert!(p > 0. && p < 1.);
            assert!((axis.price(p) / v - 1.).abs() < 1e-12);
        }
    }

    #[test]
    fn log_grid_scales_by_decade_without_an_unbounded_number_of_ticks() {
        for (lo, hi) in [(0.0123, 5.23), (18., 96.), (1e-80, 1e78), (1e-21, 1e-10)] {
            for h in [176., 410., 1600.] {
                let axis = PriceAxis::fitted((lo, hi), 1.);
                let mut last = -100.;
                let mut count = 0;
                assert!(axis.decade_grid(h, |p| {
                    assert!(p > 0.);
                    let y = h * axis.fraction(p);
                    assert!(y - last > 23., "{p:?} {y} {last}");
                    last = y;
                    count += 1;
                }));
                assert!(count >= 2 && (count as f64) < h / 20.);
            }
        }
    }
}
