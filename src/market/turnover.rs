//! Candle totals are supplied by the venue. A price change alone says
//! nothing about quantities or the side that took liquidity. The two
//! currencies stay together all the way through a reciprocal quotation.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Totals {
    pub volume: f64,
    pub amount: f64,
}

impl Totals {
    fn swapped(self) -> Self {
        Self { volume: self.amount, amount: self.volume }
    }
    fn valid(self) -> bool {
        [self.volume, self.amount].into_iter().all(|v| v.is_finite() && v >= 0.)
            && (self.volume == 0.) == (self.amount == 0.)
    }
    fn compatible(self, low: f64, high: f64) -> bool {
        if self.volume == 0. {
            return self.amount == 0.;
        }
        let mean = self.amount / self.volume;
        mean.is_finite() && mean >= low * (1. - 1e-8) && mean <= high * (1. + 1e-8)
    }

    fn less(self, other: Self) -> Self {
        Self { volume: self.volume - other.volume, amount: self.amount - other.amount }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Turnover {
    /// Includes unconfirmed bars. A reported zero is distinct.
    #[default]
    Unknown,
    /// Only the currency amount can be interpreted reliably, e.g.
    /// forward-adjusted prices, a sector index, or a pool priced in USD.
    Amount(f64),
    /// For a spot pair we have both units. Some providers also
    /// report the amounts sold to aggressive buyers.
    Spot(Totals),
    Split {
        total: Totals,
        buy: Totals,
    },
}

impl Turnover {
    pub fn reported(amount: Option<f64>) -> Self {
        amount.filter(|v| v.is_finite() && *v >= 0.).map_or(Self::Unknown, Self::Amount)
    }

    pub fn spot(volume: Option<f64>, amount: Option<f64>, taker: Option<(f64, f64)>) -> Self {
        let Some((volume, amount)) = volume.zip(amount) else { return Self::Unknown };
        let total = Totals { volume, amount };
        if !total.valid() {
            return Self::Unknown;
        }
        if let Some((volume, amount)) = taker {
            let buy = Totals { volume, amount };
            if buy.valid() && total.less(buy).valid() {
                return Self::Split { total, buy };
            }
        }
        Self::Spot(total)
    }

    pub fn inverse(self) -> Self {
        match self {
            Self::Split { total, buy } => {
                Self::Split { total: total.swapped(), buy: total.less(buy).swapped() }
            }
            Self::Spot(total) => Self::Spot(total.swapped()),
            Self::Amount(_) | Self::Unknown => Self::Unknown,
        }
    }

    pub fn amount(self) -> Option<f64> {
        match self {
            Self::Unknown => None,
            Self::Amount(v) => Some(v),
            Self::Split { total, .. } | Self::Spot(total) => Some(total.amount),
        }
    }
}

/// Only combine quantities with amounts on the chart's price scale.
/// A lot multiplier or a different adjustment basis can leave a valid
/// currency amount without a usable weighted price. A buyer subtotal
/// also needs to agree with its complement.
impl super::Candle {
    pub(crate) fn quantity(self) -> Option<f64> {
        let (Turnover::Spot(total) | Turnover::Split { total, .. }) = self.turnover else {
            return None;
        };
        total.compatible(self.low, self.high).then_some(total.volume)
    }
    pub(crate) fn taker(self) -> Option<Totals> {
        let Turnover::Split { total, buy } = self.turnover else { return None };
        (buy.compatible(self.low, self.high) && total.less(buy).compatible(self.low, self.high))
            .then_some(buy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_inverse_buyer_spent_the_native_taker_sell_volume() {
        let a = Turnover::spot(Some(100.), Some(450.), Some((20., 120.)));
        assert_eq!(a.inverse(), Turnover::spot(Some(450.), Some(100.), Some((330., 80.))));
        assert_eq!(a, a.inverse().inverse());
        assert_eq!(Turnover::Amount(100.).inverse(), Turnover::Unknown);
    }

    #[test]
    fn unknown_zero_and_malformed_splits_stay_distinct() {
        let native = |qty, amount, buy| Turnover::spot(Some(qty), Some(amount), buy);
        for n in [-1., f64::NAN, f64::INFINITY] {
            assert_eq!(Turnover::reported(Some(n)).amount(), None);
            assert_eq!(native(22., n, None).amount(), None);
            assert_eq!(native(n, 22., None).amount(), None);
        }
        for buy in [(-1., -3.), (1., f64::NAN), (5., 9.), (3., 12.), (4., 9.), (0., 1.)] {
            assert_eq!(native(4., 10., Some(buy)), native(4., 10., None));
        }
        assert_eq!(native(0., 0., Some((0., 0.))).amount(), Some(0.));
        assert_eq!(native(1., 0., None).amount(), None);
    }
}
