use super::*;
use crate::{
    tape::Sample,
    ui::{
        chart::Bookmark,
        closes::{Close, DAY},
    },
};

impl Studio {
    pub(super) fn bookmarks(&mut self) {
        self.populate(true);
        let items = self.app.shared().model().settings.watchlist.clone();
        self.theme(Locale::ZhCn, true);
        let q = self.app.shared().model().quotes[&items[1].id()];
        let (peer, peer_model) =
            self.instrument((1120., 700.), items[1].clone(), q.last, q.open, false);
        for (name, i, width, height) in [
            ("quote", 0, 1200., 760.),
            ("narrow", 0, 800., 516.),
            ("hole", 0, 1070., 630.),
            ("nav", 5, 1160., 680.),
            ("revised", 3, 880., 560.),
        ] {
            let item = items[i].clone();
            let q = self.app.shared().model().quotes[&item.id()];
            let (w, model) = self.instrument((width, height), item, q.last, q.open, true);
            let (a, b) = self.cx.update(|cx| {
                model.update(cx, |m, cx| {
                    let rows = m.analysis().candles();
                    let a = rows[rows.len() - 62];
                    let b = rows[rows.len() - 11];
                    let mark = if i == 0 {
                        let from = if name == "hole" { b.time - 26. * 60. } else { a.time };
                        let local = |t: f64, p| Sample {
                            at: t as u64 * 1000 + 16133,
                            price: p,
                            gap: false,
                        };
                        Bookmark::receipts(local(from, a.open), local(b.time, b.open))
                    } else {
                        let daily = |time: f64, price| Close {
                            time: (time as i64 + 8 * 3600).div_euclid(DAY) * DAY,
                            price,
                            gap: false,
                            origin: Default::default(),
                        };
                        let last = if name == "revised" { b.close + 0.12 } else { b.close };
                        Bookmark::closes(DAY, daily(a.time, a.close), daily(b.time, last))
                    }
                    .unwrap();
                    let bounds = m.test_bookmark(mark, cx);
                    if name == "hole" {
                        assert!(bounds.is_none());
                    } else {
                        assert_eq!(bounds, Some((a.time, b.time)));
                    }
                    (a.time, b.time)
                })
            });
            self.settle_chart(w);
            if name != "hole" {
                self.cx.update(|cx| {
                    let frame = model.read(cx).frame.get().unwrap();
                    assert!(
                        frame.left <= a && b <= frame.right,
                        "{name} {a} {b} outside {} {}",
                        frame.left,
                        frame.right
                    );
                });
            }
            self.matrix(w, &format!("bookmark-{name}"));
            self.theme(Locale::ZhCn, true);
            self.frame(w, 16);
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("chart-bookmark").is_some());
                    assert!(peer_model.read(cx).linked_closes(cx).is_none());
                    w.click("bookmark-focus", cx);
                    if name == "hole" {
                        assert!(w.try_find("bookmark-link").is_none());
                    } else {
                        w.press("g", cx);
                    }
                })
                .unwrap();
            self.settle_chart(w);
            if name == "quote" {
                self.frame(peer, 550);
                self.cx.update(|cx| {
                    let m = peer_model.read(cx);
                    let close =
                        |t| m.analysis().candles().iter().find(|c| c.time == t).map(|c| c.close);
                    assert_eq!(m.linked_closes(cx), Some((close(a), close(b))));
                    assert!(close(a).is_some());
                });
                self.shoot(w, "bookmark-aligned");
                self.shoot(peer, "bookmark-peer");
            }
            self.cx
                .update_window(w, |_, w, cx| {
                    if name != "hole" {
                        w.press("escape", cx);
                    }
                    w.render_frame(cx);
                    assert!(w.try_find("chart-bookmark").is_some());
                    if name == "nav" {
                        w.click("bookmark-close", cx);
                    } else {
                        w.press("escape", cx);
                    }
                    w.render_frame(cx);
                    assert!(w.try_find("chart-bookmark").is_none());
                })
                .unwrap();
            self.close(w);
        }
        self.close(peer);
    }
}
