//! Opening, aligning and reading the watchlist at different densities.
use super::*;

impl Studio {
    pub(super) fn breadth(&mut self) {
        for (label, width, height) in [
            ("fresh", 1200., 760.),
            ("seven", 1200., 760.),
            ("compact", 880., 546.),
            ("thirty", 1200., 760.),
            ("cold", 1100., 676.),
            ("empty", 880., 556.),
        ] {
            self.populate(!matches!(label, "fresh" | "cold" | "empty"));
            {
                let shared = self.app.shared();
                let mut m = shared.model();
                if label == "empty" {
                    m.settings.watchlist.clear();
                    shared.publish_instruments(&mut m);
                } else if label == "cold" {
                    m.quotes.clear();
                    m.tape = crate::tape::Tape::new(&m.settings);
                    m.feeds.values_mut().for_each(|f| f.status = Status::Connecting);
                }
            }
            if label == "thirty" {
                self.dense();
            }
            self.theme(Locale::ZhCn, true);
            let (w, desk) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Market, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(w, 16);
            if self.motion && label == "fresh" {
                for i in 0..=48 {
                    self.shoot(w, &format!("ignite-{i:03}"));
                    self.frame(w, 16);
                }
            }
            self.frame(w, 700);
            self.frame(w, 16);
            self.matrix(w, &format!("breadth-{label}"));
            if label != "empty" {
                let watch = self.app.shared().model().settings.watchlist.clone();
                self.cx.update_window(w, |_, w, _| voice::market(w, &watch)).unwrap();
            }
            self.theme(Locale::ZhCn, true);
            self.frame(w, 16);
            if label == "fresh" {
                for (n, id) in ["breadth-at-high", "breadth-at-reference"].into_iter().enumerate() {
                    self.cx
                        .update_window(w, |_, w, cx| {
                            let at = desk.read(cx).overview(cx).high_label(2);
                            w.pointer_move(at, None, cx);
                            w.render_frame(cx);
                        })
                        .unwrap();
                    self.frame(w, 16);
                    self.shoot(w, &format!("breadth-cap-{n}"));
                    self.cx
                        .update_window(w, |_, w, cx| {
                            let at = desk.read(cx).overview(cx).high_label(2);
                            w.pointer_down(at, MouseButton::Left, cx);
                            w.pointer_up(at, MouseButton::Left, cx);
                            w.render_frame(cx);
                            assert!(
                                w.try_find(id).is_some(),
                                "clicking an engraved price toggles its alignment"
                            );
                        })
                        .unwrap();
                    self.frame(w, 398);
                }
            }
            if matches!(label, "fresh" | "compact" | "seven" | "thirty") {
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.key_down("h", false, cx);
                        w.render_frame(cx);
                        assert!(w.try_find("breadth-at-high").is_some());
                    })
                    .unwrap();
                if self.motion && label == "fresh" {
                    for i in 0..=24 {
                        self.shoot(w, &format!("north-{i:03}"));
                        self.frame(w, 16);
                    }
                }
                self.frame(w, 390);
                self.shoot(w, &format!("breadth-high-{label}"));
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.key_down("l", false, cx);
                    })
                    .unwrap();
                self.frame(w, 65);
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.key_up("h", cx);
                        w.render_frame(cx);
                        assert!(w.try_find("breadth-at-low").is_some());
                    })
                    .unwrap();
                self.frame(w, 390);
                self.shoot(w, &format!("breadth-low-{label}"));
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.key_up("l", cx);
                        w.render_frame(cx);
                        assert!(w.try_find("breadth-at-reference").is_some());
                    })
                    .unwrap();
                self.frame(w, 390);
            }
            if label == "seven" || label == "compact" {
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.click("breadth-since", cx);
                    })
                    .unwrap();
                self.frame(w, 16);
                self.shoot(w, &format!("breadth-since-{label}"));
                self.cx
                    .update_window(w, |_, w, cx| {
                        let b = w.find("breadth-strip").bounds();
                        let from = point(b.left() + b.size.width * 0.24, b.center().y);
                        let to = point(b.left() + b.size.width * 0.84, b.center().y);
                        w.pointer_move(from, None, cx);
                        w.pointer_down(from, MouseButton::Left, cx);
                        w.pointer_move(to, Some(MouseButton::Left), cx);
                        w.pointer_up(to, MouseButton::Left, cx);
                    })
                    .unwrap();
                self.frame(w, 20);
                self.cx
                    .update_window(w, |_, w, _| assert!(w.try_find("cut-release").is_some()))
                    .unwrap();
                self.frame(w, 438);
                self.shoot(w, &format!("breadth-cut-{label}"));
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.click("breadth-high", cx);
                        w.render_frame(cx);
                        assert!(w.try_find("breadth-at-high").is_some());
                    })
                    .unwrap();
                self.frame(w, 389);
                self.shoot(w, &format!("breadth-cut-high-{label}"));
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.press("escape", cx);
                        w.render_frame(cx);
                        assert!(
                            w.try_find("breadth-at-reference").is_some()
                                && w.try_find("cut-release").is_some()
                        );
                    })
                    .unwrap();
                self.frame(w, 420);
                self.cx.update_window(w, |_, w, cx| w.key_down("space", false, cx)).unwrap();
                if self.motion && label == "seven" {
                    for i in 0..=24 {
                        self.shoot(w, &format!("plan-{i:03}"));
                        self.frame(w, 16);
                    }
                }
                self.frame(w, 450);
                self.frame(w, 16);
                self.shoot(w, &format!("breadth-flat-{label}"));
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.key_up("space", cx);
                        w.press("escape", cx);
                        w.press("b", cx);
                    })
                    .unwrap();
                self.frame(w, 470);
                self.shoot(w, &format!("breadth-burst-{label}"));
                self.reverse(w);
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.press("escape", cx);
                        w.render_frame(cx);
                        assert!(w.try_find("cut-release").is_none());
                        let b = w.find("breadth-field").bounds();
                        w.pointer_move(b.center(), None, cx);
                    })
                    .unwrap();
                self.frame(w, 24);
                self.shoot(w, &format!("breadth-inspect-{label}"));
            } else if label == "thirty" {
                self.cx.update_window(w, |_, w, cx| w.press("y", cx)).unwrap();
                self.frame(w, 475);
                self.shoot(w, "line-thirty");
                self.cx.update_window(w, |_, w, cx| w.press("escape", cx)).unwrap();
                self.frame(w, 70);
                if self.measure {
                    self.measure_level(w, &desk, label);
                }
                self.cx.update_window(w, |_, w, cx| w.press("z", cx)).unwrap();
                self.frame(w, 460);
                self.matrix(w, "breadth-dense");
                if self.measure {
                    self.measure_sweep(w, &desk, 30);
                }
            }
            self.close(w);
        }
    }
}
