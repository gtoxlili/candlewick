//! A Binance account through the user's API key: the spot, funding and
//! Simple Earn wallets, and the USDⓈ-M and COIN-M futures accounts.

use futures_util::future::join_all;
use reqwest::Method;
use serde::{Deserialize, de::DeserializeOwned};

use super::Binance;
use crate::{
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

/// Spot and wallet endpoints; `data-api.binance.vision` serves no private ones.
const SPOT: &[&str] = &["api.binance.com", "api-gcp.binance.com"];
const USD_FUTURES: &[&str] = &["fapi.binance.com"];
const COIN_FUTURES: &[&str] = &["dapi.binance.com"];
/// How far a request's time may trail Binance's clock, in milliseconds.
const RECV_WINDOW: u32 = 10_000;

static CLOCK: Clock = Clock::new();

impl Account for Binance {
    async fn check(key: &ApiKey) -> Result<(), Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Restrictions {
            enable_reading: bool,
        }
        let restrictions: Restrictions =
            get(key, Method::GET, SPOT, "/sapi/v1/account/apiRestrictions", "").await?;
        if !restrictions.enable_reading {
            return Err(Error::Message(t!("error.noReadPermission").to_owned()));
        }
        Ok(())
    }

    async fn trading(key: &ApiKey, catalog: &mut account::Catalog) -> Vec<Read> {
        // Wallet equity and contract details have independent permissions.
        let (spot, usd, usd_risk, coin, coin_risk) = tokio::join!(
            spot(key),
            futures_balance(key, USD_FUTURES, "/fapi/v3/account", Wallet::UsdFutures),
            usd_positions(key),
            futures_balance(key, COIN_FUTURES, "/dapi/v1/account", Wallet::CoinFutures),
            coin_positions(key, catalog),
        );
        vec![
            Read::balances(Segment::Spot, spot),
            Read::balances(Segment::UsdFutures, usd),
            Read::balances(Segment::CoinFutures, coin),
            Read::positions(Segment::UsdPositions, usd_risk),
            Read::positions(Segment::CoinPositions, coin_risk),
        ]
    }

    async fn savings(key: &ApiKey) -> Vec<Read> {
        #[derive(Deserialize)]
        struct Funding {
            asset: String,
            free: String,
            locked: String,
            freeze: String,
            withdrawing: String,
        }
        let funding =
            get::<Vec<Funding>>(key, Method::POST, SPOT, "/sapi/v1/asset/get-funding-asset", "");
        let (funding, flexible, locked) = tokio::join!(
            funding,
            earn(key, "/sapi/v1/simple-earn/flexible/position"),
            earn(key, "/sapi/v1/simple-earn/locked/position"),
        );
        let funding = funding.map(|funding| {
            funding
                .into_iter()
                .map(|f| {
                    let amount = [&f.free, &f.locked, &f.freeze, &f.withdrawing]
                        .iter()
                        .map(|n| crypto::num(n))
                        .sum();
                    Balance::new(Wallet::Funding, f.asset, amount)
                })
                .collect()
        });
        vec![
            Read::balances(Segment::Funding, funding),
            Read::balances(Segment::Flexible, flexible),
            Read::balances(Segment::Locked, locked),
        ]
    }
}

async fn spot(key: &ApiKey) -> Result<Vec<Balance>, Error> {
    #[derive(Deserialize)]
    struct Spot {
        balances: Vec<SpotBalance>,
    }
    #[derive(Deserialize)]
    struct SpotBalance {
        asset: String,
        free: String,
        locked: String,
    }
    let spot: Spot =
        get(key, Method::GET, SPOT, "/api/v3/account", "omitZeroBalances=true").await?;
    Ok(spot
        .balances
        .into_iter()
        // `LDBTC` and the like are receipts for Simple Earn's flexible
        // products, which the earn positions count; LDO is a coin.
        .filter(|b| !b.asset.starts_with("LD") || b.asset == "LDO")
        .map(|b| Balance::new(Wallet::Spot, b.asset, crypto::num(&b.free) + crypto::num(&b.locked)))
        .collect())
}

/// Simple Earn positions, every page of them.
async fn earn(key: &ApiKey, path: &str) -> Result<Vec<Balance>, Error> {
    #[derive(Deserialize)]
    struct Page {
        rows: Vec<Row>,
        total: usize,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Row {
        asset: String,
        /// Flexible products.
        total_amount: Option<String>,
        /// Locked products.
        amount: Option<String>,
    }
    let mut balances = Vec::new();
    for current in 1.. {
        let page: Page =
            get(key, Method::GET, SPOT, path, &format!("current={current}&size=100")).await?;
        let done = page.rows.is_empty() || current * 100 >= page.total;
        balances.extend(page.rows.into_iter().map(|row| {
            let amount = row.total_amount.or(row.amount).map_or(f64::NAN, |a| crypto::num(&a));
            Balance::new(Wallet::Earn, row.asset, amount)
        }));
        if done {
            break;
        }
    }
    Ok(balances)
}

async fn futures_balance(
    key: &ApiKey,
    hosts: &[&str],
    path: &str,
    wallet: Wallet,
) -> Result<Vec<Balance>, Error> {
    #[derive(Deserialize)]
    struct Futures {
        assets: Vec<FuturesAsset>,
    }
    let account: Futures = get(key, Method::GET, hosts, path, "").await?;
    Ok(margin_balances(account.assets, wallet))
}

async fn usd_positions(key: &ApiKey) -> Result<Vec<Position>, Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Risk {
        symbol: String,
        position_amt: String,
        entry_price: String,
        mark_price: String,
        un_realized_profit: String,
        liquidation_price: String,
        /// Signed like the position.
        notional: String,
        margin_asset: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Config {
        leverage: f64,
        /// `CROSSED` or `ISOLATED`.
        margin_type: String,
    }
    let risks: Vec<Risk> = get(key, Method::GET, USD_FUTURES, "/fapi/v3/positionRisk", "").await?;
    let open: Vec<Risk> =
        risks.into_iter().filter(|r| crypto::num(&r.position_amt) != 0.0).collect();
    let details = join_all(open.iter().map(|risk| async {
        let query = format!("symbol={}", net::percent_encode(&risk.symbol));
        let config =
            get::<Vec<Config>>(key, Method::GET, USD_FUTURES, "/fapi/v1/symbolConfig", &query);
        let day = day(USD_FUTURES[0], "/fapi/v1/ticker/24hr", &risk.symbol);
        let (config, day) = tokio::join!(config, day);
        (config.ok().and_then(|c| c.into_iter().next()), day)
    }))
    .await;
    let positions = open
        .into_iter()
        .zip(details)
        .map(|(risk, (config, day))| {
            let amount = crypto::num(&risk.position_amt);
            let settle = risk.margin_asset;
            Position {
                kind: match (settle == "USDC", risk.symbol.contains('_')) {
                    (false, false) => PositionKind::UsdtPerpetual,
                    (false, true) => PositionKind::UsdtFutures,
                    (true, false) => PositionKind::UsdcPerpetual,
                    (true, true) => PositionKind::UsdcFutures,
                },
                long: amount > 0.0,
                size: amount.abs(),
                size_unit: Some(base(&risk.symbol, &settle)),
                entry: crypto::num(&risk.entry_price),
                mark: crypto::num(&risk.mark_price),
                liquidation: risk.liquidation_price.parse().ok().filter(|p: &f64| *p > 0.0),
                leverage: config.as_ref().map(|c| c.leverage),
                margin: match config.as_ref().map(|c| c.margin_type.as_str()) {
                    Some("ISOLATED") => Margin::Isolated,
                    Some("CROSSED") => Margin::Cross,
                    _ => Margin::Unknown,
                },
                payoff: Payoff::Linear { base_per_unit: 1. },
                pnl: crypto::num(&risk.un_realized_profit),
                pnl_asset: settle,
                exposure: risk.notional.parse().ok(),
                day,
                symbol: risk.symbol,
            }
        })
        .collect();
    Ok(positions)
}

#[derive(Deserialize)]
struct CoinSpecs {
    symbols: Vec<CoinSpec>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CoinSpec {
    symbol: String,
    contract_size: f64,
    quote_asset: String,
    margin_asset: String,
}

impl CoinSpecs {
    fn contracts(self) -> account::Contracts {
        self.symbols
            .into_iter()
            .filter_map(|spec| {
                if spec.quote_asset != "USD"
                    || !spec.contract_size.is_finite()
                    || spec.contract_size <= 0.
                    || spec.margin_asset.is_empty()
                {
                    return None;
                }
                let payoff = Payoff::Inverse { usd_per_unit: spec.contract_size };
                Some((spec.symbol, account::Contract { payoff, settle: spec.margin_asset }))
            })
            .collect()
    }
}

async fn coin_specs() -> Result<account::Contracts, http::Error> {
    let url = format!("https://{}/dapi/v1/exchangeInfo", COIN_FUTURES[0]);
    http::get_json::<CoinSpecs>(&url).await.map(CoinSpecs::contracts)
}

async fn coin_positions(
    key: &ApiKey,
    catalog: &mut account::Catalog,
) -> Result<Vec<Position>, Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Risk {
        /// `BTCUSD_PERP`, `BTCUSD_250926`.
        symbol: String,
        /// Contracts, negative when short.
        position_amt: String,
        entry_price: String,
        mark_price: String,
        un_realized_profit: String,
        liquidation_price: String,
        leverage: String,
        /// `cross` or `isolated`.
        margin_type: String,
    }
    let risks: Vec<Risk> = get(key, Method::GET, COIN_FUTURES, "/dapi/v1/positionRisk", "").await?;
    let open: Vec<Risk> =
        risks.into_iter().filter(|r| crypto::num(&r.position_amt) != 0.0).collect();
    const FAMILY: &str = "COIN-M";
    let specs = async {
        if catalog.needs(FAMILY, open.iter().map(|r| r.symbol.as_str())) {
            catalog.set(FAMILY, coin_specs().await.unwrap_or_default());
        }
    };
    let ((), days) = tokio::join!(
        specs,
        join_all(open.iter().map(|r| day(COIN_FUTURES[0], "/dapi/v1/ticker/24hr", &r.symbol)))
    );
    let positions = open
        .into_iter()
        .zip(days)
        .map(|(risk, day)| {
            let contracts = crypto::num(&risk.position_amt);
            let spec = catalog.get(FAMILY, &risk.symbol);
            let coin = spec.map(|s| s.settle.clone()).unwrap_or_else(|| {
                risk.symbol.rsplit_once("USD").map(|v| v.0).unwrap_or_default().to_owned()
            });
            let payoff = spec.map_or(Payoff::Unavailable, |s| s.payoff);
            Position {
                kind: if risk.symbol.ends_with("_PERP") {
                    PositionKind::CoinPerpetual
                } else {
                    PositionKind::CoinFutures
                },
                long: contracts > 0.0,
                size: contracts.abs(),
                size_unit: None,
                entry: crypto::num(&risk.entry_price),
                mark: crypto::num(&risk.mark_price),
                liquidation: risk.liquidation_price.parse().ok().filter(|p: &f64| *p > 0.0),
                leverage: risk.leverage.parse().ok(),
                margin: match risk.margin_type.as_str() {
                    "isolated" => Margin::Isolated,
                    "cross" => Margin::Cross,
                    _ => Margin::Unknown,
                },
                payoff,
                pnl: crypto::num(&risk.un_realized_profit),
                pnl_asset: coin,
                exposure: payoff.amount(contracts.abs(), contracts > 0.),
                day,
                symbol: risk.symbol,
            }
        })
        .collect();
    Ok(positions)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FuturesAsset {
    asset: String,
    /// Wallet balance plus unrealized PnL.
    margin_balance: String,
}

fn margin_balances(assets: Vec<FuturesAsset>, wallet: Wallet) -> Vec<Balance> {
    assets
        .into_iter()
        .map(|a| Balance::new(wallet, a.asset, crypto::num(&a.margin_balance)))
        .filter(|b| b.amount != 0.0)
        .collect()
}

/// `BTCUSDT` → `BTC`, `ETHUSDT_250926` → `ETH`: what a USDⓈ-M size counts.
fn base(symbol: &str, settle: &str) -> String {
    let pair = symbol.split('_').next().unwrap_or(symbol);
    pair.strip_suffix(settle).unwrap_or(pair).to_owned()
}

/// A contract's last price and the one 24 hours before.
async fn day(host: &str, path: &str, symbol: &str) -> Option<Price> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Ticker {
        last_price: String,
        open_price: String,
    }
    // USDⓈ-M answers with one ticker, COIN-M with a list of them.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Tickers {
        One(Ticker),
        Many(Vec<Ticker>),
    }
    let url = format!("https://{host}{path}?symbol={}", net::percent_encode(symbol));
    let ticker = match http::get_json::<Tickers>(&url).await.ok()? {
        Tickers::One(ticker) => ticker,
        Tickers::Many(tickers) => tickers.into_iter().next()?,
    };
    Some(Price { last: crypto::num(&ticker.last_price), open: crypto::num(&ticker.open_price) })
}

/// Calls a signed endpoint: `query` plus the time, signed with the secret.
async fn get<T: DeserializeOwned>(
    key: &ApiKey,
    method: Method,
    hosts: &[&str],
    path: &str,
    query: &str,
) -> Result<T, Error> {
    #[derive(Deserialize)]
    struct Refusal {
        code: i64,
        #[serde(default)]
        msg: String,
    }
    let mut synced = false;
    loop {
        let mut signed = query.to_owned();
        if !signed.is_empty() {
            signed.push('&');
        }
        signed.push_str(&format!("recvWindow={RECV_WINDOW}&timestamp={}", CLOCK.now_ms()));
        let signature = sign::hex(sign::hmac_sha256(&key.secret, &signed).as_ref());
        let (status, body) = account::send(hosts, |client, host| {
            client
                .request(
                    method.clone(),
                    format!("https://{host}{path}?{signed}&signature={signature}"),
                )
                .header("X-MBX-APIKEY", &key.key)
        })
        .await?;
        if status.is_success() {
            return serde_json::from_str(&body).map_err(|_| http::Error::Format.into());
        }
        let refusal: Refusal =
            serde_json::from_str(&body).map_err(|_| http::Error::Status(status.as_u16()))?;
        if refusal.code == -1021 && !synced {
            sync_clock().await?;
            synced = true;
            continue;
        }
        log::warn!("binance {path}: {}", refusal.code);
        return Err(Error::Message(refused(refusal.code, &refusal.msg)));
    }
}

/// Learns Binance's clock after a request was refused for its time.
async fn sync_clock() -> Result<(), Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Time {
        server_time: i64,
    }
    let time: Time = crypto::get::<Binance, _>("/api/v3/time").await?;
    CLOCK.set(time.server_time);
    Ok(())
}

fn refused(code: i64, message: &str) -> String {
    let known = match code {
        -1021 => t!("error.clockSkew"),
        -1022 => return t!("error.wrongSecret", field = "API Secret"),
        -2008 | -2014 => t!("error.keyNotFound"),
        -2015 => t!("error.keyInvalid"),
        _ => return t!("error.exchangeReply", message = message, code = code),
    };
    known.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arbitrary_faces_are_read_from_the_specific_contract() {
        let json = r#"{"symbols":[
            {"symbol":"TESTUSD_PERP","quoteAsset":"USD","contractSize":3.5,"marginAsset":"TEST"},
            {"symbol":"TESTUSD_260625","quoteAsset":"USD","contractSize":125,"marginAsset":"TEST"},
            {"symbol":"BROKEN","quoteAsset":"USD","contractSize":0,"marginAsset":"TEST"}
        ]}"#;
        let list = serde_json::from_str::<CoinSpecs>(json).unwrap().contracts();
        assert_eq!(list["TESTUSD_PERP"].payoff.amount(3., true), Some(10.5));
        assert_eq!(list["TESTUSD_260625"].payoff.amount(3., false), Some(-375.));
        assert!(!list.contains_key("BROKEN"));
    }

    #[tokio::test]
    #[ignore = "anonymous public contract specifications"]
    async fn public_derivative_catalog() {
        let list = coin_specs().await.unwrap();
        let btc = &list["BTCUSD_PERP"];
        assert_eq!(btc.settle, "BTC");
        assert!(matches!(btc.payoff,Payoff::Inverse{usd_per_unit} if usd_per_unit>0.));
        println!("Binance: {} inverse specifications", list.len());
    }

    // The example in Binance's signed-endpoint docs.
    #[test]
    fn signs_like_the_docs() {
        let secret = "NhqPtmdSJYdKjVHjA7PZj4Mge3R5YNiP1e3UZjInClVN65XAbvqqM6A7H5fATj0j";
        let payload = "symbol=LTCBTC&side=BUY&type=LIMIT&timeInForce=GTC&quantity=1&price=0.1&recvWindow=5000&timestamp=1499827319559";
        assert_eq!(
            sign::hex(sign::hmac_sha256(secret, payload).as_ref()),
            "c8db56825ae71d6d79447849e617115f4a920fa2acdcab2b053c4b2838bd6b71"
        );
    }

    #[test]
    fn futures_sizes_count_the_base() {
        assert_eq!(base("BTCUSDT", "USDT"), "BTC");
        assert_eq!(base("ETHUSDC_250926", "USDC"), "ETH");
        assert_eq!(base("1000PEPEUSDT", "USDT"), "1000PEPE");
    }
}
