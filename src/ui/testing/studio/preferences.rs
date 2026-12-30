//! Display, privacy, localization and status bar preferences.
use super::*;

impl Studio {
    pub(super) fn preferences(&mut self) {
        self.populate(true);
        for (width, height) in [(760., 600.), (680., 480.)] {
            let (window, _) = self.open(Kind::Settings, width, height, |app, w, cx| {
                cx.new(|cx| ui::settings::SettingsView::new(app, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(window, 720);
            for page in ["general", "menu-bar", "market-data", "accounts", "guide"] {
                self.cx
                    .update_window(window, |_, w, cx| w.click(format!("settings-page-{page}"), cx))
                    .unwrap();
                self.cx.run_until_parked();
                if width > 700. && self.motion && page != "general" {
                    for frame in 0..=39 {
                        self.shoot(window, &format!("{page}-turn-{frame:03}"));
                        self.frame(window, 16);
                    }
                }
                self.frame(window, 680);
                self.matrix(window, &format!("prefs-{width}-{page}"));
                self.theme(Locale::ZhCn, true);
                if page == "menu-bar" {
                    for scale in [Some(crate::model::WatchScale::One), None] {
                        self.cx
                            .update_window(window, |_, w, cx| {
                                use gpui_kit::test::TestQueryExt as _;
                                w.render_frame(cx);
                                let label = scale.map_or_else(
                                    || t!("settings.display.off").to_string(),
                                    |s| s.label(),
                                );
                                let at = w.find_by_label(&label).bounds().center();
                                w.pointer_down(at, MouseButton::Left, cx);
                                w.pointer_up(at, MouseButton::Left, cx);
                            })
                            .unwrap();
                        self.frame(window, 540);
                        assert_eq!(self.app.shared().model().settings.watch_scale, scale);
                        if scale.is_some() {
                            self.matrix(window, &format!("candles-{width}"));
                            self.theme(Locale::ZhCn, true);
                        }
                    }
                }
                if page == "market-data" || (page == "accounts" && !crate::app::PREVIEW) {
                    self.cx
                        .update_window(window, |_, w, cx| w.click("source-details", cx))
                        .unwrap();
                    self.frame(window, 64);
                    self.shoot(window, &format!("received-{width}-{page}"));
                    self.cx
                        .update_window(window, |_, w, cx| w.click("source-details", cx))
                        .unwrap();
                }
                if page == "guide" {
                    for i in 1..=5usize {
                        self.cx
                            .update_window(window, |_, w, cx| w.click(("guide-tab", i), cx))
                            .unwrap();
                        self.frame(window, 180);
                        self.shoot(window, &format!("controls-{width}-{i}"));
                    }
                    self.reference(window, width);
                }
            }
            self.cx
                .update_window(window, |_, w, cx| {
                    let c = w.find("settings-seal").bounds().center();
                    w.pointer_down(c, MouseButton::Left, cx);
                    let to = c + point(px(35.), px(-15.));
                    w.pointer_move(to, Some(MouseButton::Left), cx);
                    w.pointer_up(to, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(window, 64);
            self.shoot(window, &format!("seal-{width}"));
            for page in ["market-data", "accounts", "general", "guide"] {
                self.cx
                    .update_window(window, |_, w, cx| w.click(format!("settings-page-{page}"), cx))
                    .unwrap();
                self.frame(window, 78);
            }
            self.cx
                .update_window(window, |_, w, cx| w.click("settings-page-menu-bar", cx))
                .unwrap();
            self.frame(window, 720);
            if width > 700. {
                self.cx
                    .update_window(window, |_, w, cx| w.click("display-show-change", cx))
                    .unwrap();
                self.frame(window, 410);
                assert!(self.app.shared().model().settings.show_change);
                self.shoot(window, "prefs-change");
                self.cx.update_window(window, |_, w, cx| w.click("cover-balances", cx)).unwrap();
                self.frame(window, 520);
                assert!(self.app.shared().model().settings.cover_balances);
                self.shoot(window, "prefs-covered");
            }
            self.close(window);
        }
    }

    pub(super) fn cover(&mut self) {
        self.populate(true);
        {
            let mut model = self.app.shared().model();
            model.settings.cover_balances = true;
            model.settings.holdings_in_bar = true;
        }
        let compact = crate::bar::view(&self.app);
        assert_eq!(compact.ticker.unwrap().price, "••••");
        let menu = compact.holdings.unwrap();
        assert!(menu.assets.is_empty() && menu.accounts.is_empty() && menu.day.is_none());
        let (window, _) = self.open(
            Kind::Glance,
            ui::glance::WIDTH,
            ui::glance::height(&self.app),
            |app, w, cx| cx.new(|cx| ui::glance::Glance::new(app, w, cx)),
        );
        self.theme(Locale::ZhCn, true);
        self.frame(window, 800);
        self.shoot(window, "protected");
        self.cx
            .update_window(window, |_, w, cx| {
                assert!(w.try_find("quick-holdings").is_none());
                voice::amount(w, false);
                w.key_down("v", false, cx);
            })
            .unwrap();
        self.frame(window, 70);
        self.shoot(window, "reveal");
        self.cx
            .update_window(window, |_, w, cx| {
                assert!(w.try_find("peek-cover").is_some() && w.try_find("brief-total").is_some());
                voice::amount(w, true);
                w.key_up("v", cx);
            })
            .unwrap();
        self.frame(window, 16);
        let where_pressed = self
            .cx
            .update_window(window, |_, w, cx| {
                voice::amount(w, false);
                let point = w.find("quick-shield").bounds().center();
                w.pointer_down(point, MouseButton::Left, cx);
                point
            })
            .unwrap();
        self.frame(window, 50);
        self.shoot(window, "reveal-mouse");
        self.cx
            .update_window(window, |_, w, cx| {
                assert!(w.try_find("peek-cover").is_some());
                voice::amount(w, true);
                w.pointer_up(where_pressed, MouseButton::Left, cx);
            })
            .unwrap();
        self.frame(window, 16);
        self.shoot(window, "covered-again");
        self.cx
            .update_window(window, |_, w, _| {
                voice::amount(w, false);
                assert!(
                    w.try_find("quick-shield").is_some() && w.try_find("brief-total").is_none()
                );
            })
            .unwrap();
        // A quick click can complete strictly between two frames. It
        // must not leave the unmasked view waiting for another mouse-up.
        self.cx
            .update_window(window, |_, w, cx| {
                w.pointer_down(where_pressed, MouseButton::Left, cx);
                w.pointer_up(where_pressed, MouseButton::Left, cx);
            })
            .unwrap();
        self.frame(window, 18);
        self.cx.update_window(window, |_, w, _| voice::amount(w, false)).unwrap();
        self.close(window);
        let (window, _) = self.open(
            Kind::Search,
            ui::workspace::palette::WIDTH,
            ui::workspace::palette::HEIGHT,
            |app, w, cx| cx.new(|cx| ui::workspace::palette::SearchWindow::new(app, w, cx)),
        );
        for language in [Locale::ZhCn, Locale::En, Locale::Ja] {
            self.theme(language, false);
            self.frame(window, 700);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.render_frame(cx);
                    voice::amount(w, false)
                })
                .unwrap();
        }
        self.shoot(window, "find-covered");
        self.close(window);
        let (window, _) = self.open(Kind::Workspace, 1200., 760., |app, w, cx| {
            cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Market, w, cx))
        });
        for (locale, dark) in [(Locale::En, false), (Locale::Ja, true), (Locale::ZhCn, false)] {
            self.theme(locale, dark);
            self.frame(window, 840);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.render_frame(cx);
                    assert!(w.try_find("row-portfolio").is_some());
                    voice::amount(w, false);
                })
                .unwrap();
        }
        self.shoot(window, "side-covered");
        self.close(window);
    }

    pub(super) fn display_options(&mut self) {
        use crate::ui::theme::DisplayOptions;
        self.populate(true);
        let (window, stage) = self.glass_panel();
        self.place(&stage, Desktop::White);
        self.theme(Locale::ZhCn, true);
        let previous = self.cx.update(|cx| DisplayOptions::current(cx));
        let reduced = DisplayOptions { reduce_motion: true, solid: true, contrast: true };
        self.cx.update(|cx| reduced.install(&self.app, cx));
        self.frame(window, 2);
        self.frame(window, 5);
        let still = self.cx.capture_screenshot(window).unwrap();
        assert_eq!(self.frame(window, 26), 0, "reduced motion must leave no recurring callbacks");
        self.shoot(window, "reduce-zh-dark");
        self.place(&stage, Desktop::Black);
        self.frame(window, 23);
        let black = self.cx.capture_screenshot(window).unwrap();
        assert!(still == black, "a solid window must not depend on the simulated desktop");
        self.theme(Locale::En, false);
        self.frame(window, 16);
        self.shoot(window, "reduce-en-light");
        self.cx.update(|cx| previous.install(&self.app, cx));
        self.cx.update_window(window, |_, w, cx| w.press("down", cx)).unwrap();
        let moving = self.frame(window, 18);
        assert!(moving > 0, "subsequent transitions should animate again");
        self.frame(window, 740);
        self.frame(window, 17);
        assert_eq!(self.frame(window, 17), 0, "settled views should request no recurring callback");
        self.close(window);
    }
}
