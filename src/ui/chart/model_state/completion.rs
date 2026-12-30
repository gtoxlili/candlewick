//! A trade closes the local price candle, not the exchange's volume
//! account. Ask for a short tail only when a displayed, clock-aligned
//! series has acquired an unverified last bar. Other series already get
//! regular pages from the session-aware refresh path.
use super::*;
use crate::market::channel::completed::{COOLDOWN, Completed};
use std::{sync::Arc, time::Instant};

pub(super) struct Completion {
    source: Arc<Completed>,
    current: Option<Task<()>>,
    last: Option<Attempt>,
}

struct Attempt {
    candle: (u32, f64),
    at: Instant,
    count: u8,
}

impl Completion {
    pub(super) fn new(source: Arc<Completed>) -> Self {
        Self { source, current: None, last: None }
    }
    fn wait(&self, candle: (u32, f64), now: Instant) -> Option<Duration> {
        if self.current.as_ref().is_some_and(|task| !task.is_ready()) {
            return None;
        }
        // A just-opened bucket may not be present in the provider page yet.
        let mut delay = Duration::from_millis(1500);
        if let Some(last) = &self.last {
            let interval = if last.candle == candle {
                if last.count >= 2 {
                    return None;
                }
                COOLDOWN * 2
            } else {
                COOLDOWN
            };
            delay = delay.max(interval.saturating_sub(now.saturating_duration_since(last.at)));
        }
        Some(delay)
    }
    fn sent(&mut self, candle: (u32, f64), at: Instant) {
        let count = self
            .last
            .as_ref()
            .filter(|a| a.candle == candle)
            .map_or(1, |a| a.count.saturating_add(1));
        self.last = Some(Attempt { candle, at, count });
    }
}

impl ChartModel {
    fn unverified(&self) -> Option<(u32, f64)> {
        if !self.volume.shown() || !self.activity.visible() {
            return None;
        }
        let market = self.market.as_ref()?;
        let series = market.current();
        if market.feed() != FeedState::Live
            || !series.interval().aligned
            || !series.ready()
            || series.loading()
            || series.fault().is_some()
        {
            return None;
        }
        let tail = series.candles().last()?;
        tail.turnover.amount().is_none().then_some((market.interval(), tail.time))
    }

    pub(in crate::ui::chart) fn complete_volume(&mut self, cx: &mut Context<Self>) {
        let Some(candle) = self.unverified() else { return };
        let Some(check) = &mut self.completion else { return };
        let Some(delay) = check.wait(candle, cx.background_executor().now()) else { return };
        let timer = cx.background_executor().timer(delay);
        let (generation, epoch) = (self.generation, self.market_epoch);
        check.current = Some(cx.spawn(async move |weak, cx| {
            timer.await;
            let request = weak.update(cx, |m, cx| {
                let latest = m.unverified()?;
                if !m.accepts(generation) || m.market_epoch != epoch || latest.0 != candle.0 {
                    return None;
                }
                let item = m.instrument.clone()?;
                let check = m.completion.as_mut()?;
                let source = check.source.clone();
                check.sent(latest, cx.background_executor().now());
                Some(ui::run(&m.app, async move { source.read(item, latest.0).await }))
            });
            let Ok(Some(request)) = request else { return };
            let Ok(bars) = request.await else { return };
            if bars.is_empty() {
                return;
            }
            let _ = weak.update(cx, |m, cx| {
                if m.accepts(generation)
                    && m.market_epoch == epoch
                    && m.market
                        .as_mut()
                        .is_some_and(|market| market.confirm_closed(candle.0, &bars))
                {
                    m.sync_analysis_candles();
                    m.viewport_changed(cx);
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_fast_series_is_batched_and_missing_data_does_not_retry_forever() {
        let mut c = Completion::new(Arc::default());
        let now = Instant::now();
        c.sent((1, 50.), now);
        assert!(c.wait((1, 51.), now).unwrap() >= COOLDOWN);
        assert!(c.wait((1, 50.), now).unwrap() > COOLDOWN);
        c.sent((1, 50.), now + COOLDOWN * 2);
        assert!(c.wait((1, 50.), now + COOLDOWN * 5).is_none());
        assert!(c.wait((1, 120.), now + COOLDOWN * 5).is_some());
    }
}
