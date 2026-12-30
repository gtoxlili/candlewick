//! A real second chart of the same instrument. Live gestures are private,
//! an edit is one step, and a save from a second window cannot roll it back.
use super::*;
use crate::ui::chart::{geometry, model::Drawing, model_state::ChartModel};

impl Studio {
    pub(super) fn ink(&mut self) {
        self.populate(true);
        let mut item = self.app.shared().model().settings.watchlist[0].clone();
        item.base = "INK".into();
        item.symbol = "INKUSDT".into();
        let id = item.id();
        let (a, first) = self.instrument((1200., 760.), item.clone(), 84_002., 83_805., false);
        let (b, second) = self.instrument((886., 564.), item, 84_002., 83_805., false);
        let read = |s: &mut Self, m: &Entity<ChartModel>| {
            s.cx.update(|cx| m.read(cx).analysis().drawings.clone())
        };
        let attach = |s: &mut Self, m: &Entity<ChartModel>| {
            s.cx.update(|cx| m.update(cx, |m, cx| m.join_journal(cx)));
        };
        attach(self, &first);
        attach(self, &second);
        self.theme(Locale::ZhCn, true);
        self.settle_chart(a);
        self.settle_chart(b);
        let area = |s: &mut Self, win| {
            s.cx.update_window(win, |_, w, _| w.find("Overlay").bounds()).unwrap()
        };
        let rect = area(self, a);
        let click = |s: &mut Self, win, x, y| {
            s.cx.update_window(win, |_, w, cx| w.click_at("Overlay", point(px(x), px(y)), cx))
                .unwrap();
            s.frame(win, 17);
        };
        assert!(read(self, &first).is_empty());
        self.press(a, "alt-h");
        click(self, a, 102., 139.);
        let one = read(self, &first);
        let [Drawing::Level { price, .. }] = one.as_slice() else { panic!("level {one:?}") };
        assert_eq!(read(self, &second), one);
        let frame = self.cx.update(|cx| first.read(cx).frame.get().unwrap());
        let y = geometry::mapping(&frame).y(*price);
        let start = rect.origin + point(px(155.), px(y as f32));
        self.cx
            .update_window(a, |_, w, cx| {
                w.pointer_move(start, None, cx);
                w.pointer_down(start, MouseButton::Left, cx);
            })
            .unwrap();
        for i in 1..=36 {
            let q = start + point(px(0.), px(i as f32 * 2.));
            self.cx
                .update_window(a, |_, w, cx| w.pointer_move(q, Some(MouseButton::Left), cx))
                .unwrap();
            self.frame(a, 16);
            assert_eq!(read(self, &second), one, "a peer must not persist a live drag");
            if self.motion {
                self.shoot(a, &format!("ink-move-{i:03}"));
            }
        }
        let end = start + point(px(0.), px(72.));
        self.cx.update_window(a, |_, w, cx| w.pointer_up(end, MouseButton::Left, cx)).unwrap();
        self.frame(b, 20);
        let moved = read(self, &second);
        assert_ne!(one, moved);
        assert_eq!(read(self, &first), moved);
        self.press(b, primary!("z"));
        assert_eq!(read(self, &first), one, "undo the whole gesture from the peer");
        self.press(a, primary!("shift-z"));
        assert_eq!(read(self, &second), moved);
        self.press(a, "alt-f");
        click(self, a, 41., 255.);
        assert_eq!(read(self, &first), moved);
        self.press(b, "alt-t");
        click(self, b, 68., 34.);
        click(self, b, 217., 116.);
        assert_eq!(read(self, &first).len(), 2);
        assert!(self.cx.update(|cx| first.read(cx).analysis().drafting()));
        click(self, a, 262., 78.);
        let all = read(self, &second);
        assert_eq!(all.len(), 3);
        self.press(b, primary!("z"));
        assert_eq!(read(self, &first).len(), 2);
        self.matrix(b, "ink-step");
        for width in [1160., 1200.] {
            self.cx.update_window(b, |_, w, cx| Self::resize(w, cx, [width, 695.])).unwrap();
            self.settle_chart(b);
            self.matrix(b, &format!("ink-fit-{width}"));
        }
        self.cx.update_window(b, |_, w, cx| w.click("chart-redo", cx)).unwrap();
        self.frame(b, 20);
        assert_eq!(read(self, &first), all);
        self.press(a, "l");
        self.settle_chart(a);
        self.matrix(a, "ink-scale");
        self.cx.update_window(a, |_, w, cx| w.click("chart-clear", cx)).unwrap();
        self.frame(b, 16);
        assert!(read(self, &second).is_empty());
        self.press(b, primary!("z"));
        assert_eq!(read(self, &first), all);
        self.cx.update(|cx| {
            first.update(cx, |m, cx| m.set_book_step(3, cx));
            second.update(cx, |m, cx| {
                m.analysis_mut().set_indicator("ma1", Some(true), Some(17));
                m.analysis_changed(cx);
            });
        });
        self.cx.run_until_parked();
        self.frame(b, 510);
        let stored = ui::prefs::UiPrefs::load(&crate::app::config_dir().join("ui.json")).unwrap();
        assert_eq!(stored.chart.book_step, 3);
        assert!(stored.chart.indicators.iter().any(|s| s.id == "ma1" && s.on && s.period == 17));
        assert_eq!(stored.chart.drawings[&id], all);
        self.close(b);
        self.close(a);
    }
}
