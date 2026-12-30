//! The editor shares its threshold with both the hot edge and keyboard.
//! Keep the screen scale fixed during the gesture; then inject a quote
//! between the last presented frame and the commit key.
use super::*;
use crate::{alerts::Direction, api, ui::glance::Glance};

impl Studio {
    pub(super) fn aim(&mut self) {
        for (width, height, key) in
            [(440., 687., "wide"), (388., 424., "short"), (440., 546., "medium")]
        {
            self.populate(false);
            let (win, glance) = self
                .open(Kind::Glance, width, height, |a, w, cx| cx.new(|cx| Glance::new(a, w, cx)));
            self.theme(Locale::ZhCn, true);
            self.frame(win, 820);
            let item = self.app.shared().model().settings.watchlist[0].id();
            let target = |s: &mut Self| s.cx.update(|cx| glance.read(cx).aimed(cx));
            let first = self.app.shared().model().quotes[&item];
            self.shoot(win, &format!("aim-ready-{key}"));
            let center = self
                .cx
                .update_window(win, |_, w, cx| {
                    let center = w.find("aim-scale").bounds().center();
                    w.pointer_move(center, None, cx);
                    w.pointer_down(center, MouseButton::Left, cx);
                    center
                })
                .unwrap();
            self.frame(win, 16);
            self.shoot(win, &format!("aim-first-{key}"));
            assert!(
                (target(self).unwrap() - first.open).abs() < 0.011,
                "the centre means the visible reference {key} {center:?} {} vs {:?}",
                first.open,
                target(self)
            );
            let offset = point(px(0.), px(27.));
            let drag_to = center + offset;
            self.cx
                .update_window(win, |_, w, cx| {
                    w.pointer_move(drag_to, Some(MouseButton::Left), cx);
                })
                .unwrap();
            if self.motion && key == "wide" {
                for i in 0..=30 {
                    let pos = center + point(px(0.), px(27. - i as f32 * 2.3));
                    self.cx
                        .update_window(win, |_, w, cx| {
                            w.pointer_move(pos, Some(MouseButton::Left), cx)
                        })
                        .unwrap();
                    self.frame(win, 16);
                    self.shoot(win, &format!("aim-close-{i:03}"));
                }
                self.cx
                    .update_window(win, |_, w, cx| {
                        w.pointer_move(drag_to, Some(MouseButton::Left), cx)
                    })
                    .unwrap();
            }
            let held = target(self).unwrap();
            assert!(held < first.open);
            self.app.shared().model().quotes.get_mut(&item).unwrap().last = first.last + 112.;
            self.app.notify(Topic::Quotes);
            self.cx.run_until_parked();
            self.frame(win, 500);
            self.cx
                .update_window(win, |_, w, cx| w.pointer_up(drag_to, MouseButton::Left, cx))
                .unwrap();
            self.frame(win, 70);
            assert_eq!(target(self), Some(held));
            assert!(api::get_alerts(&self.app).unwrap().is_empty());
            self.matrix(win, &format!("aim-{key}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(win, |_, w, cx| {
                    w.press("shift-up", cx);
                    w.press("]", cx);
                    w.press("r", cx);
                })
                .unwrap();
            self.frame(win, 100);
            let nudged = target(self).unwrap();
            assert!((nudged - held - 0.01).abs() < 1e-7);
            self.cx.update_window(win, |_, w, cx| w.press("h", cx)).unwrap();
            self.frame(win, 35);
            let extremes = first.range.unwrap();
            assert_eq!(
                target(self).unwrap(),
                extremes.high,
                "do not round an exchange high to a different threshold"
            );
            self.cx.update_window(win, |_, w, cx| w.click("aim-low", cx)).unwrap();
            self.frame(win, 35);
            assert_eq!(target(self).unwrap(), extremes.low);
            if key != "short" {
                self.cx.update_window(win, |_, w, cx| w.click("aim-path", cx)).unwrap();
                self.frame(win, 55);
                self.shoot(win, &format!("aim-sampled-{key}"));
                let q = target(self).unwrap();
                let recorded = self.app.shared().model().tape.samples(&item, 0);
                assert!(
                    recorded.iter().any(|s| s.price == q),
                    "use a received value, not an interpolation"
                );
            }
            self.cx.update_window(win, |_, w, cx| w.press("/", cx)).unwrap();
            self.frame(win, 350);
            self.shoot(win, &format!("aim-keys-{key}"));
            self.cx
                .update_window(win, |_, w, cx| {
                    w.press("/", cx);
                    w.press("escape", cx);
                })
                .unwrap();
            self.frame(win, 300);
            assert!(target(self).is_none());
            assert!(api::get_alerts(&self.app).unwrap().is_empty());
            self.cx.update_window(win, |_, w, cx| w.press("a", cx)).unwrap();
            self.frame(win, 500);
            self.cx.update_window(win, |_, w, cx| w.click(("alert-offset", 3usize), cx)).unwrap();
            self.frame(win, 500);
            let intended = target(self).unwrap();
            assert!(intended > first.last + 112.);
            self.shoot(win, &format!("aim-open-{key}"));
            // Price crosses before the next visible frame. It must not
            // silently change the meaning of the confirmation.
            self.app.shared().model().quotes.get_mut(&item).unwrap().last = intended + 20.;
            self.cx.update_window(win, |_, w, cx| w.press("enter", cx)).unwrap();
            self.cx.run_until_parked();
            assert!(
                api::get_alerts(&self.app).unwrap().is_empty(),
                "crossing requires a fresh decision"
            );
            self.app.notify(Topic::Quotes);
            self.cx.run_until_parked();
            self.frame(win, 56);
            self.shoot(win, &format!("aim-cross-{key}"));
            self.cx.update_window(win, |_, w, cx| w.click("alert-add", cx)).unwrap();
            self.cx.run_until_parked();
            self.frame(win, 120);
            let created = api::get_alerts(&self.app).unwrap();
            assert_eq!(created.len(), 1);
            assert_eq!(created[0].direction, Direction::Below);
            assert_eq!(created[0].target, intended);
            assert!(target(self).is_none());
            self.shoot(win, &format!("aim-saved-{key}"));
            self.frame(win, 2300);
            self.cx
                .update_window(win, |_, w, _| assert!(w.try_find("quick-market").is_some()))
                .unwrap();
            self.close(win);
        }
        self.populate(true);
        let watch = self.app.shared().model().settings.watchlist.clone();
        let fund = watch[5].clone();
        let (win, view) = self.open(Kind::Glance, 440., 687., move |a, w, cx| {
            cx.new(|cx| Glance::new(a, w, cx).at_watch(Some(fund.id())))
        });
        self.theme(Locale::ZhCn, true);
        self.frame(win, 740);
        self.cx.update_window(win, |_, w, cx| w.press("a", cx)).unwrap();
        self.frame(win, 510);
        self.cx
            .update_window(win, |_, w, cx| {
                assert!(w.try_find("aim-high").is_none());
                assert!(w.try_find("aim-path").is_none());
                w.press("e", cx);
                w.render_frame(cx);
                w.press(primary!("a"), cx);
                w.input("3.00042", cx);
            })
            .unwrap();
        self.cx.run_until_parked();
        self.frame(win, 140);
        self.shoot(win, "aim-edit-nav");
        assert_eq!(self.cx.update(|cx| view.read(cx).aimed(cx)), Some(3.00042));
        let history = api::get_alerts(&self.app).unwrap();
        self.app.shared().set_paused(1, true);
        self.app.notify(Topic::Quotes);
        self.cx.run_until_parked();
        self.frame(win, 130);
        self.cx.update_window(win, |_, w, cx| w.press("enter", cx)).unwrap();
        self.frame(win, 200);
        self.shoot(win, "aim-offline");
        assert_eq!(api::get_alerts(&self.app).unwrap(), history);
        self.app.shared().set_paused(1, false);
        self.app.notify(Topic::Quotes);
        self.cx.run_until_parked();
        self.frame(win, 150);
        self.cx.update_window(win, |_, w, cx| w.press("enter", cx)).unwrap();
        assert_eq!(
            api::get_alerts(&self.app).unwrap(),
            history,
            "a pre-sleep NAV is not a current quote"
        );
        self.close(win);
        self.app.shared().model().resumed_at = None;
    }
}
