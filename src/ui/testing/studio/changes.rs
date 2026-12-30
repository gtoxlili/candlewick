//! Exercise a valuation in which the exchange's marks, a conversion
//! rate, one quantity and the priced subset all change independently.
use super::*;
use crate::{
    currency::{Currency, Rates, Snapshot},
    manual::Input,
    ui::workspace::Workspace,
    valuation::{Comparison, Mark, Reason},
    window::Route,
};

impl Studio {
    fn account_history(&mut self) {
        self.populate(true);
        let list = self.app.shared().model().settings.watchlist.clone();
        for (i, platform, amount) in [
            (5, "基金账户", 1240.),
            (4, "证券账户", 1000.),
            (3, "黄金积存", 52.35),
            (5, "第二账户", 3500.),
            (6, "证券账户", 8.),
        ] {
            crate::api::create_manual_holding(
                &self.app,
                Input {
                    instrument: list[i].clone(),
                    platform: platform.to_string(),
                    amount,
                    cost: None,
                },
            )
            .unwrap();
        }
        let mut m = self.app.shared().model();
        m.valuations.clear();
        m.settings.currency = Currency::Cny;
        let now = portfolio::now_ms() as u64;
        let rates = |cny, jpy, date: &str| Snapshot {
            date: date.to_owned(),
            usd: Rates { cny, jpy, hkd: 7.79 },
        };
        let fund = m.quotes.remove(&list[5].id()).unwrap();
        m.exchange_rates.snapshot = Some(rates(7.18, 153.4, "2026-11-05"));
        for q in m.quotes.values_mut() {
            q.time.received = (now - 2_220_000) as f64;
        }
        let change = |m: &mut crate::model::Model, amount, price: f64| {
            let account = m.accounts.get_mut(&ProviderId::Binance).unwrap();
            let h = account.holdings.as_mut().unwrap();
            let btc = h.assets.iter_mut().find(|a| a.asset == "BTC").unwrap();
            let diff = price * amount - btc.value.unwrap();
            btc.price = Some(price);
            btc.amount = amount;
            btc.value = Some(amount * price);
            btc.held[0].amount = amount;
            h.total += diff;
        };
        change(&mut m, 0.845, 89_000.);
        m.mark_value(now - 2_200_000);
        change(&mut m, 0.841, 82_300.);
        m.mark_value(now - 1_600_000);
        change(&mut m, 0.841, 84_049.95);
        m.exchange_rates.snapshot = Some(rates(7.12, 154.3, "2026-11-06"));
        let entry = m.manual.entries.iter_mut().find(|h| h.input.instrument == list[3]).unwrap();
        entry.input.amount = 36.7;
        m.quotes.insert(list[5].id(), fund);
        let quote = m.quotes.get_mut(&list[3].id()).unwrap();
        quote.last = 894.55;
        quote.time.received = (now - 12_000) as f64;
        let a = m.valuations.history().pop().unwrap();
        let b = Mark::read(&m, now);
        for currency in Currency::ALL {
            let v = Comparison::between(&a, &b, currency).unwrap();
            assert!(v.partial && v.contracts);
            let (_, amount, partial) = m.valuations.difference(&m.portfolio_in(currency)).unwrap();
            assert!((amount - v.steps.iter().sum::<f64>()).abs() < 1e-7);
            assert_eq!(partial, v.partial);
            assert_eq!(v.rows.iter().filter(|x| x.reason == Reason::PriceArrived).count(), 2);
            let expected = v.values[1] - v.values[0];
            let total: f64 = v.effects.iter().sum();
            assert!((total - expected).abs() < 1e-6);
            assert!(v.effects[0] > 0. && v.effects[2] < 0. && v.effects[3] > 0.);
        }
    }
    pub(super) fn changes(&mut self) {
        self.account_history();
        let (wallet, _) = self.glass_panel();
        self.theme(Locale::ZhCn, true);
        self.cx
            .update_window(wallet, |_, w, cx| {
                w.render_frame(cx);
                w.press("p", cx)
            })
            .unwrap();
        self.frame(wallet, 850);
        self.cx
            .update_window(wallet, |_, w, _| assert!(w.try_find("brief-changes").is_some()))
            .unwrap();
        self.matrix(wallet, "difference");
        self.close(wallet);
        for (width, height) in [(1200., 760.), (880., 560.), (1540., 920.)] {
            let (w, desk) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| Workspace::new(app, Route::Changes(None), w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(w, 830);
            self.matrix(w, &format!("changes-{width}"));
            self.cx
                .update_window(w, |_, w, _| {
                    let head = w.find("changes-head").bounds();
                    for i in 0..3usize {
                        let cells = w.find(("changes-entry", i)).bounds();
                        assert!((cells.left() - head.left()).abs() <= px(1.));
                        assert!(
                            (cells.right() - head.right()).abs() <= px(2.),
                            "row {i} {:?} must match {:?}",
                            cells,
                            head
                        );
                    }
                })
                .unwrap();
            self.theme(Locale::ZhCn, true);
            self.cx.update_window(w, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            for i in 0..=24 {
                self.frame(w, 16);
                if self.motion && width == 1200. {
                    self.shoot(w, &format!("waterfall-{i:03}"));
                }
            }
            self.shoot(w, &format!("steps-{width}"));
            self.cx.update_window(w, |_, w, cx| w.key_up("space", cx)).unwrap();
            self.frame(w, 585);
            for i in 0..4usize {
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.render_frame(cx);
                        w.click(("effect", i), cx);
                        w.render_frame(cx);
                        w.click(("changes-entry", 0usize), cx);
                    })
                    .unwrap();
                self.frame(w, 50);
                self.shoot(w, &format!("step-{width}-{i}"));
            }
            self.cx
                .update_window(w, |_, w, cx| {
                    w.click("changes-JPY", cx);
                    w.render_frame(cx);
                    w.click("changes-earlier", cx);
                    w.render_frame(cx);
                    w.click("changes-all", cx);
                })
                .unwrap();
            self.frame(w, 470);
            self.theme(Locale::Ja, false);
            self.shoot(w, &format!("older-{width}"));
            self.cx.update_window(w, |_, w, cx| w.press(primary!("0"), cx)).unwrap();
            self.frame(w, 32);
            self.cx.update_window(w, |_, w, cx| w.press(primary!("["), cx)).unwrap();
            self.frame(w, 610);
            let at = self.app.shared().model().valuations.history()[0].at;
            self.cx.update(|cx| assert_eq!(desk.read(cx).route(), &Route::Changes(Some(at))));
            self.shoot(w, &format!("older-returned-{width}"));
            self.close(w);
        }
        self.theme(Locale::ZhCn, true);
        let (w, _) = self.open(Kind::Workspace, 1050., 650., |app, w, cx| {
            cx.new(|cx| Workspace::new(app, Route::Portfolio, w, cx))
        });
        self.frame(w, 750);
        self.cx.update_window(w, |_, w, cx| w.click("changes", cx)).unwrap();
        self.frame(w, 750);
        self.cx.update_window(w, |_, w, cx| w.click("changes-erase", cx)).unwrap();
        self.frame(w, 50);
        assert!(self.app.shared().model().valuations.latest().is_some());
        self.cx.update_window(w, |_, w, cx| w.click("changes-erase", cx)).unwrap();
        self.frame(w, 125);
        self.shoot(w, "changes-empty");
        assert!(self.app.shared().model().valuations.latest().is_none());
        self.cx.update_window(w, |_, w, cx| w.click("changes-begin", cx)).unwrap();
        self.frame(w, 610);
        assert!(self.app.shared().model().valuations.latest().is_some());
        self.shoot(w, "changes-zero");
        self.close(w);
    }
}
