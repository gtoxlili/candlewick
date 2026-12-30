//! Opt-in observations from anonymous public endpoints. Main-thread GPUI
//! and actual I/O workers, no native windows, setup flows, account access,
//! external requests for user items, or saved production preferences.

use super::*;
use crate::window::Route;
use ui::workspace::Workspace;

impl Studio {
    fn public_desk(&mut self, route: Route) -> (AnyWindowHandle, Entity<Workspace>) {
        self.open(Kind::Workspace, 1200., 760., move |app, w, cx| {
            cx.new(|cx| Workspace::new(app, route, w, cx))
        })
    }

    pub(super) fn public_markets(&mut self) {
        let settings = crate::app::scope(Settings::first_run());
        let gold = settings.instrument("eastmoney:118.AU9999").unwrap().clone();
        let fund = settings.instrument("eastmoney:150.110022").unwrap().clone();
        let btc = settings.watchlist[0].clone();
        let shared = self.app.shared();
        {
            let mut model = shared.model();
            model.settings = settings;
            shared.publish_instruments(&mut model);
        }
        self.app.set_window_count(5);
        let (desk, _) = self.public_desk(Route::Market);
        let (compare, _) = self.public_desk(Route::Comparison);
        // End the owning handle's scope here. The subscription assertion
        // below must see the same lifetimes as a real click.
        let (chart, chart_view) = {
            let (window, owner) = self.public_desk(Route::chart(btc.clone()));
            (window, owner.downgrade())
        };
        let (nav, _) = self.public_desk(Route::chart(fund));
        let (metal, _) = self.public_desk(Route::chart(gold));
        let streams = [ProviderId::Binance, ProviderId::Eastmoney].map(|id| {
            self.app
                .spawn(id.provider().watch(self.app.clone(), self.app.shared().control.subscribe()))
        });
        let windows = [desk, compare, chart, nav, metal];
        let start = Instant::now();
        let mut received = Duration::ZERO;
        let mut latencies: [Vec<u128>; 2] = Default::default();
        let mut checked = false;
        let mut duplicate = None;
        self.theme(Locale::ZhCn, true);
        loop {
            let frame = Instant::now();
            let delta = start.elapsed().saturating_sub(received);
            received = start.elapsed();
            self.cx.advance_clock(delta);
            self.cx.run_until_parked();
            for window in windows {
                self.cx
                    .update_window(window, |_, w, cx| {
                        w.draw(cx).clear(cx);
                        w.simulate_next_frame(cx);
                    })
                    .unwrap();
            }
            if let Some(twin) = duplicate {
                self.cx
                    .update_window(twin, |_, w, cx| {
                        w.draw(cx).clear(cx);
                        w.simulate_next_frame(cx);
                    })
                    .unwrap();
            }
            latencies[usize::from(duplicate.is_some())].push(frame.elapsed().as_micros());
            if received > Duration::from_millis(1800) && !checked {
                self.shoot(chart, "public-begin");
                self.shoot(compare, "public-compare-first");
                self.cx.update_window(metal, |_, w, cx| w.click("gold-open", cx)).unwrap();
                let (twin, _) = self.public_desk(Route::chart(btc.clone()));
                self.app.set_window_count(6);
                duplicate = Some(twin);
                assert_eq!(self.app.charts().readers(&btc), [2]);
                checked = true;
            }
            if let Some(twin) = duplicate
                && received > Duration::from_secs(7)
            {
                self.shoot(twin, "public-second");
                self.theme(Locale::ZhCn, true);
                self.frame(metal, 25);
                self.shoot(metal, "public-sessions");
                self.cx
                    .update_window(metal, |_, w, cx| {
                        assert!(w.try_find("gold-field").is_some());
                        w.press("up", cx);
                        w.press("m", cx);
                        w.press("enter", cx);
                    })
                    .unwrap();
                self.close(twin);
                duplicate = None;
                self.app.set_window_count(5);
                assert_eq!(self.app.charts().readers(&btc), [1]);
            }
            if received > Duration::from_secs(14) {
                break;
            }
            // Wait for transport while advancing the test clock in
            // proportion to wall time instead of simulating a fast replay.
            let rest = Duration::from_millis(33).saturating_sub(frame.elapsed());
            if !rest.is_zero() {
                std::thread::park_timeout(rest);
            }
        }
        for (i, batch) in latencies.iter_mut().enumerate() {
            batch.sort_unstable();
            if !batch.is_empty() {
                println!(
                    "{} workspaces: {} draw groups, p50={}us p95={}us, excludes readback and transport wait",
                    5 + i,
                    batch.len(),
                    batch[batch.len() / 2],
                    batch[batch.len() * 95 / 100]
                );
            }
        }
        self.shoot(metal, "public-session-peak");
        self.cx.update_window(metal, |_, w, cx| w.press("s", cx)).unwrap();
        self.frame(metal, 80);
        self.settle_chart(metal);
        for (name, w) in
            ["public-market", "public-compare", "public-spot", "public-nav", "public-gold"]
                .into_iter()
                .zip(windows)
        {
            self.shoot(w, name);
        }
        for (tag, window) in [("gold", metal), ("nav", nav)] {
            self.cx.update_window(window, |_, w, cx| w.click("date-axis", cx)).unwrap();
            self.settle_chart(window);
            self.shoot(window, &format!("public-{tag}-calendar"));
        }
        // Several windows are live. A partial draw while settling
        // another window can reuse a cached entity without registering
        // its descendants. Inspect each in the frame just completed.
        for (w, id) in [(compare, "comparison-plot"), (chart, "depth-history")] {
            self.cx
                .update_window(w, |_, w, cx| {
                    w.render_frame(cx);
                    assert!(w.try_find(id).is_some(), "missing {id} in complete live frame");
                })
                .unwrap();
        }
        self.cx.update_window(chart, |_, w, cx| w.press("z", cx)).unwrap();
        self.frame(chart, 310);
        self.shoot(chart, "public-pulses");
        self.cx
            .update_window(chart, |_, w, cx| {
                assert!(w.try_find("exposure-panel").is_some());
                w.press("d", cx);
                w.key_down("space", false, cx);
            })
            .unwrap();
        self.frame(chart, 600);
        self.shoot(chart, "public-pulses-split");
        self.cx
            .update_window(chart, |_, w, cx| {
                w.key_up("space", cx);
                w.press("enter", cx);
            })
            .unwrap();
        self.frame(chart, 612);
        self.shoot(chart, "public-pulses-zoom");
        self.cx.update_window(chart, |_, w, cx| w.press("z", cx)).unwrap();
        self.settle_chart(chart);
        for (kind, w) in [("spot", chart), ("gold", metal), ("nav", nav)] {
            self.cx.update_window(w, |_, w, cx| w.click("data-open", cx)).unwrap();
            self.frame(w, 350);
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("data-sheet").is_some());
                    w.press("shift-up", cx);
                    w.press("shift-up", cx);
                    w.press("shift-up", cx);
                })
                .unwrap();
            self.frame(w, 85);
            self.shoot(w, &format!("public-{kind}-grid"));
            if kind == "gold"
                && self.cx.update_window(w, |_, w, _| w.try_find("sheet-check").is_some()).unwrap()
            {
                let selected = |me: &mut Self| {
                    me.cx.update_window(w, |_, w, cx| w.press(primary!("c"), cx)).unwrap();
                    me.cx.update(|cx| {
                        cx.read_from_clipboard()
                            .and_then(|c| c.text())
                            .expect("gold close selection")
                    })
                };
                let before = selected(self);
                assert_eq!(before.lines().count(), 4);
                self.cx.update_window(w, |_, w, cx| w.press("r", cx)).unwrap();
                self.frame(w, 41);
                self.shoot(w, "public-gold-verifying");
                let deadline = Instant::now() + Duration::from_secs(22);
                while self
                    .cx
                    .update_window(w, |_, w, _| w.try_find("sheet-checking").is_some())
                    .unwrap()
                    && Instant::now() < deadline
                {
                    std::thread::park_timeout(Duration::from_millis(33));
                    self.frame(w, 33);
                }
                self.frame(w, 103);
                self.shoot(w, "public-gold-reports");
                self.cx
                    .update_window(w, |_, w, _| {
                        assert!(
                            w.try_find("sheet-checked").is_some(),
                            "SGE daily volumes or prices unavailable"
                        )
                    })
                    .unwrap();
                assert_eq!(
                    selected(self),
                    before,
                    "report must preserve cell selection and prices"
                );
                self.cx.update_window(w, |_, w, cx| w.press(primary!("a"), cx)).unwrap();
                let all = selected(self);
                for row in all.lines() {
                    let cells = row.split('\t').collect::<Vec<_>>();
                    let price = |i: usize| cells[i].parse::<f64>().unwrap();
                    let vwap = price(7) / price(6);
                    assert!(
                        price(3) <= vwap && vwap <= price(2),
                        "grams or CNY mismatch at {}",
                        cells[0]
                    );
                }
            }
            self.cx.update_window(w, |_, w, cx| w.press("x", cx)).unwrap();
            self.settle_chart(w);
            self.cx.update_window(w, |_, w, cx| w.click("horizon-open", cx)).unwrap();
            self.frame(w, 780);
            self.shoot(w, &format!("public-{kind}-windows"));
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("horizon-sheet").is_some(), "{kind} closes missing");
                    w.press("l", cx);
                    w.key_down("space", false, cx);
                })
                .unwrap();
            self.frame(w, 490);
            self.shoot(w, &format!("public-{kind}-sheet"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.key_up("space", cx);
                    w.press("w", cx);
                })
                .unwrap();
            self.settle_chart(w);
        }
        for (kind, w) in [("spot", chart), ("gold", metal)] {
            self.cx.update_window(w, |_, w, cx| w.click("turnover-open", cx)).unwrap();
            self.frame(w, 710);
            self.frame(w, 23);
            let deadline = Instant::now() + Duration::from_secs(15);
            while self
                .cx
                .update_window(w, |_, w, _| w.try_find("turnover-checking").is_some())
                .unwrap()
                && Instant::now() < deadline
            {
                std::thread::park_timeout(Duration::from_millis(33));
                self.frame(w, 33);
            }
            self.frame(w, 503);
            self.shoot(w, &format!("public-{kind}-turnover"));
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("turnover-plot").is_some());
                    assert!(w.try_find("turnover-total").is_some(), "{kind} total not ready");
                    w.press("h", cx);
                })
                .unwrap();
            self.frame(w, 100);
            self.shoot(w, &format!("public-{kind}-half"));
            self.cx.update_window(w, |_, w, cx| w.press("v", cx)).unwrap();
        }
        let (panel, view) = self.open(
            Kind::Glance,
            ui::glance::WIDTH,
            ui::glance::height(&self.app),
            |app, w, cx| cx.new(|cx| ui::glance::Glance::new(app, w, cx)),
        );
        self.frame(panel, 800);
        self.theme(Locale::ZhCn, true);
        self.frame(panel, 30);
        self.shoot(panel, "public-panel");
        let ready = self
            .cx
            .update_window(panel, |_, w, cx| {
                w.render_frame(cx);
                w.try_find("quick-minute").is_some()
            })
            .unwrap();
        if ready {
            self.cx.update_window(panel, |_, w, cx| w.press("z", cx)).unwrap();
            self.frame(panel, 684);
            self.shoot(panel, "public-minute");
            self.cx
                .update_window(panel, |_, w, cx| {
                    assert!(w.try_find("minute-tape").is_some());
                    w.press("l", cx);
                    w.press("]", cx);
                })
                .unwrap();
            self.frame(panel, 240);
            self.shoot(panel, "public-minute-low");
            self.cx.update_window(panel, |_, w, cx| w.press("escape", cx)).unwrap();
            self.frame(panel, 764);
        }
        for (key, name) in [("d", "public-day"), ("]", "public-week"), ("down", "public-eth")] {
            self.cx.update_window(panel, |_, w, cx| w.press(key, cx)).unwrap();
            self.frame(panel, 120);
            let deadline = Instant::now() + Duration::from_secs(12);
            while self.cx.update(|cx| view.read(cx).rewind_state().is_none())
                && Instant::now() < deadline
            {
                std::thread::park_timeout(Duration::from_millis(32));
                self.frame(panel, 32);
            }
            self.frame(panel, 770);
            self.shoot(panel, name);
            assert!(
                self.cx.update(|cx| view.read(cx).rewind_state().is_some()),
                "public {name} closes unavailable"
            );
            if name == "public-day" {
                self.cx.update_window(panel, |_, w, cx| w.press("l", cx)).unwrap();
                self.frame(panel, 420);
                self.shoot(panel, "public-bookmark-from");
                self.cx
                    .update_window(chart, |_, w, cx| {
                        let route = view.read(cx).selected_chart().unwrap();
                        assert!(matches!(route, Route::Instrument(_, Some(_))));
                        chart_view.update(cx, |desk, cx| desk.navigate(route, w, cx)).unwrap();
                    })
                    .unwrap();
                let deadline = Instant::now() + Duration::from_secs(16);
                while !self
                    .cx
                    .update_window(chart, |_, w, cx| {
                        w.render_frame(cx);
                        w.try_find("bookmark-link").is_some()
                    })
                    .unwrap()
                    && Instant::now() < deadline
                {
                    std::thread::park_timeout(Duration::from_millis(32));
                    self.frame(chart, 32);
                }
                self.settle_chart(chart);
                self.shoot(chart, "public-bookmark-chart");
                self.cx
                    .update_window(chart, |_, w, cx| {
                        w.render_frame(cx);
                        assert!(
                            w.try_find("bookmark-link").is_some(),
                            "cannot resolve public closes"
                        );
                        w.press("g", cx);
                    })
                    .unwrap();
                self.frame(chart, 524);
                self.shoot(chart, "public-bookmark-link");
                self.cx.update_window(chart, |_, w, cx| w.press("escape", cx)).unwrap();
            }
            self.cx.update_window(panel, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            self.frame(panel, 518);
            self.shoot(panel, &format!("{name}-reverse"));
            self.cx.update_window(panel, |_, w, cx| w.key_up("space", cx)).unwrap();
        }
        drop(view);
        self.close(panel);
        for task in streams {
            task.abort();
        }
        let quotes = self.app.shared().model().quotes.len();
        for w in windows {
            self.close(w);
        }
        self.app.set_window_count(0);
        assert!(chart_view.upgrade().is_none());
        assert!(self.app.charts().readers(&btc).is_empty());
        assert_eq!(quotes, 5, "all five fixed public instruments should have prices");
    }
}
impl Studio {
    /// A second-only spot interval closes many times inside the check.
    /// Observe the very same bar first without a final sum, then with one
    /// delivered by the publisher. No stored user symbols or account I/O.
    pub(super) fn settlement(&mut self) {
        use crate::ui::chart::model_state::ChartModel;
        use std::{cell::OnceCell, rc::Rc};
        let btc = Settings::default().watchlist[0].clone();
        let mut charts = Vec::new();
        self.app.set_window_count(2);
        for width in [1200., 1024.] {
            let capture = Rc::new(OnceCell::new());
            let tx = capture.clone();
            let item = btc.clone();
            let (w, _) = self.open(Kind::Workspace, width, 756., move |app, w, cx| {
                let model = cx.new(|cx| ChartModel::new(app.clone(), item, None, w, cx));
                model.update(cx, |m, cx| m.select_interval(1, cx));
                assert!(tx.set(model.clone()).is_ok());
                cx.new(|cx| Workspace::with_chart(app, model, w, cx))
            });
            charts.push((w, capture.get().unwrap().clone()));
        }
        self.theme(Locale::ZhCn, true);
        let start = Instant::now();
        let mut elapsed = Duration::ZERO;
        let mut observed = None;
        let mut result = None;
        while elapsed < Duration::from_secs(35) {
            let tick = Instant::now();
            let dt = start.elapsed().saturating_sub(elapsed);
            elapsed = start.elapsed();
            self.cx.advance_clock(dt);
            self.cx.run_until_parked();
            for (w, _) in &charts {
                self.frame(*w, 0);
            }
            let value = |time: Option<f64>, cx: &gpui_kit::App| {
                let [a, b] = [0, 1].map(|i| {
                    let model = charts[i].1.read(cx);
                    let m = model.market()?;
                    let series = m.current();
                    if m.interval() != 1
                        || !series.ready()
                        || m.feed() != crate::market::FeedState::Live
                    {
                        return None;
                    }
                    let current = series.live()?;
                    assert_eq!(current.turnover.amount(), None);
                    let c = if let Some(t) = time {
                        series.candles().iter().find(|r| r.time == t)?
                    } else {
                        series.candles().last()?
                    };
                    Some((c.time, c.turnover.amount(), c.quantity(), c.low, c.high))
                });
                let (a, b) = (a?, b?);
                (a == b).then_some(a)
            };
            if observed.is_none()
                && let Some((t, None, _, _, _)) = self.cx.update(|cx| value(None, cx))
            {
                observed = Some(t);
                self.shoot(charts[0].0, "volume-public-await");
            }
            if observed.is_some()
                && let Some((t, Some(amount), Some(volume), lo, hi)) =
                    self.cx.update(|cx| value(observed, cx))
            {
                if volume > 0. {
                    let mean = amount / volume;
                    assert!(mean >= lo * (1. - 1e-8) && mean <= hi * (1. + 1e-8));
                }
                result = Some((t, amount, volume));
                break;
            }
            let wait = Duration::from_millis(60).saturating_sub(tick.elapsed());
            if !wait.is_zero() {
                std::thread::park_timeout(wait);
            }
        }
        let w = charts[0].0;
        self.cx.update_window(w, |_, w, cx| w.press("j", cx)).unwrap();
        self.frame(w, 32);
        self.shoot(w, "volume-public-finished");
        assert_eq!(self.app.charts().readers(&btc), [2]);
        for (w, view) in charts {
            drop(view);
            self.close(w);
        }
        self.app.set_window_count(0);
        assert!(self.app.charts().readers(&btc).is_empty());
        let (at, amount, volume) = result
            .unwrap_or_else(|| panic!("No shared completed bar for {observed:?} in {elapsed:?}"));
        println!(
            "Two views shared one chart stream. Closed {at:.0} received {amount} USDT / {volume} BTC after {elapsed:?} from launch."
        );
    }
}
