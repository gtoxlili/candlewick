//! Synchronous price shocks on a single, local reading of the book.
//!
//! The independent variable is a *relative* price move. A linear contract
//! or a holding contributes a·r, an inverse contract b·r/(1+r). The
//! conversion back from settlement units is held at the initial quote.
//! A position contributes only its incremental price effect. Equity
//! already contains any PnL reported at the time of the reading.

use super::{Payoff, Position, PositionKind, Pricing, Receipt};
use crate::{
    currency::{Currency, Valuation},
    manual,
    market::{ProviderId, QuantityUnit},
    model::Model,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    Largest,
    Asset(String),
    Position(ProviderId, String, bool),
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Key {
    Exchange(ProviderId, String),
    Manual(String, String),
    Contract(ProviderId, String, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    Fixed,
    Cached,
    Price,
    Rate,
    Terms,
    Boundary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Asset,
    Lots(QuantityUnit),
    Contract,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Law {
    pub linear: f64,
    pub inverse: f64,
}

impl Law {
    /// Per unit relative price movement. No approximation to the
    /// reciprocal is used, even when the movement is very small.
    pub fn at(self, r: f64) -> f64 {
        self.inverse.mul_add(r / (1. + r), self.linear * r)
    }

    fn validate(self) -> Result<Self, Missing> {
        if self.at(-0.5).is_finite() && self.at(0.5).is_finite() {
            Ok(self)
        } else {
            Err(Missing::Terms)
        }
    }

    fn spot(price: Option<f64>, quantity: f64, k: Option<f64>) -> Result<Self, Missing> {
        let price = price.filter(|p| p.is_finite() && *p > 0.).ok_or(Missing::Price)?;
        let factor = k.filter(|k| k.is_finite() && *k > 0.).ok_or(Missing::Rate)?;
        Self { linear: quantity * price * factor, inverse: 0. }.validate()
    }

    fn contract(p: &Position, k: Option<f64>) -> Result<Self, Missing> {
        let amount = p.payoff.amount(p.size, p.long).ok_or(Missing::Terms)?;
        if !(p.mark > 0. && p.mark.is_finite()) {
            return Err(Missing::Price);
        }
        if let Some(limit) = p.liquidation
            && (if p.long { limit >= p.mark } else { limit <= p.mark })
        {
            return Err(Missing::Boundary);
        }
        let factor = k.filter(|k| k.is_finite() && *k > 0.).ok_or(Missing::Rate)?;
        match p.payoff {
            Payoff::Linear { .. } => Self { linear: amount * p.mark * factor, inverse: 0. },
            Payoff::Inverse { .. } => Self { linear: 0., inverse: amount / p.mark * factor },
            Payoff::Unavailable => return Err(Missing::Terms),
        }
        .validate()
    }
}

pub struct Leg {
    pub key: Key,
    pub group: Option<String>,
    pub label: String,
    pub platform: Option<String>,
    pub provider: ProviderId,
    pub price: Option<f64>,
    pub quote: String,
    pub decimals: Option<u8>,
    pub amount: f64,
    pub unit: Unit,
    pub contract: Option<Box<Position>>,
    pub conversion: Option<f64>,
    pub received: Option<u64>,
    pub constraint: Option<f64>,
    pub law: Result<Law, Missing>,
    pub selected: bool,
    pub stable: bool,
}

impl Leg {
    fn manual(v: &manual::Value, m: &Model, factor: f64) -> Self {
        let input = &v.holding.input;
        let item = &input.instrument;
        let conversion = m.manual_prices().usd_rate(item, &v.metadata).map(|k| k * factor);
        let law = if v.price_cached || v.conversion_cached {
            Err(Missing::Cached)
        } else {
            Law::spot(v.price, input.amount, conversion)
        };
        Self {
            key: Key::Manual(v.holding.id.clone(), item.id()),
            group: Some(v.metadata.asset_id.clone()),
            label: item.pair_label(),
            platform: Some(input.platform.clone()),
            provider: item.provider,
            price: v.price,
            quote: item.quote.clone(),
            decimals: item.decimals,
            amount: input.amount,
            unit: Unit::Lots(v.metadata.quantity_unit),
            contract: None,
            conversion,
            received: v.received.map(|t| t as u64),
            constraint: None,
            law,
            selected: false,
            stable: item.provider.is_exchange() && super::is_stable(&item.base),
        }
    }

    fn position(row: &super::PositionValue, info: Option<&Receipt>, stamp: Option<f64>) -> Self {
        let p = &row.position;
        let group = match p.payoff {
            Payoff::Inverse { .. } => Some(p.pnl_asset.as_str()),
            Payoff::Linear { .. } if row.exchange == ProviderId::Okx => p.symbol.split('-').next(),
            Payoff::Linear { .. } => p.size_unit.as_deref(),
            Payoff::Unavailable => None,
        }
        .filter(|s| !s.is_empty())
        .map(|base| format!("crypto:{base}"));
        let law = if info.is_some_and(Receipt::cached)
            || row.settlement_stamp.is_some_and(|s| s.cached)
        {
            Err(Missing::Cached)
        } else {
            Law::contract(p, row.settlement_value)
        };
        let quote = match p.kind {
            PositionKind::CoinFutures | PositionKind::CoinPerpetual => "USD",
            PositionKind::UsdcPerpetual | PositionKind::UsdcFutures => "USDC",
            PositionKind::UsdtPerpetual | PositionKind::UsdtFutures => "USDT",
            _ => "",
        };
        Self {
            key: Key::Contract(row.exchange, p.symbol.clone(), p.long),
            group,
            label: p.symbol.clone(),
            platform: None,
            provider: row.exchange,
            price: Some(p.mark).filter(|p| p.is_finite() && *p > 0.),
            quote: quote.into(),
            decimals: None,
            amount: p.size,
            unit: Unit::Contract,
            contract: Some(Box::new(p.clone())),
            conversion: row.settlement_value,
            received: info.and_then(|r| r.received).or_else(|| stamp.map(|t| t as u64)),
            constraint: p.liquidation.filter(|_| p.mark > 0.).map(|v| (v - p.mark) / p.mark),
            law,
            selected: false,
            stable: false,
        }
    }

    pub fn blocked(&self, r: f64) -> bool {
        self.constraint.is_some_and(|c| if c < 0. { r <= c } else { r >= c })
    }
    pub fn effect(&self, r: f64) -> Option<f64> {
        if !self.selected || self.blocked(r) {
            return None;
        }
        self.law.ok().map(|law| law.at(r)).filter(|v| v.is_finite())
    }

    pub fn matches(&self, target: &Start) -> bool {
        match target {
            Start::Asset(id) => self.group.as_ref() == Some(id) && self.contract.is_none(),
            Start::Position(exchange, name, side) => matches!(
                &self.key,
                Key::Contract(e, symbol, long) if exchange == e && symbol == name && side == long
            ),
            Start::Largest => !self.stable && self.law.is_ok(),
        }
    }
}

pub struct Reading {
    pub at: u64,
    pub valuation: Valuation,
    pub incomplete: bool,
    pub rows: Vec<Leg>,
}

impl Reading {
    pub fn new(m: &Model, currency: Currency, target: &Start) -> Self {
        let at = super::now_ms() as u64;
        let book = m.portfolio_in(currency);
        let k = book.valuation.rate;
        let mut rows = Vec::new();
        for account in m.accounts.values() {
            let Some(h) = &account.holdings else { continue };
            for a in &h.assets {
                let basis = h.pricing.get(&a.asset);
                let cached = h.receipts.iter().any(|r| r.cached() && r.has(a))
                    || (account.error.is_some() && h.receipts.is_empty());
                let stamp = basis.and_then(Pricing::receipt);
                let unit = basis.and_then(Pricing::unit);
                let law = if cached || stamp.is_some_and(|s| s.cached) {
                    Err(Missing::Cached)
                } else {
                    match basis {
                        Some(Pricing::Dollar) => Err(Missing::Fixed),
                        Some(Pricing::Market { .. }) if !a.partial => {
                            Law::spot(a.price, a.amount, Some(k))
                        }
                        _ => Err(Missing::Price),
                    }
                };
                rows.push(Leg {
                    key: Key::Exchange(account.exchange, a.id.clone()),
                    group: Some(a.id.clone()),
                    label: a.asset.clone(),
                    platform: None,
                    provider: account.exchange,
                    price: a.price.filter(|_| unit.is_some()),
                    quote: unit.unwrap_or("USD").into(),
                    decimals: None,
                    amount: a.amount,
                    unit: Unit::Asset,
                    contract: None,
                    conversion: Some(k),
                    received: stamp.map(|s| s.at),
                    constraint: None,
                    law,
                    selected: false,
                    stable: a.stable,
                });
            }
        }
        for value in &book.manual_holdings {
            rows.push(Leg::manual(value, m, k));
        }
        for item in &book.positions {
            let account = book.accounts.iter().find(|a| a.exchange == item.exchange);
            rows.push(Leg::position(
                item,
                account.and_then(|a| a.position_receipt(item.position.kind)),
                account.and_then(|a| a.updated),
            ));
        }
        rows.sort_by(|a, b| {
            let amount = |r: &Leg| r.law.map_or(-1., |law| law.at(0.01).abs());
            amount(b).total_cmp(&amount(a))
        });
        let mut chosen = false;
        for row in &mut rows {
            if row.matches(target) && row.law.is_ok() && (*target != Start::Largest || !chosen) {
                row.selected = true;
                chosen = true;
            }
        }
        Self {
            at,
            valuation: book.valuation,
            incomplete: book.partial || book.accounts.iter().any(|a| a.incomplete_positions()),
            rows,
        }
    }
}

// Neumaier summation keeps small offsets even when two large legs cancel.
#[derive(Default, Clone, Copy)]
struct Sum(f64, f64);
impl Sum {
    fn add(&mut self, x: f64) {
        let next = self.0 + x;
        self.1 += if self.0.abs() >= x.abs() { (self.0 - next) + x } else { (x - next) + self.0 };
        self.0 = next;
    }
    fn value(self) -> f64 {
        self.0 + self.1
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Response {
    /// Positive effect of a price increase, negative effect, then the
    /// algebraic sum. All three are in the same display unit.
    pub curves: [Law; 3],
    /// Index and signed move to the first reported liquidation mark.
    pub stops: [Option<(usize, f64)>; 2],
    pub selected: usize,
    pub missing_limits: usize,
}

impl Response {
    pub fn of(rows: &[Leg]) -> Option<Self> {
        let mut sums = [[Sum::default(); 2]; 3];
        let mut out = Self::default();
        for (i, row) in rows.iter().enumerate().filter(|(_, r)| r.selected) {
            let law = row.law.ok()?;
            let group = usize::from(law.linear < 0. || law.inverse < 0.);
            for index in [group, 2] {
                sums[index][0].add(law.linear);
                sums[index][1].add(law.inverse);
            }
            out.selected += 1;
            if let Some(c) = row.constraint {
                let stop = &mut out.stops[usize::from(c >= 0.)];
                if stop.is_none_or(|(_, old)| c.abs() < old.abs()) {
                    *stop = Some((i, c));
                }
            } else if row.contract.is_some() {
                out.missing_limits += 1;
            }
        }
        for (curve, [a, b]) in out.curves.iter_mut().zip(sums) {
            *curve = Law { linear: a.value(), inverse: b.value() }.validate().ok()?;
        }
        Some(out)
    }

    pub fn within(&self, r: f64) -> bool {
        self.stops[0].is_none_or(|(_, c)| r > c) && self.stops[1].is_none_or(|(_, c)| r < c)
    }

    pub fn read(&self, r: f64) -> Option<[f64; 3]> {
        if self.selected == 0 || !self.within(r) || !(-0.5..=0.5).contains(&r) {
            return None;
        }
        let [mut first, mut second, net] = self.curves.map(|law| law.at(r));
        if first < second {
            std::mem::swap(&mut first, &mut second);
        }
        Some([first, second, net])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portfolio::{Margin, PositionValue};

    fn position(payoff: Payoff, long: bool) -> Position {
        Position {
            symbol: "X".into(),
            long,
            kind: PositionKind::CoinFutures,
            size: 9.,
            size_unit: None,
            entry: 63_000.,
            mark: 68_125.75,
            liquidation: None,
            leverage: Some(10.),
            margin: Margin::Isolated,
            payoff,
            pnl: 45.3,
            pnl_asset: "X".into(),
            exposure: None,
            day: None,
        }
    }

    fn leg(payoff: Payoff, long: bool, mark: f64, liq: Option<f64>) -> Leg {
        let p = Position { liquidation: liq, mark, ..position(payoff, long) };
        let mut result = Leg::position(
            &PositionValue {
                settlement_value: Some(1.),
                settlement_stamp: None,
                exchange: ProviderId::Binance,
                position: p,
                change: None,
                pnl_value: Some(45.3),
                exposure_value: None,
            },
            None,
            None,
        );
        result.selected = true;
        result
    }

    #[test]
    fn a_signed_contract_sweep_matches_the_original_native_equation_without_readding_pnl() {
        for payoff in
            [Payoff::Linear { base_per_unit: 0.012 }, Payoff::Inverse { usd_per_unit: 87. }]
        {
            for long in [false, true] {
                let p = position(payoff, long);
                for k in [0.008, 1., 83_000.] {
                    let law = Law::contract(&p, Some(k)).unwrap();
                    for i in -5000..=5000 {
                        let r = f64::from(i) / 10000.;
                        let expected = k * p.effect(p.mark, p.mark * (1. + r)).unwrap();
                        let actual = law.at(r);
                        assert!((actual - expected).abs() < 4e-12 * expected.abs().max(1.));
                    }
                    assert_eq!(law.at(0.), 0.);
                }
            }
        }
    }

    #[test]
    fn mixed_long_short_and_inverse_stop_at_first_side_specific_boundary() {
        let linear = Payoff::Linear { base_per_unit: 1. };
        let rows = [
            leg(linear, true, 100., Some(80.)),
            leg(linear, false, 100., Some(120.)),
            leg(Payoff::Inverse { usd_per_unit: 80. }, true, 100., Some(90.)),
        ];
        let sums = Response::of(&rows).unwrap();
        assert_eq!(sums.stops, [Some((2, -0.1)), Some((1, 0.2))]);
        assert_eq!(sums.read(-0.1), None);
        assert_eq!(sums.read(0.2), None);
        assert_eq!(sums.read(0.), Some([0.; 3]));
        for r in [-0.09, 0.09] {
            let [gain, loss, net] = sums.read(r).unwrap();
            assert!((gain + loss - net).abs() < 1e-12);
            assert!(
                (rows.iter().map(|row| row.effect(r).unwrap()).sum::<f64>() - net).abs() < 1e-12
            );
            assert!((net - 7.2 * r / (1. + r)).abs() < 1e-12);
        }
        assert!(sums.read(-0.09).unwrap()[2].abs() > sums.read(0.09).unwrap()[2].abs());
        assert_eq!(Response::of(&[]).unwrap().read(0.), None);
        let near = leg(linear, true, 100., Some(100.));
        assert_eq!(near.law, Err(Missing::Boundary));
        assert_eq!(Response::of(&[near]), None);
    }

    #[test]
    fn unavailable_inputs_never_turn_into_negligible_effects() {
        let p = position(Payoff::Unavailable, true);
        assert_eq!(Law::contract(&p, Some(1.)), Err(Missing::Terms));
        assert_eq!(Law::spot(Some(0.), 1., Some(1.)), Err(Missing::Price));
        assert_eq!(Law::spot(Some(1.), 1., None), Err(Missing::Rate));
        assert_eq!(Law::spot(Some(1e300), 1e100, Some(1.)), Err(Missing::Terms));
        let mut sum = Sum::default();
        for n in [1e20, 0.001, -1e20] {
            sum.add(n)
        }
        assert_eq!(sum.value(), 0.001);
    }
}
