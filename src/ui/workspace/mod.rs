//! The main window: the holdings and the watchlist in a sidebar, and what the
//! user picked beside it, an instrument's chart or the holdings. Any number
//! may be open, each with its own route and history.

pub mod palette;
pub mod sidebar;

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    KeyBinding, ParentElement, Render, SharedString, Styled, Subscription, Task, Window,
    assets::IconName,
    component::{
        Disableable as _, Sizable as _, TitleBar,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use self::{
    palette::{PaletteEvent, SearchPalette},
    sidebar::{Selected, Sidebar, SidebarEvent},
};
use crate::{
    app::{App, Topic},
    platform,
    ui::{self, chart::ChartView, holdings::HoldingsView, theme::Palette},
    window::{self, Route},
};

pub mod actions {
    gpui_kit::actions!(
        workspace,
        [
            Search,
            NewWindow,
            ToggleSidebar,
            Back,
            Forward,
            ShowHoldings,
            Previous,
            Next,
            Entry1,
            Entry2,
            Entry3,
            Entry4,
            Entry5,
            Entry6,
            Entry7,
            Entry8,
            Entry9
        ]
    );
}

/// The window title for a route, which the Window menu and the app switcher
/// list.
pub fn title(route: &Route) -> String {
    match route {
        Route::Portfolio => t!("window.holdings").to_owned(),
        Route::Instrument(instrument) => t!("window.chart", pair = instrument.pair_label()),
    }
}

fn same(a: &Route, b: &Route) -> bool {
    match (a, b) {
        (Route::Portfolio, Route::Portfolio) => true,
        (Route::Instrument(a), Route::Instrument(b)) => a.id() == b.id(),
        _ => false,
    }
}

enum Detail {
    Chart(Entity<ChartView>),
    Holdings(Entity<HoldingsView>),
}

pub struct Workspace {
    app: App,
    route: Route,
    back: Vec<Route>,
    forward: Vec<Route>,
    detail: Detail,
    sidebar: Entity<Sidebar>,
    sidebar_open: bool,
    palette: Entity<SearchPalette>,
    /// Holds the keyboard where no child takes it (the holdings), so the
    /// workspace's keys still reach its context.
    focus: gpui_kit::FocusHandle,
    _subscriptions: Vec<Subscription>,
    _observers: Vec<Task<()>>,
}

impl Workspace {
    pub fn new(
        app: App,
        route: Route,
        search: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        bind_keys(cx);
        let mut observers = ui::setup(&app, window, cx);
        observers.push(ui::observe_in(&app, Topic::Locale, window, cx, |this, window, _| {
            window.set_window_title(&title(&this.route));
        }));
        // A watchlist entry renamed or re-ticked keeps its route current.
        observers.push(ui::observe_in(&app, Topic::Settings, window, cx, |this, window, _| {
            if let Route::Instrument(instrument) = &this.route {
                this.route =
                    Route::Instrument(crate::api::current_instrument(&this.app, instrument));
                window.set_window_title(&title(&this.route));
            }
        }));
        let sidebar = cx.new(|cx| Sidebar::new(app.clone(), cx));
        let palette = cx.new(|cx| SearchPalette::new(app.clone(), window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&sidebar, window, |this, _, event: &SidebarEvent, window, cx| {
                match event {
                    SidebarEvent::Open(route) => this.navigate(route.clone(), window, cx),
                    SidebarEvent::OpenNew(route) => {
                        let _ = window::show_new(&this.app, route.clone());
                    }
                    SidebarEvent::Search => this.open_palette(window, cx),
                }
            }),
            cx.subscribe_in(&palette, window, |this, _, event: &PaletteEvent, window, cx| {
                match event {
                    PaletteEvent::Open(route) => this.navigate(route.clone(), window, cx),
                    PaletteEvent::OpenNew(route) => {
                        let _ = window::show_new(&this.app, route.clone());
                    }
                }
            }),
            cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    window::workspace_activated(cx, window.window_handle());
                }
            }),
        ];
        let detail = Self::detail_for(&app, &route, window, cx);
        sidebar.update(cx, |sidebar, cx| sidebar.select(Selected::of(&route), cx));
        let focus = cx.focus_handle();
        if matches!(route, Route::Portfolio) {
            window.focus(&focus, cx);
        }
        let workspace = Self {
            focus,
            app,
            route,
            back: Vec::new(),
            forward: Vec::new(),
            detail,
            sidebar,
            sidebar_open: true,
            palette,
            _subscriptions: subscriptions,
            _observers: observers,
        };
        if search {
            let palette = workspace.palette.clone();
            window.defer(cx, move |window, cx| {
                palette.update(cx, |palette, cx| palette.open(window, cx))
            });
        }
        workspace
    }

    /// A workspace around a prepared chart, for the offscreen renderer: no
    /// feed starts.
    #[cfg(all(target_os = "macos", feature = "test-support"))]
    pub fn with_chart(
        app: App,
        chart: Entity<ui::chart::model_state::ChartModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let instrument = chart.read(cx).instrument().cloned().expect("a chart instrument");
        let mut workspace = Self::new(app.clone(), Route::Portfolio, false, window, cx);
        workspace.route = Route::Instrument(instrument);
        workspace.detail =
            Detail::Chart(cx.new(|cx| ChartView::with_model(app, chart, window, cx)));
        let selected = Selected::of(&workspace.route);
        workspace.sidebar.update(cx, |sidebar, cx| sidebar.select(selected, cx));
        workspace
    }

    pub fn route(&self) -> &Route {
        &self.route
    }

    fn detail_for(app: &App, route: &Route, window: &mut Window, cx: &mut Context<Self>) -> Detail {
        match route {
            Route::Instrument(instrument) => Detail::Chart(
                cx.new(|cx| ChartView::new(app.clone(), instrument.clone(), window, cx)),
            ),
            Route::Portfolio => {
                Detail::Holdings(cx.new(|cx| HoldingsView::new(app.clone(), window, cx)))
            }
        }
    }

    /// Shows `route`, remembering where the window was for Back.
    pub fn navigate(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        if same(&route, &self.route) {
            return;
        }
        let previous = std::mem::replace(&mut self.route, route);
        self.back.push(previous);
        self.forward.clear();
        self.apply(window, cx);
    }

    fn go_back(&mut self, _: &actions::Back, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = self.back.pop() {
            let current = std::mem::replace(&mut self.route, route);
            self.forward.push(current);
            self.apply(window, cx);
        }
    }

    fn go_forward(&mut self, _: &actions::Forward, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = self.forward.pop() {
            let current = std::mem::replace(&mut self.route, route);
            self.back.push(current);
            self.apply(window, cx);
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match (&self.route, &self.detail) {
            (Route::Instrument(instrument), Detail::Chart(chart)) => {
                let instrument = instrument.clone();
                chart.update(cx, |chart, cx| chart.show(instrument, cx));
            }
            (Route::Portfolio, Detail::Holdings(_)) => {}
            (route, _) => self.detail = Self::detail_for(&self.app, &route.clone(), window, cx),
        }
        if matches!(self.route, Route::Portfolio) {
            window.focus(&self.focus, cx);
        }
        let selected = Selected::of(&self.route);
        self.sidebar.update(cx, |sidebar, cx| sidebar.select(selected, cx));
        window.set_window_title(&title(&self.route));
        window::workspace_routed(&self.app, cx, window.window_handle(), &self.route);
        cx.notify();
    }

    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette.update(cx, |palette, cx| palette.open(window, cx));
    }

    fn search(&mut self, _: &actions::Search, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(window, cx);
    }

    fn new_window(&mut self, _: &actions::NewWindow, _: &mut Window, _: &mut Context<Self>) {
        let _ = window::show_new(&self.app, self.route.clone());
    }

    fn toggle_sidebar(
        &mut self,
        _: &actions::ToggleSidebar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    fn show_holdings(
        &mut self,
        _: &actions::ShowHoldings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate(Route::Portfolio, window, cx);
    }

    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = self.sidebar.read(cx).step(delta) {
            self.navigate(route, window, cx);
        }
    }

    fn entry(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = self.sidebar.read(cx).watchlist_route(index) {
            self.navigate(route, window, cx);
        }
    }

    fn title_bar(&self, palette: Palette, cx: &mut Context<Self>) -> TitleBar {
        let leading = if self.sidebar_open {
            px(sidebar::WIDTH - platform::window::TITLE_BAR_LEADING)
        } else {
            px(0.)
        };
        let (name, detail) = match &self.route {
            Route::Portfolio => (t!("workspace.holdings").to_owned(), String::new()),
            Route::Instrument(instrument) => {
                let name = ui::chart::header::InstrumentName::of(instrument);
                let detail = match name.venue {
                    Some(venue) => format!("{} · {venue}", name.detail.trim()),
                    None => name.detail.trim().to_owned(),
                };
                (name.name, detail)
            }
        };
        let toggle = Button::new("toggle-sidebar")
            .ghost()
            .small()
            .icon(IconName::PanelLeft)
            .accessibility_label(t!("workspace.toggleSidebar"))
            .tooltip(t!("workspace.toggleSidebar"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_sidebar(&actions::ToggleSidebar, window, cx)
            }));
        let nav = |id: &'static str, icon: IconName, enabled: bool, label: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .disabled(!enabled)
                .accessibility_label(label)
                .tooltip(label)
        };
        let back =
            nav("nav-back", IconName::ArrowLeft, !self.back.is_empty(), t!("workspace.back"))
                .on_click(
                    cx.listener(|this, _, window, cx| this.go_back(&actions::Back, window, cx)),
                );
        let forward = nav(
            "nav-forward",
            IconName::ArrowRight,
            !self.forward.is_empty(),
            t!("workspace.forward"),
        )
        .on_click(
            cx.listener(|this, _, window, cx| this.go_forward(&actions::Forward, window, cx)),
        );
        let items: AnyElement = match &self.detail {
            Detail::Chart(chart) => {
                chart.update(cx, |chart, cx| chart.title_items(cx).into_any_element())
            }
            Detail::Holdings(holdings) => {
                holdings.update(cx, |holdings, cx| holdings.title_items(cx).into_any_element())
            }
        };
        TitleBar::new()
            .bg(gpui_kit::transparent_black())
            .border_color(gpui_kit::transparent_black())
            .child(div().w(leading).h_full().flex().items_center().child(toggle))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_1()
                    .pl_2()
                    .child(back)
                    .child(forward)
                    .child(
                        div()
                            .ml_2()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .when(!detail.starts_with('/'), |title| title.gap(px(6.)))
                            .overflow_hidden()
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(SharedString::from(name)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .text_size(px(12.))
                                    .text_color(palette.muted)
                                    .child(SharedString::from(detail)),
                            ),
                    ),
            )
            .child(div().h_full().flex().items_center().pr_2().child(items))
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(&self.app, cx);
        let sidebar_width = if self.sidebar_open { sidebar::WIDTH } else { 0. };
        let width = f32::from(window.viewport_size().width) - sidebar_width;
        match &self.detail {
            Detail::Chart(chart) => chart.update(cx, |chart, cx| chart.set_width(width, cx)),
            Detail::Holdings(holdings) => {
                holdings.update(cx, |holdings, cx| holdings.set_width(width, cx))
            }
        }
        let detail: AnyElement = match &self.detail {
            Detail::Chart(chart) => chart.clone().into_any_element(),
            Detail::Holdings(holdings) => holdings.clone().into_any_element(),
        };
        let open = self.sidebar_open;
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(ui::theme::glass(cx))
            .text_color(palette.foreground)
            .on_action(cx.listener(Self::search))
            .on_action(cx.listener(Self::new_window))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::go_back))
            .on_action(cx.listener(Self::go_forward))
            .on_action(cx.listener(Self::show_holdings))
            .on_action(
                cx.listener(|this, _: &actions::Previous, window, cx| this.step(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &actions::Next, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry1, w, cx| this.entry(0, w, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry2, w, cx| this.entry(1, w, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry3, w, cx| this.entry(2, w, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry4, w, cx| this.entry(3, w, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry5, w, cx| this.entry(4, w, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry6, w, cx| this.entry(5, w, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry7, w, cx| this.entry(6, w, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry8, w, cx| this.entry(7, w, cx)))
            .on_action(cx.listener(|this, _: &actions::Entry9, w, cx| this.entry(8, w, cx)))
            // The sidebar's column reaches up behind the transparent title bar.
            .when(open, |root| {
                root.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bottom_0()
                        .w(px(sidebar::WIDTH))
                        .bg(palette.sidebar)
                        .border_r_1()
                        .border_color(palette.border),
                )
            })
            .child(self.title_bar(palette, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(open, |body| {
                        body.child(
                            div()
                                .w(px(sidebar::WIDTH))
                                .flex_shrink_0()
                                .h_full()
                                .child(self.sidebar.clone()),
                        )
                    })
                    .child(div().flex_1().min_w_0().h_full().child(detail)),
            )
    }
}

struct KeysBound;
impl gpui_kit::Global for KeysBound {}

/// The workspace's keys, registered once; its root carries the `Workspace`
/// context they are scoped to.
fn bind_keys(cx: &mut gpui_kit::App) {
    if cx.has_global::<KeysBound>() {
        return;
    }
    cx.set_global(KeysBound);
    cx.bind_keys([
        // The last binding is the one menus and hints show.
        KeyBinding::new(primary!("f"), actions::Search, Some("Workspace")),
        KeyBinding::new(primary!("k"), actions::Search, Some("Workspace")),
        KeyBinding::new(primary!("n"), actions::NewWindow, Some("Workspace")),
        KeyBinding::new(
            platform::window::TOGGLE_SIDEBAR,
            actions::ToggleSidebar,
            Some("Workspace"),
        ),
        KeyBinding::new(primary!("["), actions::Back, Some("Workspace")),
        KeyBinding::new(primary!("]"), actions::Forward, Some("Workspace")),
        KeyBinding::new(primary!("0"), actions::ShowHoldings, Some("Workspace")),
        KeyBinding::new("alt-up", actions::Previous, Some("Workspace")),
        KeyBinding::new("alt-down", actions::Next, Some("Workspace")),
        KeyBinding::new(primary!("1"), actions::Entry1, Some("Workspace")),
        KeyBinding::new(primary!("2"), actions::Entry2, Some("Workspace")),
        KeyBinding::new(primary!("3"), actions::Entry3, Some("Workspace")),
        KeyBinding::new(primary!("4"), actions::Entry4, Some("Workspace")),
        KeyBinding::new(primary!("5"), actions::Entry5, Some("Workspace")),
        KeyBinding::new(primary!("6"), actions::Entry6, Some("Workspace")),
        KeyBinding::new(primary!("7"), actions::Entry7, Some("Workspace")),
        KeyBinding::new(primary!("8"), actions::Entry8, Some("Workspace")),
        KeyBinding::new(primary!("9"), actions::Entry9, Some("Workspace")),
    ]);
}
