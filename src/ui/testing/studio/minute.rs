//! Pull the actual price, not the inspection button. Different symbols
//! in this fixture intentionally have different cadences. Two messages
//! at the same millisecond straddle a correction in a second symbol.

use super::*;
use crate::ui::glance::Glance;

impl Studio {
    fn record_minute(&mut self) -> u64 {
        self.populate(true);
        let mut m = self.app.shared().model();
        m.tape = crate::tape::Tape::new(&m.settings);
        let rows = m.settings.watchlist.clone();
        let start = crate::portfolio::now_ms() as u64 - 46_200;
        let mut write = |index: usize, ms: u64, price: f64, gap: bool| {
            let id = rows[index].id();
            let mut q = m.quotes[&id];
            q.last = price;
            q.time.received = ms as f64;
            if gap {
                m.tape.interrupt_one(&id);
            }
            m.tape.record(&id, q);
            m.quotes.insert(id, q);
        };
        for i in 0..=46 {
            let ms = start + i * 1000;
            let n = i as f64;
            write(
                0,
                ms,
                84_000. + n * 0.42 + 7. * (n * 0.27).sin() + 2.68 * (n * 1.2).cos(),
                false,
            );
            if i == 29 {
                write(0, ms, 83991.73, false);
                write(1, ms, 3160., false);
                write(0, ms, 84019., false);
            }
            if i % 2 == 0 {
                write(1, ms - 174, 3182.28 + 2.4 * (n * 0.5).cos(), i == 24);
            }
            if i % 3 == 0 {
                write(2, ms - 348, 140. + 0.02 * n, false);
            }
            if i % 7 == 0 {
                write(3, ms - 45, 875. - 0.012 * n, false);
            }
            if i % 8 == 0 {
                write(4, ms, 4.237, true);
            }
            write(5, ms, 3.005, false);
        }
        start + 29000
    }

    pub(super) fn minute(&mut self) {
        for (width, height, tag) in
            [(440., 687., "wide"), (388., 424., "short"), (440., 546., "mid")]
        {
            let moment = self.record_minute();
            let (window, v) = self
                .open(Kind::Glance, width, height, |a, w, cx| cx.new(|cx| Glance::new(a, w, cx)));
            let state = |s: &mut Self| s.cx.update(|cx| v.read(cx).minute_state());
            self.theme(Locale::ZhCn, true);
            self.frame(window, 900);
            self.shoot(window, &format!("minute-entry-{tag}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    if tag == "wide" {
                        let p = w.find("quick-price").bounds().center();
                        w.pointer_down(p, MouseButton::Left, cx);
                        w.pointer_move(p + point(px(0.), px(20.)), Some(MouseButton::Left), cx);
                    } else if tag == "short" {
                        w.click("quick-minute", cx);
                    } else {
                        w.press("z", cx);
                    }
                })
                .unwrap();
            self.frame(window, 20);
            assert!(state(self).is_some(), "entered with {tag}");
            if self.motion && tag == "wide" {
                for i in 0..=38 {
                    self.frame(window, 16);
                    self.shoot(window, &format!("minute-spool-{i:03}"));
                }
            }
            self.frame(window, 750);
            if tag == "wide" {
                self.cx
                    .update_window(window, |_, w, cx| {
                        let end = w.find("minute-tape").bounds().center();
                        w.pointer_move(end, Some(MouseButton::Left), cx);
                        w.pointer_up(end, MouseButton::Left, cx);
                    })
                    .unwrap();
                self.frame(window, 30);
                assert!(state(self).unwrap().4 > 1., "pulled to zoom");
                self.shoot(window, "minute-down");
            }
            self.cx
                .update_window(window, |_, w, cx| {
                    w.press("space", cx);
                    w.press("l", cx);
                })
                .unwrap();
            self.frame(window, 100);
            assert_eq!(state(self), Some((0, 30, moment, 83991.73, 1.)));
            assert_eq!(self.frame(window, 32), 0);
            self.matrix(window, &format!("minute-{tag}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.press("right", cx);
                    w.press("]", cx);
                    w.press("]", cx);
                })
                .unwrap();
            self.frame(window, 42);
            self.shoot(window, &format!("minute-twin-{tag}"));
            assert_eq!(state(self), Some((0, 31, moment, 84019., 4.)));
            self.cx.update_window(window, |_, w, cx| w.press("down", cx)).unwrap();
            self.frame(window, 21);
            self.shoot(window, &format!("minute-peer-{tag}"));
            assert_eq!(state(self).unwrap().0, 1);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.press("up", cx);
                    w.press("l", cx);
                    w.press("/", cx);
                })
                .unwrap();
            self.frame(window, 455);
            self.shoot(window, &format!("minute-keys-{tag}"));
            self.cx.update_window(window, |_, w, cx| w.press("escape", cx)).unwrap();
            self.frame(window, 400);
            self.cx.update_window(window, |_, w, cx| w.press("enter", cx)).unwrap();
            self.frame(window, 800);
            self.shoot(window, &format!("minute-held-{tag}"));
            self.cx.update(|cx| {
                let view = v.read(cx);
                assert_eq!(view.live_anchor(0), Some((moment, 83991.73)));
                assert_eq!(view.live_anchor(1).unwrap().0, moment - 1174);
                assert_eq!(view.live_anchor(4), None);
                assert_eq!(view.live_anchor(5), None);
            });
            self.press(window, "i");
            self.frame(window, 570);
            self.shoot(window, &format!("minute-dial-{tag}"));
            self.cx.update(|cx| {
                assert_eq!(v.read(cx).dial_state().unwrap().prices[0], Some((moment, 83991.73)));
            });
            self.press(window, "down");
            self.cx.update(|cx| {
                assert_eq!(v.read(cx).dial_state().unwrap().prices[0].unwrap().0, moment - 1174);
            });
            self.press(window, "up");
            self.press(window, "home");
            self.press(window, "g");
            self.frame(window, 750);
            self.cx.update(|cx| {
                let view = v.read(cx);
                assert_eq!(view.live_anchor(0), Some((moment, 83991.73)));
                assert_eq!(view.live_anchor(1).unwrap().0, moment - 1174);
                assert_eq!(view.live_anchor(4), None);
            });
            self.cx.update_window(window, |_, w, cx| w.press("z", cx)).unwrap();
            self.frame(window, 657);
            assert_eq!(state(self).unwrap().3, 83991.73, "reopen the same correction");
            self.cx
                .update_window(window, |_, w, cx| {
                    if tag == "wide" {
                        w.click("minute-common", cx);
                    } else {
                        w.press("c", cx);
                    }
                })
                .unwrap();
            self.frame(window, 26);
            assert_eq!(
                state(self).unwrap().2,
                moment - 5000,
                "before 24s the ETH interval has a gap"
            );
            self.shoot(window, &format!("minute-common-{tag}"));
            self.close(window);
        }
    }
}
