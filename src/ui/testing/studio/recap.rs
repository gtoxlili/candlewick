use super::*;
use crate::ui::workspace::Workspace;

impl Studio {
    fn record_visits(&mut self) -> u64 {
        let mut m = self.app.shared().model();
        let start = portfolio::now_ms() as u64 - 140_000;
        // Advance the clock of the second interval without moving any
        // machine clock. The first interval is the original fixture.
        let settings = m.settings.clone();
        m.tape = crate::tape::Tape::new(&settings);
        let mut prices = Vec::new();
        for it in &settings.watchlist {
            let id = it.id();
            let q = m.quotes.get_mut(&id).unwrap();
            q.time.received = (start - 40_000) as f64;
            prices.push(*q);
        }
        m.mark_look(start - 40_000);
        for i in 0..550u64 {
            let time = i * 300 + start - 40_000;
            for (j, it) in settings.watchlist.iter().enumerate().filter(|(i, _)| *i != 5) {
                let id = it.id();
                let mut q = prices[j];
                let relative = (i as f64 - 134.) / 416.;
                let t = relative * std::f64::consts::TAU;
                let curve = if j == 0 {
                    let swing = (t * 1.28 + 0.1).sin() * 0.009
                        + (t * 8.13).sin() * 0.00091
                        + (t * 61.3).cos() * 0.00038;
                    // A sub-second excursion, then back to the prior path.
                    if i == 350 { -0.029 } else { swing }
                } else {
                    (t * (j as f64 * 0.4 + 1.5)).cos() * 0.0017
                        + (j as f64 * 1.5).sin() * 0.012 * relative
                };
                q.last *= 1. + curve;
                q.time.received = time as f64;
                m.tape.record(&id, q);
                m.quotes.insert(id, q);
            }
            if i == 133 {
                m.mark_look(start);
            }
            if i == 410 {
                let watch = m.settings.watchlist.clone();
                m.tape.interrupt(&watch, None);
            }
        }
        m.mark_look(start + 139_000);
        start
    }

    pub(super) fn recap(&mut self) {
        self.populate(false);
        let (empty, _) = self.open(Kind::Workspace, 880., 560., |app, w, cx| {
            cx.new(|cx| Workspace::new(app, window::Route::Recap(None), w, cx))
        });
        self.theme(Locale::En, false);
        self.frame(empty, 640);
        self.shoot(empty, "recap-first");
        self.cx.update_window(empty, |_, w, cx| w.click("recap-start", cx)).unwrap();
        self.frame(empty, 40);
        self.shoot(empty, "recap-wait");
        self.close(empty);
        self.populate(true);
        for (width, height) in [(1200., 760.), (880., 560.), (1580., 960.)] {
            let (window, _) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| Workspace::new(app, window::Route::Recap(None), w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(window, 670);
            self.matrix(window, &format!("recap-{width}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.render_frame(cx);
                    w.click("recap-high", cx);
                    w.render_frame(cx);
                    assert!(w.try_find("recap-release").is_some());
                    w.press("left", cx);
                    w.press("right", cx);
                })
                .unwrap();
            self.frame(window, 54);
            self.shoot(window, &format!("recap-held-{width}"));
            self.reverse(window);
            self.cx.update_window(window, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            if self.motion && width == 1200. {
                for frame in 0..=34 {
                    self.shoot(window, &format!("orbit-{frame:03}"));
                    self.frame(window, 16);
                }
            }
            self.frame(window, 570);
            self.shoot(window, &format!("recap-linear-{width}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.key_up("space", cx);
                    w.press("escape", cx);
                    w.press("down", cx);
                    w.press("l", cx);
                })
                .unwrap();
            self.frame(window, 620);
            self.shoot(window, &format!("recap-low-{width}"));
            self.close(window);
        }
        let start = self.record_visits();
        let (window, _) = self.open(Kind::Workspace, 1200., 760., move |app, w, cx| {
            let id = app.shared().model().settings.watchlist[0].id();
            cx.new(|cx| {
                Workspace::new(
                    app,
                    window::Route::Recap(Some(ui::recap::Target {
                        from: start,
                        id,
                        receipt: None,
                    })),
                    w,
                    cx,
                )
            })
        });
        self.theme(Locale::ZhCn, true);
        self.frame(window, 720);
        self.cx
            .update_window(window, |_, w, cx| {
                w.press("l", cx);
                w.render_frame(cx);
                assert!(w.try_find("recap-release").is_some());
            })
            .unwrap();
        self.frame(window, 20);
        self.shoot(window, "recap-reversal");
        self.cx
            .update_window(window, |_, w, cx| {
                w.click("recap-earlier", cx);
                w.click("recap-unfold", cx);
            })
            .unwrap();
        self.frame(window, 560);
        self.shoot(window, "recap-earlier");
        self.cx
            .update_window(window, |_, w, cx| {
                w.click("recap-later", cx);
                w.render_frame(cx);
                let here = w.find("recap-dial").bounds().center();
                w.pointer_move(here, None, cx);
                w.pointer_down(here, MouseButton::Left, cx);
                w.pointer_up(here, MouseButton::Left, cx);
                w.render_frame(cx);
                assert!(w.try_find("recap-release").is_some());
            })
            .unwrap();
        self.shoot(window, "recap-probe");
        self.close(window);
    }
}
