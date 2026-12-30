//! Cold starts, full lists, highlights, pins and market states.
use super::*;

impl Studio {
    pub(super) fn arrival(&mut self) {
        for state in ["new", "warm", "interrupted", "empty"] {
            self.populate(false);
            {
                let shared = self.app.shared();
                let mut model = shared.model();
                match state {
                    "empty" => {
                        model.settings.watchlist.clear();
                        model.quotes.clear();
                    }
                    "new" => {
                        model.quotes.clear();
                        model.feeds.clear();
                    }
                    "interrupted" => {
                        let provider = model.settings.watchlist[0].provider;
                        model.feeds.get_mut(&provider).unwrap().status =
                            Status::Retrying { retry_in_secs: 32 };
                    }
                    _ => {}
                }
                if state != "interrupted" {
                    model.tape = crate::tape::Tape::new(&model.settings);
                    let quotes = model.quotes.clone();
                    for (id, q) in quotes {
                        model.tape.record(&id, q);
                    }
                }
                shared.publish_instruments(&mut model);
            }
            let (window, _) = self.open(
                Kind::Glance,
                ui::glance::WIDTH,
                ui::glance::height(&self.app),
                |app, w, cx| cx.new(|cx| ui::glance::Glance::new(app, w, cx)),
            );
            self.frame(window, 910);
            self.theme(Locale::ZhCn, true);
            self.shoot(window, &format!("{state}-zh-dark"));
            self.theme(Locale::En, false);
            self.shoot(window, &format!("{state}-en-light"));
            self.close(window);
        }
    }

    pub(super) fn glance(&mut self) {
        for full in [false, true] {
            self.populate(full);
            let now = Instant::now();
            let (window, _) = self.open(
                Kind::Glance,
                ui::glance::WIDTH,
                ui::glance::height(&self.app),
                |app, w, cx| cx.new(|cx| ui::glance::Glance::new(app, w, cx)),
            );
            self.theme(Locale::ZhCn, true);
            self.frame(window, 0);
            let first = now.elapsed();
            if self.motion && full {
                for frame in 0..=45 {
                    self.shoot(window, &format!("opening-{frame:03}"));
                    self.frame(window, 16);
                }
            } else {
                self.frame(window, 800);
            }
            self.frame(window, 16);
            self.matrix(window, if full { "quick" } else { "first" });
            if full {
                self.theme(Locale::ZhCn, true);
                self.cx
                    .update_window(window, |_, w, cx| {
                        w.render_frame(cx);
                        let trace = w.find("quick-timeline").bounds();
                        w.pointer_move(trace.center(), None, cx);
                    })
                    .unwrap();
                if self.motion {
                    for i in 0..=20 {
                        self.shoot(window, &format!("sweep-{i:03}"));
                        self.frame(window, 16);
                    }
                } else {
                    self.frame(window, 325);
                }
                self.shoot(window, "quick-cursor");
                if self.motion {
                    for i in 0..=33 {
                        self.cx
                            .update_window(window, |_, w, cx| {
                                let trace = w.find("quick-timeline").bounds();
                                let u = (i as f32 / 33. * std::f32::consts::TAU).cos() * 0.47;
                                w.pointer_move(
                                    trace.center() + point(trace.size.width * u, px(0.)),
                                    None,
                                    cx,
                                );
                            })
                            .unwrap();
                        self.frame(window, 16);
                        self.shoot(window, &format!("probe-{i:03}"));
                    }
                }
                self.cx
                    .update_window(window, |_, w, cx| {
                        w.click("quick-timeline", cx);
                        w.press("right", cx);
                        w.press("down", cx);
                        w.render_frame(cx);
                        assert!(
                            w.try_find("quick-unpin").is_some(),
                            "the shared playhead survives changing the foreground symbol"
                        );
                    })
                    .unwrap();
                self.frame(window, 600);
                self.shoot(window, "quick-pin");
                self.theme(Locale::Ja, false);
                self.frame(window, 32);
                self.shoot(window, "quick-pin-light");
                self.theme(Locale::ZhCn, true);
                self.cx
                    .update_window(window, |_, w, cx| {
                        w.press("escape", cx);
                        w.render_frame(cx);
                        assert!(w.try_find("quick-unpin").is_none());
                        w.press("up", cx);
                    })
                    .unwrap();
                self.cx
                    .update_window(window, |_, w, cx| {
                        w.click("quick-reference", cx);
                        w.press("down", cx);
                    })
                    .unwrap();
                self.frame(window, 700);
                self.shoot(window, "quick-next");
                let start = self
                    .cx
                    .update_window(window, |_, w, cx| {
                        let p = w.find("quick-glass").bounds().center();
                        w.pointer_down(p, MouseButton::Left, cx);
                        p
                    })
                    .unwrap();
                let mut elapsed = Vec::new();
                for i in 0..if self.measure {
                    120
                } else if self.motion {
                    48
                } else {
                    4
                } {
                    let clock = Instant::now();
                    let t = i as f32 * 0.12;
                    let p = start + point(px(88. * t.sin()), px(43. * (t * 1.45).sin()));
                    self.cx
                        .update_window(window, |_, w, cx| {
                            w.pointer_move(p, Some(MouseButton::Left), cx)
                        })
                        .unwrap();
                    self.frame(window, 16);
                    elapsed.push(clock.elapsed().as_micros());
                    if self.motion {
                        self.shoot(window, &format!("turn-{i:03}"));
                    }
                }
                elapsed.sort_unstable();
                if self.measure {
                    println!(
                        "Glance first layout + draw {first:?}, drag+draw n={} p50={}us p95={}us (no readback)",
                        elapsed.len(),
                        elapsed[elapsed.len() / 2],
                        elapsed[elapsed.len() * 95 / 100]
                    );
                }
                self.cx
                    .update_window(window, |_, w, cx| w.pointer_up(start, MouseButton::Left, cx))
                    .unwrap();
                self.frame(window, 900);
                self.shoot(window, "quick-turned");
                self.cx.update_window(window, |_, w, cx| w.press("down", cx)).unwrap();
                self.frame(window, 410);
                for name in ["gold", "etf", "nav", "stock"] {
                    self.cx.update_window(window, |_, w, cx| w.press("down", cx)).unwrap();
                    if self.motion && name == "gold" {
                        for i in 0..=26 {
                            self.shoot(window, &format!("switch-{i:03}"));
                            self.frame(window, 16);
                        }
                    } else {
                        self.frame(window, 420);
                    }
                    self.shoot(window, &format!("quick-{name}"));
                }
                self.cx
                    .update_window(window, |_, w, cx| {
                        let glass = w.find("quick-glass").bounds().center();
                        w.pointer_down(glass, MouseButton::Right, cx);
                        w.pointer_up(glass, MouseButton::Right, cx);
                    })
                    .unwrap();
                self.frame(window, 16);
                self.shoot(window, "quick-engraved");
                self.cx.update_window(window, |_, w, cx| w.press("escape", cx)).unwrap();
                self.cx.run_until_parked();
                self.cx.update(|cx| {
                    assert!(!cx.windows().contains(&window), "Escape must put away the panel")
                });
            } else {
                self.close(window);
            }
        }
    }
}
