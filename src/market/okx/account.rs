//! An OKX account through the user's API key (key, secret and passphrase).

use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::future::join_all;
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::value::RawValue;

use super::Okx;
use crate::{
    calendar,
    credentials::ApiKey,
    http,
    market::{
        Error,
        crypto::{
            self,
            account::{self, Account, Clock, Read},
        },
    },
    net,
    portfolio::{Balance, Margin, Payoff, Position, PositionKind, Price, Segment, Wallet},
    sign,
};

/// Accounts registered in the US or Australia answer only on `us.okx.com`,
/// those in the EEA only on `eea.okx.com`; elsewhere a key is unknown.
const REGIONS: [&[&str]; 3] =
    [&["openapi.okx.com", "www.okx.com"], &["us.okx.com"], &["eea.okx.com"]];
/// The region that last knew the key.
static REGION: AtomicUsize = AtomicUsize::new(0);

static CLOCK: Clock = Clock::new();

impl Account for Okx {
    async fn check(key: &ApiKey) -> Result<(), Error> {
        // Answers any working key, whatever it may do.
        get::<serde::de::IgnoredAny>(key, "/api/v5/account/config").await?;
        Ok(())
    }

    async fn trading(key: &ApiKey, catalog: &mut account::Catalog) -> Vec<Read> {
        #[derive(Deserialize)]
        struct Account {
            details: Vec<Detail>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Detail {
            ccy: String,
            /// Equity, unrealized PnL included.
            eq: String,
            eq_usd: String,
            /// Average cost of the spot holding in USD; empty for stablecoins
            /// and where OKX keeps none.
            open_avg_px: String,
            spot_upl: String,
        }
        let account = get::<Account>(key, "/api/v5/account/balance");
        let positions = get::<RawPosition>(key, "/api/v5/account/positions");
        let (account, positions) = tokio::join!(account, positions);
        let balances = account.map(|account| {
            account
                .into_iter()
                .flat_map(|account| account.details)
                .map(|d| Balance {
                    usd: d.eq_usd.parse().ok(),
                    cost: d.open_avg_px.parse().ok(),
                    pnl: d.spot_upl.parse().ok(),
                    ..Balance::new(Wallet::Trading, d.ccy, crypto::num(&d.eq))
                })
                .collect()
        });
        let positions = match positions {
            Ok(items) => hydrate(items, catalog).await,
            Err(e) => Err(e),
        };
        vec![
            Read::balances(Segment::Trading, balances),
            Read::positions(Segment::Positions, positions),
        ]
    }

    async fn savings(key: &ApiKey) -> Vec<Read> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Funding {
            ccy: String,
            bal: String,
        }
        #[derive(Deserialize)]
        struct Saving {
            ccy: String,
            amt: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Staking {
            invest_data: Vec<Saving>,
        }
        let (funding, savings, staking) = tokio::join!(
            get::<Funding>(key, "/api/v5/asset/balances"),
            get::<Saving>(key, "/api/v5/finance/savings/balance"),
            get::<Staking>(key, "/api/v5/finance/staking-defi/orders-active"),
        );
        let funding = funding.map(|funding| {
            funding
                .into_iter()
                .map(|f| Balance::new(Wallet::Funding, f.ccy, crypto::num(&f.bal)))
                .collect()
        });
        // Only on-chain orders are added here. BETH and OKSOL in
        // trading or funding are already balances in their own right.
        let held = |s: Saving| Balance::new(Wallet::Earn, s.ccy, crypto::num(&s.amt));
        let savings = savings.map(|rows| rows.into_iter().map(held).collect());
        let staking = staking.map(|orders| {
            orders.into_iter().flat_map(|order| order.invest_data).map(held).collect()
        });
        vec![
            Read::balances(Segment::Funding, funding),
            Read::balances(Segment::Flexible, savings),
            Read::balances(Segment::OnChain, staking),
        ]
    }
}

/// The contract's last price and the one 24 hours before.
async fn day(inst_id: &str) -> Option<Price> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Ticker {
        last: String,
        open_24h: String,
    }
    let path = format!("/api/v5/market/ticker?instId={}", net::percent_encode(inst_id));
    let ticker: Ticker = super::get(&path).await.ok()?.into_iter().next()?;
    Some(Price { last: crypto::num(&ticker.last), open: crypto::num(&ticker.open_24h) })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Specification {
    inst_id: String,
    ct_val: String,
    ct_mult: String,
    ct_val_ccy: String,
    ct_type: String,
    settle_ccy: String,
}

impl Specification {
    fn decode(self) -> Option<(String, account::Contract)> {
        let base = self.inst_id.split('-').next()?;
        let quantity = self.ct_val.parse::<f64>().ok()? * self.ct_mult.parse::<f64>().ok()?;
        if !quantity.is_finite() || quantity <= 0. {
            return None;
        }
        let payoff = match self.ct_type.as_str() {
            "linear"
                if self.ct_val_ccy == base
                    && matches!(self.settle_ccy.as_str(), "USDT" | "USDC") =>
            {
                Payoff::Linear { base_per_unit: quantity }
            }
            "inverse" if self.ct_val_ccy == "USD" && self.settle_ccy == base => {
                Payoff::Inverse { usd_per_unit: quantity }
            }
            _ => return None,
        };
        Some((self.inst_id, account::Contract { payoff, settle: self.settle_ccy }))
    }
}

async fn specs(family: &str) -> Result<account::Contracts, Error> {
    let path = format!("/api/v5/public/instruments?instType={family}");
    let rows = super::get::<Specification>(&path).await?;
    Ok(rows.into_iter().filter_map(Specification::decode).collect())
}

async fn hydrate(
    mut rows: Vec<RawPosition>,
    catalog: &mut account::Catalog,
) -> Result<Vec<Position>, Error> {
    if rows.iter().any(|r| !crypto::num(&r.pos).is_finite()) {
        return Err(http::Error::Format.into());
    }
    rows.retain(|r| crypto::num(&r.pos) != 0.);
    for family in ["SWAP", "FUTURES"] {
        let ids = rows.iter().filter(|r| r.inst_type == family).map(|r| r.inst_id.as_str());
        if catalog.needs(family, ids) {
            catalog.set(family, specs(family).await.unwrap_or_default());
        }
    }
    let mut positions: Vec<_> = rows
        .into_iter()
        .filter_map(|r| {
            let contract = catalog.get(&r.inst_type, &r.inst_id);
            let mut p = r.position()?;
            if let Some(c) = contract
                && p.pnl_asset == c.settle
            {
                p.payoff = c.payoff;
            }
            Some(p)
        })
        .collect();
    let days = join_all(positions.iter().map(|p| async move {
        if p.payoff == Payoff::Unavailable { None } else { day(&p.symbol).await }
    }))
    .await;
    for (position, day) in positions.iter_mut().zip(days) {
        position.day = day;
    }
    Ok(positions)
}

/// `GET /api/v5/account/positions`
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPosition {
    /// `MARGIN`, `SWAP`, `FUTURES`, `OPTION`.
    inst_type: String,
    inst_id: String,
    /// `long`, `short`, or `net`, where the sign of `pos` tells.
    pos_side: String,
    /// Contracts; for margin, the currency in `pos_ccy`.
    pos: String,
    pos_ccy: String,
    avg_px: String,
    mark_px: String,
    liq_px: String,
    lever: String,
    /// `cross` or `isolated`.
    mgn_mode: String,
    /// In `ccy`.
    upl: String,
    ccy: String,
    notional_usd: String,
}

impl RawPosition {
    fn position(self) -> Option<Position> {
        let pos = crypto::num(&self.pos);
        if pos.is_nan() || pos == 0.0 {
            return None;
        }
        let long = match self.pos_side.as_str() {
            "long" => true,
            "short" => false,
            // Margin: borrowing the quote asset to hold the base is long.
            _ if self.inst_type == "MARGIN" => {
                self.inst_id.starts_with(&format!("{}-", self.pos_ccy))
            }
            _ => pos > 0.0,
        };
        let exposure = crypto::num(&self.notional_usd).abs();
        Some(Position {
            kind: kind(&self.inst_type, &self.inst_id),
            long,
            size: pos.abs(),
            size_unit: (self.inst_type == "MARGIN").then_some(self.pos_ccy),
            entry: crypto::num(&self.avg_px),
            mark: crypto::num(&self.mark_px),
            liquidation: self.liq_px.parse().ok().filter(|p: &f64| *p > 0.0),
            leverage: self.lever.parse().ok(),
            margin: match self.mgn_mode.as_str() {
                "isolated" => Margin::Isolated,
                "cross" => Margin::Cross,
                _ => Margin::Unknown,
            },
            payoff: Payoff::Unavailable,
            pnl: crypto::num(&self.upl),
            pnl_asset: self.ccy,
            exposure: (exposure.is_finite() && self.inst_type != "OPTION").then_some(if long {
                exposure
            } else {
                -exposure
            }),
            day: None,
            symbol: self.inst_id,
        })
    }
}

/// `BTC-USDT-SWAP` → USDT perpetual, `BTC-USD-250926` → coin-margined futures.
fn kind(inst_type: &str, inst_id: &str) -> PositionKind {
    let settle = inst_id.split('-').nth(1).unwrap_or_default();
    match (inst_type, settle) {
        ("SWAP", "USDT") => PositionKind::UsdtPerpetual,
        ("SWAP", "USDC") => PositionKind::UsdcPerpetual,
        ("SWAP", "USD") => PositionKind::CoinPerpetual,
        ("FUTURES", "USDT") => PositionKind::UsdtFutures,
        ("FUTURES", "USDC") => PositionKind::UsdcFutures,
        ("FUTURES", "USD") => PositionKind::CoinFutures,
        ("OPTION", _) => PositionKind::Option,
        ("MARGIN", _) => PositionKind::Margin,
        _ => PositionKind::Other,
    }
}

/// `{"code": "0", "msg": "", "data": […]}`; `code` is a number on some
/// refusals, and `data` may be missing.
#[derive(Deserialize)]
struct Reply<'a> {
    #[serde(deserialize_with = "code")]
    code: String,
    #[serde(default)]
    msg: String,
    #[serde(borrow)]
    data: Option<&'a RawValue>,
}

fn code<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Code {
        Text(String),
        Number(i64),
    }
    Ok(match Code::deserialize(deserializer)? {
        Code::Text(text) => text,
        Code::Number(number) => number.to_string(),
    })
}

/// GETs a private endpoint's `data`, signed with `key`, from the region that
/// knows the key.
async fn get<T: DeserializeOwned>(key: &ApiKey, path: &str) -> Result<Vec<T>, Error> {
    let passphrase = key.passphrase.as_deref().unwrap_or_default();
    let first = REGION.load(Ordering::Relaxed);
    let mut synced = false;
    let mut tried = 0;
    loop {
        let region = (first + tried) % REGIONS.len();
        let timestamp = calendar::iso8601_ms(CLOCK.now_ms());
        let prehash = format!("{timestamp}GET{path}");
        let signature = sign::base64(sign::hmac_sha256(&key.secret, &prehash).as_ref());
        let (status, body) = account::send(REGIONS[region], |client, host| {
            client
                .get(format!("https://{host}{path}"))
                .header("OK-ACCESS-KEY", &key.key)
                .header("OK-ACCESS-SIGN", &signature)
                .header("OK-ACCESS-TIMESTAMP", &timestamp)
                .header("OK-ACCESS-PASSPHRASE", passphrase)
        })
        .await?;
        let reply: Reply =
            serde_json::from_str(&body).map_err(|_| http::Error::Status(status.as_u16()))?;
        match reply.code.as_str() {
            "0" => {
                REGION.store(region, Ordering::Relaxed);
                let data = reply.data.map_or("[]", RawValue::get);
                return serde_json::from_str(data).map_err(|_| http::Error::Format.into());
            }
            // Unknown here: maybe a regional account.
            "50119" if tried + 1 < REGIONS.len() => tried += 1,
            "50102" if !synced => {
                sync_clock().await?;
                synced = true;
            }
            code => {
                log::warn!("okx {path}: {code}");
                return Err(Error::Message(refusal(code, &reply.msg)));
            }
        }
    }
}

/// Learns OKX's clock after a request was refused for its time.
async fn sync_clock() -> Result<(), Error> {
    #[derive(Deserialize)]
    struct Time {
        ts: String,
    }
    let time: Vec<Time> = super::get("/api/v5/public/time").await?;
    if let Some(ts) = time.first().and_then(|t| t.ts.parse().ok()) {
        CLOCK.set(ts);
    }
    Ok(())
}

fn refusal(code: &str, message: &str) -> String {
    let known = match code {
        "50102" => t!("error.clockSkew"),
        "50105" => t!("error.wrongPassphrase"),
        "50110" => t!("error.ipBound"),
        "50111" | "50119" => t!("error.keyNotFound"),
        "50113" => return t!("error.wrongSecret", field = "Secret Key"),
        "50120" | "50030" => t!("error.noReadPermission"),
        "50101" => t!("error.demoKey"),
        _ => return t!("error.exchangeReply", message = message, code = code),
    };
    known.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplier_and_currency_are_required_for_a_contract_change() {
        let spec = |unit: &str, mult: &str| {
            Specification {
                inst_id: "ETH-USDT-SWAP".into(),
                ct_val: "0.01".into(),
                ct_mult: mult.into(),
                ct_val_ccy: unit.into(),
                ct_type: "linear".into(),
                settle_ccy: "USDT".into(),
            }
            .decode()
        };
        let (_, contract) = spec("ETH", "2").unwrap();
        assert_eq!(contract.payoff.change(10., false, 3100., 3120.), Some(-4.));
        assert!(spec("USD", "2").is_none());
        assert!(spec("ETH", "").is_none());
    }

    #[tokio::test]
    #[ignore = "anonymous public contract specifications"]
    async fn public_derivative_catalog() {
        let (swaps, dated) = tokio::join!(specs("SWAP"), specs("FUTURES"));
        let (swaps, dated) = (swaps.unwrap(), dated.unwrap());
        assert!(matches!(swaps["BTC-USD-SWAP"].payoff, Payoff::Inverse { .. }));
        assert!(matches!(swaps["BTC-USDT-SWAP"].payoff, Payoff::Linear { .. }));
        assert!(!dated.is_empty());
        println!("OKX: {} perpetual, {} dated", swaps.len(), dated.len());
    }

    // Computed from the docs' example secret and request time; OKX gives the
    // formula but no expected output.
    #[test]
    fn signs_like_the_docs_describe() {
        let sign = |prehash: &str| {
            sign::base64(sign::hmac_sha256("22582BD0CFF14C41EDBF1AB98506286D", prehash).as_ref())
        };
        assert_eq!(
            sign("2020-12-08T09:08:57.715ZGET/api/v5/account/balance?ccy=BTC"),
            "HiZhvSfMtWJA3uUIVXV3a/bSXNPCWvYFXoGCVS8V4zY="
        );
        assert_eq!(
            sign("2020-12-08T09:08:57.715ZGET/api/v5/account/balance"),
            "AkD5YszBhggtIyjDlmTy/9PpNVntel+1Lff8wh0qpQw="
        );
    }

    #[test]
    fn refusals_carry_codes_either_way() {
        let text: Reply =
            serde_json::from_str(r#"{"msg":"API key doesn't exist","code":"50119"}"#).unwrap();
        assert_eq!(text.code, "50119");
        let number: Reply =
            serde_json::from_str(r#"{"code":404,"msg":"Not Found","data":{}}"#).unwrap();
        assert_eq!(number.code, "404");
    }

    fn raw(inst_type: &str, inst_id: &str, pos_side: &str, pos: &str) -> RawPosition {
        RawPosition {
            inst_type: inst_type.into(),
            inst_id: inst_id.into(),
            pos_side: pos_side.into(),
            pos: pos.into(),
            pos_ccy: "".into(),
            avg_px: "100".into(),
            mark_px: "110".into(),
            liq_px: "".into(),
            lever: "5".into(),
            mgn_mode: "isolated".into(),
            upl: "1".into(),
            ccy: "USDT".into(),
            notional_usd: "550".into(),
        }
    }

    #[test]
    fn positions_read_their_side() {
        let net_short = raw("SWAP", "BTC-USDT-SWAP", "net", "-5").position().unwrap();
        assert_eq!(
            (net_short.kind, net_short.long, net_short.size, net_short.exposure),
            (PositionKind::UsdtPerpetual, false, 5.0, Some(-550.0))
        );
        let long = raw("FUTURES", "BTC-USD-250926", "long", "3").position().unwrap();
        assert_eq!(
            (long.kind, long.long, long.exposure),
            (PositionKind::CoinFutures, true, Some(550.0))
        );
        assert!(raw("SWAP", "ETH-USDT-SWAP", "net", "0").position().is_none());
    }
}
