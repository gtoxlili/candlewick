//! The windows: any number of workspaces and one settings window, created and
//! raised on the main thread. Other threads ask through [`App::on_gpui_task`] and
//! return at once.

use std::io;

use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Global, Point, Render, Task, WeakEntity, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size,
};

use crate::{
    app::App,
    market::ProviderId,
    model::Instrument,
    platform,
    ui::{
        self,
        settings::SettingsView,
        workspace::{Workspace, palette::SearchWindow},
    },
};

/// What a workspace shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Route {
    Portfolio,
    Instrument(Instrument),
}

impl Route {
    /// Where a workspace opened without a destination starts: the holdings
    /// when there are any, else the first watchlist entry.
    pub fn start(app: &App) -> Self {
        let model = app.shared().model();
        if model.has_holdings() {
            return Self::Portfolio;
        }
        model.settings.watchlist.first().cloned().map_or(Self::Portfolio, Self::Instrument)
    }
}

/// The kinds of window and the size each opens at.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Workspace,
    Settings,
    /// The floating search panel.
    Search,
}

#[derive(Default)]
struct Windows {
    /// Count the pending open even if the previous window closes in the meantime.
    opening: bool,
    settings: Option<AnyWindowHandle>,
    search: Option<AnyWindowHandle>,
    /// The least recently active first, each with whether it shows the
    /// holdings (kept here: a workspace reports it while it is being updated,
    /// when it cannot be read).
    workspaces: Vec<(AnyWindowHandle, WeakEntity<Workspace>, bool)>,
}
impl Global for Windows {}

impl Windows {
    fn count(&self) -> usize {
        self.workspaces.len()
            + usize::from(self.opening)
            + usize::from(self.settings.is_some())
            + usize::from(self.search.is_some())
    }
}

pub(crate) fn init(app: &App, cx: &mut gpui_kit::App) {
    cx.set_global(Windows::default());
    let app = app.clone();
    cx.on_window_closed(move |cx, id| {
        let windows = cx.global_mut::<Windows>();
        let settings = windows.settings.is_some_and(|window| window.window_id() == id);
        if settings {
            windows.settings = None;
        }
        if windows.search.is_some_and(|window| window.window_id() == id) {
            windows.search = None;
        }
        let before = windows.workspaces.len();
        windows.workspaces.retain(|(window, ..)| window.window_id() != id);
        if windows.workspaces.is_empty() && before > 0 {
            // Nobody searches any more: the exchanges' pair lists go.
            for provider in ProviderId::ALL {
                provider.provider().drop_search_cache();
            }
        }
        let count = windows.count();
        app.set_window_count(count);
        sync_holdings_open(&app, cx);
        if count == 0 {
            platform::window::did_close_all(cx);
        }
    })
    .detach();
}

/// Shows `route` in the workspace used last, opening one if none is open.
pub fn show(app: &App, route: Route) -> io::Result<()> {
    let handle = app.clone();
    dispatch(app, move |cx| match latest_workspace(cx) {
        Some((window, workspace)) => {
            let _ = window.update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| workspace.navigate(route, window, cx))
            });
            raise(&handle, cx, window);
            Task::ready(())
        }
        None => open_workspace(&handle, cx, route),
    })
}

/// Shows `route` in a workspace of its own.
pub fn show_new(app: &App, route: Route) -> io::Result<()> {
    let handle = app.clone();
    dispatch(app, move |cx| open_workspace(&handle, cx, route))
}

/// Brings up the search panel over whatever is in front, or starts it over
/// when it is up already.
pub fn search(app: &App) -> io::Result<()> {
    let handle = app.clone();
    dispatch(app, move |cx| {
        if let Some(window) = cx.global::<Windows>().search {
            let _ = window.update(cx, |root, window, cx| {
                if let Ok(view) = root
                    .downcast::<gpui_kit::base::Root>()
                    .and_then(|root| root.read(cx).view().clone().downcast::<SearchWindow>())
                {
                    view.update(cx, |view, cx| view.restart(window, cx));
                }
                window.activate_window();
            });
            return Task::ready(());
        }
        platform::window::will_show_panel(cx);
        let options = window_options(cx, Kind::Search, String::new());
        open(
            handle,
            cx,
            options,
            |app, window, cx| cx.new(|cx| SearchWindow::new(app, window, cx)),
            |app, cx, window, _| {
                cx.global_mut::<Windows>().search = Some(window);
                app.set_window_count(cx.global::<Windows>().count());
                let _ = window.update(cx, |_, window, _| window.activate_window());
            },
        )
    })
}

/// The bar names instruments by id: those of the watchlist, registered
/// holdings and alerts.
pub fn show_instrument(app: &App, id: &str) -> io::Result<()> {
    match crate::api::known_instrument(app, id) {
        Some(instrument) => show(app, Route::Instrument(instrument)),
        None => Ok(()),
    }
}

/// Opens the settings, or raises them on the page they show.
pub fn open_settings(app: &App) -> io::Result<()> {
    open_settings_at(app, None)
}

/// Opens or raises the settings on `page`.
pub fn open_settings_page(app: &App, page: ui::settings::Page) -> io::Result<()> {
    open_settings_at(app, Some(page))
}

fn open_settings_at(app: &App, page: Option<ui::settings::Page>) -> io::Result<()> {
    let handle = app.clone();
    dispatch(app, move |cx| {
        if let Some(window) = cx.global::<Windows>().settings {
            let _ = window.update(cx, |root, window, cx| {
                let Some(page) = page else { return };
                if let Ok(view) = root
                    .downcast::<gpui_kit::base::Root>()
                    .and_then(|root| root.read(cx).view().clone().downcast::<SettingsView>())
                {
                    view.update(cx, |view, cx| view.show_page(page, window, cx));
                }
            });
            raise(&handle, cx, window);
            return Task::ready(());
        }
        platform::window::will_show(cx);
        let options = window_options(cx, Kind::Settings, t!("window.settings").to_owned());
        open(
            handle,
            cx,
            options,
            move |app, window, cx| {
                cx.new(|cx| {
                    let mut view = SettingsView::new(app, window, cx);
                    if let Some(page) = page {
                        view.show_page(page, window, cx);
                    }
                    view
                })
            },
            |app, cx, window, _| {
                cx.global_mut::<Windows>().settings = Some(window);
                remembered(app, cx, window);
            },
        )
    })
}

/// A workspace became the active window: it is the one routes go to next.
pub(crate) fn workspace_activated(cx: &mut gpui_kit::App, window: AnyWindowHandle) {
    if !cx.has_global::<Windows>() {
        return;
    }
    let workspaces = &mut cx.global_mut::<Windows>().workspaces;
    if let Some(index) = workspaces.iter().position(|(handle, ..)| *handle == window) {
        let entry = workspaces.remove(index);
        workspaces.push(entry);
    }
}

/// A workspace now shows `route`.
pub(crate) fn workspace_routed(
    app: &App,
    cx: &mut gpui_kit::App,
    window: AnyWindowHandle,
    route: &Route,
) {
    if cx.has_global::<Windows>()
        && let Some(entry) =
            cx.global_mut::<Windows>().workspaces.iter_mut().find(|(handle, ..)| *handle == window)
    {
        entry.2 = matches!(route, Route::Portfolio);
    }
    sync_holdings_open(app, cx);
}

/// The holdings refresh often while a workspace shows them.
fn sync_holdings_open(app: &App, cx: &gpui_kit::App) {
    let open = cx
        .try_global::<Windows>()
        .is_some_and(|windows| windows.workspaces.iter().any(|(.., holdings)| *holdings));
    app.shared().control.send_if_modified(|control| {
        let changed = control.holdings_open != open;
        control.holdings_open = open;
        changed
    });
}

/// The language changed: every title follows.
pub fn relabel(app: &App) {
    let handle = app.clone();
    app.on_gpui(move |cx| {
        if let Some(window) = cx.global::<Windows>().settings {
            let _ =
                window.update(cx, |_, window, _| window.set_window_title(t!("window.settings")));
        }
        handle.notify(crate::app::Topic::Locale);
        platform::window::relabel(cx);
    });
}

/// The app was opened again (the Dock, Finder, a second launch): bring a
/// window forward, or open a workspace when none is.
pub fn reopen(app: &App) -> io::Result<()> {
    let handle = app.clone();
    dispatch(app, move |cx| {
        let windows = cx.global::<Windows>();
        let open: Vec<AnyWindowHandle> = windows
            .workspaces
            .iter()
            .rev()
            .map(|(window, ..)| *window)
            .chain(windows.settings)
            .collect();
        if open.is_empty() {
            let route = Route::start(&handle);
            return open_workspace(&handle, cx, route);
        }
        if !platform::window::ACTIVATION_RAISES_WINDOWS
            || !open.iter().any(|window| {
                window.update(cx, |_, w, _| platform::window::is_unminimized(w)).unwrap_or(false)
            })
        {
            raise(&handle, cx, open[0]);
        }
        Task::ready(())
    })
}

fn latest_workspace(cx: &gpui_kit::App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    cx.global::<Windows>()
        .workspaces
        .iter()
        .rev()
        .find_map(|(window, workspace, _)| Some((*window, workspace.upgrade()?)))
}

fn open_workspace(app: &App, cx: &mut gpui_kit::App, route: Route) -> Task<()> {
    platform::window::will_show(cx);
    let mut options = window_options(cx, Kind::Workspace, ui::workspace::title(&route));
    // A second workspace opens a step down and right of the one in front,
    // so both stay in sight.
    if let Some(bounds) = latest_workspace(cx)
        .and_then(|(window, _)| window.update(cx, |_, window, _| window.bounds()).ok())
    {
        let offset = Point::new(px(28.), px(28.));
        options.window_bounds =
            Some(WindowBounds::Windowed(Bounds { origin: bounds.origin + offset, ..bounds }));
    }
    open(
        app.clone(),
        cx,
        options,
        move |app, window, cx| cx.new(|cx| Workspace::new(app, route, window, cx)),
        |app, cx, window, workspace| {
            let holdings = matches!(workspace.read(cx).route(), Route::Portfolio);
            cx.global_mut::<Windows>().workspaces.push((window, workspace.downgrade(), holdings));
            remembered(app, cx, window);
            sync_holdings_open(app, cx);
        },
    )
}

fn open<V: Render>(
    app: App,
    cx: &mut gpui_kit::App,
    options: WindowOptions,
    build: impl FnOnce(App, &mut Window, &mut gpui_kit::App) -> Entity<V> + 'static,
    register: impl FnOnce(&App, &mut gpui_kit::App, AnyWindowHandle, Entity<V>) + 'static,
) -> Task<()> {
    cx.global_mut::<Windows>().opening = true;
    app.set_window_count(cx.global::<Windows>().count());
    let view_app = app.clone();
    let opening = gpui_kit::open_window(options, cx, move |window, cx| build(view_app, window, cx));
    cx.spawn(async move |cx| {
        let result = opening.await;
        cx.update(|cx| {
            cx.global_mut::<Windows>().opening = false;
            match result {
                // A search panel can lose focus and close before this task resumes.
                Ok((window, view)) if cx.windows().contains(&window) => {
                    register(&app, cx, window, view);
                    return;
                }
                Ok(_) => {}
                Err(error) => log::error!("cannot open a window: {error}"),
            }
            let count = cx.global::<Windows>().count();
            app.set_window_count(count);
            if count == 0 {
                platform::window::did_close_all(cx);
            }
        });
    })
}

fn remembered(app: &App, cx: &mut gpui_kit::App, window: AnyWindowHandle) {
    app.set_window_count(cx.global::<Windows>().count());
    raise(app, cx, window);
}

fn dispatch(
    app: &App,
    f: impl FnOnce(&mut gpui_kit::App) -> Task<()> + Send + 'static,
) -> io::Result<()> {
    if app.on_gpui_task(f) { Ok(()) } else { Err(io::Error::other("main thread unavailable")) }
}

fn raise(app: &App, cx: &mut gpui_kit::App, window: AnyWindowHandle) {
    platform::window::raise(app, cx, window);
}

pub(crate) fn window_options(cx: &mut gpui_kit::App, kind: Kind, title: String) -> WindowOptions {
    if kind == Kind::Search {
        // A rounded panel with no title bar, above everything, a fifth of
        // the way down the main display, as system search panels sit.
        let size = size(px(ui::workspace::palette::WIDTH), px(ui::workspace::palette::HEIGHT));
        let mut bounds = Bounds::centered(None, size, cx);
        if let Some(display) = cx.primary_display() {
            let screen = display.bounds();
            bounds.origin.y = screen.origin.y + screen.size.height * 0.18;
        }
        return WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            kind: gpui_kit::WindowKind::PopUp,
            focus: true,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            // Behind-window blur on macOS, Acrylic (`DWMSBT_TRANSIENTWINDOW`)
            // on Windows 11 22H2+, and solid on earlier Windows builds without
            // a system backdrop.
            window_background: if ui::theme::material() {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            },
            ..Default::default()
        };
    }
    let (width, height, min_width, min_height) = match kind {
        Kind::Workspace => (1200., 760., 880., 560.),
        Kind::Settings => (760., 600., 680., 480.),
        Kind::Search => unreachable!("laid out above"),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(width), px(height)), cx)),
        titlebar: Some(gpui_kit::TitlebarOptions {
            title: Some(title.into()),
            ..gpui_kit::component::TitleBar::title_bar_options()
        }),
        window_background: if cfg!(target_os = "windows") {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Blurred
        },
        window_min_size: Some(size(px(min_width), px(min_height))),
        is_resizable: true,
        ..gpui_kit::component::TitleBar::window_options()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        TestAppContext,
        test::{TestQueryExt as _, TestWindowExt as _},
    };

    #[test]
    fn queued_opens_reuse_windows_and_apply_the_last_request() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let cx = TestAppContext::single();
        let (shared, control) = crate::model::Shared::new(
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
        // No event-loop turn between requests. The second one must find the
        // window the first one is still opening.
        open_settings(&app).unwrap();
        open_settings_page(&app, ui::settings::Page::MarketData).unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(cx.windows().len(), 1);
            let settings = cx.global::<Windows>().settings.unwrap();
            settings
                .update(cx, |_, window, cx| {
                    window.render_frame(cx);
                    assert!(window.try_find("ths-connect").is_some());
                })
                .unwrap();
        });
        show(&app, Route::Portfolio).unwrap();
        show(&app, Route::Portfolio).unwrap();
        show_new(&app, Route::Portfolio).unwrap();
        cx.run_until_parked();
        assert!(control.borrow().holdings_open);
        cx.update(|cx| {
            assert_eq!(cx.global::<Windows>().workspaces.len(), 2);
            assert_eq!(cx.windows().len(), 3);
            for window in cx.windows() {
                window.update(cx, |_, window, _| window.remove_window()).unwrap();
            }
        });
        cx.run_until_parked();
        assert!(!control.borrow().holdings_open);
        assert!(!app.windows_open());

        search(&app).unwrap();
        search(&app).unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            let search = cx.global::<Windows>().search.unwrap();
            assert_eq!(cx.windows(), [search]);
            search
                .update(cx, |_, window, cx| {
                    window.render_frame(cx);
                    assert!(window.try_find_by_label(t!("workspace.search")).is_some());
                    window.remove_window();
                })
                .unwrap();
        });
        cx.run_until_parked();
        assert!(!app.windows_open());
    }
}
