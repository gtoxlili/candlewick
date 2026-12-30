//! The two handles, rotating instrument, price list and chart handoff
//! all share one selection on a frozen local clock.
use super::*;
use crate::ui::glance::Glance;
impl Studio {
    pub(super) fn dial(&mut self) {
        for (width, height, name) in
            [(440., 687., "wide"), (388., 424., "short"), (440., 546., "mid")]
        {
            self.populate(true);
            let (window, v) = self
                .open(Kind::Glance, width, height, |a, w, cx| cx.new(|cx| Glance::new(a, w, cx)));
            let state = |s: &mut Self| s.cx.update(|cx| v.read(cx).dial_state());
            let press = |s: &mut Self, k: &str| {
                s.cx.update_window(window, |_, w, cx| w.press(k, cx)).unwrap();
                s.frame(window, 66);
            };
            self.theme(Locale::ZhCn, true);
            self.frame(window, 900);
            self.shoot(window, &format!("dial-before-{name}"));
            if name == "mid" {
                press(self, "i");
            } else {
                self.cx
                    .update_window(window, |_, w, cx| {
                        let b = w.find("quick-timeline").bounds();
                        let pt = |u: f32| point(b.left() + b.size.width * u, b.center().y);
                        let (a, t) = if name == "wide" {
                            (pt(0.16), pt(0.87))
                        } else {
                            (pt(0.87), pt(0.16))
                        };
                        w.pointer_move(a, None, cx);
                        w.pointer_down(a, MouseButton::Left, cx);
                        w.render_frame(cx);
                        w.pointer_move(t, Some(MouseButton::Left), cx);
                        w.render_frame(cx);
                        w.pointer_up(t, MouseButton::Left, cx);
                    })
                    .unwrap();
            }
            let entered = state(self).expect("drag or key entered time dial");
            assert!(entered.a < entered.b && entered.b == entered.t);
            if self.motion && name == "wide" {
                for i in 0..=30 {
                    self.frame(window, 16);
                    self.shoot(window, &format!("dial-open-{i:03}"));
                }
            }
            self.frame(window, 600);
            self.matrix(window, &format!("dial-{name}"));
            self.theme(Locale::ZhCn, true);
            self.frame(window, 640);
            let at = self
                .cx
                .update_window(window, |_, w, cx| {
                    let b = w.find("dial-face").bounds();
                    w.pointer_move(b.center(), None, cx);
                    w.pointer_down(b.center(), MouseButton::Left, cx);
                    b.center()
                })
                .unwrap();
            let n = if self.measure {
                120
            } else if self.motion && name == "wide" {
                48
            } else {
                4
            };
            let mut dt = Vec::new();
            let mut end = at;
            for i in 0..=n {
                let mark = Instant::now();
                end = at + point(px(i as f32 * 82. / n as f32), px(0.));
                self.cx
                    .update_window(window, |_, w, cx| {
                        w.pointer_move(end, Some(MouseButton::Left), cx)
                    })
                    .unwrap();
                self.frame(window, 16);
                dt.push(mark.elapsed().as_micros());
                if self.motion && name == "wide" {
                    self.shoot(window, &format!("dial-turn-{i:03}"));
                }
            }
            if self.measure {
                dt.sort_unstable();
                println!(
                    "dial {name} drag+draw n={n} p50={}us p95={}us",
                    dt[n / 2],
                    dt[n * 95 / 100]
                );
            }
            self.cx
                .update_window(window, |_, w, cx| w.pointer_up(end, MouseButton::Left, cx))
                .unwrap();
            self.frame(window, 32);
            let rotated = state(self).unwrap();
            assert_eq!((entered.a, entered.b), (rotated.a, rotated.b));
            assert!(rotated.a < rotated.t && rotated.t < rotated.b);
            self.shoot(window, &format!("dial-turned-{name}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    let position = w.find("dial-face").bounds().center();
                    w.pointer_move(position, None, cx);
                    w.dispatch_event(
                        gpui_kit::PlatformInput::Pinch(gpui_kit::PinchEvent {
                            position,
                            delta: 1.,
                            ..Default::default()
                        }),
                        cx,
                    );
                })
                .unwrap();
            self.frame(window, 16);
            let zoomed = state(self).unwrap();
            assert_eq!(zoomed.t, rotated.t);
            assert!((2 * (zoomed.b - zoomed.a)).abs_diff(rotated.b - rotated.a) <= 1);
            self.shoot(window, &format!("dial-zoom-{name}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.scroll("dial-face", gpui_kit::ScrollDelta::Lines(point(0., 1.)), cx);
                })
                .unwrap();
            self.frame(window, 16);
            assert!(state(self).unwrap().t < zoomed.t);
            press(self, "[");
            press(self, "left");
            assert!(state(self).unwrap().t < rotated.t);
            press(self, "h");
            let peak = state(self).unwrap();
            press(self, "l");
            let low = state(self).unwrap();
            assert!(peak.prices[1].unwrap().1 > low.prices[1].unwrap().1);
            press(self, "down");
            let peer = state(self).unwrap();
            assert_eq!(peer.t, low.t);
            self.shoot(window, &format!("dial-peer-{name}"));
            self.cx.update(|cx| {
                let route = v.read(cx).selected_chart().unwrap();
                let crate::window::Route::Instrument(_, Some(bookmark)) = route else {
                    panic!("interval missing")
                };
                assert_eq!(bookmark.observations().map(|(t, p)| Some((t as u64, p))), peer.prices);
            });
            press(self, "/");
            self.frame(window, 510);
            self.shoot(window, &format!("dial-guide-{name}"));
            press(self, "escape");
            press(self, "g");
            assert!(state(self).is_none());
            assert_eq!(self.cx.update(|cx| v.read(cx).live_anchor(peer.index)), peer.prices[1]);
            self.frame(window, 610);
            self.shoot(window, &format!("dial-after-{name}"));
            self.close(window);
        }
    }
}
