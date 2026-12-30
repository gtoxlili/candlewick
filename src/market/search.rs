//! A prefix scopes one lookup. Equally good matches use a stable source
//! order independent of request completion, accounts and the watchlist.

use super::{Candidate, Instrument, ProviderId, Search, crypto, dexscreener};

#[derive(Clone, Copy)]
pub(crate) struct Lookup<'a> {
    pub term: &'a str,
    source: Option<ProviderId>,
}

impl<'a> Lookup<'a> {
    pub fn parse(input: &'a str) -> Self {
        let term = input.trim();
        if let Some((key, text)) = term.split_once([':', '：']) {
            let key = key.trim();
            let source = ProviderId::ALL.into_iter().find(|id| {
                key.eq_ignore_ascii_case(id.key())
                    || key.eq_ignore_ascii_case(id.name())
                    || (*id == ProviderId::DexScreener && key.eq_ignore_ascii_case("dex"))
            });
            if source.is_some() {
                return Self { term: text.trim(), source };
            }
        }
        Self { term, source: None }
    }

    fn includes(self, provider: ProviderId) -> bool {
        self.source.is_none_or(|id| id == provider)
    }

    pub fn sources(self) -> impl Iterator<Item = ProviderId> {
        ProviderId::ALL.into_iter().filter(move |&p| !self.term.is_empty() && self.includes(p))
    }

    pub async fn fetch(self, provider: ProviderId) -> Search {
        let mut term = self.term;
        // A full pool ID must match that chain and that exact address.
        // A token name or contract address can still return several pools.
        let pool = if self.source == Some(ProviderId::DexScreener) {
            dexscreener::parse(term)
        } else {
            None
        };
        if let Some((_, address)) = &pool {
            term = address;
        }
        let exact = if self.source == Some(ProviderId::Eastmoney) {
            provider.provider().bare(term)
        } else {
            None
        };
        if let Some(item) = &exact {
            term = &item.base;
        }
        let mut reply = provider.provider().search(term).await;
        if let Some(symbol) = pool
            .map(|(chain, address)| format!("{chain}/{address}"))
            .or_else(|| exact.map(|i| i.symbol))
        {
            reply.candidates.retain(|c| c.instrument.symbol == symbol);
        }
        reply
    }

    pub fn matches(self, item: &Instrument) -> bool {
        if !self.includes(item.provider) {
            return false;
        }
        if self.term.is_empty() {
            return true;
        }
        if self.source == Some(ProviderId::DexScreener)
            && let Some((chain, address)) = dexscreener::parse(self.term)
        {
            return item.symbol == format!("{chain}/{address}");
        }
        if item.provider.is_exchange() {
            let key = crypto::pair_key(self.term);
            if !key.is_empty() && format!("{}{}", item.base, item.quote).contains(&key) {
                return true;
            }
        }
        let query = self.term.to_lowercase();
        [&item.base, &item.symbol, &item.pair_label()]
            .into_iter()
            .chain(item.name.as_ref())
            .any(|s| s.to_lowercase().contains(&query))
    }

    /// Keep exact markets together across venues before moving on to
    /// other quote currencies and prefixes. Preserve provider order for
    /// equally good matches (including pool liquidity).
    pub fn rank(self, candidates: &mut [Candidate]) {
        let key = crypto::pair_key(self.term);
        candidates.sort_by_cached_key(|c| {
            let item = &c.instrument;
            let source = item.provider;
            let grade = if source.is_exchange() {
                if item.symbol.eq_ignore_ascii_case(self.term)
                    || key.strip_prefix(&item.base) == Some(item.quote.as_str())
                {
                    0
                } else if item.base == key {
                    crypto::quote_rank(&item.quote)
                } else {
                    usize::MAX
                }
            } else if item.symbol.eq_ignore_ascii_case(self.term)
                || (source != ProviderId::DexScreener && item.base.eq_ignore_ascii_case(self.term))
            {
                0
            } else {
                usize::MAX
            };
            (c.manual, grade, source)
        });
    }
}

pub async fn search(input: &str) -> Search {
    let query = Lookup::parse(input);
    let searches = query.sources().map(|provider| query.fetch(provider));
    let mut all = Search::default();
    for found in futures_util::future::join_all(searches).await {
        all.candidates.extend(found.candidates);
        all.notes.extend(found.notes);
    }
    query.rank(&mut all.candidates);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProviderId::*;

    #[test]
    fn source_prefix_limits_remote_and_local_results_including_case_sensitive_pools() {
        assert_eq!(Lookup::parse("BTC").sources().collect::<Vec<_>>(), ProviderId::ALL);
        for source in ProviderId::ALL {
            let query = format!("  {} ： BTC ", source.key().to_uppercase());
            let query = Lookup::parse(&query);
            assert_eq!(query.term, "BTC");
            assert_eq!(query.sources().collect::<Vec<_>>(), [source]);
        }
        let binance = Binance.provider().usdt_pair("BTC").unwrap();
        let okx = Okx.provider().usdt_pair("BTC").unwrap();
        for text in ["okx:BTCUSDT", "OKX:BTC-USDT", "okx:btc/usdt", "okx:"] {
            let query = Lookup::parse(text);
            assert!(query.matches(&okx));
            assert!(!query.matches(&binance));
        }
        assert_eq!(Lookup::parse("okx:").sources().count(), 0);
        let pool = DexScreener.provider().bare("solana/AaAbB").unwrap();
        assert!(Lookup::parse("dex:Solana/AaAbB").matches(&pool));
        assert!(!Lookup::parse("dexscreener:solana/aaabb").matches(&pool));
        assert!(!Lookup::parse("dex:base/AaAbB").matches(&pool));
    }

    #[test]
    fn listings_interleave_by_pair_before_prefixes_and_unverified_guesses() {
        let spot = |source: ProviderId, symbol: &str, manual| Candidate {
            instrument: source.provider().bare(symbol).unwrap(),
            liquidity: None,
            manual,
        };
        let candidates = vec![
            spot(Okx, "BTC-USDC", false),
            spot(Okx, "BTCD-USDT", false),
            spot(Binance, "BTCUSDC", false),
            spot(Binance, "BTCUSDT", false),
            spot(Bybit, "BTCUSDT", true),
            spot(Okx, "BTC-USDT", false),
        ];
        for rev in [true, false] {
            let mut results = candidates.clone();
            if rev {
                results.reverse();
            }
            Lookup::parse("btc").rank(&mut results);
            let ids: Vec<_> = results.iter().map(|c| c.instrument.id()).collect();
            assert_eq!(
                ids,
                [
                    "binance:BTCUSDT",
                    "okx:BTC-USDT",
                    "binance:BTCUSDC",
                    "okx:BTC-USDC",
                    "okx:BTCD-USDT",
                    "bybit:BTCUSDT"
                ]
            );
        }
    }
}
