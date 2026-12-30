//! Cross-year closures, linked time zones and a real drag on both surfaces.
use super::*;
use crate::{
    calendar::days_from_civil,
    market::hours::{MINUTE, Venue, Zone},
    ui::{hours::Target, workspace::Workspace},
    window::Route,
};

fn target(venue: Venue, at: i64) -> Route {
    Route::Hours(Target { venue: Some(venue), at: Some(at), zone: Zone::Local })
}

fn time(y: i64, m: u32, d: u32, h: i64, minute: i64) -> i64 {
    days_from_civil(y, m, d) * 86400 + h * 3600 + minute * 60
}

impl Studio {
    pub(super) fn hours(&mut self) {
        use Venue::*;
        self.populate(true);
        let original = self.app.shared().model().settings.watchlist.clone();
        for h in [687., 546., 350.] {
            let (w, _) = self.open(Kind::Glance, ui::glance::WIDTH, h, |app, w, cx| {
                cx.new(|cx| ui::glance::Glance::new(app, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(w, 840);
            self.shoot(w, &format!("hours-entry-{h}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    if h == 546. {
                        w.click("quick-hours", cx);
                    } else {
                        w.press("t", cx);
                    }
                })
                .unwrap();
            self.cx.run_until_parked();
            self.frame(w, 812);
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("hours-timeline").bounds();
                    assert!(b.bottom() <= w.viewport_size().height);
                    let at =
                        point(b.left() + px(46.), b.top() + px(if h < 400. { 62. } else { 77. }));
                    w.pointer_down(at, MouseButton::Left, cx);
                    w.pointer_up(at, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(w, 730);
            self.matrix(w, &format!("clock-small-{h}"));
            self.theme(Locale::ZhCn, true);
            for i in 0..3 {
                self.cx.update_window(w, |_, w, cx| w.press("down", cx)).unwrap();
                if h == 546. && self.motion {
                    for j in 0..=40 {
                        self.frame(w, 16);
                        self.shoot(w, &format!("clock-turn-{i}-{j:03}"));
                    }
                } else {
                    self.frame(w, 755);
                }
                self.shoot(w, &format!("clock-{h}-{i}"));
            }
            self.cx.update_window(w, |_, w, cx| w.press("t", cx)).unwrap();
            self.frame(w, 790);
            self.cx
                .update_window(w, |_, w, _| assert!(w.try_find("quick-market").is_some()))
                .unwrap();
            self.close(w);
        }
        let sample = time(2026, 12, 31, 4, 9);
        for (width, height) in [(1200., 760.), (800., 500.), (980., 640.), (1550., 990.)] {
            let (w, view) = self.open(Kind::Workspace, width, height, move |app, w, cx| {
                cx.new(|cx| Workspace::new(app, target(HongKong, sample), w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(w, 803);
            self.matrix(w, &format!("clock-{width}"));
            self.theme(Locale::ZhCn, true);
            let current = |this: &mut Self| this.cx.update(|cx| view.read(cx).clock_target(cx));
            self.frame(w, 180);
            assert_eq!(self.frame(w, 16), 0, "a clock between ticks must be idle");
            for _ in 0..3 {
                self.cx.update_window(w, |_, w, cx| w.press("z", cx)).unwrap();
            }
            assert_eq!(
                current(self),
                Target { venue: Some(HongKong), at: Some(sample), zone: Zone::Local }
            );
            self.cx.update_window(w, |_, w, cx| w.press("n", cx)).unwrap();
            assert_eq!(current(self).at, Some(sample + MINUTE));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("down", cx);
                    w.press("z", cx);
                })
                .unwrap();
            self.frame(w, 730);
            self.shoot(w, &format!("clock-gold-{width}"));
            self.cx.update_window(w, |_, w, cx| w.press("n", cx)).unwrap();
            assert_eq!(current(self).at, Some(time(2026, 12, 31, 7, 30)));
            self.cx.update_window(w, |_, w, cx| w.press("n", cx)).unwrap();
            assert_eq!(current(self).at, Some(time(2027, 1, 4, 1, 0)));
            // Dragging the facade rotates only the building.
            let before = current(self);
            let drag = |this: &mut Self, rx: f32, ry: f32, dx: f32, dy: f32| {
                this.cx
                    .update_window(w, |_, w, cx| {
                        let b = w.find("hours-model").bounds();
                        let a = b.origin + point(b.size.width * rx, b.size.height * ry);
                        let end = a + point(px(dx), px(dy));
                        w.pointer_down(a, MouseButton::Left, cx);
                        w.pointer_move(end, Some(MouseButton::Left), cx);
                        w.pointer_up(end, MouseButton::Left, cx);
                    })
                    .unwrap();
                this.frame(w, 49);
            };
            drag(self, 0.48, 0.43, 84., -19.);
            assert_eq!(before, current(self));
            self.shoot(w, &format!("clock-spin-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("0", cx);
                    w.press("down", cx);
                })
                .unwrap();
            self.frame(w, 730);
            self.shoot(w, &format!("clock-ny-{width}"));
            let before = current(self);
            let center = self
                .cx
                .update_window(w, |_, w, _| {
                    let size = w.find("hours-model").bounds().size;
                    let d = candlewick_prism::venue::Dial::new(
                        size.width.into(),
                        size.height.into(),
                        0.295,
                    );
                    (d.center.1 + d.radii.1) / f32::from(size.height)
                })
                .unwrap();
            drag(self, 0.5, center, -59., 0.);
            let after = current(self);
            assert!(after.at > before.at, "the front rim winds the clock at {width}");
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("down", cx);
                    w.press("z", cx);
                })
                .unwrap();
            self.frame(w, 701);
            self.shoot(w, &format!("clock-cn-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("hours-timeline").bounds();
                    let a = b.center();
                    w.pointer_down(a, MouseButton::Left, cx);
                    w.pointer_move(a + point(px(34.), px(0.)), Some(MouseButton::Left), cx);
                    w.pointer_up(a, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(w, 773);
            self.shoot(w, &format!("clock-tap-{width}"));
            if width == 1200. {
                for (name, at) in [
                    ("early", time(2026, 11, 27, 17, 25)),
                    ("spring", time(2027, 3, 14, 7, 0)),
                    ("fall", time(2027, 11, 7, 6, 30)),
                    ("holiday", time(2027, 7, 5, 16, 30)),
                    ("extended", time(2028, 7, 3, 16, 30)),
                    ("unknown", time(2030, 1, 4, 16, 30)),
                ] {
                    self.cx
                        .update_window(w, |_, w, cx| {
                            let route = Route::Hours(Target {
                                venue: Some(NewYork),
                                zone: Zone::Market(NewYork),
                                at: Some(at),
                            });
                            view.update(cx, |v, cx| v.navigate(route, w, cx));
                        })
                        .unwrap();
                    self.frame(w, 764);
                    self.shoot(w, &format!("clock-{name}"));
                    if name == "early" {
                        self.cx
                            .update_window(w, |_, w, cx| {
                                let b = w.find("hours-timeline").bounds();
                                let start = point(b.center().x, b.top() + px(45.));
                                let end = start + point(px(34.), px(0.));
                                w.pointer_down(start, MouseButton::Left, cx);
                                w.pointer_move(end, Some(MouseButton::Left), cx);
                            })
                            .unwrap();
                        self.frame(w, 104);
                        let dragging = current(self);
                        assert_eq!(dragging.zone, Zone::Market(NewYork));
                        self.cx
                            .update_window(w, |_, w, cx| {
                                let b = w.find("hours-timeline").bounds();
                                w.pointer_up(
                                    point(b.center().x + px(34.), b.top() + px(45.)),
                                    MouseButton::Left,
                                    cx,
                                );
                            })
                            .unwrap();
                        let released = current(self);
                        assert_eq!(released.at, dragging.at);
                        assert_eq!(released.zone, Zone::Market(Mainland));
                        self.cx
                            .update_window(w, |_, w, cx| {
                                view.update(cx, |v, cx| v.navigate(target(NewYork, at), w, cx));
                            })
                            .unwrap();
                        self.frame(w, 762);
                        self.shoot(w, "clock-mirror");
                        self.cx
                            .update_window(w, |_, w, cx| w.click("hours-exception", cx))
                            .unwrap();
                        self.frame(w, 65);
                        let special = current(self).at.unwrap();
                        assert_eq!(NewYork.local(special).day, 24);
                        assert_eq!(NewYork.local(special).month, 12);
                        self.cx.update_window(w, |_, w, cx| w.press("shift-h", cx)).unwrap();
                        assert_eq!(NewYork.local(current(self).at.unwrap()).day, 27);
                    }
                    if name == "unknown" {
                        self.cx
                            .update_window(w, |_, w, cx| w.click("hours-exception", cx))
                            .unwrap();
                        self.frame(w, 63);
                        let last = NewYork.local(current(self).at.unwrap());
                        assert_eq!((last.year, last.month, last.day), (2029, 12, 25));
                    }
                }
            }
            self.cx.update_window(w, |_, w, cx| w.press("space", cx)).unwrap();
            assert_eq!(current(self).at, None);
            self.close(w);
        }
        let (w, view) = self.open(Kind::Workspace, 1020., 620., |app, w, cx| {
            cx.new(|cx| Workspace::new(app, Route::Market, w, cx))
        });
        self.frame(w, 812);
        self.cx.update_window(w, |_, w, cx| w.click("desk-hours", cx)).unwrap();
        self.cx.run_until_parked();
        self.cx.update(|cx| assert!(matches!(view.read(cx).route(), Route::Hours(_))));
        self.frame(w, 835);
        self.cx
            .update_window(w, |_, w, cx| {
                for key in ["down", "z", "]", "right", "shift-right"] {
                    w.press(key, cx);
                }
            })
            .unwrap();
        let target = self.cx.update(|cx| view.read(cx).clock_target(cx));
        assert!(target.at.is_some());
        self.cx.update_window(w, |_, w, cx| w.press("t", cx)).unwrap();
        self.cx.run_until_parked();
        self.cx.update(|cx| assert_eq!(view.read(cx).route(), &Route::Market));
        self.frame(w, 120);
        self.cx.update_window(w, |_, w, cx| w.press(primary!("]"), cx)).unwrap();
        self.frame(w, 731);
        self.cx.update(|cx| assert_eq!(view.read(cx).clock_target(cx), target));
        self.close(w);
        assert_eq!(self.app.shared().model().settings.watchlist, original);
    }
}
