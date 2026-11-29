//! The windows: any number of workspaces and one settings window, created and
//! raised on the main thread. Other threads ask through [`App::on_gpui`] and
//! return at once.

use std::io;

use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Global, Point, WeakEntity, WindowBackgroundAppearance,
    WindowBounds, WindowOptions, px, size,
};

use crate::{
    app::App,
    market::{ProviderId, ths},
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
            ths::cancel_sign_in();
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
            return;
        }
        platform::window::will_show_panel(cx);
        let options = window_options(cx, Kind::Search, String::new());
        let view_app = handle.clone();
        match gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| SearchWindow::new(view_app, window, cx))
        }) {
            Ok((window, _)) => {
                cx.global_mut::<Windows>().search = Some(window);
                handle.set_window_count(cx.global::<Windows>().count());
                let _ = window.update(cx, |_, window, _| window.activate_window());
            }
            Err(error) => opening_failed(cx, &error),
        }
    })
}

/// The bar names instruments by id: those of the watchlist, the registered
/// holdings and the synced Tonghuashun watchlist.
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
            return;
        }
        platform::window::will_show(cx);
        let options = window_options(cx, Kind::Settings, t!("window.settings").to_owned());
        let view_app = handle.clone();
        match gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| {
                let mut view = SettingsView::new(view_app, window, cx);
                if let Some(page) = page {
                    view.show_page(page, window, cx);
                }
                view
            })
        }) {
            Ok((window, _)) => {
                cx.global_mut::<Windows>().settings = Some(window);
                remembered(&handle, cx, window);
            }
            Err(error) => opening_failed(cx, &error),
        }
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
            open_workspace(&handle, cx, route);
        } else if !platform::window::ACTIVATION_RAISES_WINDOWS
            || !open.iter().any(|window| {
                window.update(cx, |_, w, _| platform::window::is_unminimized(w)).unwrap_or(false)
            })
        {
            raise(&handle, cx, open[0]);
        }
    })
}

fn latest_workspace(cx: &gpui_kit::App) -> Option<(AnyWindowHandle, gpui_kit::Entity<Workspace>)> {
    cx.global::<Windows>()
        .workspaces
        .iter()
        .rev()
        .find_map(|(window, workspace, _)| Some((*window, workspace.upgrade()?)))
}

fn open_workspace(app: &App, cx: &mut gpui_kit::App, route: Route) {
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
    let view_app = app.clone();
    match gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| Workspace::new(view_app, route, window, cx))
    }) {
        Ok((window, workspace)) => {
            let holdings = matches!(workspace.read(cx).route(), Route::Portfolio);
            cx.global_mut::<Windows>().workspaces.push((window, workspace.downgrade(), holdings));
            remembered(app, cx, window);
            sync_holdings_open(app, cx);
        }
        Err(error) => opening_failed(cx, &error),
    }
}

fn remembered(app: &App, cx: &mut gpui_kit::App, window: AnyWindowHandle) {
    app.set_window_count(cx.global::<Windows>().count());
    raise(app, cx, window);
}

fn opening_failed(cx: &mut gpui_kit::App, error: &dyn std::fmt::Display) {
    log::error!("cannot open a window: {error}");
    if cx.global::<Windows>().count() == 0 {
        platform::window::did_close_all(cx);
    }
}

fn dispatch(app: &App, f: impl FnOnce(&mut gpui_kit::App) + Send + 'static) -> io::Result<()> {
    if app.on_gpui(f) { Ok(()) } else { Err(io::Error::other("main thread unavailable")) }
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
