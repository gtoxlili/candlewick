//! Finding a pair: a ranked match over the exchange's list of pairs, loaded
//! on first use and kept while the workspace is open.

use std::{
    future::Future,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use super::{Exchange, inverse};
use crate::{
    market::{Candidate, Error, ProviderId, Search},
    model::Instrument,
};

/// A spot pair being traded.
pub struct Pair {
    pub symbol: String,
    pub base: String,
    pub quote: String,
    /// Decimals of the tick size.
    pub decimals: u8,
    /// Base and quote run together, as people type them: `BTCUSDT`.
    key: String,
}

impl Pair {
    /// `tick` is the tick size as the exchange writes it, e.g. `"0.01"`.
    pub fn new(symbol: String, base: String, quote: String, tick: &str) -> Self {
        let key = format!("{base}{quote}");
        Self { symbol, base, quote, decimals: tick_decimals(tick), key }
    }

    fn instrument(&self, provider: ProviderId) -> Instrument {
        Instrument {
            provider,
            symbol: self.symbol.clone(),
            base: self.base.clone(),
            quote: self.quote.clone(),
            name: None,
            decimals: Some(self.decimals),
            pinned: false,
            venue: None,
        }
    }
}

/// `"0.01000000"` → 2, `"1"` → 0
fn tick_decimals(tick: &str) -> u8 {
    let fraction = tick.split_once('.').map_or("", |(_, fraction)| fraction);
    fraction.trim_end_matches('0').len() as u8
}

/// Listings change rarely; one download serves searches for this long.
const TTL: Duration = Duration::from_secs(30 * 60);

/// One exchange's list of pairs.
struct Cache {
    list: Mutex<Option<(Instant, Arc<Vec<Pair>>)>>,
    /// Moves on when the list is dropped, so a download still running then
    /// doesn't fill it again for nobody.
    generation: AtomicU64,
    /// One download at a time: searches typed meanwhile wait for it.
    download: tokio::sync::Mutex<()>,
}

impl Cache {
    const fn new() -> Self {
        Self {
            list: Mutex::new(None),
            generation: AtomicU64::new(0),
            download: tokio::sync::Mutex::const_new(()),
        }
    }

    fn of(provider: ProviderId) -> &'static Self {
        static CACHES: [Cache; ProviderId::EXCHANGES.len()] =
            [const { Cache::new() }; ProviderId::EXCHANGES.len()];
        let index = ProviderId::EXCHANGES.iter().position(|&p| p == provider);
        &CACHES[index.expect("a crypto exchange")]
    }

    fn cached(&self) -> Option<Arc<Vec<Pair>>> {
        let list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        list.as_ref().filter(|(at, _)| at.elapsed() < TTL).map(|(_, list)| list.clone())
    }

    async fn get<F: Future<Output = Result<Vec<Pair>, Error>>>(
        &self,
        download: impl FnOnce() -> F,
    ) -> Result<Arc<Vec<Pair>>, Error> {
        if let Some(list) = self.cached() {
            return Ok(list);
        }
        let _download = self.download.lock().await;
        if let Some(list) = self.cached() {
            return Ok(list);
        }
        let generation = self.generation.load(Ordering::Acquire);
        let list = Arc::new(download().await?);
        let mut cached = self.list.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.load(Ordering::Acquire) == generation {
            *cached = Some((Instant::now(), list.clone()));
        }
        Ok(list)
    }

    fn drop_list(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        *self.list.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub fn drop_cache(provider: ProviderId) {
    Cache::of(provider).drop_list();
}

/// An exact listing retains its units and tick size when /market follows
/// /search. A cold lookup must not substitute a different market or spelling.
pub(super) fn from_symbol<E: Exchange>(symbol: &str) -> Option<Instrument> {
    if let Some(list) = Cache::of(E::ID).cached()
        && let Some(pair) = list.iter().find(|p| p.symbol == symbol)
    {
        return Some(pair.instrument(E::ID));
    }
    parse_pair::<E>(symbol).filter(|item| item.symbol == symbol)
}

const LIMIT: usize = 8;
const QUOTE_RANK: [&str; 6] = ["USDT", "USDC", "FDUSD", "BTC", "ETH", "BNB"];

pub(crate) fn quote_rank(quote: &str) -> usize {
    QUOTE_RANK.iter().position(|q| *q == quote).unwrap_or(QUOTE_RANK.len())
}

pub async fn search<E: Exchange>(query: &str) -> Search {
    // Never load three directories for an address or a qualified stock code.
    let key = normalize(query.trim_start_matches('~'));
    if key.chars().count() > 32 || !key.chars().all(char::is_alphanumeric) {
        return Search::default();
    }
    match Cache::of(E::ID).get(E::pairs).await {
        Ok(list) => Search {
            candidates: instruments(&list, query, E::ID)
                .into_iter()
                .map(|instrument| Candidate { instrument, manual: false, liquidity: None })
                .collect(),
            notes: Vec::new(),
        },
        Err(e) => {
            log::warn!("cannot load {} pairs: {e}", E::ID.key());
            Search {
                candidates: fallback::<E>(query)
                    .map(|instrument| Candidate { instrument, manual: true, liquidity: None })
                    .into_iter()
                    .collect(),
                notes: vec![t!("error.pairListFailed", source = E::ID.name())],
            }
        }
    }
}

/// An explicit reciprocal ID always keeps its direction. For typed pairs
/// prefer the direct listing. A bare ticker keeps its usual ranking.
fn instruments(list: &[Pair], query: &str, provider: ProviderId) -> Vec<Instrument> {
    if let Some((base, quote)) = inverse::split(&query.to_uppercase()) {
        return list
            .iter()
            .find(|p| p.quote == base && p.base == quote)
            .map(|_| inverted(provider, base, quote))
            .into_iter()
            .collect();
    }
    let key = normalize(query);
    let ranked = rank(list, &key);
    let reversed = if let Some((base, quote)) = query.split_once(['/', '-', '_']) {
        let (base, quote) = (normalize(base), normalize(quote));
        if let Some(direct) = list.iter().find(|p| p.base == base && p.quote == quote) {
            return vec![direct.instrument(provider)];
        }
        list.iter().find(|p| p.base == quote && p.quote == base)
    } else if ranked.iter().any(|p| p.base == key || p.key == key) {
        None
    } else {
        list.iter().find(|p| key.strip_prefix(&p.quote) == Some(&p.base))
    };
    if let Some(pair) = reversed {
        return vec![inverted(provider, &pair.quote, &pair.base)];
    }
    ranked.into_iter().map(|pair| pair.instrument(provider)).collect()
}

fn inverted(provider: ProviderId, base: &str, quote: &str) -> Instrument {
    let mut view = Instrument::bare(provider, &inverse::symbol(base, quote));
    view.base = base.to_owned();
    view.quote = quote.to_owned();
    view
}

/// These three liquid markets exist on all supported exchanges. Without
/// listings, don't send a made-up BTCETH symbol to the socket.
fn fallback<E: Exchange>(query: &str) -> Option<Instrument> {
    if let Some((base, quote)) = inverse::split(&query.to_uppercase()) {
        return Some(inverted(E::ID, base, quote));
    }
    match normalize(query).as_str() {
        "BTC" => parse_pair::<E>("BTC/USDT"),
        "ETH" => parse_pair::<E>("ETH/USDT"),
        "BTCETH" => Some(inverted(E::ID, "BTC", "ETH")),
        _ => parse_pair::<E>(query),
    }
}

/// Exact base or pair first, then prefixes; within each, the common quotes.
fn rank<'a>(pairs: &'a [Pair], query: &str) -> Vec<&'a Pair> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<(usize, &Pair)> = pairs
        .iter()
        .filter_map(|pair| {
            let matched = if pair.base == query || pair.key == query {
                0
            } else if pair.base.starts_with(query) {
                1
            } else if pair.key.starts_with(query) {
                2
            } else {
                return None;
            };
            let quote = quote_rank(&pair.quote);
            Some((matched * 100 + quote, pair))
        })
        .collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.key.cmp(&b.1.key)));
    ranked.into_iter().take(LIMIT).map(|(_, pair)| pair).collect()
}

const MANUAL_QUOTES: [&str; 10] =
    ["FDUSD", "USDT", "USDC", "USD1", "TUSD", "BTC", "ETH", "BNB", "EUR", "TRY"];

/// Without the pair list: `SOL/USDT` (or `-`, `_`), or `SOLUSDT` split at a
/// known quote asset. Decimals stay unknown, so the app picks them by
/// magnitude.
fn parse_pair<E: Exchange>(input: &str) -> Option<Instrument> {
    let raw = input.trim().to_uppercase();
    let (base, quote) = match raw.split_once(['/', '-', '_']) {
        Some((base, quote)) => (normalize(base), normalize(quote)),
        None => {
            let symbol = normalize(&raw);
            let quote =
                MANUAL_QUOTES.iter().find(|q| symbol.ends_with(*q) && symbol.len() > q.len())?;
            (symbol[..symbol.len() - quote.len()].to_owned(), (*quote).to_owned())
        }
    };
    (super::valid_asset(&base) && super::valid_asset(&quote)).then(|| Instrument {
        provider: E::ID,
        symbol: E::symbol(&base, &quote),
        base,
        quote,
        name: None,
        decimals: None,
        pinned: false,
        venue: None,
    })
}

/// Upper case without spaces or the separators people type in pair names.
pub(crate) fn normalize(s: &str) -> String {
    s.trim()
        .to_uppercase()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '/' | '_' | '-'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{binance::Binance, okx::Okx};

    fn pair(base: &str, quote: &str) -> Pair {
        Pair::new(format!("{base}-{quote}"), base.into(), quote.into(), "0.01")
    }

    #[test]
    fn ranks_exact_then_prefix_then_quote() {
        let pairs =
            [pair("SOL", "BTC"), pair("SOLV", "USDT"), pair("SOL", "USDT"), pair("SOL", "USDC")];
        let ranked = |query: &str| -> Vec<String> {
            rank(&pairs, &normalize(query)).iter().map(|p| p.symbol.clone()).collect()
        };
        assert_eq!(ranked("sol"), ["SOL-USDT", "SOL-USDC", "SOL-BTC", "SOLV-USDT"]);
        // Typed as one word or with a separator, the pair itself comes first.
        assert_eq!(ranked("solbtc")[0], "SOL-BTC");
        assert_eq!(ranked("SOL/BTC")[0], "SOL-BTC");
    }

    #[test]
    fn market_lookup_keeps_units_without_a_watchlist() {
        use crate::market::Provider as _;
        for (provider, symbol) in [
            (ProviderId::Binance, "AVAXUSDT"),
            (ProviderId::Bybit, "AVAXUSDT"),
            (ProviderId::Okx, "AVAX-USDT"),
        ] {
            let item = provider.provider().bare(symbol).unwrap();
            assert_eq!(item.symbol, symbol);
            assert_eq!(item.metadata().asset_id, "crypto:AVAX");
            let chart = provider.provider().chart_spec(&item);
            assert_eq!(chart.volume_unit.as_deref(), Some("AVAX"));
            assert_eq!(chart.turnover_unit, "USDT");
        }
        let opaque = Binance.bare("UNKNOWNPAIR").unwrap();
        assert_eq!(opaque.metadata().asset_id, "binance:UNKNOWNPAIR");
        assert_eq!(Binance.chart_spec(&opaque).volume_unit, None);
        assert_eq!(Binance.chart_spec(&opaque).link, None);
    }

    #[test]
    fn manual_pairs_take_the_exchanges_spelling() {
        let sol = parse_pair::<Binance>(" solusdt").unwrap();
        assert_eq!(
            (sol.base.as_str(), sol.quote.as_str(), sol.symbol.as_str()),
            ("SOL", "USDT", "SOLUSDT")
        );
        let aeur = parse_pair::<Okx>("sol/aeur").unwrap();
        assert_eq!((aeur.base.as_str(), aeur.quote.as_str()), ("SOL", "AEUR"));
        assert_eq!(aeur.symbol, "SOL-AEUR");
        assert_eq!(parse_pair::<Okx>("sol-usdt").unwrap().symbol, "SOL-USDT");
        assert!(parse_pair::<Binance>("USDT").is_none());
    }

    #[test]
    fn finds_a_listed_reverse_pair_but_prefers_a_direct_market() {
        let pairs = [pair("ETH", "BTC"), pair("ETH", "USDT"), pair("BTC", "USDT")];
        for query in ["btc/eth", "Btc-Eth", "btceth", " BTC _ ETH ", "~BTC-ETH"] {
            let hits = instruments(&pairs, query, ProviderId::Okx);
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].id(), "okx:~BTC-ETH");
            assert_eq!(hits[0].pair_label(), "BTC/ETH");
            assert_eq!(fallback::<Okx>(query).unwrap().id(), hits[0].id());
        }
        assert_eq!(instruments(&pairs, "btc", ProviderId::Okx)[0].symbol, "BTC-USDT");
        assert_eq!(instruments(&pairs, "eth/btc", ProviderId::Okx)[0].symbol, "ETH-BTC");
        assert!(instruments(&pairs, "btc/foobar", ProviderId::Okx).is_empty());
        assert_eq!(
            instruments(&[pair("ETH", "BTC"), pair("BTC", "ETH")], "btc/eth", ProviderId::Okx)[0]
                .symbol,
            "BTC-ETH"
        );
        assert_eq!(fallback::<Binance>("btc").unwrap().symbol, "BTCUSDT");
        assert_eq!(fallback::<Okx>("ETH").unwrap().symbol, "ETH-USDT");
    }

    #[test]
    fn tick_sizes_give_decimals() {
        assert_eq!(tick_decimals("0.01000000"), 2);
        assert_eq!(tick_decimals("1.00000000"), 0);
        assert_eq!(tick_decimals("0.0000000000001"), 13);
        assert_eq!(tick_decimals("1"), 0);
    }
}
