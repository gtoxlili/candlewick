//! Local discovery, public market results and comparison staging.
use super::*;

impl Studio {
    pub(super) fn finder(&mut self) {
        use crate::market::{Candidate, Search};
        use ui::workspace::palette::{HEIGHT, SearchWindow, WIDTH};
        self.populate(true);
        let saved = self.app.shared().model().settings.watchlist.clone();
        let (window, view) = self.open(Kind::Search, WIDTH, HEIGHT, |app, w, cx| {
            cx.new(|cx| SearchWindow::new(app, w, cx))
        });
        let mut new = ProviderId::Ths.provider().bare("000001.SH").unwrap();
        new.name = Some("上证指数".into());
        let found = Search {
            candidates: vec![Candidate { instrument: new.clone(), manual: false, liquidity: None }],
            ..Search::default()
        };
        self.cx.update(|cx| view.update(cx, |v, _| v.fixture = Some(found)));
        self.theme(Locale::ZhCn, true);
        self.frame(window, 720);
        self.matrix(window, "find");
        self.theme(Locale::ZhCn, true);
        self.cx.update_window(window, |_, w, cx| w.press("down", cx)).unwrap();
        self.frame(window, 480);
        self.shoot(window, "find-btc");
        self.cx
            .update_window(window, |_, w, cx| {
                w.press(primary!("j"), cx);
                w.render_frame(cx);
                assert!(w.try_find(("drop-choice", 0usize)).is_some());
                for _ in 0..3 {
                    w.press("down", cx);
                }
                w.click("stage-item", cx);
            })
            .unwrap();
        self.frame(window, 480);
        self.shoot(window, "find-gold");
        self.cx
            .update_window(window, |_, w, cx| {
                assert!(w.try_find(("drop-choice", 1usize)).is_some());
                w.press("down", cx);
                w.press("down", cx);
            })
            .unwrap();
        self.frame(window, 460);
        self.matrix(window, "find-nav");
        self.theme(Locale::ZhCn, true);
        self.cx.update_window(window, |_, w, cx| w.input("上证", cx)).unwrap();
        self.cx.run_until_parked();
        self.frame(window, 80);
        self.shoot(window, "find-pending");
        self.cx
            .update_window(window, |_, w, _| {
                assert!(
                    w.try_find(("drop-choice", 1usize)).is_some(),
                    "choices stay available while awaiting providers"
                );
            })
            .unwrap();
        self.frame(window, 160);
        self.frame(window, 480);
        self.cx
            .update_window(window, |_, w, cx| {
                w.press(primary!("j"), cx);
                w.render_frame(cx);
                assert!(w.try_find(("drop-choice", 2usize)).is_some());
            })
            .unwrap();
        self.frame(window, 400);
        self.shoot(window, "find-symbol");
        self.cx
            .update_window(window, |_, w, cx| {
                w.click(("drop-choice", 1usize), cx);
                w.press("escape", cx);
            })
            .unwrap();
        self.cx.run_until_parked();
        self.frame(window, 420);
        self.shoot(window, "find-picked");
        self.cx.update_window(window, |_, w, cx| w.input("eth", cx)).unwrap();
        self.cx.run_until_parked();
        self.frame(window, 50);
        self.cx
            .update_window(window, |_, w, cx| {
                w.press(primary!("j"), cx);
                assert!(
                    w.try_find(("drop-choice", 2usize)).is_some(),
                    "local items are selectable during debounce"
                );
            })
            .unwrap();
        self.shoot(window, "find-local");
        assert_eq!(saved, self.app.shared().model().settings.watchlist);
        let selection =
            ui::study::Selection::comparison(vec![saved[0].clone(), new.clone(), new.clone()]);
        assert_eq!(selection.slot(&new.id()), Some(1));
        self.close(window);
        for (width, height) in [(354., 418.), (730., 492.)] {
            let (win, _) = self.open(Kind::Search, width, height, |app, w, cx| {
                cx.new(|cx| SearchWindow::new(app, w, cx))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(win, 680);
            for _ in &saved {
                self.press(win, "down");
            }
            self.press(win, primary!("j"));
            self.frame(win, 480);
            self.frame(win, 33);
            self.shoot(win, &format!("find-last-{width}"));
            self.cx
                .update_window(win, |_, w, _| {
                    let last = w.find(gpui_kit::component::IndexPath::new(saved.len()).section(0));
                    assert_eq!(last.selected(), Some(true));
                    let list = w.find("finder-list").bounds();
                    assert!(
                        last.bounds().top() >= list.top() + px(25.)
                            && last.bounds().bottom() <= list.bottom() + px(0.5),
                        "the first choice displaced the selected item: {:?} in {list:?}",
                        last.bounds()
                    );
                })
                .unwrap();
            self.close(win);
        }
        for (width, height) in [(354., 418.), (460., 332.), (582., 380.), (695., 346.)] {
            let (win, _) = self.open(Kind::Search, width, height, |app, w, cx| {
                cx.new(|cx| SearchWindow::new(app, w, cx))
            });
            self.theme(Locale::Ja, false);
            self.frame(win, 630);
            self.shoot(win, &format!("find-start-{width}"));
            for _ in 0..4 {
                self.cx
                    .update_window(win, |_, w, cx| {
                        w.press("down", cx);
                        w.press(primary!("j"), cx);
                    })
                    .unwrap();
                self.frame(win, 320);
            }
            self.frame(win, 660);
            self.matrix(win, &format!("find-four-{width}"));
            self.cx
                .update_window(win, |_, w, cx| {
                    w.render_frame(cx);
                    let field = w.find("finder-list").bounds();
                    let preview = w.find("finder-preview").bounds();
                    assert!(!field.intersects(&preview), "{field:?} / {preview:?}");
                    for id in ["stage-item", "watch-item"] {
                        let b = w.find(id).bounds();
                        assert!(
                            b.left() >= preview.left()
                                && b.right() <= preview.right()
                                && b.top() >= preview.top()
                                && b.bottom() <= preview.bottom(),
                            "{id} {b:?} / {preview:?}"
                        );
                    }
                    use gpui_kit::test::TestQueryExt as _;
                    let label = t!("finder.launch", n = 4);
                    let action = w.find_by_label(&label).bounds();
                    assert_eq!(action, w.find("launch-comparison").bounds());
                    assert_eq!(
                        w.find_by_label(t!("finder.unstage")).bounds(),
                        w.find("stage-item").bounds()
                    );
                    let buttons = w.find_all_by_role(gpui_kit::Role::Button);
                    assert!(buttons.iter().any(|b| b.bounds() == action));
                    assert!(action.top() >= preview.bottom() && action.right() <= px(width));
                    w.click(("drop-choice", 2usize), cx);
                    w.render_frame(cx);
                    assert!(w.try_find(("drop-choice", 3usize)).is_none());
                    w.press("down", cx);
                })
                .unwrap();
            self.frame(win, 630);
            self.shoot(win, &format!("find-three-{width}"));
            self.close(win);
        }
        assert_eq!(saved, self.app.shared().model().settings.watchlist);
    }
}
