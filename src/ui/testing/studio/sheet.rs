//! Inspect an actual Kit cell selection and the test platform's private
//! clipboard. We never touch the system pasteboard.
use super::*;

impl Studio {
    pub(super) fn sheet(&mut self) {
        self.populate(true);
        let list = self.app.shared().model().settings.watchlist.clone();
        for (index, size, gap, name) in [
            (0, (1200., 760.), false, "spot"),
            (0, (800., 500.), true, "short"),
            (3, (1060., 660.), false, "gold"),
            (5, (880., 560.), false, "nav"),
            (6, (1460., 880.), false, "stock"),
        ] {
            let q = self.app.shared().model().quotes[&list[index].id()];
            let (w, m) = self.instrument(size, list[index].clone(), q.last, q.open, gap);
            self.theme(Locale::ZhCn, true);
            self.frame(w, 36);
            let data = self.cx.update(|cx| m.read(cx).visible_observations(false).to_vec());
            let n = data.len();
            let column = if name == "nav" { 1 } else { 4 };
            self.cx
                .update_window(w, |_, w, cx| {
                    if name == "spot" {
                        w.click("data-open", cx);
                    } else {
                        w.press("x", cx);
                    }
                })
                .unwrap();
            self.frame(w, 23);
            self.frame(w, 380);
            self.shoot(w, &format!("grid-open-{name}"));
            if name == "spot" {
                self.legend(w, "grid-keys");
                self.frame(w, 60);
                self.cx
                    .update_window(w, |_, w, cx| {
                        assert!(w.try_find("data-sheet").is_some());
                        w.press("escape", cx);
                    })
                    .unwrap();
                self.frame(w, 250);
                self.cx
                    .update_window(w, |_, w, cx| {
                        assert!(w.try_find("data-sheet").is_none());
                        w.press("x", cx);
                    })
                    .unwrap();
                self.frame(w, 210);
            }
            if name == "spot" {
                // The live edge has a quote but no published totals.
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.press(primary!("c"), cx);
                        w.press("right", cx);
                        w.press("right", cx);
                        w.press("shift-right", cx);
                        w.press(primary!("c"), cx);
                    })
                    .unwrap();
                self.frame(w, 60);
                self.shoot(w, "grid-blanks");
                self.cx.update(|cx| {
                    assert_eq!(
                        cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
                        Some("\t")
                    )
                });
                self.cx
                    .update_window(w, |_, w, cx| {
                        for _ in 0..3 {
                            w.press("left", cx);
                        }
                    })
                    .unwrap();
                self.frame(w, 61);
            }
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("data-sheet").is_some(), "{name}");
                    w.press("shift-up", cx);
                    w.press("shift-up", cx);
                    if name != "nav" {
                        w.press("shift-left", cx);
                    }
                    w.press(primary!("c"), cx);
                })
                .unwrap();
            self.frame(w, 40);
            self.shoot(w, &format!("grid-key-{name}"));
            let expected = data[n - 3..]
                .iter()
                .map(|row| {
                    if name == "nav" {
                        row.close.to_string()
                    } else {
                        format!("{}\t{}", row.low, row.close)
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let clipboard = |s: &mut Self| {
                s.cx.update(|cx| {
                    cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default()
                })
            };
            assert_eq!(clipboard(self), expected, "copy {name}");
            self.cx
                .update_window(w, |_, w, _| {
                    let lead = if name == "nav" { data[n - 3].close } else { data[n - 3].low };
                    assert_eq!(w.find("grid-readout").value(), Some(lead.to_string().as_str()));
                })
                .unwrap();
            self.matrix(w, &format!("grid-{name}"));
            self.cx.update_window(w, |_, w, cx| w.click("sheet-copy", cx)).unwrap();
            self.frame(w, 30);
            self.shoot(w, &format!("grid-headers-{name}"));
            let with = clipboard(self);
            let (headline, values) = with.split_once('\n').expect("header and selection");
            assert_eq!(headline.split('\t').count(), if name == "nav" { 1 } else { 2 });
            assert_eq!(values, expected);
            self.cx.update_window(w, |_, w, cx| w.click("grid-values", cx)).unwrap();
            self.frame(w, 40);
            assert_eq!(clipboard(self), expected, "mouse and keyboard copy the same cells");
            self.shoot(w, &format!("grid-data-{name}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press(primary!("a"), cx);
                    w.press(primary!("c"), cx);
                })
                .unwrap();
            self.frame(w, 45);
            self.shoot(w, &format!("grid-all-{name}"));
            let all = clipboard(self);
            assert_eq!(all.lines().count(), n, "select every row");
            for (line, c) in all.lines().zip(&data) {
                assert_eq!(line.split('\t').nth(column).unwrap().parse::<f64>().unwrap(), c.close);
            }
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("sheet-scale").bounds();
                    let p = b.origin + point(b.size.width * 0.16, b.size.height * 0.5);
                    let q = b.origin + point(b.size.width * 0.50, b.size.height * 0.5);
                    w.pointer_down(p, MouseButton::Left, cx);
                    w.pointer_move(q, Some(MouseButton::Left), cx);
                    w.pointer_up(q, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(w, 55);
            self.shoot(w, &format!("grid-seek-{name}"));
            self.cx.update_window(w, |_, w, cx| w.press(primary!("c"), cx)).unwrap();
            self.frame(w, 30);
            let chosen = clipboard(self);
            let picked: f64 = chosen.parse().unwrap_or_else(|_| {
                panic!(
                    "one price from preview {name}: {:?}",
                    chosen.chars().take(32).collect::<String>()
                )
            });
            assert!(data[n / 2..].iter().any(|v| v.close == picked));
            self.cx
                .update_window(w, |_, w, cx| {
                    for _ in 0..16 {
                        w.press("right", cx);
                    }
                })
                .unwrap();
            self.frame(w, 55);
            self.shoot(w, &format!("grid-last-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("sheet-scale").bounds();
                    let p = b.origin + point(b.size.width * 0.255, b.size.height * 0.5);
                    w.pointer_down(p, MouseButton::Left, cx);
                    w.pointer_up(p, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(w, 155);
            self.shoot(w, &format!("grid-middle-{name}"));
            let pair = self
                .cx
                .update_window(w, |_, w, cx| {
                    let visible = (0..n)
                        .filter_map(|i| {
                            Some((i, w.try_find(format!("sheet-cell-{i}-0"))?.bounds().center()))
                        })
                        .filter(|(_, p)| p.y > px(210.) && p.y < w.viewport_size().height - px(85.))
                        .collect::<Vec<_>>();
                    assert!(visible.len() >= 4, "{name} {} rows visible", visible.len());
                    let (i, a) = visible[1];
                    let (j, b) = visible[visible.len() - 2];
                    w.pointer_move(a, None, cx);
                    w.pointer_down(a, MouseButton::Left, cx);
                    w.pointer_move(b, Some(MouseButton::Left), cx);
                    w.pointer_up(b, MouseButton::Left, cx);
                    (i, j)
                })
                .unwrap();
            self.frame(w, 60);
            self.shoot(w, &format!("grid-drag-{name}"));
            self.cx.update_window(w, |_, w, cx| w.press("g", cx)).unwrap();
            self.settle_chart(w);
            self.shoot(w, &format!("grid-link-{name}"));
            assert_eq!(
                self.cx.update(|cx| m.read(cx).linked_closes(cx)),
                Some((Some(data[pair.0].close), Some(data[pair.1].close))),
                "dragged rows in {name}"
            );
            self.close(w);
        }
    }
}
