//! Charts have an independent lifetime from watchlist, holdings and
//! alerts. An obscured chart can release its own work without pausing
//! any other reader, or losing the viewport and drawings.
use super::*;
use crate::model::AccountEpoch;
use gpui_kit::{Subscription, Window};

// Covering the chart for a moment (switching apps, opening a palette)
// should not require a new history request and connection handshake.
const GRACE: Duration = Duration::from_secs(8);

#[derive(Default)]
pub(super) struct Activity {
    pub active: Option<AccountEpoch>,
    parked: bool,
    grace: Option<Task<()>>,
    visibility: Option<Subscription>,
}

impl Activity {
    pub(super) fn visible(&self) -> bool {
        self.active.is_some() && !self.parked && self.grace.is_none()
    }
}

impl ChartModel {
    pub(super) fn observe_activity(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.activity.visibility = Some(cx.observe_window_visibility(w, |model, state, _, cx| {
            model.visibility(state.is_visible(), cx)
        }));
        if !w.is_visible() {
            self.visibility(false, cx);
        }
        let mut control = self.app.shared().control.subscribe();
        self.observers.push(cx.spawn(async move |weak, cx| {
            while control.changed().await.is_ok() {
                if weak
                    .update(cx, |model, cx| {
                        if let Some(item) = &model.target
                            && model.access != Some(control.borrow().access(item.provider))
                        {
                            model.sync_instrument(cx);
                        } else {
                            model.reconcile(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.activity.grace = None;
        if visible {
            self.activity.parked = false;
            self.reconcile(cx);
            self.complete_volume(cx);
        } else if !self.activity.parked {
            let timer = cx.background_executor().timer(GRACE);
            self.activity.grace = Some(cx.spawn(async move |weak, cx| {
                timer.await;
                let _ = weak.update(cx, |this, cx| {
                    this.activity.parked = true;
                    this.reconcile(cx);
                });
            }));
        }
    }

    fn wanted(&self) -> Option<AccountEpoch> {
        if self.activity.parked || self.market.is_none() {
            return None;
        }
        let provider = self.instrument.as_ref()?.provider;
        let control = self.app.shared().control.borrow();
        (control.paused == 0 && control.access(provider).enabled)
            .then(|| control.chart_epoch(provider))
    }

    /// A sleep/wake pair can reach GPUI in one turn. Check the epoch at
    /// delivery too, rather than assuming the wake observer ran first.
    pub(super) fn accepts(&self, generation: u64) -> bool {
        self.generation == generation
            && self.activity.active.is_some()
            && self.activity.active == self.wanted()
    }

    pub(super) fn reconcile(&mut self, cx: &mut Context<Self>) {
        let wanted = self.wanted();
        if self.activity.active == wanted {
            return;
        }
        if self.activity.active.take().is_some() {
            self.tasks.clear();
            self.completion = None;
            self.generation = self.generation.wrapping_add(1);
            self.market_epoch = self.market_epoch.wrapping_add(1);
            self.refreshing.clear();
            self.last_direction = 0;
            if let Some(market) = self.market.as_mut() {
                market.apply(LiveEvent::State { state: FeedState::Offline });
            }
        }
        self.activity.active = wanted;
        if wanted.is_some() {
            let market = self.market.as_mut().expect("chart awaiting a stream");
            market.apply(LiveEvent::State { state: FeedState::Connecting });
            let load = market.reset();
            self.request_history(load, None, PAGE, false, cx);
            self.load_trades(cx);
            self.connect(cx);
            self.start_refresh_timer(cx);
        }
        cx.notify();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        market::ProviderId,
        model::{Settings, Shared},
    };
    use gpui_kit::{AppContext, TestAppContext, WindowVisibility};

    #[test]
    fn brief_cover_keeps_the_feed_long_cover_and_coalesced_sleep_cancel_it() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut test = TestAppContext::single();
        let (shared, _) = Shared::new(
            Settings::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let app = test.update(|cx| App::new(cx, runtime.handle().clone(), shared));
        let cx = test.add_empty_window();
        let view = cx.update(|w, cx| {
            cx.new(|cx| {
                // This invalid ID is rejected before I/O by both Eastmoney
                // endpoints. The actual GPUI tasks and observers still run.
                let item = Instrument::bare(ProviderId::Eastmoney, "no-such-series");
                assert!(item.provider.provider().bare(&item.symbol).is_none());
                let spec = api::chart_spec(&item);
                let market = Market::new(spec.intervals[0]);
                let mut model = ChartModel::with_market(app.clone(), Some(item), spec, market);
                model.observe_activity(w, cx);
                model.reconcile(cx);
                model
            })
        });
        let state = |cx: &gpui_kit::App| {
            let m = view.read(cx);
            (m.activity.parked, m.activity.active.is_some(), m.generation, m.tasks.is_empty())
        };
        cx.run_until_parked();
        assert_eq!(cx.read(state), (false, true, 0, false));
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        cx.executor().advance_clock(GRACE / 2);
        cx.simulate_visibility_change(WindowVisibility::Visible);
        cx.executor().advance_clock(GRACE);
        assert_eq!(cx.read(state), (false, true, 0, false));
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        cx.executor().advance_clock(GRACE + Duration::from_millis(1));
        cx.run_until_parked();
        assert_eq!(cx.read(state), (true, false, 1, true));
        cx.simulate_visibility_change(WindowVisibility::Visible);
        cx.run_until_parked();
        assert_eq!(cx.read(state), (false, true, 1, false));
        app.shared().set_paused(1, true);
        app.shared().set_paused(1, false);
        assert!(!cx.read(|cx| view.read(cx).accepts(1)));
        cx.run_until_parked();
        assert_eq!(cx.read(state), (false, true, 2, false));
        app.shared().set_paused(1, true);
        cx.run_until_parked();
        assert_eq!(cx.read(state), (false, false, 3, true));
    }
}
