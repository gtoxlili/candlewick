//! The candles, dates and anchor must pick the same bar on compact,
//! equal-date, live and incomplete histories. No orders or account calls.
use super::*;
use crate::{market::Turnover, ui::chart::geometry};

impl Studio {
    pub(super) fn volume(&mut self) {
        self.populate(true);
        let items = self.app.shared().model().settings.watchlist.clone();
        for (name, i, width, height, gap) in [
            ("spot", 0, 1200., 760., false),
            ("narrow", 0, 800., 500., false),
            ("interrupted", 0, 1160., 755., true),
            ("amount", 4, 1270., 798., false),
            ("metal", 3, 1200., 680., false),
            ("nav", 5, 860., 525., false),
        ] {
            let quote = self.app.shared().model().quotes[&items[i].id()];
            self.theme(Locale::ZhCn, true);
            let (w, model) =
                self.instrument((width, height), items[i].clone(), quote.last, quote.open, gap);
            self.theme(Locale::ZhCn, true);
            self.settle_chart(w);
            let read = |this: &mut Self| this.cx.update(|cx| model.read(cx).activity_reading());
            let press = |this: &mut Self, key: &str| {
                this.cx.update_window(w, |_, w, cx| w.press(key, cx)).unwrap();
                this.settle_chart(w);
            };
            let point_on = |this: &mut Self, back: usize| {
                this.cx
                    .update_window(w, |_, w, cx| {
                        let origin = w.find("Overlay").bounds().origin;
                        let m = model.read(cx);
                        let f = m.frame.get().unwrap();
                        let bars = m.market().unwrap().current().candles();
                        let bar = bars[bars.len() - 1 - back];
                        let map = geometry::dated(&f, m.analysis().candles());
                        let x = map.x(bar.time + f.candle_width * 0.5);
                        let bottom = f.plot_y + f.plot_h;
                        assert!(
                            (f.plot_x..f.plot_x + f.plot_w).contains(&x),
                            "visible {name} {back}"
                        );
                        assert!(f.time_axis() - bottom > 25., "height {name}: {f:?}");
                        let y = 0.4 * bottom + 0.6 * f.time_axis();
                        (origin + point(px(x as f32), px(y as f32)), bar.time)
                    })
                    .unwrap()
            };
            let elsewhere = |this: &mut Self| {
                this.cx
                    .update_window(w, |_, w, cx| w.pointer_move(point(px(30.), px(18.)), None, cx))
                    .unwrap();
                this.settle_chart(w);
            };
            elsewhere(self);
            if name == "nav" {
                assert_eq!(read(self), None);
                press(self, "q");
                press(self, "j");
                assert_eq!(read(self), None);
                self.close(w);
                continue;
            }
            self.shoot(w, &format!("volume-start-{name}"));
            assert_eq!(read(self), Some((false, None)));
            let (a, start) = point_on(self, if gap { 39 } else { 18 });
            let (b, end) = point_on(self, if gap { 38 } else { 20 });
            self.cx.update_window(w, |_, w, cx| w.pointer_move(a, None, cx)).unwrap();
            self.settle_chart(w);
            self.shoot(w, &format!("volume-hit-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.pointer_down(a, MouseButton::Left, cx);
                    w.render_frame(cx);
                })
                .unwrap();
            self.frame(w, 24);
            let picked = read(self).unwrap().1.expect("clicked a completed bar");
            assert_eq!(picked.0, start);
            assert_eq!(picked.2, gap);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.pointer_move(b, Some(MouseButton::Left), cx);
                    w.pointer_up(b, MouseButton::Left, cx);
                })
                .unwrap();
            self.settle_chart(w);
            elsewhere(self);
            let (pinned, mean, broken) = read(self).unwrap().1.unwrap();
            assert_eq!(pinned, end);
            assert_eq!(broken, gap);
            if i == 0 {
                self.cx.update(|cx| {
                    let m = model.read(cx);
                    let mut sums = (0., 0.);
                    let mut at = end;
                    for c in
                        m.market().unwrap().current().candles().iter().filter(|b| b.time >= end)
                    {
                        if c.time != at {
                            break;
                        }
                        let (Turnover::Spot(t) | Turnover::Split { total: t, .. }) = c.turnover
                        else {
                            break;
                        };
                        sums.0 += t.amount;
                        sums.1 += t.volume;
                        at += 60.;
                    }
                    assert_eq!(mean, Some(sums.0 / sums.1));
                });
            } else {
                assert_eq!(mean, None);
            }
            self.shoot(w, &format!("volume-anchor-{name}"));
            if matches!(name, "spot" | "narrow") {
                self.matrix(w, &format!("volume-watch-{name}"));
                self.theme(Locale::ZhCn, true);
            }
            press(self, "[");
            assert!(read(self).unwrap().1.unwrap().0 < end);
            press(self, "]");
            assert_eq!(read(self).unwrap().1.unwrap().0, end);
            if name == "metal" {
                press(self, "t");
                self.shoot(w, "volume-calendar");
                let (at, t) = point_on(self, 10);
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.pointer_move(at, None, cx);
                        w.pointer_down(at, MouseButton::Left, cx);
                        w.pointer_up(at, MouseButton::Left, cx);
                    })
                    .unwrap();
                self.settle_chart(w);
                assert_eq!(read(self).unwrap().1.unwrap().0, t);
                self.shoot(w, "volume-calendar-hover");
            }
            if i == 0 {
                press(self, "q");
                assert!(read(self).unwrap().0);
                self.shoot(w, &format!("volume-quantity-{name}"));
            }
            self.cx.update_window(w, |_, w, cx| w.press("q", cx)).unwrap();
            if self.motion && name == "spot" {
                for j in 0..=22 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("shut-volume-{j:03}"));
                }
            }
            self.settle_chart(w);
            assert_eq!(read(self), None);
            self.shoot(w, &format!("volume-off-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("Overlay").bounds();
                    let pt = b.bottom_right() - point(px(22.), px(14.));
                    w.pointer_move(pt, None, cx);
                    w.pointer_down(pt, MouseButton::Left, cx);
                    w.pointer_up(pt, MouseButton::Left, cx);
                })
                .unwrap();
            self.settle_chart(w);
            assert_eq!(read(self), Some((false, None)));
            elsewhere(self);
            press(self, "j");
            assert!(read(self).unwrap().1.is_some());
            self.shoot(w, &format!("volume-peak-{name}"));
            press(self, "escape");
            assert_eq!(read(self), Some((false, None)));
            self.close(w);
        }
    }
}
