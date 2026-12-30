//! Start on a small watchlist mark. Hold it through an update from a
//! different edition of the same five-second bucket. Select in two axes
//! and carry exactly the displayed receipts back to the live view.
use super::*;
use crate::ui::glance::Glance;

impl Studio {
    pub(super) fn rack(&mut self) {
        for (width, height, tag, n) in [
            (440., 546., "first", 3usize),
            (440., 687., "mixed", 7),
            (354., 425., "compact", 7),
            (440., 687., "full", 30),
            (353., 454., "thin", 30),
        ] {
            self.populate(n > 3);
            if n == 30 {
                self.dense();
            }
            let (win, v) = self.open(Kind::Glance, width, height, |app, w, cx| {
                cx.new(|cx| Glance::new(app, w, cx))
            });
            let state = |this: &mut Self| this.cx.update(|cx| v.read(cx).rack_state());
            self.theme(Locale::ZhCn, true);
            self.frame(win, 793);
            let grip =
                self.cx.update_window(win, |_, w, _| w.find("quick-strip").bounds()).unwrap();
            let from = |i: usize| {
                point(
                    grip.left() + grip.size.width * ((i as f32 + 0.5) / n as f32),
                    grip.center().y,
                )
            };
            let start = from(1);
            let high = point(start.x, start.y * 0.55);
            self.cx
                .update_window(win, |_, w, cx| {
                    w.pointer_move(start, None, cx);
                    w.pointer_down(start, MouseButton::Left, cx);
                    w.pointer_move(high, Some(MouseButton::Left), cx);
                })
                .unwrap();
            let snap = state(self).expect("upward drag takes a snapshot");
            assert_eq!(snap.active, 1, "vertical detent must keep the gripped instrument");
            assert_eq!(snap.points.len(), n);
            let expected = {
                let mut m = self.app.shared().model();
                let id = m.settings.watchlist[1].id();
                let mut q = m.quotes[&id];
                assert_eq!(snap.points[1][1], Some((q.time.received as u64, q.last)));
                let expected = m
                    .settings
                    .watchlist
                    .iter()
                    .map(|item| {
                        let data = m.tape.samples(&item.id(), 0);
                        let latest = data.iter().rev().find(|s| s.at <= snap.at)?;
                        (snap.at - latest.at <= 10_000).then_some((latest.at, latest.price))
                    })
                    .collect::<Vec<_>>();
                q.last += 4.5;
                m.quotes.insert(id.clone(), q);
                m.tape.record(&id, q);
                expected
            };
            self.app.notify(Topic::Quotes);
            self.cx.run_until_parked();
            for (i, read) in expected.iter().enumerate() {
                assert_eq!(snap.points[i][0], *read, "unaligned row {i} at {}", snap.at);
            }
            if self.motion && tag == "mixed" {
                for j in 0..24 {
                    self.frame(win, 16);
                    self.shoot(win, &format!("slits-{j:03}"));
                }
            }
            self.frame(win, 490);
            self.matrix(win, &format!("rack-{tag}"));
            self.theme(Locale::ZhCn, true);
            self.frame(win, 32);
            assert_eq!(state(self), Some(snap), "the same millisecond was revised");
            let edge = point(px(width - 16.), px(132.));
            self.cx
                .update_window(win, |_, w, cx| {
                    w.pointer_move(edge, Some(MouseButton::Left), cx);
                })
                .unwrap();
            self.frame(win, 24);
            let last = state(self).unwrap();
            assert_eq!(last.active, n - 1);
            self.shoot(win, &format!("rack-edge-{tag}"));
            if self.measure || (self.motion && tag == "mixed") {
                let mut times = vec![];
                for i in 0..120 {
                    let t = i as f32 / 119.;
                    let pos = point(
                        px(20. + (width - 44.) * t),
                        px(80. + (f32::from(start.y) - 115.) * (0.5 - 0.5 * (t * 7.).cos())),
                    );
                    let then = Instant::now();
                    self.cx
                        .update_window(win, |_, w, cx| {
                            w.pointer_move(pos, Some(MouseButton::Left), cx)
                        })
                        .unwrap();
                    self.frame(win, 16);
                    times.push(then.elapsed().as_micros());
                    if self.motion && tag == "mixed" {
                        self.shoot(win, &format!("comb-{i:03}"));
                    }
                }
                times.sort_unstable();
                println!(
                    "Watchlist rewind {tag}, 120 drags p50={}us p95={}us, no readback",
                    times[60], times[113]
                );
            }
            self.cx
                .update_window(win, |_, w, cx| {
                    w.pointer_move(high, Some(MouseButton::Left), cx);
                    w.pointer_up(high, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(win, 750);
            assert!(state(self).is_none());
            self.cx
                .update_window(win, |_, w, cx| {
                    let g = v.read(cx);
                    assert_eq!(g.active(), 1);
                    for (i, pt) in expected.iter().enumerate() {
                        assert_eq!(g.live_anchor(i), *pt, "pin changed after exit, row {i}");
                    }
                    w.find("quick-unpin");
                })
                .unwrap();
            self.shoot(win, &format!("rack-held-{tag}"));
            // Move back into the detent to cancel without discarding a pin.
            self.cx
                .update_window(win, |_, w, cx| {
                    let b = w.find("quick-strip").bounds().center();
                    w.pointer_move(b, None, cx);
                    w.pointer_down(b, MouseButton::Left, cx);
                    w.pointer_move(high, Some(MouseButton::Left), cx);
                    w.render_frame(cx);
                    w.pointer_move(b, Some(MouseButton::Left), cx);
                    w.render_frame(cx);
                    w.pointer_up(b, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(win, 502);
            assert!(state(self).is_none());
            assert_eq!(self.cx.update(|cx| v.read(cx).live_anchor(1)), expected[1]);
            self.press(win, "w");
            self.frame(win, 434);
            self.press(win, "home");
            let left = state(self).unwrap();
            self.press(win, "down");
            let right = state(self).unwrap();
            assert!(right.at > left.at);
            self.press(win, "right");
            assert_eq!(state(self).unwrap().active, (left.active + 1).min(n - 1));
            self.press(win, "end");
            self.frame(win, 100);
            self.shoot(win, &format!("rack-end-{tag}"));
            self.press(win, "enter");
            assert!(state(self).is_some(), "a lone observation must not replace a pin");
            self.press(win, "home");
            self.press(win, "r");
            self.frame(win, 406);
            if tag == "mixed" {
                self.press(win, "/");
                self.frame(win, 490);
                self.cx
                    .update_window(win, |_, w, _| {
                        w.find("keymap");
                    })
                    .unwrap();
                self.matrix(win, "rack-guide");
                self.press(win, "escape");
                self.frame(win, 442);
            }
            self.cx.update_window(win, |_, w, cx| w.click("rack-pin", cx)).unwrap();
            self.frame(win, 551);
            assert!(state(self).is_none());
            self.close(win);
        }
    }
}
