//! Watch the reference plane assemble as sources resolve independently.
//! No history or ranges survive the cold start in a fixture.
use super::*;
use crate::{tape::STEP, test_support::set_clock};

const START: u64 = EPOCH_MS / STEP * STEP;

impl Studio {
    pub(super) fn debut(&mut self) {
        set_clock(START);
        for (name, width, height, all) in [
            ("first", 1200., 760., false),
            ("mixed", 1352., 792., true),
            ("narrow", 880., 560., false),
            ("endpoints", 1200., 760., true),
        ] {
            self.populate(all);
            let app = self.app.clone();
            let shared = app.shared();
            let (items, quotes) = {
                let mut m = shared.model();
                if name == "endpoints" {
                    m.settings = crate::app::scope(Settings::first_run());
                    m.accounts = Default::default();
                    m.alerts = Default::default();
                    let gold = m.quotes.get_mut("eastmoney:118.AU9999").unwrap();
                    gold.last = 847.30;
                    gold.range = None;
                    gold.time.intraday = true;
                    shared.publish_instruments(&mut m);
                }
                let quotes = std::mem::take(&mut m.quotes);
                m.tape = crate::tape::Tape::new(&m.settings);
                for feed in m.feeds.values_mut() {
                    feed.status = Status::Connecting;
                }
                (m.settings.watchlist.clone(), quotes)
            };
            self.theme(Locale::ZhCn, true);
            let (w, desk) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Market, w, cx))
            });
            self.frame(w, 18);
            self.frame(w, 792);
            self.matrix(w, &format!("begin-{name}"));
            self.theme(Locale::ZhCn, true);
            self.frame(w, 20);
            for (i, source) in
                [items[0].provider, ProviderId::Eastmoney, ProviderId::Ths].into_iter().enumerate()
            {
                if !all && i > 0 || name == "endpoints" && i > 1 {
                    break;
                }
                {
                    let mut m = shared.model();
                    m.feeds.entry(source).or_default().status = Status::Live;
                    for item in items.iter().filter(|v| v.provider == source) {
                        let id = item.id();
                        let mut q = quotes[&id];
                        q.time.received = portfolio::now_ms();
                        m.tape.record(&id, q);
                        m.quotes.insert(id, q);
                    }
                }
                self.app.notify(Topic::Quotes);
                self.cx.run_until_parked();
                if self.motion && name != "narrow" {
                    for frame in 0..=48 {
                        self.frame(w, 16);
                        self.shoot(w, &format!("begin-{name}-{i}-{frame:03}"));
                    }
                } else {
                    self.frame(w, 272);
                    self.shoot(w, &format!("begin-{name}-{i}-016"));
                    self.frame(w, 512);
                    self.shoot(w, &format!("begin-{name}-{i}-048"));
                }
            }
            self.frame(w, 1140);
            assert_eq!(self.frame(w, 24), 0, "arrival must settle");
            self.matrix(w, &format!("received-{name}"));
            if name == "endpoints" {
                self.first_minute(w, desk);
            }
            self.close(w);
        }
    }

    fn first_minute(&mut self, win: AnyWindowHandle, desk: Entity<ui::workspace::Workspace>) {
        self.theme(Locale::ZhCn, true);
        let mut previous = 0;
        for end in [1, 2, 3, 7, 12, 37] {
            {
                let mut m = self.app.shared().model();
                for k in previous..end {
                    for (i, change) in [2.47, -0.08, 0.03].into_iter().enumerate() {
                        let id = m.settings.watchlist[i].id();
                        let mut q = m.quotes[&id];
                        q.last += if k % 4 == 3 { -1.8 * change } else { change };
                        // The first BTC closes 1 ms before the next open.
                        let offset = [STEP - 1, 0, 820][i];
                        q.time.received = (START + k * STEP + offset) as f64;
                        m.tape.record(&id, q);
                        m.quotes.insert(id, q);
                    }
                }
                previous = end;
            }
            set_clock(START + end * STEP);
            self.app.notify(Topic::Quotes);
            self.cx.run_until_parked();
            if self.motion && end == 2 {
                for frame in 0..=23 {
                    self.frame(win, 16);
                    self.shoot(win, &format!("receive-open-{frame:03}"));
                }
            }
            self.frame(win, 480);
            assert_eq!(self.frame(win, 16), 0);
            self.shoot(win, &format!("receive-{end}"));
            self.cx
                .update_window(win, |_, w, _| {
                    assert_eq!(w.try_find("breadth-strip").is_some(), end > 1);
                })
                .unwrap();
            if end == 3 {
                self.cx
                    .update_window(win, |_, w, cx| {
                        let b = w.find("breadth-strip").bounds();
                        let edge = b.left() + b.size.width / 3.;
                        let a = point(edge - px(1.), b.top() + px(6.));
                        let t = point(edge + px(1.), a.y);
                        w.pointer_move(a, None, cx);
                        w.pointer_down(a, MouseButton::Left, cx);
                        w.pointer_move(t, Some(MouseButton::Left), cx);
                        w.pointer_up(t, MouseButton::Left, cx);
                        w.press("]", cx);
                    })
                    .unwrap();
                self.frame(win, 508);
                self.cx
                    .update_window(win, |_, w, cx| {
                        let read = |i| desk.read(cx).overview(cx).observation(i).unwrap().1;
                        assert_eq!(read(0), START + STEP - 1);
                        assert_eq!(read(1), START);
                        w.press("]", cx);
                    })
                    .unwrap();
                self.frame(win, 24);
                self.cx.update(|cx| {
                    let overview = desk.read(cx).overview(cx);
                    assert_eq!(overview.observation(0).unwrap().1, START + 2 * STEP - 1);
                    assert_eq!(overview.observation(1).unwrap().1, START + STEP);
                    assert!(overview.observation(4).is_none());
                });
                self.shoot(win, "receive-cut");
                self.cx
                    .update_window(win, |_, w, cx| {
                        w.press("escape", cx);
                        w.press("escape", cx);
                        w.pointer_move(point(px(0.), px(0.)), None, cx);
                    })
                    .unwrap();
                self.frame(win, 600);
            }
        }
    }
}
