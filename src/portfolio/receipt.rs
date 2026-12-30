//! Provenance for each independently read portion of one account.
//! A wallet can consist of separately permissioned services. An empty
//! successful reply and an unavailable reply are different observations.
use super::{Asset, PositionKind};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Segment {
    Spot,
    Trading,
    UsdFutures,
    CoinFutures,
    Positions,
    UsdPositions,
    CoinPositions,
    Usdt,
    Usdc,
    Inverse,
    Options,
    Funding,
    Flexible,
    Locked,
    OnChain,
}

impl Segment {
    pub fn positions(self) -> bool {
        matches!(
            self,
            Self::Positions
                | Self::UsdPositions
                | Self::CoinPositions
                | Self::Usdt
                | Self::Usdc
                | Self::Inverse
                | Self::Options
        )
    }
    pub fn reports(self, kind: PositionKind) -> bool {
        use PositionKind::*;
        match self {
            Self::Positions => true,
            Self::UsdPositions => {
                matches!(kind, UsdtPerpetual | UsdtFutures | UsdcPerpetual | UsdcFutures)
            }
            Self::CoinPositions | Self::Inverse => matches!(kind, CoinPerpetual | CoinFutures),
            Self::Usdt => matches!(kind, UsdtPerpetual | UsdtFutures),
            Self::Usdc => matches!(kind, UsdcPerpetual | UsdcFutures),
            Self::Options => kind == Option,
            _ => false,
        }
    }
    fn slow(self) -> bool {
        matches!(self, Self::Funding | Self::Flexible | Self::Locked | Self::OnChain)
    }
    pub fn primary(self) -> bool {
        matches!(self, Self::Spot | Self::Trading)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Spot => t!("holdings.wallet.spot"),
            Self::Trading => t!("holdings.wallet.trading"),
            Self::Funding => t!("holdings.wallet.funding"),
            Self::UsdFutures => t!("holdings.wallet.usdFutures"),
            Self::CoinFutures => t!("holdings.wallet.coinFutures"),
            Self::Positions => t!("accounts.derivatives"),
            Self::UsdPositions => t!("accounts.usdPositions"),
            Self::CoinPositions => t!("accounts.coinPositions"),
            Self::Usdt => t!("accounts.usdtPositions"),
            Self::Usdc => t!("accounts.usdcPositions"),
            Self::Inverse => t!("accounts.inverse"),
            Self::Options => t!("accounts.options"),
            Self::Flexible => t!("accounts.flexible"),
            Self::Locked => t!("accounts.locked"),
            Self::OnChain => t!("accounts.onChain"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Issue {
    Refused,
    Invalid,
    Offline,
    Interrupted,
}

impl Issue {
    pub fn label(self) -> &'static str {
        match self {
            Self::Refused => t!("accounts.refused"),
            Self::Invalid => t!("accounts.invalid"),
            Self::Offline => t!("accounts.offline"),
            Self::Interrupted => t!("accounts.interrupted"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Receipt {
    pub segment: Segment,
    pub received: Option<u64>,
    pub checked: u64,
    pub issue: Option<Issue>,
    /// Nonzero balances included in this read, by exchange asset code.
    pub symbols: Arc<[String]>,
}

impl super::Holdings {
    pub fn interrupt(&mut self) {
        // Savings are periodic by design. They keep the actual read time.
        for r in &mut self.receipts {
            if !r.segment.slow() && r.issue.is_none() {
                r.issue = Some(Issue::Interrupted);
            }
        }
        for p in &mut self.positions {
            if let Some(mark) = p.settlement_stamp.as_mut() {
                mark.cached = true;
            }
        }
        for basis in self.pricing.values_mut() {
            if let super::Pricing::Market { receipt: Some(mark), .. } = basis {
                mark.cached = true;
            }
        }
    }
}

impl Receipt {
    pub fn has(&self, asset: &Asset) -> bool {
        self.symbols.binary_search(&asset.asset).is_ok()
    }
    pub fn cached(&self) -> bool {
        self.received.is_some() && self.issue.is_some()
    }
    pub fn missing_balance(&self) -> bool {
        !self.segment.positions() && self.received.is_none()
    }
    pub fn summary(receipts: &[Self]) -> Option<String> {
        let current = receipts.iter().filter(|r| r.issue.is_none()).count();
        let all = receipts.len();
        (current < all).then(|| t!("accounts.confirmed", count = current, total = all))
    }
    pub fn issues(receipts: &[Self]) -> Option<String> {
        let omitted = receipts.iter().filter(|r| r.received.is_none()).count();
        let cached = receipts.iter().filter(|r| r.cached()).count();
        let mut parts = vec![Self::summary(receipts)?];
        if cached > 0 {
            parts.push(t!("accounts.backupCount", count = cached));
        }
        if omitted > 0 {
            parts.push(t!("accounts.omittedCount", count = omitted));
        }
        Some(parts.join(" · "))
    }

    pub fn note(&self) -> String {
        let name = self.segment.label();
        match (self.issue, self.received) {
            (Some(issue), Some(_)) => {
                format!("{name} · {} · {}", issue.label(), t!("accounts.prior"))
            }
            (Some(issue), None) => {
                format!("{name} · {} · {}", issue.label(), t!("accounts.omitted"))
            }
            _ => name.into(),
        }
    }
}

/// An account balance that appeared only because a previously unreadable
/// service became available must not look like a purchase. Check this per
/// asset, so a silent ETH wallet can't mask a change in an observed BTC lot.
#[derive(Clone, Copy, Default)]
pub(crate) struct Included {
    present: u32,
    missing: u32,
}
impl Included {
    pub fn capture(receipts: &[Receipt], asset: &Asset) -> Self {
        let mut out = Self::default();
        for r in receipts {
            let bit = 1 << r.segment as u8;
            if r.missing_balance() {
                out.missing |= bit;
            } else if r.has(asset) {
                out.present |= bit;
            }
        }
        out
    }
    pub fn comparable(self, other: Self) -> bool {
        self.missing & other.present == 0 && other.missing & self.present == 0
    }
}
