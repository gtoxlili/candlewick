use super::*;

impl Studio {
    pub(super) fn board(&mut self) {
        for (name, width, height) in
            [("full", 1280., 768.), ("small", 800., 522.), ("cut", 1030., 642.)]
        {
            self.populate(true);
            let (win, _) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Market, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(win, 825);
            if name == "cut" {
                self.cx.update_window(win, |_, w, cx| w.press("z", cx)).unwrap();
                self.frame(win, 480);
                self.cx.update_window(win, |_, w, cx| w.press("[", cx)).unwrap();
            }
            self.cx
                .update_window(win, |_, w, cx| {
                    if name == "small" {
                        w.click("board-show", cx);
                    } else {
                        w.press("x", cx);
                    }
                })
                .unwrap();
            self.frame(win, 40);
            self.matrix(win, &format!("board-{name}"));
            self.theme(Locale::ZhCn, true);
            self.frame(win, 60);
            let copied = |s: &mut Self| {
                s.cx.update(|cx| {
                    cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default()
                })
            };
            self.cx
                .update_window(win, |_, w, cx| {
                    w.render_frame(cx);
                    assert!(w.try_find("market-board").is_some());
                    w.press(primary!("c"), cx);
                })
                .unwrap();
            let first = copied(self);
            assert!(first.parse::<f64>().is_ok(), "selected price {first}");
            if name != "cut" {
                assert_eq!(first, "84049.95");
            }
            self.cx
                .update_window(win, |_, w, cx| {
                    w.press("shift-right", cx);
                    w.press("shift-down", cx);
                    w.press(primary!("c"), cx);
                })
                .unwrap();
            let rect = copied(self);
            let values = rect.lines().flat_map(|s| s.split('\t')).collect::<Vec<_>>();
            assert_eq!(values.len(), 4, "rectangle {rect}");
            if name != "cut" {
                assert_eq!(values[0], "84049.95");
                assert_eq!(values[2], "3182.41");
            }
            self.frame(win, 20);
            self.shoot(win, &format!("board-select-{name}"));
            if name == "full" {
                self.legend(win, "board-keys");
                self.frame(win, 90);
            }
            self.cx.update_window(win, |_, w, cx| w.click("board-copy", cx)).unwrap();
            let with_header = copied(self);
            assert_eq!(with_header.lines().count(), 3);
            assert!(with_header.ends_with(&rect));
            self.frame(win, 30);
            self.cx.update_window(win, |_, w, cx| w.click("grid-values", cx)).unwrap();
            assert_eq!(copied(self), rect);
            self.frame(win, 60);
            self.shoot(win, &format!("board-copy-{name}"));
            self.cx
                .update_window(win, |_, w, cx| {
                    w.press("4", cx);
                    w.render_frame(cx);
                    w.press(primary!("a"), cx);
                    w.press(primary!("c"), cx);
                })
                .unwrap();
            let raw = copied(self);
            assert_eq!(raw.lines().count(), 7, "copy all {raw}");
            let mut prev = f64::INFINITY;
            let mut missing = false;
            for row in raw.lines() {
                let cells = row.split('\t').collect::<Vec<_>>();
                assert_eq!(cells.len(), 16);
                if cells[2].is_empty() {
                    missing = true;
                } else {
                    let value = cells[2].parse::<f64>().unwrap().abs();
                    assert!(!missing && value <= prev);
                    prev = value;
                }
                if name == "cut" {
                    assert!(cells[13].is_empty());
                    if cells[14] == "150.110022" {
                        assert!(cells[1].is_empty());
                    }
                } else if cells[14] == "150.110022" {
                    assert_eq!(cells[13], "2026-11-05");
                }
            }
            self.frame(win, 16);
            self.shoot(win, &format!("board-sort-{name}"));
            self.cx
                .update_window(win, |_, w, cx| {
                    let b = w.find("board-spectrum").bounds();
                    let last = point(b.right() - px(7.), b.center().y);
                    w.pointer_down(b.center(), MouseButton::Left, cx);
                    w.pointer_move(last, Some(MouseButton::Left), cx);
                    w.pointer_up(last, MouseButton::Left, cx);
                    w.render_frame(cx);
                    for _ in 0..16 {
                        w.press("right", cx);
                    }
                    w.press(primary!("c"), cx);
                })
                .unwrap();
            assert_eq!(copied(self), raw.lines().last().unwrap().split('\t').next_back().unwrap());
            self.frame(win, 62);
            self.shoot(win, &format!("board-end-{name}"));
            if name != "cut" {
                let id = self.app.shared().model().settings.watchlist[0].id();
                self.app.shared().model().quotes.get_mut(&id).unwrap().last = 84063.16;
                self.app.notify(Topic::Quotes);
                self.cx.run_until_parked();
                self.frame(win, 100);
                self.cx
                    .update_window(win, |_, w, cx| {
                        w.press(primary!("a"), cx);
                        w.press(primary!("c"), cx);
                    })
                    .unwrap();
                assert_eq!(copied(self), raw, "the live sidebar cannot change a snapshot");
                self.cx.update_window(win, |_, w, cx| w.press("r", cx)).unwrap();
                self.frame(win, 55);
                self.cx
                    .update_window(win, |_, w, cx| {
                        w.press(primary!("a"), cx);
                        w.press(primary!("c"), cx);
                    })
                    .unwrap();
                assert!(copied(self).contains("\t84063.16\t"));
            }
            self.cx.update_window(win, |_, w, cx| w.press("escape", cx)).unwrap();
            self.frame(win, 433);
            self.cx
                .update_window(win, |_, w, cx| {
                    w.render_frame(cx);
                    assert!(w.try_find("market-board").is_none());
                    assert!(w.try_find("breadth-field").is_some());
                })
                .unwrap();
            // Opening the table with a momentary origin freezes the
            // reading, even when H is released and R fetches a new table.
            self.cx
                .update_window(win, |_, w, cx| {
                    w.key_down("h", false, cx);
                    w.render_frame(cx);
                    assert!(w.try_find("breadth-at-high").is_some());
                    w.press("x", cx);
                    w.render_frame(cx);
                    w.key_up("h", cx);
                    if name != "cut" {
                        w.press("r", cx);
                    }
                    w.render_frame(cx);
                    w.press(primary!("a"), cx);
                    w.press(primary!("c"), cx);
                })
                .unwrap();
            let from_peak = copied(self);
            let mut checked = 0;
            for row in from_peak.lines() {
                let cells: Vec<_> = row.split('\t').collect();
                if let Ok(change) = cells[2].parse::<f64>() {
                    assert!(change <= 0. && cells[5] == cells[7], "{row}");
                    checked += 1;
                }
            }
            assert!(checked > 1);
            self.frame(win, 20);
            self.shoot(win, &format!("board-high-{name}"));
            self.cx
                .update_window(win, |_, w, cx| {
                    w.press("x", cx);
                    w.render_frame(cx);
                    assert!(w.try_find("breadth-at-reference").is_some());
                })
                .unwrap();
            self.close(win);
        }
    }
}
