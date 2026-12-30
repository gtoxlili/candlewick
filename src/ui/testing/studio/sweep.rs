//! Cross-instrument read head. Receipts in a bucket are intentionally
//! staggered. A broken series, a daily NAV and a tiny move exercise the
//! selection, time and direction rules together on the real surface.
use super::*;

impl Studio {
    pub(super) fn measure_sweep(
        &mut self,
        win: AnyWindowHandle,
        desk: &Entity<ui::workspace::Workspace>,
        n: usize,
    ) {
        for mode in ["read", "scan", "fold"] {
            let mut timings = Vec::new();
            for j in 0..100 {
                let start = Instant::now();
                self.cx
                    .update_window(win, |_, w, cx| {
                        if mode == "fold" {
                            if j % 24 == 0 {
                                w.key_down("space", false, cx);
                            } else if j % 24 == 12 {
                                w.key_up("space", cx);
                            }
                        } else {
                            let i = if mode == "read" { 0 } else { j % n };
                            let pos = desk.read(cx).overview(cx).trace_position(i, j as f32 / 101.);
                            w.pointer_move(pos, None, cx);
                        }
                    })
                    .unwrap();
                self.frame(win, 16);
                if j >= 4 {
                    timings.push(start.elapsed().as_micros());
                }
            }
            timings.sort_unstable();
            println!(
                "Market {n} columns {mode} n=96 p50={}us p95={}us (no readback)",
                timings[48], timings[91]
            );
        }
        self.cx
            .update_window(win, |_, w, cx| {
                w.key_up("space", cx);
                w.pointer_move(point(px(0.), px(0.)), None, cx);
            })
            .unwrap();
        self.frame(win, 500);
    }
    pub(super) fn sweep(&mut self) {
        const STEP: u64 = crate::tape::STEP;
        for (tag, n, width, height) in [
            ("one", 1, 1044., 652.),
            ("three", 3, 1216., 766.),
            ("many", 7, 1296., 800.),
            ("small", 7, 800., 522.),
        ] {
            self.populate(n > 3);
            let first = portfolio::now_ms() as u64 / STEP * STEP - 125 * STEP;
            let price = |i: usize, k: u64| {
                let t = k as f64;
                let u = (t - i as f64 * 4.).max(0.);
                let v = (u * 0.167).sin()
                    + (u * 0.079).cos()
                    + (u * 0.975).sin() * 0.27
                    + (u * 2.126).cos() * 0.12
                    + (-(u - 77.).powi(2) / 45.).exp() * 2.4;
                let scale = if i == 3 {
                    0.
                } else if i.is_multiple_of(2) {
                    1.
                } else {
                    -0.68
                };
                [84050., 3182., 142., 874., 4.23, 3., 1474.][i]
                    * (1. + v * scale * if n == 1 { 0.000003 } else { 0.003 })
            };
            {
                let shared = self.app.shared();
                let mut m = shared.model();
                m.settings.watchlist.truncate(n);
                shared.publish_instruments(&mut m);
                m.tape = crate::tape::Tape::new(&m.settings);
                let items = m.settings.watchlist.clone();
                for k in 0..=120 {
                    for (i, item) in items.iter().enumerate() {
                        if (i == 2 && (45..=67).contains(&k)) || i == 5 {
                            continue;
                        }
                        let id = item.id();
                        let mut q = m.quotes[&id];
                        q.last = price(i, k);
                        q.time.received = (first + k * STEP + 100 + 660 * i as u64) as f64;
                        m.tape.record(&id, q);
                        m.quotes.insert(id, q);
                    }
                }
            }
            self.theme(Locale::ZhCn, true);
            let (win, desk) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Market, w, cx))
            });
            self.frame(win, 806);
            self.cx.update_window(win, |_, w, cx| w.press("z", cx)).unwrap();
            if self.motion && tag == "three" {
                for i in 0..=28 {
                    self.frame(win, 16);
                    self.shoot(win, &format!("unfold-{i:03}"));
                }
            }
            self.frame(win, 446);
            self.matrix(win, &format!("sweep-{tag}"));
            if self.measure && n == 3 {
                self.measure_sweep(win, &desk, n);
            }
            self.theme(Locale::ZhCn, true);
            self.frame(win, 16);

            let fixed = self
                .cx
                .update_window(win, |_, w, cx| {
                    assert!(w.try_find("cut-release").is_some());
                    let point = desk.read(cx).overview(cx).trace_position(0, 0.455);
                    w.pointer_move(point, None, cx);
                    w.render_frame(cx);
                    w.pointer_down(point, MouseButton::Left, cx);
                    w.pointer_up(point, MouseButton::Left, cx);
                    w.render_frame(cx);
                    let overview = desk.read(cx).overview(cx);
                    let head = overview.observation(0).unwrap();
                    for i in 0..n {
                        if matches!(i, 2 | 5) {
                            assert!(overview.observation(i).is_none());
                        } else {
                            let (at, stamp, value) = overview.observation(i).unwrap();
                            assert_eq!(at, head.0);
                            let base = first + 100 + 660 * i as u64;
                            let step = (at - base) / STEP;
                            assert_eq!((stamp, value), (base + step * STEP, price(i, step)));
                        }
                    }
                    head
                })
                .unwrap();
            self.frame(win, 17);
            self.shoot(win, &format!("sweep-pinned-{tag}"));
            if n == 3 {
                self.cx.update_window(win, |_, w, cx| w.press("t", cx)).unwrap();
                self.frame(win, 825);
                self.cx
                    .update(|cx| assert!(matches!(desk.read(cx).route(), window::Route::Hours(_))));
                self.cx.update_window(win, |_, w, cx| w.press("t", cx)).unwrap();
                self.frame(win, 16);
                self.cx.update(|cx| {
                    assert_eq!(desk.read(cx).overview(cx).observation(0), Some(fixed))
                });
                self.shoot(win, "sweep-return");
            }
            self.cx
                .update_window(win, |_, w, cx| {
                    let point = desk.read(cx).overview(cx).trace_position(n - 1, 0.82);
                    w.pointer_move(point, None, cx);
                    w.render_frame(cx);
                    assert_eq!(desk.read(cx).overview(cx).observation(0), Some(fixed));
                    w.key_down("space", false, cx);
                })
                .unwrap();
            self.frame(win, 412);
            self.shoot(win, &format!("sweep-bars-{tag}"));
            self.cx
                .update_window(win, |_, w, cx| {
                    assert_eq!(desk.read(cx).overview(cx).observation(0), Some(fixed));
                    w.key_up("space", cx);
                    w.press("]", cx);
                    let next = desk.read(cx).overview(cx).observation(0).unwrap();
                    assert_eq!(next.0, fixed.1 + STEP);
                    assert_eq!(next.0, next.1);
                    w.press("[", cx);
                    assert_eq!(desk.read(cx).overview(cx).observation(0).unwrap().1, fixed.1);
                    w.key_down("h", false, cx);
                })
                .unwrap();
            self.frame(win, 425);
            self.shoot(win, &format!("sweep-high-{tag}"));
            self.cx
                .update_window(win, |_, w, cx| {
                    w.key_up("h", cx);
                    w.press("escape", cx);
                    w.render_frame(cx);
                    assert!(desk.read(cx).overview(cx).observation(0).is_none());
                    assert!(w.try_find("cut-release").is_some());
                    w.press("z", cx);
                    w.render_frame(cx);
                    assert!(w.try_find("cut-release").is_none());
                })
                .unwrap();
            self.close(win);
        }
    }
}
