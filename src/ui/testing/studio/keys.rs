//! The keyboard must never undo work underneath it. Use actual focus
//! routing and GPUI input instead of invoking the command methods.
use super::*;
use crate::{ui::workspace::Workspace, window::Route};

fn cap(name: &str) -> (&'static str, usize) {
    (
        "keybed-key",
        candlewick_prism::keyboard::KEYS.iter().position(|key| key.name == name).unwrap(),
    )
}

impl Studio {
    pub(super) fn press(&mut self, win: AnyWindowHandle, key: &str) {
        self.cx.update_window(win, |_, w, cx| w.press(key, cx)).unwrap();
        self.frame(win, 20);
    }
    pub(super) fn legend(&mut self, w: AnyWindowHandle, name: &str) {
        self.press(w, "/");
        self.frame(w, 490);
        self.cx
            .update_window(w, |_, w, _| {
                assert!(w.try_find("keybed").is_some(), "{name}: {:?}", w.context_stack());
            })
            .unwrap();
        self.matrix(w, name);
        self.theme(Locale::ZhCn, true);
        self.press(w, "escape");
        self.cx.update_window(w, |_, w, _| assert!(w.try_find("keymap").is_none())).unwrap();
    }

    pub(super) fn deck(&mut self) {
        self.populate(true);
        let list = self.app.shared().model().settings.watchlist.clone();
        for (width, h) in [(1200., 760.), (880., 560.), (800., 500.)] {
            self.theme(Locale::ZhCn, true);
            let (win, desk) = self.open(Kind::Workspace, width, h, |app, w, cx| {
                cx.new(|cx| Workspace::new(app, Route::Market, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(win, 850);
            self.shoot(win, &format!("key-base-{width}"));
            self.cx.update_window(win, |_, w, cx| w.click("desk-controls", cx)).unwrap();
            if self.measure && width == 1200. {
                let mut times = Vec::new();
                for _ in 0..29 {
                    let t = Instant::now();
                    self.frame(win, 16);
                    times.push(t.elapsed().as_micros());
                }
                times.sort_unstable();
                println!(
                    "Keyboard reveal 29 frame draws p50={}us p95={}us (no readback)",
                    times[14], times[27]
                );
            }
            if self.motion && width == 1200. {
                for i in 0..=30 {
                    self.frame(win, 16);
                    self.shoot(win, &format!("deploy-{i:03}"));
                }
            }
            self.frame(win, 510);
            self.cx
                .update_window(win, |_, w, _| {
                    assert!(w.try_find("keybed").is_some(), "{:?}", w.context_stack())
                })
                .unwrap();
            self.matrix(win, &format!("keys-market-{width}"));
            self.theme(Locale::ZhCn, true);
            if width == 1200. {
                for (key, via_button) in [("h", false), ("space", true), ("l", false)] {
                    let at = self
                        .cx
                        .update_window(win, |_, w, cx| {
                            let at = if via_button {
                                w.find("map-hold-space")
                            } else {
                                w.find(cap(key))
                            }
                            .bounds()
                            .center();
                            w.pointer_move(at, None, cx);
                            w.render_frame(cx);
                            w.pointer_down(at, MouseButton::Left, cx);
                            at
                        })
                        .unwrap();
                    if self.motion && via_button {
                        for i in 0..24 {
                            self.frame(win, 16);
                            self.shoot(win, &format!("try-{i:03}"));
                        }
                    }
                    self.frame(win, 500);
                    self.shoot(win, &format!("try-{key}"));
                    self.cx
                        .update_window(win, |_, w, cx| {
                            assert!(w.try_find("key-audition").is_some());
                            assert!(w.try_find("keybed").is_none());
                            match key {
                                "h" => assert!(w.try_find("breadth-at-high").is_some()),
                                "l" => assert!(w.try_find("breadth-at-low").is_some()),
                                _ => {}
                            }
                            let stop = if key == "l" { point(px(-130.), px(-80.)) } else { at };
                            w.pointer_up(stop, MouseButton::Left, cx);
                        })
                        .unwrap();
                    self.frame(win, 540);
                    self.cx
                        .update_window(win, |_, w, _| {
                            assert!(w.try_find("breadth-at-reference").is_some());
                            assert!(w.try_find("keybed").is_some());
                        })
                        .unwrap();
                }
            }
            self.press(win, "tab");
            self.frame(win, 540);
            self.matrix(win, &format!("keys-all-{width}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(win, |_, w, cx| {
                    let at = w.find(cap("a")).bounds().center();
                    w.pointer_move(at, None, cx);
                })
                .unwrap();
            self.frame(win, 180);
            self.shoot(win, &format!("keys-chord-{width}"));
            self.cx.update_window(win, |_, w, cx| w.click(cap("a"), cx)).unwrap();
            self.frame(win, 780);
            self.cx
                .update_window(win, |_, w, _| assert!(w.try_find("alert-create").is_some()))
                .unwrap();
            if width == 1200. {
                self.legend(win, "keys-alerts");
                self.press(win, "a");
                self.frame(win, 600);
                self.cx
                    .update_window(win, |_, w, _| assert!(w.try_find("alert-dial").is_some()))
                    .unwrap();
                self.cx
                    .update_window(win, |_, w, cx| {
                        w.click("alert-price-input", cx);
                        w.render_frame(cx);
                        let context = w.context_stack();
                        assert!(
                            context.iter().any(|c| c.primary().is_some_and(|v| v.key == "Input")),
                            "editor focus: {context:?}"
                        );
                        w.press("/", cx);
                        w.render_frame(cx);
                        assert!(
                            w.try_find("keymap").is_none(),
                            "a slash typed in the editor is never a command"
                        );
                    })
                    .unwrap();
                self.press(win, "escape");
            }
            for (route, key) in [
                (Route::Portfolio, "book"),
                (Route::Changes(None), "changes"),
                (Route::Hours(Default::default()), "time"),
                (Route::Recap(None), "recap"),
                (Route::Comparison, "study"),
            ] {
                if width != 880. && key != "book" {
                    continue;
                }
                self.cx
                    .update_window(win, |_, w, cx| {
                        desk.update(cx, |v, cx| v.navigate(route, w, cx))
                    })
                    .unwrap();
                self.frame(win, 750);
                self.legend(win, &format!("keys-{key}-{width}"));
                if key == "book" && width != 1200. {
                    self.press(win, "s");
                    self.frame(win, 750);
                    self.press(win, "down");
                    self.legend(win, &format!("keys-scenario-{width}"));
                }
            }
            self.close(win);
        }
        for (index, (width, h)) in
            [(0, (1200., 760.)), (0, (880., 560.)), (3, (800., 500.)), (5, (1200., 760.))]
        {
            let item = list[index].clone();
            let q = self.app.shared().model().quotes[&item.id()];
            let (w, chart) = self.instrument((width, h), item, q.last, q.open, false);
            self.theme(Locale::ZhCn, true);
            self.frame(w, 740);
            self.legend(w, &format!("keys-chart-{index}-{width}"));
            if index == 0 {
                self.press(w, "/");
                self.frame(w, 580);
                self.cx.update_window(w, |_, w, cx| w.click(cap("t"), cx)).unwrap();
                self.frame(w, 75);
                let tool = self.cx.update(|cx| chart.read(cx).analysis().tool);
                assert_eq!(
                    tool,
                    ui::chart::analysis::Tool::Drawing(ui::chart::model::DrawingKind::Trend)
                );
                self.press(w, "/");
                self.press(w, "escape");
                self.cx
                    .update_window(w, |_, w, cx| {
                        assert!(w.try_find("keymap").is_none());
                        assert_eq!(tool, chart.read(cx).analysis().tool);
                        w.click_at("Overlay", point(px(88.), px(110.)), cx);
                        w.click_at("Overlay", point(px(200.), px(80.)), cx);
                    })
                    .unwrap();
                self.settle_chart(w);
                let count = self.cx.update(|cx| chart.read(cx).analysis().drawings.len());
                assert!(count > 0);
                self.press(w, "escape");
                self.cx.update(|cx| {
                    chart.update(cx, |m, cx| {
                        let selected = m.analysis().drawings.last().map(|d| d.id().to_owned());
                        m.analysis_mut().selected = selected;
                        cx.notify();
                    })
                });
                for key in ["delete", "backspace", primary!("z")] {
                    self.press(w, "/");
                    self.press(w, key);
                    assert_eq!(
                        count,
                        self.cx.update(|cx| chart.read(cx).analysis().drawings.len())
                    );
                }
                self.press(w, "/");
                self.frame(w, 510);
                self.cx.update_window(w, |_, w, cx| w.click(cap("v"), cx)).unwrap();
                self.frame(w, 700);
                self.cx
                    .update_window(w, |_, w, _| assert!(w.try_find("turnover-plot").is_some()))
                    .unwrap();
                self.press(w, "h");
                self.legend(w, &format!("keys-cash-{width}"));
            } else if index == 3 {
                self.press(w, "s");
                self.frame(w, 800);
                self.legend(w, "keys-metal");
            }
            self.close(w);
        }
    }
}

impl Studio {
    pub(super) fn reference(&mut self, w: AnyWindowHandle, width: f32) {
        if width > 700. {
            self.cx.update_window(w, |_, w, cx| w.key_down("v", false, cx)).unwrap();
            self.frame(w, 470);
            self.shoot(w, "guide-down");
            self.cx.update_window(w, |_, w, cx| w.key_up("v", cx)).unwrap();
            if self.motion {
                for i in 0..=22 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("spring-{i:03}"));
                }
            }
            self.frame(w, 445);
            self.shoot(w, "guide-up");
        }
        for (key, min) in [("r", 6usize), ("space", 7), ("h", 5), ("v", 4), ("left", 6), ("9", 1)] {
            self.press(w, key);
            self.frame(w, 480);
            self.shoot(w, &format!("guide-{width}-{key}"));
            self.cx
                .update_window(w, |_, w, _| {
                    assert!(
                        w.try_find(("guide-key", min - 1)).is_some(),
                        "guide: missing {key} matches"
                    );
                    assert!(w.try_find(("guide-key", 30usize)).is_none());
                    if key == "9" {
                        assert!(
                            w.try_find(("guide-key", 1_usize)).is_none(),
                            "just one digit range"
                        );
                    }
                })
                .unwrap();
            if matches!(key, "r" | "space") {
                self.matrix(w, &format!("lookup-{width}-{key}"));
                self.theme(Locale::ZhCn, true);
            }
        }
        self.press(w, "escape");
        self.frame(w, 50);
        self.cx
            .update_window(w, |_, w, cx| {
                w.click(("guide-tab", 3usize), cx);
                w.render_frame(cx);
                w.click(("guide-key", 2usize), cx);
            })
            .unwrap();
        self.frame(w, 55);
        self.shoot(w, &format!("lookup-cap-{width}"));
        self.cx.update_window(w, |_, w, cx| w.click("guide-listen", cx)).unwrap();
    }
}

impl Studio {
    pub(super) fn edges(&mut self) {
        for (tag, rows, full, cover, width, max_h) in [
            ("bare", 0, false, false, 440., 900.),
            ("bare-shield", 0, true, true, 440., 900.),
            ("wallet", 0, true, false, 440., 900.),
            ("single", 1, false, false, 440., 900.),
            ("alone", 1, false, false, 388., 424.),
            ("tight", 3, false, false, 388., 424.),
            ("start", 1, false, false, 440., 900.),
            ("nav", 1, true, true, 440., 900.),
            ("single-book", 1, true, false, 440., 900.),
            ("two", 2, false, false, 440., 900.),
            ("two-shield", 2, true, true, 440., 900.),
            ("low", 7, true, true, 440., 474.),
            ("tall", 7, true, false, 440., 900.),
            ("narrow", 7, true, true, 388., 558.),
        ] {
            self.populate(full);
            let history = matches!(tag, "start" | "nav").then(|| super::rewind::history(&self.app));
            {
                let shared = self.app.shared();
                let mut m = shared.model();
                if tag == "nav" {
                    m.settings.watchlist.swap(0, 5);
                } else if tag == "start" {
                    m.tape = crate::tape::Tape::new(&m.settings);
                }
                m.settings.watchlist.truncate(rows);
                m.settings.cover_balances = cover;
                shared.publish_instruments(&mut m);
            }
            let h = ui::glance::height(&self.app).min(max_h);
            let (win, view) = self.open(Kind::Glance, width, h, |app, w, cx| {
                cx.new(|cx| {
                    let mut panel = ui::glance::Glance::new(app, w, cx);
                    if let Some(data) = history {
                        panel.replay_closes(data);
                    }
                    panel
                })
            });
            self.theme(Locale::ZhCn, true);
            self.frame(win, 790);
            self.matrix(win, &format!("edge-{tag}"));
            self.theme(Locale::ZhCn, true);
            self.press(win, "/");
            self.frame(win, 360);
            self.shoot(win, &format!("edge-{tag}-keys"));
            self.cx
                .update_window(win, |_, w, cx| {
                    assert!(w.try_find("keymap").is_some());
                    w.press("escape", cx);
                    w.render_frame(cx);
                    assert!(w.try_find("keymap").is_none());
                    assert!(
                        w.find("quick-search").bounds().bottom() <= w.viewport_size().height,
                        "{tag}: search"
                    );
                })
                .unwrap();
            if cover {
                self.cx
                    .update_window(win, |_, w, cx| {
                        w.key_down("v", false, cx);
                        w.render_frame(cx);
                        w.press("/", cx);
                    })
                    .unwrap();
                self.frame(win, 730);
                self.shoot(win, &format!("edge-{tag}-peek"));
                self.cx
                    .update_window(win, |_, w, cx| {
                        assert!(w.try_find("peek-cover").is_some());
                        assert!(w.try_find("keymap").is_none());
                        w.key_up("v", cx);
                        w.render_frame(cx);
                        assert!(w.try_find("brief-total").is_none());
                    })
                    .unwrap();
            }
            if rows == 1 && matches!(tag, "start" | "nav") {
                self.cx
                    .update_window(win, |_, w, cx| w.click(("quick-period", 1usize), cx))
                    .unwrap();
                self.frame(win, 730);
                self.shoot(win, &format!("edge-{tag}-history"));
                self.cx.update(|cx| {
                    assert_eq!(
                        view.read(cx).rewind_state().unwrap().1,
                        if tag == "start" { 168 } else { 59 }
                    )
                });
            } else if rows == 1 {
                self.cx.update_window(win, |_, w, cx| w.click(("quick-back", 2usize), cx)).unwrap();
                self.frame(win, 420);
                self.shoot(win, &format!("edge-{tag}-back"));
                self.cx
                    .update_window(win, |_, w, _| assert!(w.try_find("quick-unpin").is_some()))
                    .unwrap();
                self.press(win, "escape");
            }
            if rows == 0 {
                self.press(win, "t");
                self.frame(win, 725);
                self.shoot(win, &format!("edge-{tag}-clock"));
                self.press(win, "/");
                self.frame(win, 390);
                self.shoot(win, &format!("edge-{tag}-trainer"));
            }
            self.close(win);
        }
    }
}
