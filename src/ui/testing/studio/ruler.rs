//! Link ordinary chart windows, including two different calendars.
//! All points are chosen in the live GPUI projection, never by array index
//! on the receiving chart.
use super::*;
use crate::ui::chart::{geometry, model_state::ChartModel};
use gpui_kit::{Modifiers, Pixels, Point};
type Slot = (AnyWindowHandle, Entity<ChartModel>);

fn clicked(w: &Window, m: &ChartModel, back: usize) -> Point<Pixels> {
    let frame = m.frame.get().unwrap();
    let rows = m.analysis().candles();
    let bar = rows[rows.len() - 1 - back];
    let map = geometry::dated(&frame, rows);
    let x = map.x(bar.time + frame.candle_width * 0.5) as f32;
    let y = (frame.plot_y + frame.plot_h * 0.5) as f32;
    let bounds = w.find("Overlay").bounds();
    assert!(
        x >= frame.plot_x as f32 && x <= (frame.plot_x + frame.plot_w) as f32,
        "{x},{y} {back}"
    );
    bounds.origin + point(px(x), px(y))
}

fn shift(shift: bool) -> Modifiers {
    Modifiers { shift, ..Default::default() }
}

impl Studio {
    fn check_marker(&mut self, slot: &Slot, name: &str) {
        self.frame(slot.0, 24);
        self.cx
            .update_window(slot.0, |_, w, cx| {
                assert!(
                    w.try_find(name.to_string()).is_some(),
                    "{name} expected. active: {:?}, visible: {}",
                    slot.1.read(cx).linked_closes(cx),
                    w.is_visible()
                );
            })
            .unwrap();
    }

    fn link_sweep(&mut self, slot: &Slot, source: usize, to: usize) {
        let (w, m) = slot;
        self.cx
            .update_window(*w, |_, w, cx| {
                let a = clicked(w, m.read(cx), source);
                let b = clicked(w, m.read(cx), to);
                w.pointer_move(a, None, cx);
                w.change_modifiers(shift(true), cx);
                w.pointer_down(a, MouseButton::Left, cx);
                w.pointer_move(b, Some(MouseButton::Left), cx);
                w.pointer_up(b, MouseButton::Left, cx);
                w.change_modifiers(shift(false), cx);
            })
            .unwrap();
        self.frame(*w, 42);
        let initial = self.cx.update(|cx| {
            let chart = m.read(cx);
            let rows = chart.analysis().candles();
            let close = |i: usize| rows[rows.len() - 1 - i].close;
            (Some(close(source.max(to))), Some(close(source.min(to))))
        });
        assert_eq!(self.cx.update(|cx| m.read(cx).linked_closes(cx)), Some(initial));
    }
    fn measure_link(&mut self, base: &Slot, others: &[AnyWindowHandle]) {
        let mut elapsed = Vec::new();
        self.cx.update_window(base.0, |_, w, cx| w.change_modifiers(shift(true), cx)).unwrap();
        for i in 0..126 {
            let t = Instant::now();
            self.cx
                .update_window(base.0, |_, w, cx| {
                    let p = clicked(w, base.1.read(cx), 2 + (i * 7) % 44);
                    w.pointer_move(p, None, cx);
                })
                .unwrap();
            self.cx.run_until_parked();
            self.frame(base.0, 0);
            for w in others {
                self.frame(*w, 0);
            }
            if i >= 6 {
                elapsed.push(t.elapsed().as_micros());
            }
        }
        elapsed.sort_unstable();
        println!(
            "Linked charts, {} windows input + draw, n=120 p50={}us p95={}us (no readback)",
            1 + others.len(),
            elapsed[60],
            elapsed[114]
        );
        self.cx.update_window(base.0, |_, w, cx| w.change_modifiers(shift(false), cx)).unwrap();
    }
    pub(super) fn ruler(&mut self) {
        self.populate(true);
        let items = self.app.shared().model().settings.watchlist.clone();
        let mut open = |size, i: usize, missing| {
            let item = items[i].clone();
            let q = self.app.shared().model().quotes[&item.id()];
            self.instrument(size, item, q.last, q.open, missing)
        };
        let base = open((1200., 760.), 0, false);
        let peer = open((880., 560.), 1, true);
        let gold = open((1024., 640.), 3, false);
        let nav = open((800., 500.), 5, false);
        self.theme(Locale::ZhCn, true);
        for s in [&base, &peer, &gold, &nav] {
            self.frame(s.0, 750);
        }
        if self.measure {
            self.measure_link(&base, &[peer.0, gold.0, nav.0]);
        }
        let (w, m) = &base;
        self.cx
            .update_window(*w, |_, w, cx| {
                let a = clicked(w, m.read(cx), 18);
                w.pointer_move(a, None, cx);
                w.change_modifiers(shift(true), cx);
            })
            .unwrap();
        self.check_marker(&base, "ruler-point");
        self.check_marker(&peer, "ruler-point");
        self.check_marker(&nav, "ruler-period");
        self.shoot(base.0, "link-source");
        self.shoot(peer.0, "link-peer");
        self.shoot(nav.0, "link-unlike");
        self.cx
            .update_window(*w, |_, w, cx| {
                let a = clicked(w, m.read(cx), 36);
                w.pointer_move(a, None, cx);
            })
            .unwrap();
        self.check_marker(&peer, "ruler-empty");
        self.shoot(peer.0, "link-hole");
        self.cx.update_window(*w, |_, w, cx| w.change_modifiers(shift(false), cx)).unwrap();
        self.frame(peer.0, 30);
        self.cx.update(|cx| assert!(peer.1.read(cx).linked_closes(cx).is_none()));
        self.link_sweep(&base, 3, 46);
        self.check_marker(&peer, "ruler-range");
        if self.motion {
            for i in 0..30 {
                self.frame(base.0, 16);
                self.frame(peer.0, 0);
                self.shoot(base.0, &format!("lock-{i:03}"));
                if i % 4 == 0 {
                    self.shoot(peer.0, &format!("echo-{i:03}"));
                }
            }
        }
        self.frame(base.0, 495);
        self.matrix(base.0, "link-ends");
        self.matrix(peer.0, "link-mate");
        self.cx.update(|cx| {
            let chart = peer.1.read(cx);
            let actual = chart.linked_closes(cx).unwrap();
            let master = base.1.read(cx).analysis().candles();
            let price = |n: usize| {
                let at = master[master.len() - 1 - n].time;
                chart.analysis().candles().iter().find(|c| c.time == at).map(|c| c.close)
            };
            assert_eq!(actual, (price(46), price(3)));
        });
        self.theme(Locale::ZhCn, true);
        self.link_sweep(&base, 5, 2);
        self.check_marker(&peer, "ruler-range");
        self.shoot(peer.0, "link-short");
        self.link_sweep(&base, 2, 0);
        self.check_marker(&peer, "ruler-range");
        self.shoot(peer.0, "link-fresh");
        self.cx.update_window(peer.0, |_, w, cx| w.click("ruler-clear", cx)).unwrap();
        self.frame(base.0, 25);
        assert!(self.cx.update(|cx| base.1.read(cx).linked_closes(cx).is_none()));
        self.link_sweep(&base, 36, 12);
        self.check_marker(&peer, "ruler-empty");
        self.shoot(peer.0, "link-half");
        self.cx.update_window(peer.0, |_, w, cx| w.press("escape", cx)).unwrap();
        self.frame(base.0, 35);
        assert!(self.cx.update(|cx| base.1.read(cx).linked_closes(cx).is_none()));

        self.link_sweep(&nav, 10, 10);
        self.check_marker(&gold, "ruler-point");
        self.shoot(nav.0, "link-pinned-nav");
        self.link_sweep(&nav, 42, 3);
        self.check_marker(&gold, "ruler-range");
        self.check_marker(&base, "ruler-period");
        self.frame(gold.0, 495);
        self.matrix(gold.0, "link-gold");
        self.matrix(nav.0, "link-nav");
        self.shoot(base.0, "link-period");
        self.cx
            .update_window(base.0, |_, w, cx| {
                let a = clicked(w, base.1.read(cx), 26);
                w.pointer_move(a, None, cx);
                w.change_modifiers(shift(true), cx);
            })
            .unwrap();
        self.check_marker(&peer, "ruler-point");
        self.cx.update_window(base.0, |_, w, cx| w.change_modifiers(shift(false), cx)).unwrap();
        self.check_marker(&gold, "ruler-range");
        self.check_marker(&base, "ruler-period");
        self.cx.update_window(base.0, |_, w, cx| w.click("ruler-switch", cx)).unwrap();
        self.frame(base.0, 35);
        assert_eq!(self.cx.update(|cx| base.1.read(cx).market().unwrap().interval()), 86400);
        self.close(nav.0);
        self.frame(gold.0, 36);
        assert!(
            self.cx.update(|cx| gold.1.read(cx).linked_closes(cx).is_none()),
            "closing source releases the pin"
        );
        self.close(peer.0);
        self.close(base.0);
        self.close(gold.0);
    }
}
