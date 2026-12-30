//! Exercise the same marked holding before and after offsetting it with its
//! spot balance. Neither inspecting it nor refreshing it changes the wallet.
use super::*;
use crate::{currency::Currency, portfolio::trial::Start, ui::workspace::Workspace, window::Route};

impl Studio {
    pub(super) fn trial(&mut self) {
        self.populate(true);
        let exchange = ProviderId::Binance;
        self.app.shared().model().settings.currency = Currency::Usd;
        let original = self.app.shared().model().portfolio();
        let target = Start::Position(exchange, "ETHUSDT".into(), false);
        for (width, height) in [(1200., 760.), (880., 560.), (800., 500.), (1540., 920.)] {
            self.theme(Locale::ZhCn, true);
            let route =
                if width == 1200. { Route::Portfolio } else { Route::Trial(target.clone()) };
            let (w, view) = self.open(Kind::Workspace, width, height, move |app, w, cx| {
                cx.new(|cx| Workspace::new(app, route, w, cx))
            });
            let state = |this: &mut Self| this.cx.update(|cx| view.read(cx).trial_state(cx));
            self.frame(w, 810);
            if width == 1200. {
                self.cx.update_window(w, |_, w, cx| w.click("capital-positions", cx)).unwrap();
                self.frame(w, 380);
                self.cx.update_window(w, |_, w, cx| w.click(("position", 1usize), cx)).unwrap();
                self.cx.run_until_parked();
                self.cx
                    .update(|cx| assert_eq!(view.read(cx).route(), &Route::Trial(target.clone())));
                self.frame(w, 700);
                self.shoot(w, "trial-short");
            }
            let (n, r, short) = state(self);
            assert_eq!((n, r), (1, -300));
            assert!((short.unwrap() - 3. * 3412.1 * 0.03).abs() < 1e-6);
            self.cx.update_window(w, |_, w, cx| w.click("trial-similar", cx)).unwrap();
            self.frame(w, 592);
            let (n, r, both) = state(self);
            assert_eq!((n, r), (2, -300));
            let expected = -1.2 * 3412.1 * 0.03;
            assert!((both.unwrap() - expected).abs() < 1e-6);
            self.matrix(w, &format!("trial-{width}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("m", cx);
                    w.press("shift-left", cx);
                })
                .unwrap();
            self.frame(w, 40);
            assert_eq!(state(self).1, 299);
            self.cx.update_window(w, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            for i in 0..=22 {
                self.frame(w, 16);
                if self.motion && width == 1200. {
                    self.shoot(w, &format!("wings-{i:03}"));
                }
            }
            self.shoot(w, &format!("curves-{width}"));
            self.cx.update_window(w, |_, w, cx| w.key_up("space", cx)).unwrap();
            self.frame(w, 550);
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("trial-graph").bounds();
                    let center = b.center();
                    let pos = center + point(b.size.width * (0.433 * 0.9), px(0.));
                    w.pointer_down(center, MouseButton::Left, cx);
                    w.pointer_move(pos, Some(MouseButton::Left), cx);
                    w.pointer_up(pos, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(w, 40);
            let (n, bp, change) = state(self);
            assert_eq!((n, bp, change), (2, 900, None));
            self.shoot(w, &format!("stop-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.click(("trial-range", 1usize), cx);
                    w.press("r", cx);
                })
                .unwrap();
            self.frame(w, 490);
            assert_eq!(state(self).1, 500);
            self.cx.update_window(w, |_, w, cx| w.click("trial-clear", cx)).unwrap();
            self.frame(w, 50);
            assert_eq!(state(self).0, 0);
            if width == 880. {
                self.shoot(w, "trial-none");
            }
            self.cx.update_window(w, |_, w, cx| w.press("escape", cx)).unwrap();
            self.frame(w, 360);
            self.cx.update(|cx| assert_eq!(view.read(cx).route(), &Route::Portfolio));
            if width == 1200. {
                self.cx
                    .update_window(w, |_, w, cx| {
                        assert!(w.try_find(("position", 0usize)).is_some());
                        w.click("price-trial", cx);
                    })
                    .unwrap();
                self.frame(w, 720);
                self.cx.update_window(w, |_, w, cx| w.click("trial-book", cx)).unwrap();
                self.frame(w, 488);
                self.shoot(w, "trial-all");
            }
            self.close(w);
        }
        assert_eq!(self.app.shared().model().portfolio(), original);
        self.theme(Locale::Ja, false);
        let target = Start::Position(ProviderId::Okx, "BTC-USD-SWAP".into(), true);
        let (w, view) = self.open(Kind::Workspace, 1200., 760., move |app, w, cx| {
            cx.new(|cx| Workspace::new(app, Route::Trial(target), w, cx))
        });
        self.frame(w, 680);
        self.cx
            .update_window(w, |_, w, cx| {
                w.click(("trial-range", 4usize), cx);
                w.press("0", cx);
                for _ in 0..40 {
                    w.press("right", cx);
                }
            })
            .unwrap();
        self.frame(w, 500);
        let (n, r, change) = self.cx.update(|cx| view.read(cx).trial_state(cx));
        assert_eq!((n, r), (1, 2000));
        assert!((change.unwrap() - 1400.).abs() < 1e-6);
        self.shoot(w, "trial-inverse");
        self.cx.update_window(w, |_, w, cx| w.click("trial-refresh", cx)).unwrap();
        self.frame(w, 500);
        // Masking on another surface invalidates any retained selection.
        self.app.shared().model().settings.cover_balances = true;
        self.app.notify(Topic::Settings);
        self.cx.run_until_parked();
        assert_eq!(self.cx.update(|cx| view.read(cx).trial_state(cx)).0, 0);
        self.close(w);
    }
}
