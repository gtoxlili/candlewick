//! Holdings on the crypto exchanges the user gave an API key: what
//! each wallet holds and the open derivatives positions, valued in USD at
//! the exchange's own prices. `market::crypto::account` fetches them; this is
//! what they are worth, as the dropdown's total and the holdings window show
//! it. [`value`] prices one exchange's balances; [`Portfolio::of`] merges
//! every exchange into the one picture the window and the menu draw from.

mod contract;
mod receipt;
pub mod trial;
pub(crate) use contract::{Margin, Payoff};
pub(crate) use receipt::{Included, Issue, Receipt, Segment};

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::currency::Valuation;
use crate::market::ProviderId;

/// Where a balance sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Wallet {
    /// Binance's spot wallet.
    Spot,
    /// Bybit's unified trading account and OKX's trading account: spot and
    /// derivatives together, at equity (unrealized PnL included).
    Trading,
    Funding,
    Earn,
    /// Binance's USDⓈ-M futures wallet, at margin balance (unrealized PnL
    /// included).
    UsdFutures,
    /// Binance's COIN-M futures wallet, the same way.
    CoinFutures,
}

/// An asset in a wallet, as the exchange reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Balance {
    pub wallet: Wallet,
    pub asset: String,
    pub amount: f64,
    /// The exchange's own value in USD, for an asset the valuation can't
    /// price (no USDT pair).
    pub usd: Option<f64>,
    /// Average cost in USD, where the exchange keeps one (OKX).
    pub cost: Option<f64>,
    /// Unrealized PnL in USD against that cost.
    pub pnl: Option<f64>,
}

impl Balance {
    pub fn new(wallet: Wallet, asset: impl Into<String>, amount: f64) -> Self {
        Self { wallet, asset: asset.into(), amount, usd: None, cost: None, pnl: None }
    }
}

/// An open derivatives position.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    /// As the exchange writes it: `BTCUSDT`, `BTCUSD_PERP`, `BTC-USDT-SWAP`.
    pub symbol: String,
    pub kind: PositionKind,
    pub long: bool,
    /// How much, in `size_unit`.
    pub size: f64,
    /// The base asset, or none for a number of contracts.
    pub size_unit: Option<String>,
    pub entry: f64,
    pub mark: f64,
    pub liquidation: Option<f64>,
    pub leverage: Option<f64>,
    #[serde(rename = "isolated", serialize_with = "contract::isolated")]
    pub margin: Margin,
    #[serde(skip)]
    pub payoff: Payoff,
    /// Unrealized, in `pnl_asset`.
    pub pnl: f64,
    pub pnl_asset: String,
    /// Signed notional at the mark. The reader supplies USD for inverse
    /// contracts and OKX, quote units otherwise. Valuation normalizes
    /// this to USD before exposing it to consumers.
    pub exposure: Option<f64>,
    /// The contract's own last price and the one 24 hours before, which
    /// tell what its 24h move made of the position.
    #[serde(skip)]
    pub day: Option<Price>,
}

/// What a position is: what its margin and PnL are settled in, and
/// whether it expires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PositionKind {
    UsdtPerpetual,
    UsdtFutures,
    UsdcPerpetual,
    UsdcFutures,
    /// Settled in the coin itself (inverse).
    CoinPerpetual,
    CoinFutures,
    Option,
    /// A spot margin position (OKX).
    Margin,
    Other,
}

/// A dollar valuation price: now, and 24 hours before.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub last: f64,
    pub open: f64,
}

/// How the exchange balance was priced. Balances and marks can have very
/// different clocks even within one wallet. These notes are session-local.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pricing {
    Dollar,
    /// The exact USDT reference used by this exchange's valuation.
    /// It can differ from a watchlist ticker for the same asset.
    Market {
        reference: Option<f64>,
        receipt: Option<PriceReceipt>,
    },
    ExchangeValue,
    Missing,
}

impl Pricing {
    pub fn receipt(&self) -> Option<PriceReceipt> {
        match self {
            Self::Market { receipt, .. } => *receipt,
            _ => None,
        }
    }

    pub fn unit(&self) -> Option<&'static str> {
        match self {
            Self::Market { .. } => Some("USDT"),
            Self::Dollar => Some("USD"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PriceReceipt {
    pub at: u64,
    pub live: bool,
    pub cached: bool,
}

/// One exchange's holdings, valued.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Holdings {
    #[serde(skip)]
    pub pricing: HashMap<String, Pricing>,
    #[serde(skip)]
    pub receipts: Vec<Receipt>,
    /// In USD.
    pub total: f64,
    /// What the 24h price moves made of today's holdings, in USD.
    pub change: f64,
    pub wallets: Vec<WalletValue>,
    /// Most valuable first; those without a price last.
    pub assets: Vec<Asset>,
    pub positions: Vec<PositionValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletValue {
    pub wallet: Wallet,
    pub value: f64,
}

/// An asset, across the wallets of one exchange or of all of them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    /// Stable identity, independent of display name and quote source.
    pub id: String,
    pub asset: String,
    pub amount: f64,
    /// In the valuation currency; none without a pair or exchange value.
    pub price: Option<f64>,
    pub value: Option<f64>,
    /// Some quantities have no valuation; value sums only the priced parts.
    pub partial: bool,
    /// What the source-reference price move made of this amount, in the valuation currency.
    pub change: Option<f64>,
    /// The source-reference price change, in percent.
    pub change_pct: Option<f64>,
    /// A dollar stablecoin: cash, as far as the holdings are concerned.
    pub stable: bool,
    /// Where it sits, largest first.
    pub held: Vec<Holding>,
    pub cost: Option<f64>,
    pub pnl: Option<f64>,
}

impl Asset {
    /// Compare the merged value in its display unit, before rounding. An
    /// unknown remainder or a debt must never disappear with small balances.
    pub fn below_usd(&self, minimum: u32, rate: f64) -> bool {
        !self.partial && self.value.is_some_and(|v| v >= 0. && v < f64::from(minimum) * rate)
    }
}

/// Part of an asset in an exchange wallet or a registered platform.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Holding {
    #[serde(flatten)]
    pub source: HoldingSource,
    pub amount: f64,
}

/// Exchange locations keep their existing wire fields. Manual locations
/// carry the user-provided platform and the editable record's ID.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum HoldingSource {
    Exchange { exchange: ProviderId, wallet: Wallet },
    Manual { manual_id: String, platform: String },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionValue {
    pub exchange: ProviderId,
    #[serde(flatten)]
    pub position: Position,
    /// One settlement unit in the display currency, even at zero PnL.
    #[serde(skip)]
    pub settlement_value: Option<f64>,
    #[serde(skip)]
    pub settlement_stamp: Option<PriceReceipt>,
    /// Unrealized PnL in the valuation currency, when `pnl_asset` has a price.
    pub pnl_value: Option<f64>,
    /// Signed exposure in the portfolio's valuation currency.
    pub exposure_value: Option<f64>,
    /// What the contract's 24h move made of the position, in the valuation currency.
    pub change: Option<f64>,
}

/// Stablecoins are grouped in the allocation. Pricing remains independent.
pub fn is_stable(asset: &str) -> bool {
    matches!(
        asset,
        "USDT"
            | "USDC"
            | "FDUSD"
            | "USD1"
            | "TUSD"
            | "BUSD"
            | "DAI"
            | "USDE"
            | "PYUSD"
            | "USDD"
            | "USDP"
            | "RLUSD"
            | "USDS"
            | "USDG"
            | "EURC"
    )
}

/// Values `balances` and `positions` at `prices` (by asset; USD and USDT are valued 1:1).
pub fn value<'a>(
    exchange: ProviderId,
    balances: impl IntoIterator<Item = &'a Balance>,
    positions: impl IntoIterator<Item = &'a Position>,
    prices: &HashMap<String, Price>,
) -> Holdings {
    let price_of = |asset: &str| match asset {
        "USD" | "USDT" => Some(Price { last: 1.0, open: 1.0 }),
        _ => prices.get(asset).copied().filter(|p| p.last.is_finite() && p.last > 0.),
    };

    let mut by_asset: BTreeMap<&str, Vec<&Balance>> = BTreeMap::new();
    for balance in balances.into_iter().filter(|b| b.amount != 0.0) {
        by_asset.entry(&balance.asset).or_default().push(balance);
    }
    let mut pricing = HashMap::with_capacity(by_asset.len());
    let mut wallets: BTreeMap<Wallet, f64> = BTreeMap::new();
    let mut change = 0.0;
    let mut assets: Vec<Asset> = by_asset
        .into_iter()
        .map(|(asset, held)| {
            let price = price_of(asset);
            let amount: f64 = held.iter().map(|b| b.amount).sum();
            let mut value = None;
            for balance in &held {
                let worth = match price {
                    Some(price) => Some(balance.amount * price.last),
                    None => balance.usd,
                };
                if let Some(worth) = worth.filter(|n| n.is_finite()) {
                    *wallets.entry(balance.wallet).or_default() += worth;
                    *value.get_or_insert(0.0) += worth;
                }
            }
            let measured = price.filter(|p| p.open.is_finite() && p.open > 0.);
            let moved = measured.map(|p| amount * (p.last - p.open));
            change += moved.unwrap_or(0.0);
            let mut where_held: Vec<Holding> = held
                .iter()
                .map(|b| Holding {
                    source: HoldingSource::Exchange { exchange, wallet: b.wallet },
                    amount: b.amount,
                })
                .collect();
            where_held.sort_by(|a, b| b.amount.total_cmp(&a.amount));
            let cost = if amount != 0. {
                held.iter()
                    .map(|b| b.cost.map(|cost| cost * (b.amount / amount)))
                    .sum::<Option<f64>>()
            } else {
                None
            };
            let pnl = held.iter().map(|b| b.pnl).sum::<Option<f64>>();
            let partial = held.iter().any(|balance| match price {
                Some(price) => !(price.last * balance.amount).is_finite(),
                None => balance.usd.is_none_or(|usd| !usd.is_finite()),
            });
            let basis = if matches!(asset, "USD" | "USDT") {
                Pricing::Dollar
            } else if price.is_some() {
                Pricing::Market { reference: measured.map(|p| p.open), receipt: None }
            } else if value.is_some() {
                Pricing::ExchangeValue
            } else {
                Pricing::Missing
            };
            pricing.insert(asset.to_owned(), basis);
            Asset {
                id: format!("crypto:{asset}"),
                asset: asset.to_owned(),
                amount,
                price: price.map(|p| p.last).or_else(|| {
                    if partial || amount == 0. { None } else { value.map(|v| v / amount) }
                }),
                value,
                partial,
                change: moved,
                change_pct: price.and_then(|p| pct(p.last, p.open)),
                stable: is_stable(asset),
                held: where_held,
                cost,
                pnl,
            }
        })
        .collect();
    sort_assets(&mut assets);

    let positions = positions
        .into_iter()
        .map(|position| {
            let settlement_value = price_of(&position.pnl_asset).map(|p| p.last);
            let convert = |amount: f64| {
                settlement_value.map(|rate| rate * amount).filter(|value| value.is_finite())
            };
            let mut position = position.clone();
            if exchange != ProviderId::Okx && matches!(position.payoff, Payoff::Linear { .. }) {
                position.exposure = position.exposure.and_then(convert);
            }
            let moved = position.daily_effect().and_then(convert);
            change += moved.unwrap_or(0.0);
            PositionValue {
                exchange,
                settlement_value,
                settlement_stamp: None,
                pnl_value: convert(position.pnl),
                exposure_value: position.exposure,
                position,
                change: moved,
            }
        })
        .collect();

    Holdings {
        pricing,
        receipts: Vec::new(),
        total: wallets.values().sum(),
        change,
        wallets: wallets.into_iter().map(|(wallet, value)| WalletValue { wallet, value }).collect(),
        assets,
        positions,
    }
}

/// Most valuable first; those without a price last, by name.
fn sort_assets(assets: &mut [Asset]) {
    assets.sort_by(|a, b| match (a.value, b.value) {
        (Some(a), Some(b)) => b.total_cmp(&a),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.asset.cmp(&b.asset),
    });
}

/// Epoch milliseconds, as holdings carry times.
pub fn now_ms() -> f64 {
    crate::calendar::now().as_millis() as f64
}

/// `(last − open) / open` in percent, when there is an `open`.
pub fn pct(last: f64, open: f64) -> Option<f64> {
    crate::format::change_pct(last, open)
}

/// One exchange's account, as the app keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub exchange: ProviderId,
    /// The last good refresh; none before the first.
    pub holdings: Option<Holdings>,
    /// When it was taken, epoch milliseconds.
    pub updated: Option<f64>,
    /// Why the last refresh failed, if it did.
    pub error: Option<String>,
    /// When the last refresh, good or not, finished.
    pub checked: Option<f64>,
}

impl Account {
    pub fn new(exchange: ProviderId) -> Self {
        Self { exchange, holdings: None, updated: None, error: None, checked: None }
    }
}

/// Whether the aggregate price contribution is measurable. Exchange
/// responses sum the known contributions, sometimes returning zero even
/// when no reference exists. Keep the original API fields unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Coverage {
    Complete,
    Partial,
    Missing,
}

impl Coverage {
    fn of(items: impl Iterator<Item = Option<f64>>) -> Self {
        let mut measured = false;
        let mut missing = false;
        for value in items {
            if value.is_some_and(f64::is_finite) {
                measured = true;
            } else {
                missing = true;
            }
        }
        if !measured {
            Self::Missing
        } else if missing {
            Self::Partial
        } else {
            Self::Complete
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Movement {
    pub known: Option<f64>,
    pub pct: Option<f64>,
    pub complete: bool,
}

impl Movement {
    fn new(total: Option<f64>, change: Option<f64>, coverage: Coverage) -> Self {
        let known = change.filter(|n| coverage != Coverage::Missing && n.is_finite());
        let complete = coverage == Coverage::Complete && known.is_some();
        let pct = total
            .zip(known)
            .filter(|_| complete)
            .and_then(|(total, change)| crate::portfolio::pct(total, total - change));
        Self { known, pct, complete }
    }
}

/// One exchange's part of the portfolio: its totals and where they sit,
/// without the assets (the portfolio merges those).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    #[serde(skip)]
    coverage: Coverage,
    #[serde(skip)]
    pub partial: bool,
    #[serde(skip)]
    pub cached_assets: Vec<String>,
    #[serde(skip)]
    pub receipts: Vec<Receipt>,
    pub exchange: ProviderId,
    /// None before the first good refresh.
    pub total: Option<f64>,
    pub change: Option<f64>,
    pub wallets: Vec<WalletValue>,
    /// Epoch milliseconds of the last good refresh.
    pub updated: Option<f64>,
    pub error: Option<String>,
}

impl AccountView {
    fn of(account: &Account) -> Self {
        let book = account.holdings.as_ref();
        let coverage = book.map_or(Coverage::Missing, |h| {
            Coverage::of(
                h.assets
                    .iter()
                    .filter(|a| a.value.is_some())
                    .map(|a| a.change)
                    .chain(h.positions.iter().map(|p| p.change))
                    .chain(
                        h.positions
                            .iter()
                            .filter(|p| p.settlement_stamp.is_some_and(|r| r.cached))
                            .map(|_| None),
                    )
                    .chain(
                        h.receipts
                            .iter()
                            .filter(|r| r.segment.positions() && r.issue.is_some())
                            .map(|_| None),
                    ),
            )
        });
        let partial = book.is_none_or(|h| {
            h.assets.iter().any(|a| a.partial) || h.receipts.iter().any(Receipt::missing_balance)
        });
        // An exchange-confirmed empty wallet has zero equity. A nonempty
        // wallet with no priced amount has no subtotal at all.
        let total = book
            .filter(|h| {
                (h.assets.is_empty() && !partial) || h.assets.iter().any(|a| a.value.is_some())
            })
            .map(|h| h.total)
            .filter(|total| total.is_finite());
        let change = book.filter(|_| coverage != Coverage::Missing).map(|h| h.change);
        let cached_assets = book.map_or_else(Vec::new, |h| {
            h.assets
                .iter()
                .filter(|a| {
                    let old_price = matches!(
                        h.pricing.get(&a.asset),
                        Some(Pricing::Market { receipt: Some(receipt), .. }) if receipt.cached
                    );
                    old_price || h.receipts.iter().any(|r| r.cached() && r.has(a))
                })
                .map(|a| a.id.clone())
                .collect()
        });
        Self {
            coverage,
            partial,
            cached_assets,
            receipts: book.map_or_else(Vec::new, |h| h.receipts.clone()),
            exchange: account.exchange,
            total,
            change,
            wallets: book.map(|h| h.wallets.clone()).unwrap_or_default(),
            updated: account.updated,
            error: account.error.clone(),
        }
    }

    pub fn position_receipt(&self, kind: PositionKind) -> Option<&Receipt> {
        self.receipts.iter().find(|r| r.segment.reports(kind))
    }

    pub fn incomplete_positions(&self) -> bool {
        (self.receipts.is_empty() && self.updated.is_none())
            || self.receipts.iter().any(|r| r.segment.positions() && r.issue.is_some())
    }

    pub fn movement(&self) -> Movement {
        let mut value = Movement::new(self.total, self.change, self.coverage);
        value.complete &= !self.partial;
        value
    }
}

/// Synced exchange equity and registered quantities, valued as one portfolio.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Portfolio {
    pub valuation: Valuation,
    pub accounts: Vec<AccountView>,
    /// Sum of valued holdings in `valuation.currency`; none before any valuation.
    pub total: Option<f64>,
    pub change: Option<f64>,
    /// Merged by asset across the accounts, most valuable first.
    pub assets: Vec<Asset>,
    /// Largest unrealized PnL (either way) first.
    pub positions: Vec<PositionValue>,
    /// Quantities/costs in instrument units, plus their live valuation.
    pub manual_holdings: Vec<crate::manual::Value>,
    pub partial: bool,
    pub manual_error: Option<String>,
}

impl Portfolio {
    /// Evaluate coverage before merging a holding across venues. A single
    /// missing reference among the valued amounts hides the percentage.
    /// A genuine subtotal can retain its own percentage if both sides
    /// of the ratio cover precisely the same set of holdings.
    pub fn movement(&self) -> Movement {
        let any = self.accounts.iter().any(|a| a.coverage != Coverage::Missing)
            || self.manual_holdings.iter().any(|m| m.change.is_some());
        let complete =
            self.accounts.iter().all(|a| match a.total {
                // A position read can succeed without any wallet equity.
                // Its price effect belongs in the known sum but must not
                // be divided by the equity of an unrelated account.
                None => a.change.is_none(),
                Some(_) => a.coverage == Coverage::Complete,
            }) && self.manual_holdings.iter().all(|m| m.value.is_none() || m.change.is_some());
        let coverage = if !any {
            Coverage::Missing
        } else if complete {
            Coverage::Complete
        } else {
            Coverage::Partial
        };
        let mut movement = Movement::new(self.total, self.change, coverage);
        movement.complete &= !self.partial;
        movement
    }

    pub fn of(
        accounts: &BTreeMap<ProviderId, Account>,
        registered: impl IntoIterator<Item = (Asset, crate::manual::Value)>,
        manual_error: Option<&str>,
    ) -> Self {
        let views: Vec<_> = accounts.values().map(AccountView::of).collect();
        let mut total = views.iter().filter_map(|v| v.total).reduce(|a, b| a + b);
        let mut change = views.iter().filter_map(|v| v.change).reduce(|a, b| a + b);
        let mut partial = manual_error.is_some() || views.iter().any(|view| view.partial);
        let mut manual_assets = Vec::new();
        let mut manual_holdings = Vec::new();
        for (asset, value) in registered {
            partial |= asset.partial;
            total = add(total, asset.value);
            change = add(change, asset.change);
            manual_assets.push(asset);
            manual_holdings.push(value);
        }
        let valued = accounts.values().filter_map(|a| a.holdings.as_ref());
        let mut positions: Vec<PositionValue> =
            valued.clone().flat_map(|h| h.positions.iter().cloned()).collect();
        positions.sort_by(|a, b| {
            let size = |p: &PositionValue| p.pnl_value.unwrap_or(0.0).abs();
            size(b).total_cmp(&size(a))
        });
        let assets = merge(valued.flat_map(|h| h.assets.iter()).chain(manual_assets.iter()));
        if !assets.is_empty() && assets.iter().all(|a| a.value.is_none()) {
            total = None;
        }
        Self {
            valuation: Valuation::default(),
            accounts: views,
            total,
            change,
            assets,
            positions,
            manual_holdings,
            partial,
            manual_error: manual_error.map(str::to_owned),
        }
    }

    /// Converts only monetary valuation fields. Token amounts, contract
    /// prices and their units, and percentage changes retain their meaning.
    pub fn converted(mut self, valuation: Valuation) -> Self {
        if valuation.currency == crate::currency::Currency::Usd {
            self.valuation = valuation;
            return self;
        }
        let convert = |v: Option<f64>| v.map(|v| v * valuation.rate);
        self.total = convert(self.total);
        self.change = convert(self.change);
        for account in &mut self.accounts {
            account.total = convert(account.total);
            account.change = convert(account.change);
            for wallet in &mut account.wallets {
                wallet.value *= valuation.rate;
            }
        }
        for asset in &mut self.assets {
            asset.price = convert(asset.price);
            asset.value = convert(asset.value);
            asset.change = convert(asset.change);
            asset.cost = convert(asset.cost);
            asset.pnl = convert(asset.pnl);
        }
        for manual in &mut self.manual_holdings {
            manual.value = convert(manual.value);
            manual.change = convert(manual.change);
            manual.pnl = convert(manual.pnl);
        }
        for position in &mut self.positions {
            position.settlement_value = convert(position.settlement_value);
            position.pnl_value = convert(position.pnl_value);
            position.exposure_value = convert(position.exposure_value);
            position.change = convert(position.change);
        }
        self.valuation = valuation;
        self
    }
}

/// The same asset on several exchanges becomes one line: amounts, values
/// and moves add up, and `held` lists every wallet of every exchange.
fn merge<'a>(assets: impl Iterator<Item = &'a Asset>) -> Vec<Asset> {
    let mut by_asset: BTreeMap<&str, Asset> = BTreeMap::new();
    for asset in assets {
        match by_asset.get_mut(asset.id.as_str()) {
            None => {
                by_asset.insert(&asset.id, asset.clone());
            }
            Some(merged) => {
                let amount = merged.amount + asset.amount;
                merged.cost = merged.cost.zip(asset.cost).and_then(|(a, b)| {
                    if amount != 0. {
                        Some(a * (merged.amount / amount) + b * (asset.amount / amount))
                    } else {
                        None
                    }
                });
                merged.amount += asset.amount;
                merged.value = add(merged.value, asset.value);
                merged.change = merged.change.zip(asset.change).map(|(a, b)| a + b);
                merged.pnl = merged.pnl.zip(asset.pnl).map(|(a, b)| a + b);
                merged.partial |= asset.partial;
                merged.price = if merged.partial {
                    None
                } else {
                    merged.value.and_then(|value| (amount != 0.).then_some(value / amount))
                };
                merged.change_pct = merged
                    .value
                    .zip(merged.change)
                    .and_then(|(value, change)| pct(value, value - change));
                merged.held.extend(asset.held.iter().cloned());
            }
        }
    }
    let mut merged: Vec<Asset> = by_asset.into_values().collect();
    for asset in &mut merged {
        asset.held.sort_by(|a, b| b.amount.total_cmp(&a.amount));
        // Priced on one exchange, valued by the other: one price for the whole.
        if asset.price.is_none() && !asset.partial && asset.amount != 0. {
            asset.price = asset.value.map(|v| v / asset.amount);
        }
    }
    sort_assets(&mut merged);
    merged
}

/// A sum that is unknown only while both parts are.
fn add(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (None, None) => None,
        _ => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prices() -> HashMap<String, Price> {
        [("BTC", 100.0, 80.0), ("ETH", 10.0, 10.0)]
            .map(|(asset, last, open)| (asset.to_owned(), Price { last, open }))
            .into()
    }

    #[test]
    fn no_valuation_is_never_zero_but_an_empty_account_is() {
        let a = ProviderId::Binance;
        let b = ProviderId::Okx;
        let mut accounts =
            BTreeMap::from([(a, account(a, &[Balance::new(Wallet::Spot, "UNKNOWN", 2.)]))]);
        let book = Portfolio::of(&accounts, [], None);
        assert_eq!((book.total, book.change), (None, None));
        assert_eq!((book.accounts[0].total, book.accounts[0].change), (None, None));
        assert!(book.partial && book.accounts[0].partial);
        assert_eq!(book.assets[0].amount, 2.);
        assert!(serde_json::to_value(&book).unwrap()["total"].is_null());
        accounts.insert(b, account(b, &[]));
        assert_eq!(Portfolio::of(&accounts, [], None).total, None);
        accounts.remove(&a);
        let empty = Portfolio::of(&accounts, [], None);
        assert_eq!(empty.total, Some(0.));
        assert!(!empty.partial);
        assert_eq!(empty.accounts[0].total, Some(0.));
    }

    #[test]
    fn priced_does_not_imply_a_measured_return() {
        let exchange = ProviderId::Binance;
        let cash = Balance::new(Wallet::Spot, "USDT", 200.);
        let broker = Balance { usd: Some(90.), ..Balance::new(Wallet::Funding, "EUR", 77.) };
        let from = |balances: &[Balance]| {
            let mut account = Account::new(exchange);
            account.holdings = Some(value(exchange, balances, &[], &prices()));
            Portfolio::of(&BTreeMap::from([(exchange, account)]), [], None)
        };
        let book = from(std::slice::from_ref(&broker));
        assert_eq!(book.total, Some(90.));
        assert!(!book.partial);
        assert_eq!(book.movement(), Movement { known: None, pct: None, complete: false });
        let book = from(std::slice::from_ref(&cash));
        assert_eq!(book.movement(), Movement { known: Some(0.), pct: Some(0.), complete: true });
        let book = from(&[cash, broker, Balance::new(Wallet::Spot, "BTC", 0.5)]);
        assert_eq!(book.movement(), Movement { known: Some(10.), pct: None, complete: false });
        assert_eq!(book.accounts[0].movement(), book.movement());
        let json = serde_json::to_string(&book).unwrap();
        assert!(!json.contains("coverage"));
    }

    #[test]
    fn subtotal_is_comparable_when_an_entire_unpriced_line_was_excluded() {
        let exchange = ProviderId::Binance;
        let mut account = Account::new(exchange);
        account.holdings = Some(value(
            exchange,
            &[Balance::new(Wallet::Spot, "BTC", 1.), Balance::new(Wallet::Spot, "UNKNOWN", 2.)],
            &[],
            &prices(),
        ));
        let book = Portfolio::of(&BTreeMap::from([(exchange, account)]), [], None);
        assert!(book.partial);
        assert_eq!(book.movement(), Movement { known: Some(20.), pct: Some(25.), complete: false });
    }

    #[test]
    fn assets_add_up_across_wallets() {
        let balances = [
            Balance::new(Wallet::Spot, "BTC", 1.0),
            Balance::new(Wallet::Earn, "BTC", 0.5),
            Balance::new(Wallet::Funding, "USDT", 50.0),
            // No USDT pair, but the exchange values it.
            Balance { usd: Some(7.0), ..Balance::new(Wallet::Funding, "EUR", 6.0) },
            Balance::new(Wallet::Spot, "NOPAIR", 3.0),
            Balance::new(Wallet::Spot, "ETH", 0.0),
        ];
        let holdings = value(ProviderId::Binance, &balances, &[], &prices());
        let assets: Vec<(&str, Option<f64>)> =
            holdings.assets.iter().map(|a| (a.asset.as_str(), a.value)).collect();
        assert_eq!(
            assets,
            [("BTC", Some(150.0)), ("USDT", Some(50.0)), ("EUR", Some(7.0)), ("NOPAIR", None)]
        );
        assert_eq!(holdings.total, 207.0);
        // BTC rose 20 on 1.5 held.
        assert_eq!(holdings.change, 30.0);
        assert_eq!(holdings.assets[0].change, Some(30.0));
        assert_eq!(holdings.assets[0].change_pct, Some(25.0));
        assert!(holdings.assets[1].stable && !holdings.assets[0].stable);
        let wallets: Vec<(Wallet, f64)> =
            holdings.wallets.iter().map(|w| (w.wallet, w.value)).collect();
        assert_eq!(wallets, [(Wallet::Spot, 100.0), (Wallet::Funding, 57.0), (Wallet::Earn, 50.0)]);
        assert!(matches!(
            holdings.assets[0].held[0].source,
            HoldingSource::Exchange { wallet: Wallet::Spot, .. }
        ));
    }

    #[test]
    fn positions_move_with_their_base() {
        let short = Position {
            symbol: "BTCUSDT".into(),
            kind: PositionKind::UsdtPerpetual,
            long: false,
            size: 2.0,
            size_unit: Some("BTC".into()),
            entry: 90.0,
            mark: 100.0,
            liquidation: None,
            leverage: Some(5.0),
            margin: Margin::Cross,
            payoff: Payoff::Linear { base_per_unit: 1. },
            pnl: -20.0,
            pnl_asset: "USDT".into(),
            exposure: Some(-200.0),
            day: Some(Price { last: 100.0, open: 80.0 }),
        };
        let holdings = value(
            ProviderId::Binance,
            &[Balance::new(Wallet::UsdFutures, "USDT", 1000.0)],
            std::slice::from_ref(&short),
            &prices(),
        );
        // The contract rose from 80 to 100: the short, worth 200 now, lost 40.
        assert_eq!(holdings.change, -40.0);
        assert_eq!(holdings.positions[0].change, Some(-40.0));
        assert_eq!(holdings.total, 1000.0);
        assert_eq!(holdings.positions[0].pnl_value, Some(-20.0));

        let usdc =
            Position { pnl_asset: "USDC".into(), kind: PositionKind::UsdcPerpetual, ..short };
        let rows = [usdc];
        let prices = HashMap::from([("USDC".into(), Price { last: 0.98, open: 0.99 })]);
        let valued = value(ProviderId::Bybit, [], &rows, &prices);
        let row = &valued.positions[0];
        assert_eq!(row.position.exposure, Some(-196.));
        assert_eq!(row.settlement_value, Some(0.98));
        assert_eq!(row.change, Some(-39.2));
        assert_eq!(row.pnl_value, Some(-19.6));
        let no_rate = value(ProviderId::Bybit, [], &rows, &HashMap::new());
        assert_eq!(no_rate.positions[0].position.exposure, None);
        assert_eq!(no_rate.positions[0].pnl_value, None);
        let reported = value(ProviderId::Okx, [], &rows, &prices);
        assert_eq!(reported.positions[0].position.exposure, Some(-200.));
    }

    #[test]
    fn a_partial_exchange_valuation_has_no_implied_whole_price_or_invented_return() {
        let balances = [
            Balance { usd: Some(48.), ..Balance::new(Wallet::Spot, "ALPHA", 12.) },
            Balance::new(Wallet::Funding, "ALPHA", 6.),
            Balance::new(Wallet::Spot, "BETA", 2.),
        ];
        let prices = HashMap::from([("BETA".into(), Price { last: 7., open: 0. })]);
        let h = value(ProviderId::Binance, &balances, &[], &prices);
        assert_eq!(h.total, 62.);
        let a = &h.assets[0];
        assert_eq!(a.amount, 18.);
        assert_eq!(a.value, Some(48.));
        assert!(a.partial && a.price.is_none());
        assert_eq!(h.assets[1].price, Some(7.));
        assert!(h.assets[1].change.is_none());
        assert!(h.assets[1].change_pct.is_none());
        assert_eq!(h.change, 0.);
    }

    fn account(exchange: ProviderId, balances: &[Balance]) -> Account {
        Account {
            holdings: Some(value(exchange, balances, &[], &prices())),
            updated: Some(1.0),
            ..Account::new(exchange)
        }
    }

    // The window and the menu show one line per asset however many
    // exchanges hold it, with each exchange's wallets listed under it.
    #[test]
    fn the_portfolio_merges_assets_across_exchanges() {
        let accounts: BTreeMap<ProviderId, Account> = [
            (
                ProviderId::Binance,
                account(
                    ProviderId::Binance,
                    &[
                        Balance::new(Wallet::Spot, "BTC", 1.0),
                        Balance::new(Wallet::Spot, "USDT", 10.0),
                    ],
                ),
            ),
            (
                ProviderId::Okx,
                account(ProviderId::Okx, &[Balance::new(Wallet::Trading, "BTC", 0.5)]),
            ),
            (ProviderId::Bybit, Account::new(ProviderId::Bybit)),
        ]
        .into();
        let portfolio = Portfolio::of(&accounts, std::iter::empty(), None);
        assert_eq!((portfolio.total, portfolio.change), (Some(160.0), Some(30.0)));
        assert!(portfolio.partial, "Bybit has not supplied a valuation yet");
        let btc = &portfolio.assets[0];
        assert_eq!((btc.asset.as_str(), btc.amount, btc.value), ("BTC", 1.5, Some(150.0)));
        assert_eq!(btc.change, Some(30.0));
        let held: Vec<(ProviderId, f64)> = btc
            .held
            .iter()
            .map(|h| match h.source {
                HoldingSource::Exchange { exchange, .. } => (exchange, h.amount),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(held, [(ProviderId::Binance, 1.0), (ProviderId::Okx, 0.5)]);
        assert_eq!(portfolio.accounts.len(), 3);
        // Accounts come in ProviderId order: Binance, Bybit (never read), OKX.
        assert_eq!(portfolio.accounts[1].total, None);
        let pct = portfolio.movement().pct.unwrap();
        assert!((pct - 30.0 / 130.0 * 100.0).abs() < 1e-9);
        assert_eq!(Portfolio::of(&BTreeMap::new(), std::iter::empty(), None).total, None);
    }

    // contract: the app values USDT and USD 1:1. Display conversion scales
    // monetary values while keeping contract prices and quantities native.
    #[test]
    fn portfolio_values_have_one_currency_and_keep_native_contract_units() {
        let balances = [
            Balance::new(Wallet::Spot, "USDT", 100.),
            Balance::new(Wallet::Spot, "BTC", 1.),
            Balance {
                usd: Some(10.),
                cost: Some(5.),
                pnl: Some(3.),
                ..Balance::new(Wallet::Spot, "EUR", 2.)
            },
        ];
        let position = Position {
            symbol: "BTCUSD_PERP".into(),
            kind: PositionKind::CoinPerpetual,
            long: true,
            size: 1.,
            size_unit: Some("BTC".into()),
            entry: 80.,
            mark: 100.,
            liquidation: Some(50.),
            leverage: Some(5.),
            margin: Margin::Cross,
            payoff: Payoff::Inverse { usd_per_unit: 50. },
            pnl: 0.1,
            pnl_asset: "BTC".into(),
            exposure: Some(50.),
            day: Some(Price { last: 100., open: 80. }),
        };
        let holdings =
            value(ProviderId::Binance, &balances, std::slice::from_ref(&position), &prices());
        let mut account = Account::new(ProviderId::Binance);
        account.holdings = Some(holdings);
        let portfolio =
            Portfolio::of(&[(ProviderId::Binance, account)].into(), std::iter::empty(), None);
        assert_eq!(portfolio.total, Some(210.));
        assert_eq!(portfolio.valuation.currency, crate::currency::Currency::Usd);
        let valuation = Valuation {
            currency: crate::currency::Currency::Cny,
            rate: 7.,
            date: Some("2026-11-06".into()),
            error: None,
        };
        let cny = portfolio.clone().converted(valuation.clone());
        // USDT 100 + BTC 100 + EUR's USD 10 = USD 210.
        assert_eq!(cny.total, Some(1470.));
        // BTC 20 plus an inverse face of 50 USD × (1/80 − 1/100) BTC/USD × spot 100.
        assert_eq!(cny.change, Some(227.5));
        assert_eq!(cny.accounts[0].wallets[0].value, 1470.);
        let eur = cny.assets.iter().find(|a| a.asset == "EUR").unwrap();
        assert_eq!(
            (eur.amount, eur.price, eur.value, eur.cost, eur.pnl),
            (2., Some(35.), Some(70.), Some(35.), Some(21.))
        );
        let btc = cny.assets.iter().find(|a| a.asset == "BTC").unwrap();
        assert_eq!((btc.amount, btc.price, btc.change_pct), (1., Some(700.), Some(25.)));
        assert_eq!(cny.positions[0].position, position);
        assert_eq!(cny.positions[0].pnl_value, Some(70.));
        assert_eq!(cny.positions[0].exposure_value, Some(350.));
        assert_eq!(cny.positions[0].change, Some(87.5));
        let json = serde_json::to_value(&cny).unwrap();
        assert_eq!(json["valuation"]["currency"], "CNY");
        assert_eq!(json["positions"][0]["pnlValue"], 70.);

        let jpy = portfolio.clone().converted(Valuation {
            currency: crate::currency::Currency::Jpy,
            rate: 150.5,
            ..valuation.clone()
        });
        assert_eq!(jpy.total, Some(31_605.));
        assert_eq!(jpy.positions[0].pnl_value, Some(1_505.));
        assert_eq!(jpy.positions[0].exposure_value, Some(7_525.));
        assert_eq!(jpy.positions[0].position, position);

        let available = portfolio.clone().converted(
            crate::currency::ExchangeRates::default().valuation(crate::currency::Currency::Jpy),
        );
        assert_eq!(available, portfolio);
    }
}
