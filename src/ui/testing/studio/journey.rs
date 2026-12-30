//! Follow a press through the real window coordinator. All windows live
//! in GPUI's isolated platform. No native bar, activation or accounts.
use super::*;
use crate::{
    bar,
    window::{BarAnchor, Route},
};

impl Studio {
    fn enter_bar(&mut self, watch: Option<String>) -> AnyWindowHandle {
        let before = self.cx.update(|cx| cx.windows());
        window::glance(
            &self.app,
            BarAnchor { watch, display: None, center: point(px(990.), px(0.)) },
        )
        .unwrap();
        self.cx.run_until_parked();
        let win = self
            .cx
            .update(|cx| cx.windows())
            .into_iter()
            .find(|w| !before.contains(w))
            .expect("glance window");
        self.cx.simulate_window_scale_factor_change(win, self.scale);
        self.frame(win, 16);
        self.frame(win, 830);
        self.cx.update_window(win, |_, w, _| assert!(w.try_find("glance").is_some())).unwrap();
        win
    }

    fn desk_route(&mut self) -> (AnyWindowHandle, Route) {
        self.cx.run_until_parked();
        self.cx.update(|cx| {
            let (win, owner) = window::latest_workspace(cx).unwrap();
            (win, owner.read(cx).route().clone())
        })
    }

    fn send_from(&mut self, from: AnyWindowHandle, key: &str) {
        self.cx.update_window(from, |_, w, cx| w.press(key, cx)).unwrap();
        self.cx.run_until_parked();
        assert!(!self.cx.update(|cx| cx.windows()).contains(&from), "previous panel closed");
    }

    pub(super) fn journey(&mut self) {
        self.app.connect_scene(&mut self.cx);
        self.theme(Locale::ZhCn, true);
        let epoch = portfolio::now_ms() as u64;
        self.populate(false);
        let id = {
            let mut m = self.app.shared().model();
            m.settings.watch_scale = Some(crate::model::WatchScale::One);
            m.settings.watchlist[1].id()
        };
        let update = |s: &mut Self, ms: u64, last: f64| {
            crate::test_support::set_clock(ms);
            let mut m = s.app.shared().model();
            let q = m.quotes.get_mut(&id).unwrap();
            q.last = last;
            q.time.received = ms as f64;
            let q = *q;
            m.tape.record(&id, q);
            drop(m);
            s.app.notify(Topic::Quotes);
            s.cx.run_until_parked();
            let m = s.app.shared().model();
            let strip = bar::preview(&m).unwrap().wicks.unwrap();
            let pick = strip.hit(strip.width() * 0.5);
            assert_eq!(pick.as_ref(), Some(&id));
            pick
        };
        let start = self.enter_bar(None);
        self.shoot(start, "journey-01-open");
        self.send_from(start, "escape");
        assert!(!self.app.windows_open());
        let prior = self.app.shared().model().tape.last_look();
        assert_eq!(prior, Some(epoch));
        let watch = update(self, epoch + 10_000, 3193.05);
        let second = self.enter_bar(watch);
        self.shoot(second, "journey-02-eth");
        self.send_from(second, "enter");
        let (desk, route) = self.desk_route();
        let Route::Instrument(ref item, Some(bookmark)) = route else {
            panic!("lost receipt in {route:?}")
        };
        assert_eq!(item.id(), id);
        assert_eq!(
            bookmark.observations(),
            [(epoch as i64, 3182.41), ((epoch + 10_000) as i64, 3193.05)]
        );
        self.cx.simulate_window_scale_factor_change(desk, self.scale);
        self.frame(desk, 20);
        self.frame(desk, 720);
        self.shoot(desk, "journey-03-transfer");
        let verify = |s: &mut Self, expected: Option<&str>| {
            s.cx.update_window(desk, |_, w, _| {
                let clock = w.find("source-clock");
                let label = clock.label().unwrap_or_default();
                assert_eq!(label.contains(t!("chart.barQuote")), expected.is_some(), "{label}");
                if w.is_a11y_active() {
                    let hero = w.find("Hero");
                    let value = hero.value().unwrap();
                    assert!(value.starts_with(expected.unwrap_or("—")), "{value}");
                }
                assert!(w.try_find("axis-log").is_none());
            })
            .unwrap();
        };
        verify(self, Some("3,193.05"));
        update(self, epoch + 11_000, 3193.14);
        self.frame(desk, 16);
        verify(self, Some("3,193.14"));
        // A cached quote under a failed subscription cannot fill the
        // header while the detail stream is also unavailable.
        for stale in [true, false] {
            self.app.shared().model().feeds.get_mut(&item.provider).unwrap().stale = stale;
            self.app.notify(Topic::Quotes);
            self.cx.run_until_parked();
            self.frame(desk, 16);
            verify(self, (!stale).then_some("3,193.14"));
        }
        assert_eq!(self.desk_route().1, route);
        self.cx.update_window(desk, |_, w, cx| w.click("row-market", cx)).unwrap();
        self.frame(desk, 710);
        assert_eq!(self.desk_route().1, Route::Market);
        self.shoot(desk, "journey-04-overview");
        self.press(desk, primary!("["));
        assert_eq!(self.desk_route().1, route);
        self.press(desk, primary!("]"));
        assert_eq!(self.desk_route().1, Route::Market);
        for i in 1..=18 {
            update(self, epoch + 10_000 + i * 5000, 3193.05 - (i as f64 * 0.47).sin() * 12.);
        }
        crate::test_support::set_clock(epoch + 101_000);
        let third = self.enter_bar(Some(id.clone()));
        self.send_from(third, "r");
        let (same, route) = self.desk_route();
        assert_eq!(desk, same);
        let Route::Recap(Some(target)) = route else { panic!("lost selected visit") };
        assert_eq!(target.id, id);
        assert_eq!(target.from, epoch + 10_000);
        self.frame(desk, 16);
        self.frame(desk, 821);
        self.shoot(desk, "journey-05-return");
        let last = self.enter_bar(None);
        self.send_from(last, primary!("enter"));
        let (other, _) = self.desk_route();
        assert_ne!(other, desk, "modifier must request a new workspace");
        self.close(other);
        self.close(desk);
        self.search_route();
        self.desk_route_from_panel(&id);
        self.ledger_route();
        assert!(self.cx.update(|cx| cx.windows()).is_empty());
        assert!(!self.app.windows_open());
    }

    fn single_window(&mut self) -> AnyWindowHandle {
        let windows = self.cx.update(|cx| cx.windows());
        assert_eq!(windows.len(), 1);
        let handle = windows[0];
        self.cx.simulate_window_scale_factor_change(handle, self.scale);
        self.theme(Locale::ZhCn, true);
        self.frame(handle, 22);
        self.frame(handle, 812);
        handle
    }

    fn search_route(&mut self) {
        let pick = self.enter_bar(None);
        self.send_from(pick, primary!("k"));
        let search = self.single_window();
        let before = self.app.shared().model().settings.watchlist.clone();
        for _ in 0..2 {
            self.press(search, "down");
            self.press(search, primary!("j"));
        }
        self.frame(search, 500);
        self.shoot(search, "journey-06-search");
        self.send_from(search, primary!("shift-enter"));
        let comparison = self.single_window();
        assert_eq!(self.desk_route().1, Route::Comparison);
        assert_eq!(self.app.shared().model().settings.watchlist, before);
        self.shoot(comparison, "journey-07-comparison");
        self.cx
            .update_window(comparison, |_, w, cx| {
                assert!(
                    w.try_find("comparison-plot").is_some(),
                    "search should use the same recorded clocks as the watchlist"
                );
                w.click(("period", 1usize), cx);
            })
            .unwrap();
        self.frame(comparison, 32);
        self.frame(comparison, 400);
        self.shoot(comparison, "journey-07-history");
        self.cx
            .update_window(comparison, |_, w, _| {
                let issue = w.find("study-issue");
                assert_ne!(issue.label(), Some(t!("study.noMatch")));
            })
            .unwrap();
        self.close(comparison);
    }

    fn desk_route_from_panel(&mut self, id: &str) {
        let pick = self.enter_bar(Some(id.into()));
        self.send_from(pick, "f");
        let desk = self.single_window();
        self.shoot(desk, "journey-08-detached");
        let again = self.enter_bar(Some(id.into()));
        self.send_from(again, "f");
        assert_eq!(self.single_window(), desk);
        self.press(desk, "enter");
        let (chart, route) = self.desk_route();
        assert_ne!(chart, desk);
        assert!(matches!(route,Route::Instrument(item,Some(_)) if item.id()==id));
        self.close(chart);
        self.close(desk);
    }

    fn ledger_route(&mut self) {
        use crate::currency::{Currency, Rates, Snapshot};
        self.populate(true);
        let price_at = portfolio::now_ms() as u64 - 73_625;
        {
            let mut m = self.app.shared().model();
            m.exchange_rates.snapshot = Some(Snapshot {
                date: "2026-11-06".into(),
                usd: Rates { cny: 7.12, jpy: 153., hkd: 7.78 },
            });
            m.settings.currency = Currency::Usd;
            let a = m.accounts.get_mut(&ProviderId::Okx).unwrap();
            let h = a.holdings.as_mut().unwrap();
            let Some(portfolio::Pricing::Market { receipt, .. }) = h.pricing.get_mut("BTC") else {
                panic!("expected a quoted BTC balance")
            };
            *receipt = Some(portfolio::PriceReceipt { at: price_at, live: false, cached: true });
        }
        let glance = self.enter_bar(None);
        self.theme(Locale::ZhCn, true);
        self.press(glance, "p");
        self.frame(glance, 774);
        self.press(glance, "down");
        self.shoot(glance, "journey-09-wallet");
        self.send_from(glance, "enter");
        let holding = self.single_window();
        let chosen = self.desk_route().1;
        assert!(matches!(chosen, Route::Holding(_)));
        self.shoot(holding, "journey-10-position");
        self.cx
            .update_window(holding, |_, w, cx| {
                Self::resize(w, cx, [932., 578.]);
                w.click("view-JPY", cx);
            })
            .unwrap();
        self.frame(holding, 584);
        self.cx
            .update_window(holding, |_, w, cx| {
                let position = w.find(("location", 0usize)).bounds().center();
                w.pointer_move(position, None, cx);
                w.dispatch_event(
                    gpui_kit::PlatformInput::Scroll(gpui_kit::ScrollEvent {
                        position,
                        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-475.))),
                        ..Default::default()
                    }),
                    cx,
                );
            })
            .unwrap();
        self.frame(holding, 345);
        self.shoot(holding, "journey-11-account");
        let top = self
            .cx
            .update_window(holding, |_, w, cx| {
                let top = w.find(("location", 1usize)).bounds().top();
                w.click(("quote-location", 1usize), cx);
                top
            })
            .unwrap();
        self.frame(holding, 720);
        let Route::Instrument(item, Some(mark)) = self.desk_route().1 else {
            panic!("missing valuation mark")
        };
        assert_eq!(item.id(), "okx:BTC-USDT");
        assert_eq!(mark.observations(), [(price_at as i64, 84_049.95); 2]);
        self.shoot(holding, "journey-12-holding-price");
        self.press(holding, primary!("["));
        self.frame(holding, 760);
        assert_eq!(self.desk_route().1, chosen);
        self.cx
            .update_window(holding, |_, w, _| {
                assert_eq!(w.find("view-JPY").checked(), Some(true));
                let new_top = w.find(("location", 1usize)).bounds().top();
                assert!((new_top - top).abs() <= px(1.), "{new_top:?} vs {top:?}");
            })
            .unwrap();
        {
            let model = self.app.shared().model();
            assert!(model.settings.instrument("okx:BTC-USDT").is_none());
            assert_eq!(model.settings.currency, Currency::Usd);
        }
        self.shoot(holding, "journey-13-back");
        self.cx.update_window(holding, |_, w, cx| w.click("row-portfolio", cx)).unwrap();
        self.frame(holding, 764);
        assert_eq!(self.desk_route().1, Route::Portfolio);
        self.press(holding, primary!("["));
        assert_eq!(self.desk_route().1, chosen);
        self.close(holding);
    }
}
