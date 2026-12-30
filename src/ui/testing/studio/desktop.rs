use super::*;
use crate::{
    tape::Sample,
    ui::{
        desktop::{Desk, HEIGHT, Start, WIDTH},
        watch::Watch,
    },
};

impl Studio {
    fn measure_desktop(&mut self, windows: &[AnyWindowHandle]) {
        let w = windows[0];
        let bounds = self.cx.update_window(w, |_, w, _| w.find("desk-timeline").bounds()).unwrap();
        let mut elapsed = vec![];
        self.cx
            .update_window(w, |_, w, cx| {
                w.change_modifiers(gpui_kit::Modifiers { shift: true, ..Default::default() }, cx)
            })
            .unwrap();
        for i in 0..126 {
            let t = Instant::now();
            self.cx
                .update_window(w, |_, w, cx| {
                    w.pointer_move(
                        point(
                            bounds.left() + bounds.size.width * (0.16 + 0.66 * (i as f32 / 125.)),
                            bounds.center().y,
                        ),
                        None,
                        cx,
                    )
                })
                .unwrap();
            self.cx.run_until_parked();
            for &peer in windows {
                self.frame(peer, 0);
            }
            if i >= 6 {
                elapsed.push(t.elapsed().as_micros());
            }
        }
        elapsed.sort_unstable();
        println!(
            "{} desktop quotes, linked input + all windows drawn n={} p50={}us p95={}us (no readback)",
            windows.len(),
            elapsed.len(),
            elapsed[elapsed.len() / 2],
            elapsed[elapsed.len() * 95 / 100]
        );
        self.cx
            .update_window(w, |_, w, cx| {
                w.change_modifiers(Default::default(), cx);
                w.pointer_move(point(px(0.), px(0.)), None, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn quote_window(
        &mut self,
        i: usize,
        which: Option<usize>,
    ) -> (AnyWindowHandle, gpui_kit::WeakEntity<Desk>) {
        let watch = Watch::read(&self.app);
        let row = &watch.rows[i];
        let from = which.and_then(|idx| row.samples.get(idx).copied());
        let start = Start::from_row(row, from).unwrap();
        let (window, desk) = self.open(Kind::Desktop, WIDTH, HEIGHT, |app, w, cx| {
            cx.new(|cx| Desk::new(app, start, w, cx))
        });
        self.frame(window, 530);
        (window, desk.downgrade())
    }
    pub(super) fn desktop(&mut self) {
        self.populate(true);
        self.theme(Locale::ZhCn, true);
        let desks = [
            (0, Some(95)),
            (1, Some(8)),
            (5, None),
            (3, Some(170)),
            (4, Some(245)),
            (6, Some(25)),
            (2, None),
        ]
        .map(|(i, n)| self.quote_window(i, n));
        let windows = desks.each_ref().map(|(w, _)| *w);
        let reading = |this: &mut Self, i: usize| {
            this.cx.update(|cx| desks[i].1.upgrade()?.read(cx).bookmark().map(|m| m.observations()))
        };
        for (i, &w) in windows.iter().enumerate() {
            self.matrix(w, &format!("desk-{i}"));
            self.theme(Locale::ZhCn, true);
            self.frame(w, 60);
            assert_eq!(self.frame(w, 20), 0, "an idle quote must release the display clock");
        }
        for (changed, name) in [(false, "desk-revised"), (true, "desk-published")] {
            {
                let mut m = self.app.shared().model();
                let id = m.settings.watchlist[5].id();
                let q = m.quotes.get_mut(&id).unwrap();
                q.last = if changed { 3.0471 } else { 3.0041 };
                q.time.received = portfolio::now_ms();
                if changed {
                    q.time.source = q.time.source.map(|t| t + 3. * 86400000.);
                }
                let q = *q;
                m.tape.record(&id, q);
            }
            self.app.notify(Topic::Quotes);
            self.cx.run_until_parked();
            self.frame(windows[2], 125);
            let [(a, start), (b, end)] = reading(self, 2).unwrap();
            assert_eq!((start, end), (3.005, if changed { 3.0471 } else { 3.0041 }));
            assert_eq!(b - a, if changed { 3 * 86400 } else { 0 });
            self.shoot(windows[2], name);
        }
        if self.measure {
            self.measure_desktop(&windows);
        }
        let w = windows[0];
        let other = windows[1];
        self.cx.update_window(other, |_, w, cx| w.press("l", cx)).unwrap();
        self.frame(other, 25);
        self.shoot(other, "desk-before");
        self.cx
            .update_window(w, |_, w, cx| {
                let center = w.find("desk-timeline").bounds().center();
                w.change_modifiers(gpui_kit::Modifiers { shift: true, ..Default::default() }, cx);
                w.pointer_move(center, None, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
        for (i, &window) in windows.iter().enumerate() {
            self.frame(window, 20);
            self.cx
                .update_window(window, |_, w, _| {
                    assert_eq!(
                        w.try_find("desk-sync").is_some(),
                        matches!(i, 0 | 1 | 3 | 5),
                        "desk {i} must match only real quotes"
                    );
                    assert_eq!(
                        w.try_find("desk-sync-missing").is_some(),
                        matches!(i, 4 | 6),
                        "desk {i} must not backfill a reading"
                    );
                })
                .unwrap();
            if matches!(i, 4 | 6) {
                assert_eq!(reading(self, i), None);
            } else if i != 2 {
                let [origin, end] = reading(self, i).unwrap();
                let slot = [0, 1, 5, 3, 4, 6, 2][i];
                let row = &Watch::read(&self.app).rows[slot];
                let at = reading(self, 0).unwrap()[0].0;
                let target = ui::watch::sample_at(&row.samples, at as u64).unwrap();
                let quote = row.quote.unwrap();
                assert_eq!(origin, (target.at as i64, target.price));
                assert_eq!(end, (quote.time.received as i64, quote.last));
            }
            self.shoot(window, &format!("desk-linked-{i}"));
        }
        self.cx
            .update_window(w, |_, w, cx| {
                w.change_modifiers(Default::default(), cx);
                w.pointer_move(point(px(1.), px(11.)), None, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
        self.frame(other, 35);
        self.cx.update_window(other, |_, w, _| assert!(w.try_find("desk-sync").is_none())).unwrap();
        self.shoot(other, "desk-restored");
        self.cx.update_window(other, |_, w, cx| w.press("escape", cx)).unwrap();
        for key in ["h", "l", "left", "right", "escape"] {
            self.cx.update_window(w, |_, w, cx| w.press(key, cx)).unwrap();
            self.frame(w, 30);
            self.shoot(w, &format!("desk-{key}"));
        }
        self.cx
            .update_window(w, |_, w, cx| {
                let x = w.find("desk-timeline").bounds().center();
                w.pointer_move(x, None, cx);
                w.pointer_down(x, MouseButton::Left, cx);
                w.pointer_up(x, MouseButton::Left, cx);
            })
            .unwrap();
        self.frame(w, 30);
        self.shoot(w, "desk-locked");
        // A pinned owner can still lend the pointer to the other
        // windows. Losing a peer keeps the link. Losing the owner ends it.
        let owner = windows[1];
        let peer = windows[3];
        self.cx
            .update_window(owner, |_, w, cx| {
                w.press("l", cx);
                let b = w.find("desk-timeline").bounds();
                w.pointer_move(b.center(), None, cx);
            })
            .unwrap();
        self.frame(owner, 50);
        self.shoot(owner, "desk-owner-pin");
        let begin = |this: &mut Self| {
            this.cx
                .update_window(owner, |_, w, cx| {
                    let b = w.find("desk-timeline").bounds();
                    w.change_modifiers(
                        gpui_kit::Modifiers { shift: true, ..Default::default() },
                        cx,
                    );
                    w.pointer_move(b.center() + point(b.size.width * 0.37, px(0.)), None, cx);
                })
                .unwrap();
            this.cx.run_until_parked();
            this.frame(peer, 20);
            this.cx
                .update_window(peer, |_, w, _| assert!(w.try_find("desk-sync").is_some()))
                .unwrap();
        };
        begin(self);
        self.frame(owner, 50);
        self.shoot(owner, "desk-owner-shift");
        self.cx
            .update_window(owner, |_, w, cx| w.change_modifiers(Default::default(), cx))
            .unwrap();
        self.cx.run_until_parked();
        self.frame(owner, 50);
        self.shoot(owner, "desk-owner-return");
        begin(self);
        self.close(windows[5]);
        self.frame(peer, 27);
        self.cx.update_window(peer, |_, w, _| assert!(w.try_find("desk-sync").is_some())).unwrap();
        self.close(owner);
        self.frame(peer, 26);
        self.cx
            .update_window(peer, |_, w, _| {
                assert!(
                    w.try_find("desk-sync").is_none() && w.try_find("desk-sync-missing").is_none()
                );
            })
            .unwrap();
        let id = self.app.shared().model().settings.watchlist[0].id();
        let send = |app: &App, point: Sample| {
            let mut m = app.shared().model();
            let mut q = m.quotes[&id];
            q.last = point.price;
            q.time.received = point.at as f64;
            if point.gap {
                m.tape.interrupt_one(&id);
            }
            m.tape.record(&id, q);
            m.quotes.insert(id.clone(), q);
            drop(m);
            app.notify(Topic::Quotes);
        };
        let now = portfolio::now_ms() as u64;
        send(&self.app, Sample { at: now + 120000, price: 83_142.65, gap: true });
        self.cx.run_until_parked();
        self.frame(w, 50);
        self.cx
            .update_window(w, |_, w, cx| {
                assert!(w.try_find("desk-gap").is_some());
                w.press("escape", cx);
            })
            .unwrap();
        self.frame(w, 50);
        self.shoot(w, "desk-gap");
        self.app.shared().model().feeds.get_mut(&ProviderId::Binance).unwrap().status =
            Status::Retrying { retry_in_secs: 4 };
        self.app.notify(Topic::Quotes);
        self.cx.run_until_parked();
        self.frame(w, 50);
        self.shoot(w, "desk-delayed");
        self.app.shared().model().feeds.get_mut(&ProviderId::Binance).unwrap().status =
            Status::Live;
        send(&self.app, Sample { at: now + 122000, price: 83_121.73, gap: true });
        self.cx.run_until_parked();
        self.frame(w, 50);
        self.cx.update_window(w, |_, w, cx| w.click("desk-reset", cx)).unwrap();
        self.frame(w, 600);
        self.shoot(w, "desk-restart");
        for i in 1..=125u64 {
            send(&self.app, Sample { at: now + 122000 + i * 5000, price: 83_121.73, gap: false });
        }
        self.cx.run_until_parked();
        self.frame(w, 20);
        self.shoot(w, "desk-horizontal");
        send(&self.app, Sample { at: now - 98, price: 83_120., gap: false });
        self.cx.run_until_parked();
        self.frame(w, 20);
        self.shoot(w, "desk-rewind");
        self.cx.update_window(w, |_, w, cx| w.click("desk-close", cx)).unwrap();
        self.cx.run_until_parked();
        self.cx.update(|cx| assert!(!cx.windows().contains(&w)));
        for i in [2, 3, 4, 6] {
            self.close(windows[i]);
        }
    }
}
