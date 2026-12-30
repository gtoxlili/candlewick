//! A short, shared check of the provider's last completed bars. It lives
//! with the chart publisher, so different source identities cannot join
//! even when the ticker text happens to match.

use crate::{
    http,
    market::{Candle, Error},
    model::Instrument,
};
use std::{
    collections::BTreeMap,
    future::Future,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Mutex as AsyncMutex;

pub(crate) const COOLDOWN: Duration = Duration::from_secs(12);

#[derive(Default)]
pub(crate) struct Completed {
    by_interval: Mutex<BTreeMap<u32, Arc<AsyncMutex<Page>>>>,
}

struct Page {
    available: Instant,
    bars: Arc<[Candle]>,
    failures: u32,
}

impl Completed {
    pub(crate) async fn read(&self, item: Instrument, interval: u32) -> Arc<[Candle]> {
        self.get(interval, || async move {
            // One-second candles can close many times between checks.
            let limit = if interval < 60 { 96 } else { 12 };
            item.provider.provider().history(&item, interval, None, limit).await
        })
        .await
    }

    async fn get<F: Future<Output = Result<Vec<Candle>, Error>>>(
        &self,
        interval: u32,
        fetch: impl FnOnce() -> F,
    ) -> Arc<[Candle]> {
        let slot = self
            .by_interval
            .lock()
            .unwrap()
            .entry(interval)
            .or_insert_with(|| {
                Arc::new(AsyncMutex::new(Page {
                    available: Instant::now(),
                    bars: Arc::default(),
                    failures: 0,
                }))
            })
            .clone();
        // No synchronous lock survives this point. Another window asking
        // for this interval waits for this response, not a second request.
        let mut page = slot.lock().await;
        if Instant::now() < page.available {
            return page.bars.clone();
        }
        let (bars, pause) = match fetch().await {
            Ok(mut rows) if rows.windows(2).all(|pair| pair[0].time < pair[1].time) => {
                // Never promote a last row just because our live feed
                // advanced before the provider's REST response arrived.
                rows.pop();
                page.failures = 0;
                (rows.into(), COOLDOWN)
            }
            failure => {
                let server = match failure {
                    Err(Error::Http(http::Error::Throttled(wait))) => wait.unwrap_or(60),
                    Err(error) if error.transient() => 0,
                    _ => 60,
                };
                let delay = (15u64 << page.failures.min(4)).max(server);
                page.failures = page.failures.saturating_add(1);
                (Arc::default(), Duration::from_secs(delay))
            }
        };
        let now = Instant::now();
        page.available = now.checked_add(pause).unwrap_or_else(|| now + Duration::from_secs(86400));
        page.bars = bars;
        page.bars.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn candle(time: f64) -> Candle {
        Candle {
            time,
            open: 1.,
            high: 2.,
            low: 1.,
            close: 2.,
            turnover: crate::market::Turnover::Amount(99.),
            origin: Default::default(),
        }
    }

    #[tokio::test]
    async fn concurrent_windows_share_one_response_and_never_its_forming_tail() {
        let pool = Completed::default();
        let hits = AtomicUsize::new(0);
        let fetch = || async {
            hits.fetch_add(1, Ordering::Relaxed);
            tokio::task::yield_now().await;
            Ok(vec![candle(60.), candle(120.), candle(180.)])
        };
        let (a, b) = tokio::join!(pool.get(60, fetch), pool.get(60, fetch));
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(a.iter().map(|b| b.time).collect::<Vec<_>>(), [60., 120.]);
        assert_eq!(hits.load(Ordering::Relaxed), 1);
        assert_eq!(pool.get(1, fetch).await.len(), 2);
        assert_eq!(hits.load(Ordering::Relaxed), 2);
    }

    #[tokio::test]
    async fn ambiguous_order_and_throttling_keep_a_gap() {
        let pool = Completed::default();
        let unordered = || async { Ok(vec![candle(120.), candle(60.)]) };
        assert!(pool.get(60, unordered).await.is_empty());
        let wait = || async { Err(Error::Http(http::Error::Throttled(Some(180)))) };
        let now = Instant::now();
        assert!(pool.get(1, wait).await.is_empty());
        assert!(pool.get(1, || async { unreachable!() }).await.is_empty());
        let key = pool.by_interval.lock().unwrap()[&1].clone();
        assert!(key.lock().await.available >= now + Duration::from_secs(180));
    }
}
