//! Drive the actual surface, rails and sorted observations. Match both
//! endpoints back to the main series after each trip through the study.
use super::*;

impl Studio {
    pub(super) fn horizon(&mut self) {
        self.populate(true);
        let list = self.app.shared().model().settings.watchlist.clone();
        for (index, size, gap, label) in [
            (0, (1200., 760.), false, "spot"),
            (0, (800., 500.), false, "small"),
            (0, (1540., 906.), false, "dense"),
            (0, (880., 546.), true, "gap"),
            (3, (1200., 760.), false, "gold"),
            (6, (1040., 640.), false, "stock"),
            (5, (1540., 906.), false, "nav"),
        ] {
            let q = self.app.shared().model().quotes[&list[index].id()];
            self.theme(Locale::ZhCn, true);
            let (w, m) = self.instrument(size, list[index].clone(), q.last, q.open, gap);
            if label == "dense" {
                self.cx.update(|cx| {
                    m.update(cx, |view, cx| {
                        view.viewport_mut().show_span(326. * 60.);
                        view.viewport_changed(cx);
                    })
                });
                self.settle_chart(w);
            }
            for (locale, name) in [(Locale::En, "en"), (Locale::Ja, "ja"), (Locale::ZhCn, "zh")] {
                self.theme(locale, true);
                self.frame(w, 40);
                self.shoot(w, &format!("span-entry-{label}-{name}"));
                self.cx
                    .update_window(w, |_, w, _| {
                        let bounds = w.find("quote-delta").bounds();
                        let limit = ["gold-open", "turnover-open", "horizon-open", "show-bands"]
                            .into_iter()
                            .filter_map(|id| w.try_find(id))
                            .map(|node| node.bounds().left())
                            .reduce(|x, y| x.min(y))
                            .unwrap();
                        assert!(
                            bounds.right() + px(3.) <= limit,
                            "quote {label} {name} {bounds:?} exceeds {limit:?}"
                        );
                    })
                    .unwrap();
            }
            let bars = self.cx.update(|cx| m.read(cx).visible_observations(true).to_vec());
            let n = bars.len();
            assert!(n >= if label == "dense" { 300 } else { 20 });
            self.cx
                .update_window(w, |_, w, cx| {
                    if size.0 == 1200. {
                        w.click("horizon-open", cx);
                    } else {
                        w.press("w", cx);
                    }
                })
                .unwrap();
            self.frame(w, 16);
            self.cx
                .update_window(w, |_, w, _| {
                    assert!(w.try_find("horizon-sheet").is_some(), "missing {label}");
                })
                .unwrap();
            if self.motion && label == "spot" {
                for i in 0..=46 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("span-rise-{i:03}"));
                }
            }
            self.frame(w, 840);
            self.frame(w, 16);
            assert_eq!(self.frame(w, 24), 0);
            if self.measure && matches!(label, "spot" | "dense") {
                self.time_surface(w, n);
            }
            self.matrix(w, &format!("span-{label}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("h", cx);
                    let b = w.find("horizon-sheet").bounds();
                    let pt = |x: f32| b.origin + point(b.size.width * x, b.size.height * 0.51);
                    w.pointer_down(pt(0.74), MouseButton::Right, cx);
                    w.pointer_move(pt(0.21), Some(MouseButton::Right), cx);
                    w.pointer_up(pt(0.21), MouseButton::Right, cx);
                })
                .unwrap();
            self.frame(w, 20);
            self.shoot(w, &format!("span-yaw-{label}"));
            self.cx.update_window(w, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            if self.motion && label == "spot" {
                for i in 0..=31 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("span-plane-{i:03}"));
                }
            }
            self.frame(w, 500);
            self.shoot(w, &format!("span-flat-{label}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("horizon-sheet").bounds();
                    let pt = |x: f32| b.origin + point(b.size.width * x, b.size.height * 0.80);
                    w.pointer_down(pt(0.25), MouseButton::Left, cx);
                    w.pointer_move(pt(0.43), Some(MouseButton::Left), cx);
                    w.pointer_up(pt(0.43), MouseButton::Left, cx);
                    w.key_up("space", cx);
                })
                .unwrap();
            self.frame(w, 520);
            self.shoot(w, &format!("span-row-{label}"));
            if gap {
                self.cx
                    .update_window(w, |_, w, cx| {
                        assert!(
                            w.try_find("horizon-missing").is_some(),
                            "the row crossed the absent span"
                        );
                        w.click("horizon-restore", cx);
                    })
                    .unwrap();
                self.frame(w, 20);
            }
            self.cx.update_window(w, |_, w, cx| w.click("horizon-rank", cx)).unwrap();
            self.frame(w, 22);
            self.shoot(w, &format!("span-median-{label}"));
            if gap {
                self.cx
                    .update_window(w, |_, w, cx| {
                        let r = w.find("horizon-rail").bounds();
                        let at = |u: f32| r.origin + point(r.size.width * u, r.size.height * 0.25);
                        w.pointer_down(at(0.19), MouseButton::Left, cx);
                        w.pointer_move(at(0.91), Some(MouseButton::Left), cx);
                        w.pointer_up(at(0.91), MouseButton::Left, cx);
                        w.press("g", cx);
                    })
                    .unwrap();
                self.frame(w, 20);
                self.shoot(w, "span-forbidden");
                self.cx
                    .update_window(w, |_, w, cx| {
                        assert!(w.try_find("horizon-missing").is_some());
                        w.press("escape", cx);
                    })
                    .unwrap();
                self.frame(w, 21);
            }
            let (a, b) = (n - 18, n - 3);
            self.cx
                .update_window(w, |_, w, cx| {
                    let r = w.find("horizon-rail").bounds();
                    let width = f32::from(r.size.width);
                    let (margin, tail) = if width < 740. { (72., 21.) } else { (102., 32.) };
                    let at = |i: usize| {
                        let step = (width - margin - tail) / n as f32;
                        r.origin + point(px(margin + (i as f32 + 0.5) * step), r.size.height * 0.23)
                    };
                    w.pointer_down(at(b), MouseButton::Left, cx);
                    w.pointer_move(at(a), Some(MouseButton::Left), cx);
                    w.pointer_up(at(a), MouseButton::Left, cx);
                    w.press("left", cx);
                    w.press("up", cx);
                })
                .unwrap();
            self.frame(w, 25);
            self.shoot(w, &format!("span-pick-{label}"));
            self.cx.update_window(w, |_, w, cx| w.click("horizon-link", cx)).unwrap();
            self.settle_chart(w);
            self.shoot(w, &format!("span-link-{label}"));
            assert_eq!(
                self.cx.update(|cx| m.read(cx).visible_observations(true).len()),
                n,
                "cohort changed on linking {label}"
            );
            let expected = Some((Some(bars[a - 2].close), Some(bars[b - 1].close)));
            assert_eq!(self.cx.update(|cx| m.read(cx).linked_closes(cx)), expected, "{label}");
            self.cx.update_window(w, |_, w, cx| w.press("w", cx)).unwrap();
            self.frame(w, 810);
            self.shoot(w, &format!("span-resume-{label}"));
            self.cx.update_window(w, |_, w, cx| w.press("enter", cx)).unwrap();
            self.settle_chart(w);
            assert_eq!(self.cx.update(|cx| m.read(cx).linked_closes(cx)), expected, "{label}");
            self.cx.update_window(w, |_, w, cx| w.press("w", cx)).unwrap();
            self.frame(w, 780);
            for (axis, tag) in [("horizon-start", "a"), ("horizon-end", "b"), ("horizon-span", "d")]
            {
                self.cx
                    .update_window(w, |_, w, cx| {
                        if label == "spot" {
                            w.click(axis, cx);
                        } else {
                            w.press(tag, cx);
                        }
                        if tag != "d" {
                            w.press("right", cx);
                        }
                    })
                    .unwrap();
                if self.motion && label == "spot" {
                    for i in 0..=20 {
                        self.frame(w, 16);
                        self.shoot(w, &format!("slice-{tag}-{i:03}"));
                    }
                }
                self.frame(w, 386);
                self.shoot(w, &format!("span-{tag}-{label}"));
            }
            self.cx.update_window(w, |_, w, cx| w.press("g", cx)).unwrap();
            self.settle_chart(w);
            assert_eq!(
                self.cx.update(|cx| m.read(cx).linked_closes(cx)),
                Some((Some(bars[a - 1].close), Some(bars[b].close))),
                "{label} slide one endpoint at a time"
            );
            self.close(w);
        }
    }
}
impl Studio {
    /// Split the cost of changing the camera (including the texture)
    /// from selecting an observation on the stationary surface.
    fn time_surface(&mut self, w: AnyWindowHandle, n: usize) {
        let b = self.cx.update_window(w, |_, w, _| w.find("horizon-sheet").bounds()).unwrap();
        let travel = 224. / f32::from(b.size.width);
        let at = |t: f32| b.origin + point(b.size.width * t, b.size.height * 0.62);
        for rotating in [false, true] {
            let action = rotating.then_some(MouseButton::Right);
            let mut elapsed = Vec::new();
            let count = if rotating { 48 } else { 120 };
            if rotating {
                self.cx
                    .update_window(w, |_, w, cx| w.pointer_down(at(0.65), MouseButton::Right, cx))
                    .unwrap();
            }
            for i in 0..count + 4 {
                let t = (i as f32 / (count + 4) as f32 * 2. - 1.).abs();
                let clock = Instant::now();
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.pointer_move(
                            at(if rotating { 0.65 - travel * (1. - t) } else { 0.10 + 0.80 * t }),
                            action,
                            cx,
                        );
                    })
                    .unwrap();
                self.frame(w, 16);
                if i >= 4 {
                    elapsed.push(clock.elapsed().as_micros());
                }
            }
            if rotating {
                self.cx
                    .update_window(w, |_, w, cx| w.pointer_up(at(0.68), MouseButton::Right, cx))
                    .unwrap();
            }
            elapsed.sort_unstable();
            let name = if rotating { "turn" } else { "hover" };
            println!(
                "Price windows ({n} closes) {name}+draw n={count} p50={}us p95={}us (no readback)",
                elapsed[count / 2],
                elapsed[count * 95 / 100]
            );
        }
    }
}
