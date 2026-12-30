//! The same desk on three clocks, including different opening days.
use super::*;
use crate::{market::Candle, model::Instrument, window::Route};
use ui::{
    study::{Replay, Selection},
    workspace::Workspace,
};

impl Studio {
    pub(super) fn study(&mut self) {
        self.populate(true);
        for (width, height) in [(1200., 760.), (880., 560.)] {
            let (window, _) = self.open(Kind::Workspace, width, height, |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Comparison, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(window, 700);
            self.matrix(window, &format!("study-{width}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(window, |_, window, cx| {
                    window.render_frame(cx);
                    let plot = window.find("comparison-plot").bounds();
                    let here = plot.center() - point(px(44.), px(7.));
                    window.pointer_move(here, None, cx);
                    window.pointer_down(here, MouseButton::Left, cx);
                    window.pointer_up(here, MouseButton::Left, cx);
                    window.pointer_move(plot.center() + point(px(100.), px(40.)), None, cx);
                })
                .unwrap();
            self.frame(window, 24);
            self.shoot(window, &format!("measure-{width}"));
            self.reverse(window);
            self.cx.update_window(window, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            if self.motion && width > 1000. {
                for frame in 0..=28 {
                    self.shoot(window, &format!("fold-{frame:03}"));
                    self.frame(window, 16);
                }
            } else {
                self.frame(window, 540);
            }
            self.shoot(window, &format!("flat-{width}"));
            self.cx.update_window(window, |_, w, cx| w.key_up("space", cx)).unwrap();
            self.frame(window, 520);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.click("restore-basis", cx);
                    w.click(("slot", 3usize), cx);
                })
                .unwrap();
            self.cx.run_until_parked();
            self.frame(window, 420);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.render_frame(cx);
                    assert!(
                        w.try_find(("study-remove", 3usize)).is_some(),
                        "adding a fourth symbol must update the ledger"
                    );
                })
                .unwrap();
            self.shoot(window, &format!("four-{width}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.click("widest-gap", cx);
                })
                .unwrap();
            self.frame(window, 180);
            self.shoot(window, &format!("spread-{width}"));
            self.cx
                .update_window(window, |_, w, cx| {
                    w.click(("study-remove", 2usize), cx);
                })
                .unwrap();
            self.cx.run_until_parked();
            self.frame(window, 64);
            self.cx
                .update_window(window, |_, w, cx| {
                    w.render_frame(cx);
                    assert!(w.try_find(("study-remove", 3usize)).is_none());
                })
                .unwrap();
            self.close(window);
            self.mixed_dates(width, height);
        }
    }

    fn replay(
        &mut self,
        items: Vec<Instrument>,
        bars: Vec<Vec<Candle>>,
        width: f32,
        height: f32,
    ) -> AnyWindowHandle {
        let at = crate::calendar::days_from_civil(2026, 11, 20) * 86_400 + 8 * 3600;
        let series = items.iter().map(Instrument::id).zip(bars).collect();
        let plan = Selection::replay(items, Replay { at, series });
        let (window, _) = self.open(Kind::Workspace, width, height, move |app, w, cx| {
            cx.new(|cx| Workspace::build(app, Route::Comparison, plan, w, cx))
        });
        self.theme(Locale::ZhCn, true);
        self.frame(window, 720);
        window
    }

    fn mixed_dates(&mut self, width: f32, height: f32) {
        let list = self.app.shared().model().settings.watchlist.clone();
        let apple = ProviderId::Longbridge.provider().bare("AAPL.US").unwrap();
        let items = vec![list[0].clone(), list[5].clone(), apple, list[4].clone()];
        let first = crate::calendar::days_from_civil(2026, 8, 1);
        let holiday = crate::calendar::days_from_civil(2026, 10, 1);
        let standard = crate::calendar::days_from_civil(2026, 11, 2);
        let prices = [68_500., 3.0, 274., 4.1];
        let histories: Vec<Vec<Candle>> = items
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let mut state = 43 * (i as u64 + 31);
                let mut last = prices[i];
                (first..first + 115)
                    .filter(|&day| {
                        i == 0
                            || ((day + 4) % 7 != 0
                                && (day + 4) % 7 != 6
                                && (i == 2 || !(holiday..holiday + 8).contains(&day))
                                && (i != 1
                                    || ![holiday + 32, holiday + 43, holiday + 49].contains(&day)))
                    })
                    .map(|day| {
                        let stamp = day * 86_400;
                        let offset = match i {
                            0 => 0,
                            2 if day < standard => 4 * 3600,
                            2 => 5 * 3600,
                            _ => -8 * 3600,
                        };
                        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                        let delta = ((state >> 33) as f64 / i32::MAX as f64 - 0.51)
                            * [0.033, 0.028, 0.031, 0.017][i];
                        let open = last;
                        last *= 1. + delta;
                        let close = last;
                        Candle {
                            time: (stamp + offset) as f64,
                            open,
                            close,
                            high: open.max(close),
                            low: open.min(close),
                            turnover: Default::default(),
                            origin: Default::default(),
                        }
                    })
                    .collect()
            })
            .collect();
        let w = self.replay(items.clone(), histories.clone(), width, height);
        self.matrix(w, &format!("month-{width}"));
        self.theme(Locale::ZhCn, true);
        self.cx
            .update_window(w, |_, w, cx| {
                w.render_frame(cx);
                w.click(("period", 3usize), cx);
            })
            .unwrap();
        self.frame(w, 700);
        self.shoot(w, &format!("quarter-{width}"));
        self.cx
            .update_window(w, |_, w, cx| {
                w.click("widest-gap", cx);
                w.key_down("space", false, cx);
            })
            .unwrap();
        self.frame(w, 600);
        self.shoot(w, &format!("daily-gap-{width}"));
        self.cx.update_window(w, |_, w, cx| w.click("common-days", cx)).unwrap();
        for frame in 0..=33 {
            self.frame(w, 16);
            if self.motion && width > 1000. {
                self.shoot(w, &format!("align-{frame:03}"));
            }
        }
        self.shoot(w, &format!("common-{width}"));
        self.cx
            .update_window(w, |_, w, cx| {
                w.key_down("t", false, cx);
                w.key_up("t", cx);
            })
            .unwrap();
        self.frame(w, 110);
        self.cx.update_window(w, |_, w, cx| w.click("common-days", cx)).unwrap();
        self.frame(w, 540);
        use crate::ui::theme::DisplayOptions;
        let previous = self.cx.update(|cx| DisplayOptions::current(cx));
        let reduced = DisplayOptions { reduce_motion: true, ..previous };
        self.cx.update(|cx| reduced.install(&self.app, cx));
        self.cx
            .update_window(w, |_, w, cx| {
                w.key_up("space", cx);
                w.click("common-days", cx);
            })
            .unwrap();
        self.frame(w, 16);
        self.frame(w, 16);
        assert_eq!(self.frame(w, 23), 0, "reduced motion should finish immediately");
        self.shoot(w, &format!("daily-reduced-{width}"));
        self.cx.update(|cx| previous.install(&self.app, cx));
        self.close(w);
        if width > 1000. {
            let mut sparse = histories.clone();
            sparse[0].clear();
            let w = self.replay(items.clone(), sparse, width, height);
            self.cx.update_window(w, |_, w, cx| w.click("widest-gap", cx)).unwrap();
            self.frame(w, 600);
            self.shoot(w, "daily-missing");
            self.close(w);
        } else {
            let old = histories[0][0..8].to_vec();
            let mut empty = histories;
            empty[0] = old;
            empty[3].drain(..12);
            let w = self.replay(items, empty, width, height);
            self.cx
                .update_window(w, |_, w, _| assert!(w.try_find("comparison-plot").is_none()))
                .unwrap();
            self.shoot(w, "daily-disjoint");
            self.close(w);
        }
    }
}
