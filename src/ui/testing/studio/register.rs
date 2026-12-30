//! Start with a chart that is not on the watchlist. Its labelled print
//! may price a draft, never an account or a subscription.
use super::*;
use crate::{api, manual::Input};

impl Studio {
    pub(super) fn register(&mut self) {
        self.populate(false);
        self.theme(Locale::ZhCn, true);
        let gold = Settings::first_run().instrument("eastmoney:118.AU9999").unwrap().clone();
        let (w, chart) = self.instrument((880., 560.), gold.clone(), 873.56, 865.66, false);
        self.cx.update_window(w, |_, w, cx| w.press("p", cx)).unwrap();
        self.frame(w, 570);
        for (i, text) in ["金积存", "33.627", "816.84"].iter().enumerate() {
            self.cx
                .update_window(w, |_, w, cx| {
                    if i > 0 {
                        w.press("tab", cx);
                    }
                    w.input(text, cx);
                })
                .unwrap();
            self.frame(w, 20);
        }
        self.matrix(w, "chart-record");
        self.theme(Locale::ZhCn, true);
        self.cx.update_window(w, |_, w, cx| w.click("registration-save", cx)).unwrap();
        self.frame(w, 650);
        self.cx.update(|cx| {
            let chart = chart.read(cx);
            assert!((chart.cost_basis().unwrap() - 816.84).abs() < 1e-9);
            assert_eq!(chart.position().unwrap().0.amount, 33.627);
        });
        let first = {
            let model = self.app.shared().model();
            assert_eq!(model.manual.entries.len(), 1);
            let record = &model.manual.entries[0];
            assert_eq!(record.input.instrument.id(), gold.id());
            assert_eq!(record.input.amount, 33.627);
            assert_eq!(record.input.cost, Some(816.84));
            assert_eq!(record.input.platform, "金积存");
            assert!(model.settings.instrument(&gold.id()).is_none());
            assert!(!model.quotes.contains_key(&gold.id()));
            assert!(model.portfolio().manual_holdings[0].price.is_none());
            record.clone()
        };
        self.cx.update_window(w, |_, w, cx| w.click("chart-holding", cx)).unwrap();
        self.frame(w, 620);
        self.shoot(w, "chart-existing");
        self.cx
            .update_window(w, |_, w, cx| {
                w.input("另一笔", cx);
                w.render_frame(cx);
                w.click(("registration-peer", 0usize), cx);
            })
            .unwrap();
        self.frame(w, 540);
        self.shoot(w, "chart-prior");
        let now = api::replace_manual_holding(
            &self.app,
            &first.id,
            Input { amount: 27., ..first.input.clone() },
        )
        .unwrap();
        self.cx.run_until_parked();
        self.cx
            .update_window(w, |_, w, cx| {
                w.press(primary!("a"), cx);
                w.input("31", cx);
                w.press("enter", cx);
            })
            .unwrap();
        self.cx.run_until_parked();
        self.frame(w, 680);
        self.shoot(w, "chart-conflict");
        self.cx
            .update_window(w, |_, w, _| assert!(w.try_find("registration-problem").is_some()))
            .unwrap();
        assert!(api::edit_manual_holding(&self.app, &first, None).is_err());
        assert_eq!(api::get_manual_holdings(&self.app).unwrap(), [now]);
        self.cx.update_window(w, |_, w, cx| w.press("escape", cx)).unwrap();
        self.frame(w, 540);
        self.shoot(w, "chart-draft");
        self.cx
            .update_window(w, |_, w, _| assert!(w.try_find("registration-existing").is_some()))
            .unwrap();
        self.cx.update_window(w, |_, w, cx| w.click(("registration-peer", 0usize), cx)).unwrap();
        self.frame(w, 520);
        self.cx
            .update_window(w, |_, w, cx| {
                w.press(primary!("a"), cx);
                w.input("30.01", cx);
                w.press("enter", cx);
            })
            .unwrap();
        self.frame(w, 680);
        self.shoot(w, "chart-resaved");
        let entries = api::get_manual_holdings(&self.app).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].input.amount, 30.01);
        self.cx
            .update_window(w, |_, w, cx| {
                assert!(w.try_find("registration-existing").is_some());
                w.click("registration-cancel", cx);
            })
            .unwrap();
        self.frame(w, 580);
        self.cx
            .update_window(w, |_, w, _| {
                assert!(w.try_find("registration-existing").is_none());
            })
            .unwrap();
        self.close(w);
        api::remove_manual_holding(&self.app, &first.id).unwrap();

        self.populate(true);
        let btc = self.app.shared().model().settings.watchlist[0].clone();
        let mut by_id = Vec::new();
        for platform in ["冷钱包", "Cold storage · Personal"] {
            by_id.push(
                api::create_manual_holding(
                    &self.app,
                    Input {
                        instrument: btc.clone(),
                        platform: platform.into(),
                        amount: 0.0025,
                        cost: Some(71_002.55),
                    },
                )
                .unwrap()
                .id,
            );
        }
        let (w, _) = self.instrument((1200., 760.), btc, 84049.95, 83025.45, false);
        self.cx.update_window(w, |_, w, cx| w.click("chart-holding", cx)).unwrap();
        self.frame(w, 510);
        self.matrix(w, "chart-joint");
        self.cx
            .update_window(w, |_, w, cx| {
                w.scroll(
                    ("registration-peer", 1usize),
                    gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-95.))),
                    cx,
                );
            })
            .unwrap();
        self.frame(w, 150);
        self.shoot(w, "chart-accounts");
        self.cx
            .update_window(w, |_, w, _| {
                assert!(w.try_find(("registration-peer", 3usize)).is_some());
            })
            .unwrap();
        self.close(w);
        for id in by_id {
            api::remove_manual_holding(&self.app, &id).unwrap();
        }
        let index = ProviderId::Ths.provider().bare("000001.SH").unwrap();
        let (w, _) = self.instrument((880., 560.), index, 3824., 3801., false);
        self.cx
            .update_window(w, |_, w, cx| {
                assert!(w.try_find("chart-holding").is_none());
                w.press("p", cx)
            })
            .unwrap();
        self.frame(w, 550);
        self.cx
            .update_window(w, |_, w, _| assert!(w.try_find("registration-save").is_none()))
            .unwrap();
        self.close(w);
    }
}
