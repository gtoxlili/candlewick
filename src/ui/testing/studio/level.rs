//! Operate the price plane at its actual scale, including a price edit
//! against a quote that changed while the workspace stayed frozen.

use super::*;

impl Studio {
    pub(super) fn level(&mut self) {
        for (name, width, height, full) in [
            ("trio", 1200., 760., false),
            ("new", 884., 545., false),
            ("wide", 1400., 888., true),
            ("small", 800., 500., true),
            ("past", 1040., 630., true),
        ] {
            self.populate(full);
            if name == "new" {
                let mut m = self.app.shared().model();
                m.tape = crate::tape::Tape::new(&m.settings);
            }
            self.theme(Locale::ZhCn, true);
            let (w, desk) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Market, w, cx))
            });
            let read =
                |this: &mut Self| this.cx.update(|cx| desk.read(cx).overview(cx).line_reading());
            let at =
                |this: &mut Self, k| this.cx.update(|cx| desk.read(cx).overview(cx).ruler_point(k));
            self.frame(w, 800);
            if name == "past" {
                self.cx.update_window(w, |_, w, cx| w.press("z", cx)).unwrap();
                self.frame(w, 530);
            }
            self.shoot(w, &format!("line-entry-{name}"));
            self.theme(Locale::ZhCn, true);
            self.frame(w, 32);
            let initial = at(self, 0.);
            if name == "small" {
                self.cx.update_window(w, |_, w, cx| w.click("level-show", cx)).unwrap();
            } else if name == "trio" {
                let hit = at(self, 0.25);
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.pointer_move(hit, None, cx);
                        w.pointer_down(hit, MouseButton::Left, cx)
                    })
                    .unwrap();
            } else {
                self.cx.update_window(w, |_, w, cx| w.press("y", cx)).unwrap();
            }
            if self.motion && name == "trio" {
                for i in 0..24 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("blade-{i:03}"));
                }
            }
            self.frame(w, 430);
            let after = at(self, 0.);
            assert_eq!(after, initial, "zero moved while opening the ruler in {name}");
            let (i, rate, price, counts) = read(self).expect("percentage reference open");
            if name != "past" {
                assert_eq!(i, 0);
                assert_eq!(rate, 1.);
                assert!((price.unwrap() - 83855.7045).abs() < 1e-7);
                assert_eq!(counts, if full { [2, 2, 2, 1] } else { [2, 0, 1, 0] });
            }
            self.matrix(w, &format!("line-{name}"));
            self.theme(Locale::ZhCn, true);
            self.frame(w, 16);
            if name == "new" {
                self.cx.update_window(w, |_, w, cx| w.press("0", cx)).unwrap();
                self.frame(w, 60);
                assert_eq!(read(self).unwrap().1, 0.);
                self.shoot(w, "line-zero");
                self.cx.update_window(w, |_, w, cx| w.press("a", cx)).unwrap();
                self.frame(w, 490);
                self.cx.update_window(w, |_, w, cx| w.press("escape", cx)).unwrap();
                self.frame(w, 520);
                assert!(crate::api::get_alerts(&self.app).unwrap().is_empty());
                assert!(read(self).is_some());
            }
            if name == "wide" {
                self.cx
                    .update_window(w, |_, w, cx| {
                        let b = w.find("level-samples").bounds();
                        w.pointer_move(b.center(), None, cx);
                    })
                    .unwrap();
                self.frame(w, 36);
                self.shoot(w, "line-sample");
                self.cx
                    .update_window(w, |_, w, cx| w.pointer_move(point(px(0.), px(0.)), None, cx))
                    .unwrap();
                self.frame(w, 16);
            }
            let to = at(self, -0.25);
            if name == "trio" {
                if self.motion {
                    for i in 0..=36 {
                        let pos = at(self, 0.25 - (i as f32 / 36.) * 0.5);
                        self.cx
                            .update_window(w, |_, w, cx| {
                                w.pointer_move(pos, Some(MouseButton::Left), cx)
                            })
                            .unwrap();
                        self.frame(w, 16);
                        self.shoot(w, &format!("moving-plane-{i:03}"));
                    }
                }
                self.cx
                    .update_window(w, |_, w, cx| w.pointer_up(to, MouseButton::Left, cx))
                    .unwrap();
                self.frame(w, 40);
                let (_, value, _, n) = read(self).unwrap();
                assert_eq!(value, -1.);
                assert_eq!(n, [1, 1, 1, 0]);
            } else {
                self.cx.update_window(w, |_, w, cx| w.press("2", cx)).unwrap();
            }
            self.frame(w, 42);
            self.shoot(w, &format!("line-cross-{name}"));
            if name == "wide" {
                assert_eq!(read(self).unwrap().0, 3);
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.press("1", cx);
                        w.press("shift-up", cx);
                    })
                    .unwrap();
                self.frame(w, 64);
                let before = read(self).unwrap();
                assert_eq!(before.0, 0);
                assert_eq!(before.1, 1.1);
                self.shoot(w, "line-btc");
                let id = {
                    let mut model = self.app.shared().model();
                    let id = model.settings.watchlist[0].id();
                    let q = model.quotes.get_mut(&id).unwrap();
                    q.last = 83_410.;
                    q.open = 82_970.;
                    id
                };
                self.app.notify(Topic::Quotes);
                self.cx.run_until_parked();
                self.frame(w, 420);
                assert_eq!(read(self).unwrap(), before, "frozen reference moved");
                self.cx.update_window(w, |_, w, cx| w.press("a", cx)).unwrap();
                self.frame(w, 540);
                self.shoot(w, "line-prompt");
                self.cx.update_window(w, |_, w, cx| w.press("enter", cx)).unwrap();
                self.cx.run_until_parked();
                self.frame(w, 620);
                self.shoot(w, "line-set");
                let saved = crate::api::get_instrument_alerts(&self.app, &id).unwrap();
                assert_eq!(saved.len(), 1);
                assert_eq!(saved[0].direction, crate::alerts::Direction::Above);
                assert_eq!(saved[0].target, 83_938.729_95);
                crate::api::remove_alert(&self.app, &saved[0].id).unwrap();
                self.cx.update_window(w, |_, w, cx| w.press("r", cx)).unwrap();
                self.frame(w, 140);
                assert_ne!(read(self).unwrap().2, before.2);
            }
            self.cx.update_window(w, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            self.frame(w, 470);
            self.shoot(w, &format!("line-flat-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.key_up("space", cx);
                    w.press("escape", cx);
                })
                .unwrap();
            self.frame(w, 580);
            assert!(read(self).is_none());
            if name == "past" {
                self.cx
                    .update_window(w, |_, w, _| assert!(w.try_find("cut-release").is_some()))
                    .unwrap();
            }
            if name == "wide" {
                self.cx.update_window(w, |_, w, cx| w.click("breadth-since", cx)).unwrap();
                self.frame(w, 100);
                self.cx.update_window(w, |_, w, cx| w.key_down("h", false, cx)).unwrap();
                self.frame(w, 400);
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.press("y", cx);
                        w.key_up("h", cx);
                    })
                    .unwrap();
                self.frame(w, 422);
                assert!(read(self).unwrap().1 < 0.);
                self.shoot(w, "line-since-high");
                self.cx.update_window(w, |_, w, cx| w.press("escape", cx)).unwrap();
                self.frame(w, 408);
                self.cx
                    .update_window(w, |_, w, _| {
                        assert!(w.try_find("breadth-at-reference").is_some())
                    })
                    .unwrap();
            }
            if name == "past" {
                // Straddle the caption and history-strip breakpoints. One
                // device pixel of rounding is OK, a scale reversal is not.
                let step = if self.motion { 3 } else { 15 };
                let mut previous = None;
                for (k, height) in (558..=738).step_by(step).enumerate() {
                    self.cx
                        .update_window(w, |_, w, cx| Self::resize(w, cx, [width, height as f32]))
                        .unwrap();
                    self.frame(w, 16);
                    let zero = at(self, 0.).y;
                    if let Some(prev) = previous {
                        let delta = zero - prev;
                        assert!(
                            delta >= px(-1.) && delta <= px(step as f32 + 1.),
                            "zero jumped by {delta:?} at height {height}"
                        );
                    }
                    previous = Some(zero);
                    if self.motion {
                        self.shoot(w, &format!("line-resize-{k:03}"));
                    }
                }
            }
            if self.measure && matches!(name, "wide" | "trio") {
                self.measure_level(w, &desk, name);
            }
            self.close(w);
        }
    }
}
impl Studio {
    pub(super) fn measure_level(
        &mut self,
        w: AnyWindowHandle,
        desk: &Entity<ui::workspace::Workspace>,
        name: &str,
    ) {
        self.cx.update_window(w, |_, w, cx| w.click("breadth-source", cx)).unwrap();
        self.frame(w, 660);
        self.cx
            .update_window(w, |_, w, cx| {
                let p = desk.read(cx).overview(cx).ruler_point(0.);
                w.pointer_down(p, MouseButton::Left, cx);
            })
            .unwrap();
        self.frame(w, 384);
        let mut elapsed = Vec::new();
        for j in 0..126 {
            let t = Instant::now();
            self.cx
                .update_window(w, |_, w, cx| {
                    let pos = desk
                        .read(cx)
                        .overview(cx)
                        .ruler_point(((j as f32 * 0.065).sin() * 0.44) + 0.05);
                    w.pointer_move(pos, Some(MouseButton::Left), cx)
                })
                .unwrap();
            self.frame(w, 16);
            if j >= 6 {
                elapsed.push(t.elapsed().as_micros());
            }
        }
        elapsed.sort_unstable();
        println!(
            "Level ruler {name} n=120 p50={}us p95={}us (no readback)",
            elapsed[59], elapsed[113]
        );
        self.cx
            .update_window(w, |_, w, cx| {
                let pos = desk.read(cx).overview(cx).ruler_point(0.);
                w.pointer_up(pos, MouseButton::Left, cx);
                assert!(desk.read(cx).overview(cx).line_reading().is_some());
                w.press("escape", cx);
            })
            .unwrap();
        self.frame(w, 440);
    }
}
