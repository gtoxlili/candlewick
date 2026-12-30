//! A quote can be retained as last known while access is gone. A replay
//! must not keep publishing an old recording under a new connection.
use super::*;
use crate::{
    ui::{glance::Glance, workspace::Workspace},
    window::Route,
};

impl Studio {
    fn ths_switch(&mut self, enabled: bool) {
        let shared = self.app.shared();
        {
            let mut m = shared.model();
            m.settings.ths_enabled = enabled;
            shared.publish_instruments(&mut m);
        }
        self.app.notify(Topic::Settings);
        self.cx.run_until_parked();
    }

    pub(super) fn access(&mut self) {
        self.populate(true);
        let recorded = super::rewind::history(&self.app);
        let (w, v) =
            self.open(Kind::Glance, 440., ui::glance::height(&self.app), move |app, w, cx| {
                cx.new(|cx| {
                    let mut panel = Glance::new(app, w, cx);
                    panel.replay_closes(recorded);
                    panel
                })
            });
        self.frame(w, 713);
        self.cx
            .update_window(w, |_, w, cx| {
                for _ in 0..4 {
                    w.press("down", cx);
                }
                w.press("d", cx);
            })
            .unwrap();
        self.frame(w, 820);
        self.cx.update(|cx| assert!(v.read(cx).rewind_state().is_some()));
        self.ths_switch(false);
        self.frame(w, 800);
        self.matrix(w, "source-quick");
        self.cx
            .update_window(w, |_, w, cx| {
                assert!(w.try_find("quick-reconnect").is_some());
                assert!(v.read(cx).rewind_state().is_none());
                w.press("r", cx);
                w.render_frame(cx);
                assert!(v.read(cx).rewind_state().is_none());
            })
            .unwrap();
        self.ths_switch(true);
        self.frame(w, 700);
        self.cx.update(|cx| assert!(v.read(cx).rewind_state().is_some()));
        self.close(w);
        self.ths_switch(false);
        let a = self.app.shared().model().settings.watchlist[6].clone();
        let b = ProviderId::Longbridge.provider().bare("AAPL.US").unwrap();
        let both = vec![a.clone(), b.clone()];
        for (item, width, height) in [(a, 1152., 720.), (b, 800., 500.)] {
            assert!(!self.app.shared().control.borrow().access(item.provider).enabled);
            let route = Route::chart(item);
            let (w, _) = self.open(Kind::Workspace, width, height, move |app, w, cx| {
                cx.new(|cx| Workspace::new(app, route, w, cx))
            });
            self.frame(w, 815);
            self.matrix(w, &format!("source-chart-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("source-access").is_some());
                    assert!(w.try_find("PriceCanvas").is_none());
                    w.press("r", cx);
                    w.press("v", cx);
                })
                .unwrap();
            self.frame(w, 1568);
            self.cx
                .update_window(w, |_, w, _| assert!(w.try_find("source-access").is_some()))
                .unwrap();
            assert_eq!(self.frame(w, 20000), 0);
            self.close(w);
        }

        let (w, _) = self.open(Kind::Workspace, 980., 604., move |app, w, cx| {
            let selection = ui::study::Selection::comparison(both);
            cx.new(|cx| Workspace::build(app, Route::Comparison, selection, w, cx))
        });
        self.theme(Locale::ZhCn, true);
        self.frame(w, 825);
        self.cx
            .update_window(w, |_, w, cx| {
                w.click(("period", 2usize), cx);
            })
            .unwrap();
        self.frame(w, 816);
        self.cx.update_window(w, |_, w, _| assert!(w.try_find("study-connect").is_some())).unwrap();
        self.matrix(w, "source-pair");
        self.close(w);
        self.populate(true);
    }
}
