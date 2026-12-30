//! Create and revise crossing rules and keep the original direction.
use super::*;

impl Studio {
    pub(super) fn monitor(&mut self) {
        self.populate(false);
        let (window, _) = self.open(Kind::Workspace, 1120., 720., |app, w, cx| {
            cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Alerts, w, cx))
        });
        self.theme(Locale::ZhCn, true);
        self.frame(window, 720);
        self.shoot(window, "quiet");
        self.cx
            .update_window(window, |_, w, cx| {
                w.click("alert-create", cx);
                w.render_frame(cx);
                w.click(("alert-pick", 1usize), cx);
                w.render_frame(cx);
                let area = w.find("alert-dial").bounds();
                let start = area.center() + point(px(42.), px(1.));
                w.pointer_down(start, MouseButton::Left, cx);
                w.pointer_move(start - point(px(227.), px(1.)), Some(MouseButton::Left), cx);
                w.pointer_up(start - point(px(227.), px(1.)), MouseButton::Left, cx);
            })
            .unwrap();
        self.frame(window, 132);
        self.shoot(window, "aimed");
        assert!(
            crate::api::get_alerts(&self.app).unwrap().is_empty(),
            "dragging alone never commits a target"
        );
        self.cx
            .update_window(window, |_, w, cx| {
                w.click(("alert-offset", 4usize), cx);
            })
            .unwrap();
        self.frame(window, 330);
        self.shoot(window, "composing");
        self.cx.update_window(window, |_, w, cx| w.click("alert-add", cx)).unwrap();
        self.cx.run_until_parked();
        let created = crate::api::get_alerts(&self.app).unwrap();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].instrument.base, "ETH");
        assert!((created[0].target - 3246.06).abs() < 0.01);
        self.frame(window, 650);
        self.shoot(window, "one-gate");
        self.close(window);
        self.populate(true);
        let items = self.app.shared().model().settings.watchlist.clone();
        for (index, target) in
            [(0, 84000.), (0, 85500.), (1, 3150.), (2, 154.), (3, 835.), (4, 4.242), (5, 2.7)]
        {
            api_create(&self.app, items[index].clone(), target);
        }
        let history = items
            .iter()
            .take(4)
            .enumerate()
            .map(|(i, item)| {
                let quote = self.app.shared().model().quotes[&item.id()].last;
                let sign = if i % 2 == 0 { 1. } else { -1. };
                let target = (quote * (1. + sign * 0.02) * 100.).round() / 100.;
                let alert =
                    crate::api::create_alert(&self.app, item.clone(), target, None).unwrap();
                let fired = portfolio::now_ms() - (i * 17_300_828) as f64;
                (
                    alert.id,
                    crate::alerts::Trigger {
                        price: target * (1. + sign * 0.0002),
                        fired_at: fired,
                        source_time: Some(fired - 442.),
                    },
                )
            })
            .collect();
        {
            let shared = self.app.shared();
            let mut model = shared.model();
            model.alerts.fire(&crate::alerts::path(shared), history).unwrap();
            model.settings.watchlist.remove(3);
            shared.publish_instruments(&mut model);
        }
        for (width, height) in [(1200., 760.), (880., 560.)] {
            let (window, _) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Alerts, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            if self.motion && width > 1000. {
                for i in 0..=38 {
                    self.shoot(window, &format!("gate-{i:03}"));
                    self.frame(window, 16);
                }
            } else {
                self.frame(window, 625);
            }
            self.matrix(window, &format!("alerts-{width}"));
            self.theme(Locale::ZhCn, true);
            self.cx.update_window(window, |_, w, cx| w.click("reminders-fired", cx)).unwrap();
            self.frame(window, 240);
            self.shoot(window, &format!("fired-{width}"));
            let id = crate::api::get_alerts(&self.app)
                .unwrap()
                .into_iter()
                .find(|v| v.triggered.is_some())
                .unwrap()
                .id;
            self.cx
                .update_window(window, |_, w, cx| {
                    w.click(gpui_kit::SharedString::from(format!("again-{id}")), cx);
                })
                .unwrap();
            self.cx.run_until_parked();
            self.frame(window, 730);
            assert!(
                crate::api::get_alerts(&self.app)
                    .unwrap()
                    .iter()
                    .any(|v| v.id == id && v.triggered.is_none())
            );
            self.shoot(window, &format!("rearmed-{width}"));
            let remove = gpui_kit::SharedString::from(format!("delete-{id}"));
            self.cx.update_window(window, |_, w, cx| w.click(remove.clone(), cx)).unwrap();
            self.frame(window, 150);
            self.shoot(window, &format!("confirm-{width}"));
            assert!(crate::api::get_alerts(&self.app).unwrap().iter().any(|v| v.id == id));
            self.cx.update_window(window, |_, w, cx| w.click(remove, cx)).unwrap();
            self.cx.run_until_parked();
            assert!(!crate::api::get_alerts(&self.app).unwrap().iter().any(|v| v.id == id));
            self.cx.update_window(window, |_, w, cx| w.click("alert-create", cx)).unwrap();
            self.frame(window, 230);
            self.shoot(window, &format!("create-{width}"));
            self.close(window);
        }
    }
}
