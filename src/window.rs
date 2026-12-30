//! The windows: any number of workspaces and one settings window, created and
//! raised on the main thread. Other threads ask through [`App::on_gpui_task`] and
//! return at once.

mod desktop;
mod placement;
pub(crate) use desktop::keep;
pub(crate) use placement::Screen;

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
    Alerts,
    /// A prior look and the instrument to keep in view, when entering
    /// from the transient panel.
    Recap(Option<ui::recap::Target>),
    Market,
    Hours(ui::hours::Target),
    Comparison,
    Portfolio,
    Changes(Option<u64>),
    Trial(crate::portfolio::trial::Start),
    Holding(String),
    Instrument(Instrument, Option<ui::chart::Bookmark>),
}

impl Route {
    pub fn chart(instrument: Instrument) -> Self {
        Self::Instrument(instrument, None)
    }
    pub fn alert(alert: &crate::alerts::Alert) -> Self {
        Self::Instrument(alert.instrument.clone(), ui::chart::Bookmark::alert(alert))
    }
    pub fn is_portfolio(&self) -> bool {
        matches!(self, Self::Portfolio | Self::Holding(_) | Self::Changes(_) | Self::Trial(_))
    }
    pub fn asset(&self) -> Option<&str> {
        if let Self::Holding(id) = self { Some(id) } else { None }
    }
    /// Without an explicit destination, open the market desk. Someone
    /// using only the portfolio still lands directly among their holdings.
    pub fn start(app: &App) -> Self {
        let model = app.shared().model();
        if model.has_holdings() && model.settings.watchlist.is_empty() {
            Self::Portfolio
        } else {
            Self::Market
        }
    }
}

/// The kinds of window and the size each opens at.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Workspace,
    Settings,
    /// The floating search panel.
    Search,
    /// A transient, non-resizable view anchored to the system bar.
    Glance,
    /// A movable, non-activating quote window with a local reference.
    Desktop,
}

#[derive(Default)]
struct Windows {
    /// Count the pending open even if the previous window closes in the meantime.
    opening: bool,
    settings: Option<AnyWindowHandle>,
    search: Option<AnyWindowHandle>,
    glance: Option<AnyWindowHandle>,
    desktop: Vec<desktop::Entry>,
    /// The least recently active first, each with whether it shows the
    /// holdings (kept here: a workspace reports it while it is being updated,
    /// when it cannot be read).
    workspaces: Vec<(AnyWindowHandle, WeakEntity<Workspace>, bool)>,
}
impl Global for Windows {}

impl Windows {
    fn count(&self) -> usize {
        self.desktop.len()
            + self.workspaces.len()
            + usize::from(self.opening)
            + usize::from(self.settings.is_some())
            + usize::from(self.search.is_some())
            + usize::from(self.glance.is_some())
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
        if windows.glance.is_some_and(|window| window.window_id() == id) {
            windows.glance = None;
            app.mark_look();
        }
        windows.desktop.retain(|entry| entry.window.window_id() != id);
        let before = windows.workspaces.len();
        windows.workspaces.retain(|(window, ..)| window.window_id() != id);
        if windows.workspaces.is_empty() && before > 0 {
            // Nobody searches any more: the exchanges' pair lists go.
            for provider in ProviderId::ALL {
                provider.provider().drop_search_cache();
            }
        }
        let count = windows.count();
        let passive = count == windows.desktop.len();
        app.set_window_count(count);
        sync_holdings_open(&app, cx);
        if passive {
            platform::window::did_close_all(cx);
        }
    })
    .detach();
}

/// Shows `route` in the workspace used last, opening one if none is open.
pub fn show(app: &App, route: Route) -> io::Result<()> {
    Screen::default().show(app, route, false)
}

/// Shows `route` in a workspace of its own.
pub fn show_new(app: &App, route: Route) -> io::Result<()> {
    Screen::default().show(app, route, true)
}

pub fn search(app: &App) -> io::Result<()> {
    Screen::default().search(app)
}

impl Screen {
    pub fn show(self, app: &App, route: Route, new: bool) -> io::Result<()> {
        let handle = app.clone();
        dispatch(app, move |cx| {
            if !new && let Some((window, workspace)) = latest_workspace(cx) {
                let _ = window.update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.navigate(route, window, cx))
                });
                raise(&handle, cx, window);
                Task::ready(())
            } else {
                open_workspace(&handle, cx, self, route, Vec::new())
            }
        })
    }

    /// Start again on an existing panel or open one on this display.
    pub fn search(self, app: &App) -> io::Result<()> {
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
            let options = self.options(cx, Kind::Search, String::new());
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
}

/// The point is expressed in the display's logical coordinate space.
pub struct BarAnchor {
    /// The candle under the pointer in the frame actually shown by the OS.
    pub watch: Option<String>,
    pub display: Option<gpui_kit::DisplayId>,
    pub center: Point<gpui_kit::Pixels>,
}

fn glance_bounds(
    work: Bounds<gpui_kit::Pixels>,
    center: Point<gpui_kit::Pixels>,
    height: f32,
) -> Bounds<gpui_kit::Pixels> {
    let gap = px(6.);
    let width = px(ui::glance::WIDTH).min(work.size.width - gap * 2.);
    let height = px(height).min(work.size.height - gap * 2.);
    let x = (center.x - width * 0.5).max(work.left() + gap).min(work.right() - gap - width);
    let y =
        if center.y < work.center().y { work.top() + gap } else { work.bottom() - gap - height };
    Bounds::new(Point::new(x, y), size(width, height))
}

/// Primary bar press toggles a single glance. Its lifetime is independent
/// of workspaces and never requests an app activation on macOS.
pub fn glance(app: &App, anchor: BarAnchor) -> io::Result<()> {
    let handle = app.clone();
    dispatch(app, move |cx| {
        if let Some(window) = cx.global::<Windows>().glance {
            let _ = window.update(cx, |_, window, _| window.remove_window());
            return Task::ready(());
        }
        crate::bar::menu_opening(&handle);
        platform::window::will_show_panel(cx);
        let mut options = window_options(cx, Kind::Glance, t!("watch.panel").into());
        if let Some(display) = cx
            .displays()
            .into_iter()
            .find(|d| Some(d.id()) == anchor.display)
            .or_else(|| cx.primary_display())
        {
            options.display_id = Some(display.id());
            options.window_bounds = Some(WindowBounds::Windowed(glance_bounds(
                display.visible_bounds(),
                anchor.center,
                ui::glance::height(&handle),
            )));
        }
        open(
            handle,
            cx,
            options,
            move |app, window, cx| {
                cx.new(|cx| ui::glance::Glance::new(app, window, cx).at_watch(anchor.watch))
            },
            |app, cx, window, _| {
                cx.global_mut::<Windows>().glance = Some(window);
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
        Some(instrument) => show(app, Route::chart(instrument)),
        None => Ok(()),
    }
}

/// Opens the settings, or raises them on the page they show.
pub fn open_settings(app: &App) -> io::Result<()> {
    Screen::default().settings(app, None)
}

/// Opens or raises the settings on `page`.
pub fn open_settings_page(app: &App, page: ui::settings::Page) -> io::Result<()> {
    Screen::default().settings(app, Some(page))
}

impl Screen {
    pub fn settings(self, app: &App, page: Option<ui::settings::Page>) -> io::Result<()> {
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
            let options = self.options(cx, Kind::Settings, t!("window.settings").to_owned());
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
        entry.2 = route.is_portfolio();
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
    if crate::app::offscreen() {
        app.notify(crate::app::Topic::Locale);
        return;
    }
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
            return open_workspace(&handle, cx, Screen::default(), route, Vec::new());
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

pub(crate) fn latest_workspace(cx: &gpui_kit::App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    cx.global::<Windows>()
        .workspaces
        .iter()
        .rev()
        .find_map(|(window, workspace, _)| Some((*window, workspace.upgrade()?)))
}

/// A comparison owns its selection. Dispatch separately from navigation
/// so a search cannot disturb the study or history already on the desk.
impl Screen {
    pub fn compare(self, app: &App, instruments: Vec<Instrument>) -> io::Result<()> {
        let handle = app.clone();
        dispatch(app, move |cx| open_workspace(&handle, cx, self, Route::Comparison, instruments))
    }
}

fn open_workspace(
    app: &App,
    cx: &mut gpui_kit::App,
    screen: Screen,
    route: Route,
    instruments: Vec<Instrument>,
) -> Task<()> {
    platform::window::will_show(cx);
    let prior = latest_workspace(cx).and_then(|(h, _)| {
        h.update(cx, |_, w, cx| Some((w.display(cx)?, w.bounds()))).ok().flatten()
    });
    let target = Screen(screen.0.or_else(|| prior.as_ref().map(|(d, _)| d.id())));
    let mut options = target.options(cx, Kind::Workspace, ui::workspace::title(&route));
    if let Some((display, bounds)) = prior
        && Some(display.id()) == options.display_id
        && let Some(minimum) = options.window_min_size
    {
        options.window_bounds = Some(WindowBounds::Windowed(placement::next_window(
            display.visible_bounds(),
            bounds,
            minimum,
        )));
    }
    open(
        app.clone(),
        cx,
        options,
        move |app, window, cx| {
            cx.new(|cx| {
                if instruments.is_empty() {
                    Workspace::new(app, route, window, cx)
                } else {
                    Workspace::comparison(app, instruments, window, cx)
                }
            })
        },
        |app, cx, window, workspace| {
            let holdings = workspace.read(cx).route().is_portfolio();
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
    #[cfg(feature = "test-support")]
    let options = if crate::app::offscreen() {
        WindowOptions { show: false, focus: false, ..options }
    } else {
        options
    };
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
            if count == cx.global::<Windows>().desktop.len() {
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
    #[cfg(feature = "test-support")]
    if !app.routes_enabled() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "window navigation outside the linked offscreen scene",
        ));
    }
    if app.on_gpui_task(f) { Ok(()) } else { Err(io::Error::other("main thread unavailable")) }
}

fn raise(app: &App, cx: &mut gpui_kit::App, window: AnyWindowHandle) {
    if crate::app::offscreen() {
        let _ = window.update(cx, |_, w, _| w.activate_window());
    } else {
        platform::window::raise(app, cx, window);
    }
}

pub(crate) fn window_options(cx: &mut gpui_kit::App, kind: Kind, title: String) -> WindowOptions {
    Screen::default().options(cx, kind, title)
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
                    assert!(window.try_find("source-details").is_some());
                    assert!(window.try_find("exchange-select").is_some());
                    assert_eq!(window.try_find("ths-connect").is_some(), !crate::app::PREVIEW);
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
