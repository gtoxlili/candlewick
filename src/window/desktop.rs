//! Quote windows do not participate in workspace routing, Dock policy or
//! the fast account refresh. They count as visible for automatic updates.
use super::*;
use crate::ui::desktop::{Desk, HEIGHT, Start, WIDTH};
use gpui_kit::{DisplayId, Pixels, point};

pub(super) struct Entry {
    pub window: AnyWindowHandle,
    id: String,
    view: WeakEntity<Desk>,
}

/// Look for an empty place near the originating system bar. Stay in the
/// display's own logical coordinate space, including negative origins.
fn place(work: Bounds<Pixels>, taken: &[Bounds<Pixels>], bottom: bool) -> Bounds<Pixels> {
    let gap = px(12.);
    let width = px(WIDTH).min((work.size.width - gap * 2.).max(px(1.)));
    let height = px(HEIGHT).min((work.size.height - gap * 2.).max(px(1.)));
    let step = size(width + gap, height + gap);
    let rows = ((work.size.height - gap) / step.height).floor().max(1.) as usize;
    let cols = ((work.size.width - gap) / step.width).floor().max(1.) as usize;
    let slot = |i: usize| {
        let col = i / rows;
        let row = i % rows;
        let x = work.right() - step.width * (col + 1) as f32;
        let y = if bottom {
            work.bottom() - step.height * (row + 1) as f32
        } else {
            work.top() + gap + step.height * row as f32
        };
        Bounds::new(point(x, y), size(width, height))
    };
    (0..rows * cols)
        .map(slot)
        .find(|b| taken.iter().all(|other| !b.intersects(other)))
        .unwrap_or_else(|| {
            let mut b = slot(taken.len() % (rows * cols));
            let d = px(23. * (1 + taken.len() % 3) as f32);
            b.origin.x = (b.origin.x - d).max(work.left() + gap);
            b.origin.y = (b.origin.y + d).min(work.bottom() - gap - height);
            b
        })
}

pub(crate) fn keep(app: &App, start: Start, screen: Option<DisplayId>) -> io::Result<()> {
    let handle = app.clone();
    dispatch(app, move |cx| {
        let id = start.item.id();
        if handle.shared().model().settings.instrument(&id).is_none() {
            return Task::ready(());
        }
        let panels = &cx.global::<Windows>().desktop;
        if let Some((window, desk)) =
            panels.iter().find(|p| p.id == id).and_then(|p| Some((p.window, p.view.upgrade()?)))
        {
            let _ = window.update(cx, |_, w, cx| {
                desk.update(cx, |v, cx| v.restart(start, cx));
                platform::window::keep_visible(w);
            });
            return Task::ready(());
        }
        let existing: Vec<_> = panels.iter().map(|p| p.window).collect();
        let mut options = window_options(cx, Kind::Desktop, String::new());
        if let Some(display) = cx
            .displays()
            .into_iter()
            .find(|d| Some(d.id()) == screen)
            .or_else(|| cx.primary_display())
        {
            let taken: Vec<_> = existing
                .into_iter()
                .filter_map(|h| {
                    h.update(cx, |_, w, cx| {
                        (w.display(cx)?.id() == display.id()).then(|| w.bounds())
                    })
                    .ok()
                    .flatten()
                })
                .collect();
            options.display_id = Some(display.id());
            options.window_bounds = Some(WindowBounds::Windowed(place(
                display.visible_bounds(),
                &taken,
                cfg!(windows),
            )));
        }
        open(
            handle,
            cx,
            options,
            move |app, w, cx| cx.new(|cx| Desk::new(app, start, w, cx)),
            move |app, cx, window, view| {
                cx.global_mut::<Windows>().desktop.push(Entry {
                    id,
                    window,
                    view: view.downgrade(),
                });
                app.set_window_count(cx.global::<Windows>().count());
                let _ = window.update(cx, |_, w, _| platform::window::keep_visible(w));
                if cx.global::<Windows>().count() == cx.global::<Windows>().desktop.len() {
                    platform::window::did_close_all(cx);
                }
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_view_hands_off_a_real_point_without_opening_an_account_or_a_new_feed() {
        use crate::{
            app::Topic,
            model::{Quote, Shared, Status},
            portfolio,
        };
        use gpui_kit::{TestAppContext, test::TestWindowExt as _};
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let cx = TestAppContext::single();
        let (shared, control) = Shared::new(
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let app = cx.update(|cx| {
            gpui_kit::init(cx);
            let app = App::new(cx, runtime.handle().clone(), shared);
            init(&app, cx);
            app
        });
        let (first, second, subscribed) = {
            let mut m = app.shared().model();
            let items = m.settings.watchlist.clone();
            let now = portfolio::now_ms() as u64;
            for (i, item) in items.iter().enumerate() {
                m.feeds.entry(item.provider).or_default().status = Status::Live;
                for j in 0..=15 {
                    let mut q =
                        Quote { last: 80. + i as f64 + j as f64, open: 80., ..Default::default() };
                    q.time.received = (now - (15 - j) * 5000) as f64;
                    m.tape.record(&item.id(), q);
                    m.quotes.insert(item.id(), q);
                }
            }
            let start = |i: usize| Start::current(&items[i], m.quotes[&items[i].id()]).unwrap();
            (start(0), start(1), m.symbols())
        };
        glance(&app, BarAnchor { watch: None, display: None, center: point(px(760.), px(1.)) })
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            let g = cx.global::<Windows>().glance.unwrap();
            g.update(cx, |_, w, cx| {
                w.render_frame(cx);
                w.click("quick-timeline", cx);
                w.render_frame(cx);
                assert!(w.try_find("quick-keep").is_some());
                w.press("f", cx);
            })
            .unwrap();
        });
        cx.run_until_parked();
        let created = cx.update(|cx| {
            let windows = cx.global::<Windows>();
            assert!(windows.glance.is_none());
            assert_eq!(windows.desktop.len(), 1);
            let w = windows.desktop[0].window;
            let view = windows.desktop[0].view.upgrade().unwrap();
            assert!(view.read(cx).has_trail());
            w
        });
        assert!(app.windows_open());
        keep(&app, first.clone(), None).unwrap();
        keep(&app, second, None).unwrap();
        cx.run_until_parked();
        assert!(!control.borrow().holdings_open);
        assert_eq!(subscribed, app.shared().model().symbols());
        cx.update(|cx| {
            let windows = cx.global::<Windows>();
            assert_eq!(cx.windows().len(), 2);
            assert_eq!(created, windows.desktop[0].window);
            assert!(!windows.desktop[0].view.upgrade().unwrap().read(cx).has_trail());
        });
        {
            let mut m = app.shared().model();
            m.settings.watchlist.retain(|i| i.id() != first.item.id());
            app.shared().publish_instruments(&mut m);
        }
        app.notify(Topic::Settings);
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(cx.windows().len(), 1);
            let last = &cx.global::<Windows>().desktop[0];
            let h = last.window;
            assert_ne!(h, created);
            h.update(cx, |_, w, cx| {
                w.render_frame(cx);
                w.click("desk-close", cx);
            })
            .unwrap();
        });
        cx.run_until_parked();
        assert!(!app.windows_open());
        assert!(!control.borrow().holdings_open);
    }

    #[test]
    fn placement_respects_work_area_and_other_detached_quotes() {
        for x in [-1280., 0., 650.] {
            let screen = Bounds::new(point(px(x), px(-120.)), size(px(1160.), px(710.)));
            for bottom in [true, false] {
                let mut taken = vec![];
                for _ in 0..9 {
                    let b = place(screen, &taken, bottom);
                    assert!(taken.iter().all(|r| !b.intersects(r)));
                    assert!(b.left() > screen.left() && b.top() > screen.top());
                    assert!(b.right() < screen.right() && b.bottom() < screen.bottom());
                    taken.push(b);
                }
                assert_eq!(taken[0].center().y > screen.center().y, bottom);
            }
        }
    }
}
