//! Chronology and reversal on the same small panel. No provider access.

use super::*;
use crate::{
    market::Candle,
    ui::glance::{Glance, rewind::Replay},
};

pub(super) fn history(app: &App) -> Replay {
    let m = app.shared().model();
    let mut rows = std::collections::HashMap::new();
    let at = crate::calendar::now().as_secs() as i64;
    for (index, item) in m.settings.watchlist.iter().enumerate() {
        let close = m.quotes[&item.id()].last;
        if index == 6 {
            continue;
        }
        for (step, n) in [(900, 98), (3600, 170), (86400, 126)] {
            let mut value = close;
            let local_days = step == 86400 && index >= 3;
            let t = if index == 5 {
                m.quotes[&item.id()].time.source.unwrap() as i64 / 1000
            } else {
                at
            };
            let mut day = (t + 28800) / 86400;
            let mut series = Vec::new();
            let mut seed = 368414_u64 + index as u64;
            for i in 0..n {
                let mut noise = || {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    (seed >> 32) as f64 / u32::MAX as f64 - 0.5
                };
                let swing = if (n / 4..n * 3 / 5).contains(&i) { 0.0094 } else { 0.0041 };
                let open = value * (1. + swing * (noise() + noise() + noise()) - 0.00011);
                let time = if local_days {
                    while (day + 3).rem_euclid(7) >= 5 {
                        day -= 1;
                    }
                    day -= 1;
                    (day + 1) * 86400 - 28800
                } else {
                    (at / step - i) * step
                };
                if index != 1 || !(31..40).contains(&i) {
                    series.push(Candle {
                        time: time as f64,
                        open,
                        close: value,
                        low: open.min(value),
                        high: open.max(value),
                        turnover: Default::default(),
                        origin: Default::default(),
                    });
                }
                value = open;
            }
            series.reverse();
            rows.insert((item.id(), step), series);
        }
    }
    Replay { at, rows }
}

impl Studio {
    pub(super) fn rewind(&mut self) {
        self.populate(true);
        for h in [546., 687., 454.] {
            let replay = history(&self.app);
            let (window, view) = self.open(Kind::Glance, ui::glance::WIDTH, h, |app, w, cx| {
                cx.new(|cx| {
                    let mut panel = Glance::new(app, w, cx);
                    panel.replay_closes(replay);
                    panel
                })
            });
            self.theme(Locale::ZhCn, true);
            self.frame(window, 800);
            self.cx
                .update_window(window, |_, w, cx| {
                    if h == 546. {
                        w.click("quick-glass", cx);
                    } else {
                        w.press("d", cx);
                    }
                    w.render_frame(cx);
                    assert_eq!(view.read(cx).rewind_state(), Some((0, 96, false)));
                })
                .unwrap();
            if self.motion && h == 546. {
                for i in 0..=38 {
                    self.shoot(window, &format!("reveal-{i:03}"));
                    self.frame(window, 16);
                }
            }
            self.frame(window, 630);
            self.matrix(window, &format!("reel-{h}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.render_frame(cx);
                    let plot = w.find("rewind-plot").bounds();
                    assert!(plot.size.height > px(130.));
                    assert!(w.find("rewind-notes").bounds().bottom() <= w.viewport_size().height);
                    w.key_down("space", false, cx);
                })
                .unwrap();
            if self.motion && h == 546. {
                for i in 0..=31 {
                    self.frame(window, 16);
                    self.shoot(window, &format!("revolve-{i:03}"));
                }
            }
            self.frame(window, 600);
            self.shoot(window, &format!("reel-return-{h}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.key_up("space", cx);
                    w.render_frame(cx);
                    let b = w.find("rewind-plot").bounds();
                    let at = |t: f32| {
                        point(
                            b.left() + b.size.width * candlewick_prism::rewind::time_x(t),
                            b.center().y,
                        )
                    };
                    w.pointer_move(at(0.25), None, cx);
                    w.pointer_down(at(0.25), MouseButton::Left, cx);
                    w.pointer_move(at(0.75), Some(MouseButton::Left), cx);
                    w.pointer_up(at(0.75), MouseButton::Left, cx);
                    w.render_frame(cx);
                    assert_eq!(view.read(cx).rewind_state(), Some((24, 72, false)));
                })
                .unwrap();
            self.frame(window, 572);
            self.shoot(window, &format!("reel-pin-{h}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.press("shift-left", cx);
                    w.press("right", cx);
                    w.click("rewind-flip", cx);
                    w.render_frame(cx);
                    assert_eq!(view.read(cx).rewind_state(), Some((25, 71, true)));
                })
                .unwrap();
            self.frame(window, 580);
            self.shoot(window, &format!("reel-change-{h}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.press("escape", cx);
                    w.click("rewind-flip", cx);
                    w.render_frame(cx);
                    w.press("]", cx);
                    w.render_frame(cx);
                    assert_eq!(view.read(cx).rewind_state(), Some((0, 168, false)));
                })
                .unwrap();
            self.frame(window, 695);
            self.shoot(window, &format!("reel-week-{h}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    let b = w.find("rewind-ticks").bounds();
                    w.pointer_move(b.center(), None, cx);
                    w.render_frame(cx);
                    assert_eq!(view.read(cx).rewind_state(), Some((84, 168, false)));
                })
                .unwrap();
            self.frame(window, 180);
            self.shoot(window, &format!("reel-strip-{h}"));
            self.cx.update_window(window, |_, w, cx| w.click("rewind-next", cx)).unwrap();
            self.frame(window, 705);
            self.shoot(window, &format!("reel-gap-{h}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    let b = w.find("rewind-plot").bounds();
                    let x = candlewick_prism::rewind::time_x(134. / 168.);
                    w.pointer_move(point(b.left() + b.size.width * x, b.center().y), None, cx);
                    w.render_frame(cx);
                    assert!(w.try_find("rewind-hole").is_some());
                })
                .unwrap();
            self.frame(window, 180);
            self.shoot(window, &format!("reel-hole-{h}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    for _ in 0..4 {
                        w.press("down", cx);
                        w.render_frame(cx);
                    }
                    assert_eq!(view.read(cx).rewind_state(), Some((0, 19, false)));
                })
                .unwrap();
            self.frame(window, 704);
            if h == 687. {
                self.matrix(window, "reel-nav");
            } else {
                self.shoot(window, &format!("reel-nav-{h}"));
            }
            self.cx
                .update_window(window, |_, w, cx| {
                    w.press("down", cx);
                    w.render_frame(cx);
                    assert!(w.try_find("rewind-failed").is_some());
                })
                .unwrap();
            self.frame(window, 700);
            self.shoot(window, &format!("reel-fail-{h}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.press("escape", cx);
                    w.render_frame(cx);
                    assert!(w.try_find("quick-glass").is_some());
                })
                .unwrap();
            self.frame(window, 812);
            self.close(window);
        }
    }
}

impl Studio {
    pub(super) fn keys(&mut self) {
        for full in [false, true] {
            self.populate(full);
            let h = ui::glance::height(&self.app);
            let replay = history(&self.app);
            let (win, view) = self.open(Kind::Glance, ui::glance::WIDTH, h, |app, w, cx| {
                cx.new(|cx| {
                    let mut panel = Glance::new(app, w, cx);
                    panel.replay_closes(replay);
                    panel
                })
            });
            self.theme(Locale::ZhCn, true);
            self.frame(win, 850);
            self.shoot(win, &format!("map-base-{h}"));
            self.cx.update_window(win, |_, w, cx| w.key_down("/", false, cx)).unwrap();
            if self.motion && full {
                for i in 0..21 {
                    self.frame(win, 16);
                    self.shoot(win, &format!("map-open-{i:03}"));
                }
            }
            self.frame(win, 320);
            self.cx
                .update_window(win, |_, w, cx| {
                    assert!(w.try_find("keymap").is_some());
                    w.key_up("/", cx);
                })
                .unwrap();
            self.frame(win, 50);
            self.cx
                .update_window(win, |_, w, cx| {
                    assert!(w.try_find("keymap").is_none());
                    w.click("quick-map", cx);
                })
                .unwrap();
            self.frame(win, 400);
            self.matrix(win, &format!("map-{h}"));
            self.cx.update_window(win, |_, w, cx| w.click("map-tap-d", cx)).unwrap();
            self.frame(win, 540);
            self.cx
                .update_window(win, |_, w, cx| {
                    assert!(w.try_find("keymap").is_none());
                    assert!(
                        view.read(cx).rewind_state().is_some(),
                        "clicking the history cap opens D"
                    );
                    w.press("/", cx);
                })
                .unwrap();
            self.frame(win, 390);
            self.matrix(win, &format!("map-history-{h}"));
            self.cx.update_window(win, |_, w, cx| w.press("escape", cx)).unwrap();
            self.frame(win, 16);
            self.cx
                .update_window(win, |_, w, cx| {
                    assert!(view.read(cx).rewind_state().is_some());
                    w.press("d", cx);
                })
                .unwrap();
            self.frame(win, 720);
            if full {
                self.cx.update_window(win, |_, w, cx| w.key_down("p", false, cx)).unwrap();
                self.frame(win, 730);
                self.cx.update_window(win, |_, w, cx| w.key_down("p", true, cx)).unwrap();
                self.frame(win, 32);
                self.cx
                    .update_window(win, |_, w, cx| {
                        w.key_up("p", cx);
                        assert!(
                            w.try_find("brief-total").is_some(),
                            "auto-repeat must keep P open"
                        );
                    })
                    .unwrap();
                self.cx.update_window(win, |_, w, cx| w.press("/", cx)).unwrap();
                self.frame(win, 320);
                self.matrix(win, "map-wallet");
                self.cx.update_window(win, |_, w, cx| w.press("p", cx)).unwrap();
                self.frame(win, 300);
            }
            self.cx.update_window(win, |_, w, cx| w.press("t", cx)).unwrap();
            self.frame(win, 960);
            self.cx.update_window(win, |_, w, cx| w.press("/", cx)).unwrap();
            self.frame(win, 350);
            self.matrix(win, &format!("map-clock-{h}"));
            self.close(win);
        }
    }
}
