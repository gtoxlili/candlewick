//! Quantities in a derivatives position need not count the underlying.
//! A linear contract carries an amount of base, an inverse one a fixed
//! quote notional. Keep the arithmetic in the settlement currency.

use super::{Position, Price};
use serde::Serializer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Margin {
    Isolated,
    Cross,
    Portfolio,
    Unknown,
}

/// Preserve the existing local API flag. Only an explicitly isolated
/// position sets it. Unknown is never presented as cross in the UI.
pub(super) fn isolated<S: Serializer>(mode: &Margin, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_bool(*mode == Margin::Isolated)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Payoff {
    Linear { base_per_unit: f64 },
    Inverse { usd_per_unit: f64 },
    Unavailable,
}
impl Payoff {
    /// Signed units in the numerator of the payoff equation.
    pub fn amount(self, size: f64, long: bool) -> Option<f64> {
        let multiplier = match self {
            Self::Linear { base_per_unit } => base_per_unit,
            Self::Inverse { usd_per_unit } => usd_per_unit,
            Self::Unavailable => return None,
        };
        let total = size * multiplier;
        (size > 0. && multiplier > 0. && total.is_finite() && total > 0.).then_some(if long {
            total
        } else {
            -total
        })
    }

    pub fn change(self, size: f64, long: bool, from: f64, to: f64) -> Option<f64> {
        if !from.is_finite() || !to.is_finite() || from <= 0. || to <= 0. {
            return None;
        }
        let amount = self.amount(size, long)?;
        let value = match self {
            Self::Linear { .. } => amount * (to - from),
            // Algebraically 1/from - 1/to. Subtract prices before
            // dividing to avoid cancellation on a one-tick move.
            Self::Inverse { .. } => amount * ((to - from) / from) / to,
            Self::Unavailable => return None,
        };
        value.is_finite().then_some(value)
    }
}

impl Position {
    /// The reported PnL is kept independently. This is the price effect
    /// on the *current* size over a quoted interval, before fees or funding.
    pub fn effect(&self, from: f64, to: f64) -> Option<f64> {
        self.payoff.change(self.size, self.long, from, to)
    }
    pub fn daily_effect(&self) -> Option<f64> {
        let Price { last, open } = self.day?;
        self.effect(open, last)
    }
}
