//! Collect independent account replies before applying one refresh.
//! All caches here are owned by a single credential generation.
use super::{Balance, Error, Position, http, portfolio};
use portfolio::{Issue, Receipt, Segment};
use std::collections::BTreeMap;

#[derive(Default)]
struct Contents {
    balances: Vec<Balance>,
    positions: Vec<Position>,
}

impl Contents {
    fn checked(mut self) -> Result<Self, Error> {
        // A malformed amount must not turn a previously observed balance
        // into an empty account. Optional metadata is independently nullable.
        let valid = |n: &f64| n.is_finite();
        for b in &mut self.balances {
            if b.asset.is_empty() || !b.amount.is_finite() {
                return Err(http::Error::Format.into());
            }
            b.usd = b.usd.filter(valid);
            b.cost = b.cost.filter(valid);
            b.pnl = b.pnl.filter(valid);
        }
        for p in &mut self.positions {
            if p.symbol.is_empty() || ![p.size, p.mark, p.entry, p.pnl].iter().all(valid) {
                return Err(http::Error::Format.into());
            }
            p.exposure = p.exposure.filter(valid);
            p.liquidation = p.liquidation.filter(valid);
            p.leverage = p.leverage.filter(valid);
        }
        Ok(self)
    }
}

pub struct Read {
    segment: Segment,
    result: Result<Contents, Error>,
}
impl Read {
    pub fn balances(segment: Segment, result: Result<Vec<Balance>, Error>) -> Self {
        debug_assert!(!segment.positions());
        Self::checked(segment, result.map(|balances| Contents { balances, positions: vec![] }))
    }
    pub fn positions(segment: Segment, result: Result<Vec<Position>, Error>) -> Self {
        debug_assert!(segment.positions());
        Self::checked(segment, result.map(|positions| Contents { balances: vec![], positions }))
    }
    fn checked(segment: Segment, result: Result<Contents, Error>) -> Self {
        Self { segment, result: result.and_then(Contents::checked) }
    }
}

struct Layer {
    data: Contents,
    receipt: Receipt,
}

#[derive(Default)]
pub(super) struct Ledger {
    layers: BTreeMap<Segment, Layer>,
    pub updated: Option<f64>,
    pub error: Option<String>,
}

impl Ledger {
    pub fn apply(&mut self, reads: impl IntoIterator<Item = Read>, when: u64) {
        for Read { segment, result } in reads {
            let layer = self.layers.entry(segment).or_insert_with(|| Layer {
                data: Contents::default(),
                receipt: Receipt {
                    segment,
                    received: None,
                    checked: when,
                    issue: None,
                    symbols: Default::default(),
                },
            });
            let r = &mut layer.receipt;
            r.checked = when;
            match result {
                Ok(data) => {
                    let mut names: Vec<_> = data
                        .balances
                        .iter()
                        .filter(|b| b.amount != 0.)
                        .map(|b| b.asset.clone())
                        .collect();
                    names.sort_unstable();
                    names.dedup();
                    r.symbols = names.into();
                    r.received = Some(when);
                    r.issue = None;
                    layer.data = data;
                    if segment.primary() {
                        self.updated = Some(when as f64);
                        self.error = None;
                    }
                }
                Err(error) => {
                    log::debug!("account {segment:?}: {}", error.diagnostic());
                    r.issue = Some(match &error {
                        Error::Http(http::Error::Format) => Issue::Invalid,
                        _ if error.transient() => Issue::Offline,
                        _ => Issue::Refused,
                    });
                    if segment.primary() {
                        self.error = Some(error.to_string());
                    }
                }
            }
        }
    }
    pub fn balances(&self) -> impl Iterator<Item = &Balance> {
        self.layers.values().flat_map(|l| l.data.balances.iter())
    }
    pub fn positions(&self) -> impl Iterator<Item = &Position> {
        self.layers.values().flat_map(|l| l.data.positions.iter())
    }
    pub fn receipts(&self) -> Vec<Receipt> {
        self.layers.values().map(|l| l.receipt.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::crypto::account::Kept;
    use crate::{
        currency::Currency,
        market::{ProviderId, binance::Binance},
        model::Shared,
        portfolio::{Account, Price, Wallet},
        valuation::{Comparison, Mark, Reason},
    };

    fn account(kept: &Kept) -> Account {
        let mut a = Account::new(ProviderId::Binance);
        a.holdings = Some(kept.priced::<Binance>());
        a.updated = kept.ledger.updated;
        a.error = kept.ledger.error.clone();
        a
    }
    fn summary(kept: &Kept) -> portfolio::Portfolio {
        let a = account(kept);
        portfolio::Portfolio::of(&[(a.exchange, a)].into(), [], None)
    }
    fn cash(amount: f64) -> Read {
        Read::balances(Segment::Spot, Ok(vec![Balance::new(Wallet::Spot, "USDT", amount)]))
    }
    fn savings(amount: f64) -> Read {
        Read::balances(Segment::Flexible, Ok(vec![Balance::new(Wallet::Earn, "USDT", amount)]))
    }
    fn denied(segment: Segment) -> Read {
        Read::balances(segment, Err(Error::Message("not permitted".into())))
    }

    #[test]
    fn a_refused_read_is_not_an_empty_wallet_and_recovery_replaces_the_prior_contents() {
        let mut k = Kept::default();
        k.ledger.apply([cash(0.), denied(Segment::Flexible)], 1);
        let missing = summary(&k);
        assert_eq!(missing.total, None);
        assert!(missing.partial);
        assert!(missing.accounts[0].error.is_none());
        k.ledger.apply([cash(20.), savings(80.)], 2);
        let valid = summary(&k);
        assert_eq!(valid.total, Some(100.));
        assert!(!valid.partial);
        k.ledger.apply(
            [cash(25.), Read::balances(Segment::Flexible, Err(Error::Http(http::Error::Timeout)))],
            3,
        );
        let previous = summary(&k);
        assert_eq!(previous.total, Some(105.));
        assert!(!previous.partial);
        let old = &previous.accounts[0].receipts[1];
        assert!(old.cached());
        assert_eq!(old.issue, Some(Issue::Offline));
        assert_eq!((old.checked, old.received), (3, Some(2)));
        assert_eq!(previous.accounts[0].cached_assets, ["crypto:USDT"]);
        k.ledger.apply([cash(26.), savings(f64::NAN)], 4);
        let previous = summary(&k);
        assert_eq!(previous.total, Some(106.));
        assert_eq!(previous.accounts[0].receipts[1].issue, Some(Issue::Invalid));
        k.ledger.apply([Read::balances(Segment::Flexible, Ok(vec![]))], 5);
        let redeemed = summary(&k);
        assert_eq!(redeemed.total, Some(26.));
        assert!(!redeemed.partial);
        assert!(redeemed.accounts[0].cached_assets.is_empty());
        assert!(Receipt::issues(&redeemed.accounts[0].receipts).is_none());
        // No schema expansion or endpoint response in the local API.
        let wire = serde_json::to_value(&redeemed).unwrap();
        assert!(wire["accounts"][0].get("receipts").is_none());
    }

    #[test]
    fn newly_read_components_are_not_quantity_changes_in_otherwise_comparable_lots() {
        let (shared, _) = Shared::new(
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let mut m = shared.model();
        let mut k = Kept::default();
        let holdings = || {
            Read::balances(
                Segment::Spot,
                Ok(vec![
                    Balance::new(Wallet::Spot, "BTC", 2.),
                    Balance::new(Wallet::Spot, "ETH", 3.),
                ]),
            )
        };
        k.ledger.apply([holdings(), denied(Segment::Flexible)], 1000);
        k.quote("BTC".into(), Price { last: 100., open: 91. }, true);
        k.quote("ETH".into(), Price { last: 20., open: 21. }, true);
        m.accounts.insert(ProviderId::Binance, account(&k));
        let start = Mark::read(&m, 1000);
        k.ledger.apply(
            [
                holdings(),
                Read::balances(Segment::Flexible, Ok(vec![Balance::new(Wallet::Earn, "ETH", 4.)])),
            ],
            2000,
        );
        k.quote("BTC".into(), Price { last: 110., open: 91. }, true);
        m.accounts.insert(ProviderId::Binance, account(&k));
        let end = Mark::read(&m, 2000);
        let diff = Comparison::between(&start, &end, Currency::Usd).unwrap();
        assert_eq!(diff.values, [260., 360.]);
        assert_eq!(diff.effects, [20., 0., 0., 80.]);
        assert_eq!(diff.rows[0].reason, Reason::Coverage);
        assert_eq!(diff.rows[1].reason, Reason::Measured);
    }

    #[test]
    fn a_position_detail_failure_cannot_turn_confirmed_equity_into_a_partial_balance() {
        let mut k = Kept::default();
        k.ledger.apply(
            [
                Read::balances(
                    Segment::Trading,
                    Ok(vec![Balance::new(Wallet::Trading, "USD", 50.)]),
                ),
                Read::positions(Segment::Positions, Err(Error::Http(http::Error::Format))),
            ],
            1,
        );
        let view = summary(&k);
        assert_eq!(view.total, Some(50.));
        assert!(!view.partial);
        assert!(view.movement().pct.is_none());
        assert!(!view.accounts[0].movement().complete);
        assert!(Receipt::issues(&view.accounts[0].receipts).is_some());
    }
}
