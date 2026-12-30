//! Changes between actual reads of the portfolio in this process. An
//! endpoint contains only the components of equity, never the account
//! response, API credentials, or a second copy of derivative PnL.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

use crate::{
    currency::{Currency, ExchangeRates},
    market::ProviderId,
    model::Model,
    portfolio::{Included, Pricing},
};

const LIMIT: usize = 12;

/// Compare before merging across sources. Two manually kept lots can
/// share a symbol, a platform name or both. A changed instrument cannot
/// inherit another instrument's baseline.
#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
enum Key {
    Exchange(ProviderId, String),
    Manual(String, String),
}

#[derive(Clone)]
pub(crate) struct Part {
    pub asset: String,
    pub platform: String,
    pub venue: Option<String>,
    pub unit: String,
    pub amount: f64,
    pub price: Option<f64>,
    pub decimals: Option<u8>,
    pub usd: Option<f64>,
    pub conversion: Option<f64>,
    pub at: Option<u64>,
    basis: Basis,
    scope: Included,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Basis {
    Quoted,
    Cached,
    Combined,
}

impl Part {
    fn factor(&self, unit: Currency, rate: f64) -> Option<f64> {
        if self.unit == unit.code() {
            return Some(1.);
        }
        self.conversion.map(|r| r * rate)
    }
}

pub(crate) struct Mark {
    pub at: u64,
    pub total: Option<f64>,
    pub rates: ExchangeRates,
    pub partial: bool,
    pub contracts: bool,
    parts: BTreeMap<Key, Part>,
}

impl Mark {
    pub fn read(m: &Model, at: u64) -> Self {
        let book = m.portfolio_in(Currency::Usd);
        let mut parts = BTreeMap::new();
        for account in m.accounts.values() {
            let Some(h) = &account.holdings else { continue };
            for asset in &h.assets {
                let pricing = h.pricing.get(&asset.asset);
                let receipt = pricing.and_then(Pricing::receipt);
                let unit = pricing.and_then(Pricing::unit);
                let basis = if (account.error.is_some() && h.receipts.is_empty())
                    || receipt.is_some_and(|r| r.cached)
                    || h.receipts.iter().any(|r| r.cached() && r.has(asset))
                {
                    Basis::Cached
                } else if asset.partial || unit.is_none() {
                    Basis::Combined
                } else {
                    Basis::Quoted
                };
                parts.insert(
                    Key::Exchange(account.exchange, asset.id.clone()),
                    Part {
                        asset: asset.asset.clone(),
                        platform: account.exchange.name().to_owned(),
                        venue: None,
                        unit: unit.unwrap_or("USD").into(),
                        amount: asset.amount,
                        price: asset.price.filter(|_| unit.is_some()),
                        decimals: None,
                        conversion: Some(1.),
                        usd: asset.value,
                        at: receipt.map(|r| r.at),
                        basis,
                        scope: Included::capture(&h.receipts, asset),
                    },
                );
            }
        }
        let prices = m.manual_prices();
        for value in book.manual_holdings {
            let lot = &value.holding.input;
            let item = &lot.instrument;
            parts.insert(
                Key::Manual(value.holding.id, item.id()),
                Part {
                    asset: match &item.name {
                        Some(name)
                            if !item.base.is_empty()
                                && name != &item.base
                                && !item.provider.is_exchange()
                                && item.venue.is_none() =>
                        {
                            format!("{} {name}", item.base)
                        }
                        _ => item.pair_label(),
                    },
                    venue: Some(format!("{}   {}", item.provider.name(), item.symbol)),
                    platform: lot.platform.clone(),
                    unit: item.quote.clone(),
                    amount: lot.amount,
                    price: value.price,
                    decimals: item.decimals,
                    usd: value.value,
                    conversion: prices.usd_rate(item, &value.metadata),
                    at: value.received.map(|t| t as u64),
                    scope: Included::default(),
                    basis: if value.price_cached || value.conversion_cached {
                        Basis::Cached
                    } else {
                        Basis::Quoted
                    },
                },
            );
        }
        Self {
            at,
            total: book.total.filter(|n| n.is_finite()),
            rates: m.exchange_rates.clone(),
            partial: book.partial,
            contracts: !book.positions.is_empty(),
            parts,
        }
    }
}

#[derive(Default)]
pub(crate) struct Journal {
    marks: VecDeque<Arc<Mark>>,
    /// A view of the old state must vanish after a connection is changed.
    pub revision: u64,
}

impl Journal {
    pub fn clear(&mut self) {
        self.marks.clear();
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn latest(&self) -> Option<u64> {
        self.marks.back().map(|m| m.at)
    }
    /// A fast headline. When one mark has no rate in this currency
    /// defer comparison to the full ledger where it can explain fallback.
    pub fn difference(&self, book: &crate::portfolio::Portfolio) -> Option<(u64, f64, bool)> {
        let first = self.marks.back()?;
        let currency = book.valuation.currency;
        let rate = first.rates.valuation(currency);
        if rate.currency != currency {
            return None;
        }
        let a = first.total? * rate.rate;
        let b = book.total?;
        if !a.is_finite() || !b.is_finite() {
            return None;
        }
        let d = currency.decimals();
        Some((first.at, round(round(b, d) - round(a, d), d), first.partial || book.partial))
    }
    pub fn history(&self) -> Vec<Arc<Mark>> {
        self.marks.iter().cloned().collect()
    }
    pub fn advance(&mut self, at: u64) {
        if self.latest().is_some_and(|start| start > at) {
            self.clear();
        }
    }
    fn push(&mut self, mark: Mark) {
        if self.latest() == Some(mark.at) {
            self.marks.pop_back();
        }
        if self.marks.len() == LIMIT {
            self.marks.pop_front();
        }
        self.marks.push_back(Arc::new(mark));
        self.revision = self.revision.wrapping_add(1);
    }
}

impl Model {
    pub(crate) fn mark_value(&mut self, at: u64) -> bool {
        self.valuations.advance(at);
        if !self.has_holdings() {
            return false;
        }
        let mark = Mark::read(self, at);
        if mark.total.is_none() {
            return false;
        }
        self.valuations.push(mark);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    Measured,
    Entered,
    Left,
    PriceArrived,
    PriceLost,
    Coverage,
    Unknown,
    Combined,
    Cached,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Price,
    Conversion,
    Amount,
    Scope,
}

impl Effect {
    pub const ALL: [Self; 4] = [Self::Price, Self::Conversion, Self::Amount, Self::Scope];
}

pub(crate) struct Row {
    pub before: Option<Part>,
    pub after: Option<Part>,
    pub reason: Reason,
    pub delta: Option<f64>,
    pub factors: Option<(f64, f64)>,
    /// Non-comparable changes are attributed only to Scope.
    pub effects: [f64; 4],
}

impl Row {
    /// Price at opening quantity and conversion, then conversion at
    /// current price and opening quantity, then quantity at final marks.
    /// The order deliberately assigns the interaction to the later step.
    fn compare(a: Option<&Part>, b: Option<&Part>, unit: Currency, r0: f64, r1: f64) -> Self {
        let x = a.and_then(|v| v.usd).map(|v| v * r0);
        let y = b.and_then(|v| v.usd).map(|v| v * r1);
        // An omitted component has no price. Its *contribution to the
        // displayed subtotal* is absent; that is all we subtract here.
        let delta = (x.is_some() || y.is_some()).then(|| y.unwrap_or(0.) - x.unwrap_or(0.));
        let mut row = Self {
            before: a.cloned(),
            after: b.cloned(),
            reason: Reason::Unknown,
            delta,
            factors: None,
            effects: [0., 0., 0., delta.unwrap_or(0.)],
        };
        row.reason = match (a, b, x, y) {
            (None, None, _, _) => Reason::Unknown,
            (None, Some(_), _, _) => Reason::Entered,
            (Some(_), None, _, _) => Reason::Left,
            (_, _, None, None) => Reason::Unknown,
            (_, _, None, Some(_)) => Reason::PriceArrived,
            (_, _, Some(_), None) => Reason::PriceLost,
            (Some(a), Some(b), Some(x), Some(y)) => {
                if !a.scope.comparable(b.scope) {
                    Reason::Coverage
                } else if a.basis == Basis::Cached || b.basis == Basis::Cached {
                    Reason::Cached
                } else if a.basis == Basis::Quoted
                    && b.basis == Basis::Quoted
                    && a.unit == b.unit
                    && let (Some(p0), Some(p1), Some(k0), Some(k1)) =
                        (a.price, b.price, a.factor(unit, r0), b.factor(unit, r1))
                {
                    let price = a.amount * (p1 - p0) * k0;
                    let fx = a.amount * p1 * (k1 - k0);
                    let size = (b.amount - a.amount) * p1 * k1;
                    let tolerance = 1e-10 * (1. + x.abs() + y.abs());
                    if (price + fx + size - (y - x)).abs() < tolerance {
                        row.effects = [price, fx, size, 0.];
                        row.factors = Some((k0, k1));
                        Reason::Measured
                    } else {
                        Reason::Combined
                    }
                } else {
                    Reason::Combined
                }
            }
        };
        row
    }
    pub fn part(&self) -> &Part {
        self.after.as_ref().or(self.before.as_ref()).expect("a union entry exists at one endpoint")
    }
    pub fn effect(&self, kind: Option<Effect>) -> Option<f64> {
        match kind {
            None => self.delta,
            Some(Effect::Scope) => self.delta.filter(|_| self.reason != Reason::Measured),
            Some(k) => (self.reason == Reason::Measured).then_some(self.effects[k as usize]),
        }
    }
}

pub(crate) struct Comparison {
    pub unit: Currency,
    pub values: [f64; 2],
    pub rates: [f64; 2],
    pub effects: [f64; 4],
    pub steps: [f64; 4],
    pub measured: bool,
    pub rows: Vec<Row>,
    pub partial: bool,
    pub contracts: bool,
    pub cached_rates: bool,
}

impl Comparison {
    pub fn between(a: &Mark, b: &Mark, requested: Currency) -> Option<Self> {
        if a.at > b.at {
            return None;
        }
        let left = a.rates.valuation(requested);
        let right = b.rates.valuation(requested);
        // Both ends must be expressed in the same unit. Don't borrow
        // today's exchange rate to value an earlier, unconvertible mark.
        let (unit, r0, r1) = if left.currency == right.currency {
            (left.currency, left.rate, right.rate)
        } else {
            (Currency::Usd, 1., 1.)
        };
        let values = [a.total? * r0, b.total? * r1];
        if values.iter().any(|n| !n.is_finite()) {
            return None;
        }
        let mut rows = Vec::with_capacity(a.parts.len().max(b.parts.len()));
        for (k, v) in &a.parts {
            rows.push(Row::compare(Some(v), b.parts.get(k), unit, r0, r1));
        }
        for (k, v) in &b.parts {
            if !a.parts.contains_key(k) {
                rows.push(Row::compare(None, Some(v), unit, r0, r1));
            }
        }
        let mut effects = [0.; 4];
        for row in &rows {
            for (total, part) in effects.iter_mut().zip(row.effects) {
                *total += part;
            }
        }
        if effects.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let measured = rows.iter().any(|r| r.reason == Reason::Measured);
        let steps = display_steps(values, effects, unit.decimals());
        let mut comparison = Self {
            steps,
            measured,
            unit,
            values,
            effects,
            rows,
            rates: [r0, r1],
            partial: a.partial || b.partial,
            contracts: a.contracts || b.contracts,
            cached_rates: [a, b].into_iter().any(|m| {
                m.rates.error.is_some()
                    && (unit != Currency::Usd
                        || m.parts.values().any(|part| {
                            part.usd.is_some()
                                && matches!(part.unit.as_str(), "JPY" | "HKD" | "CNY")
                        }))
            }),
        };
        comparison.sort(None);
        Some(comparison)
    }
    pub fn sort(&mut self, effect: Option<Effect>) {
        self.rows.sort_by(|a, b| {
            let amount = |r: &Row| r.effect(effect).map_or(-1., f64::abs);
            amount(b)
                .total_cmp(&amount(a))
                .then_with(|| a.part().asset.cmp(&b.part().asset))
                .then_with(|| a.part().platform.cmp(&b.part().platform))
        });
    }
}

fn round(value: f64, places: usize) -> f64 {
    format!("{value:.places$}").parse::<f64>().unwrap_or(value)
}

/// Round cumulative endpoints with the same decimal formatter as
/// prices. Subtracting each pair of displayed endpoints makes the chart
/// add up even when several sub-cent changes cross a rounding boundary.
/// A genuinely absent effect never receives a rounding adjustment.
fn display_steps(values: [f64; 2], effects: [f64; 4], decimals: usize) -> [f64; 4] {
    let round = |v| round(v, decimals);
    let Some(last) = effects.iter().rposition(|v| *v != 0.) else {
        return [0.; 4];
    };
    let mut prior = round(values[0]);
    let mut level = values[0];
    let mut out = [0.; 4];
    for (i, step) in effects.into_iter().enumerate().take(last + 1) {
        level += step;
        let next = round(if i == last { values[1] } else { level });
        out[i] = round(next - prior);
        prior = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        currency::{Rates, Snapshot},
        model::Shared,
        portfolio::{Account, Balance, Price, Wallet},
    };

    #[test]
    fn displayed_steps_reconcile_at_the_unit_precision_without_an_artificial_last_step() {
        assert_eq!(display_steps([30., 30.012], [0.004, 0.004, 0.004, 0.], 2), [0., 0.01, 0., 0.]);
        assert_eq!(display_steps([30., 31.8], [0.4, 1.4, 0., 0.], 0), [0., 2., 0., 0.]);
        assert_eq!(display_steps([10., 8.1], [-0.6, -0.6, 0., -0.7], 0), [-1., 0., 0., -1.]);
    }

    fn lot(amount: f64, unit_price: f64, rate: f64) -> Part {
        Part {
            asset: "ETF".into(),
            platform: "one".into(),
            venue: None,
            unit: "CNY".into(),
            amount,
            price: Some(unit_price),
            decimals: Some(4),
            usd: Some(amount * unit_price / rate),
            conversion: Some(1. / rate),
            at: Some(1_700_000_000_000),
            basis: Basis::Quoted,
            scope: Included::default(),
        }
    }
    fn mark(t: u64, lot: Part, rate: f64) -> Mark {
        Mark {
            at: t,
            total: lot.usd,
            rates: ExchangeRates {
                snapshot: Some(Snapshot {
                    date: "2026-12-23".into(),
                    usd: Rates { cny: rate, jpy: 150., hkd: 7.8 },
                }),
                error: None,
            },
            partial: false,
            contracts: false,
            parts: BTreeMap::from([(Key::Manual("m".into(), "510300.SH".into()), lot)]),
        }
    }
    #[test]
    fn price_then_conversion_then_quantity_reconciles_in_all_units() {
        let first = mark(100, lot(4., 5., 5.), 5.);
        let last = mark(200, lot(5., 6., 8.), 8.);
        let usd = Comparison::between(&first, &last, Currency::Usd).unwrap();
        assert_eq!(usd.values, [4., 3.75]);
        assert!((usd.effects[0] - 0.8).abs() < 1e-9);
        assert!((usd.effects[1] + 1.8).abs() < 1e-9);
        assert_eq!(usd.effects[2], 0.75);
        assert_eq!(usd.effects[3], 0.);
        let cny = Comparison::between(&first, &last, Currency::Cny).unwrap();
        assert_eq!(cny.values, [20., 30.]);
        assert_eq!(cny.effects, [4., 0., 6., 0.]);
        for &a in &[0.00001, 2., 77., 1e6] {
            for &b in &[0.00001, 5., 113., 2e6] {
                for unit in Currency::ALL {
                    let c = Comparison::between(
                        &mark(1, lot(a, 1.13, 7.1), 7.1),
                        &mark(2, lot(b, 2.41, 7.3), 7.3),
                        unit,
                    )
                    .unwrap();
                    assert_eq!(c.rows[0].reason, Reason::Measured);
                    assert!(
                        (c.values[1] - c.values[0] - c.effects.iter().sum::<f64>()).abs() < 1e-6
                    );
                }
            }
        }
    }

    #[test]
    fn a_missing_earlier_rate_changes_both_endpoint_units_together() {
        let mut first = mark(1, lot(1., 1., 1.), 1.);
        first.rates.snapshot = None;
        let b = mark(2, lot(1., 1.5, 1.), 1.);
        let changes = Comparison::between(&first, &b, Currency::Cny).unwrap();
        assert_eq!(changes.unit, Currency::Usd);
        assert_eq!(changes.effects, [0.5, 0., 0., 0.]);
        assert!(Comparison::between(&b, &first, Currency::Usd).is_none());
        first.total = None;
        assert!(Comparison::between(&first, &b, Currency::Usd).is_none());
    }

    #[test]
    fn coverage_is_not_a_gain_or_loss_and_an_unpriced_amount_stays_unknown() {
        let old = lot(1., 5., 1.);
        let missing = Part { usd: None, price: None, ..old.clone() };
        let other = Part { basis: Basis::Combined, ..old.clone() };
        let stale = Part { basis: Basis::Cached, ..old.clone() };
        let fresh = lot(1., 9., 1.);
        for (x, y, reason, v) in [
            (None, Some(&missing), Reason::Entered, None),
            (Some(&missing), None, Reason::Left, None),
            (Some(&missing), Some(&fresh), Reason::PriceArrived, Some(9.)),
            (Some(&missing), Some(&missing), Reason::Unknown, None),
            (Some(&fresh), Some(&missing), Reason::PriceLost, Some(-9.)),
            (Some(&other), Some(&fresh), Reason::Combined, Some(4.)),
            (Some(&stale), Some(&fresh), Reason::Cached, Some(4.)),
            (Some(&old), None, Reason::Left, Some(-5.)),
            (None, Some(&fresh), Reason::Entered, Some(9.)),
        ] {
            let row = Row::compare(x, y, Currency::Usd, 1., 1.);
            assert_eq!(row.reason, reason);
            assert_eq!(row.effect(Some(Effect::Scope)), v);
            assert_eq!(row.effect(Some(Effect::Price)), None);
            assert_eq!(row.effect(Some(Effect::Amount)), None);
        }
    }

    #[test]
    fn records_are_bounded_covered_and_invalidate_on_a_reversed_clock() {
        let (shared, _) = Shared::new(
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let mut m = shared.model();
        let ex = ProviderId::Okx;
        let balances =
            [Balance::new(Wallet::Spot, "BTC", 0.5), Balance::new(Wallet::Trading, "USD", 250.)];
        let prices = [("BTC".into(), Price { last: 50000., open: 48000. })].into();
        let h = crate::portfolio::value(ex, &balances, &[], &prices);
        m.accounts.insert(ex, Account { holdings: Some(h), ..Account::new(ex) });
        for i in 0..20 {
            m.mark_look(100 + i);
        }
        assert_eq!(m.valuations.history().len(), LIMIT);
        assert_eq!(m.valuations.latest(), Some(119));
        m.mark_look(96);
        let history = m.valuations.history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].total, Some(25250.));
        m.settings.cover_balances = true;
        m.mark_look(107);
        assert_eq!(m.valuations.latest(), Some(96));
        m.accounts.clear();
        m.mark_look(57);
        assert_eq!(m.valuations.latest(), None);
    }
}
