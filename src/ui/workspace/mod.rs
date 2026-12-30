//! The main window: the holdings and the watchlist in a sidebar, and what the
//! user picked beside it, an instrument's chart or the holdings. Any number
//! may be open, each with its own route and history.

mod history;
mod keys;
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

use self::sidebar::{Selected, Sidebar, SidebarEvent};
use crate::{
    app::{App, Topic},
    platform,
    ui::{
        self,
        chart::ChartView,
        holdings::HoldingsView,
        study::{MarketView, Selection},
        theme::Palette,
    },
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
            ShowMarket,
            ShowComparison,
            ShowRecap,
            ShowAlerts,
            Guide,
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
        Route::Hours(_) => format!("{} · {}", crate::app::NAME, t!("hours.title")),
        Route::Trial(_) => format!("{} · {}", crate::app::NAME, t!("trial.title")),
        Route::Changes(_) => format!("{} · {}", crate::app::NAME, t!("changes.title")),
        Route::Recap(_) => format!("{} · {}", crate::app::NAME, t!("recap.title")),
        Route::Alerts => format!("{} · {}", crate::app::NAME, t!("watch.alarm")),
        Route::Market => format!("{} · {}", crate::app::NAME, t!("watch.market")),
        Route::Comparison => format!("{} · {}", crate::app::NAME, t!("study.title")),
        Route::Holding(_) => format!("{} · {}", crate::app::NAME, t!("capital.details")),
        Route::Portfolio => t!("window.holdings").to_owned(),
        Route::Instrument(instrument, _) => t!("window.chart", pair = instrument.quote_label()),
    }
}

fn same(a: &Route, b: &Route) -> bool {
    match (a, b) {
        (Route::Alerts, Route::Alerts)
        | (Route::Comparison, Route::Comparison)
        | (Route::Market, Route::Market)
        | (Route::Portfolio, Route::Portfolio) => true,
        (Route::Hours(a), Route::Hours(b)) => a == b,
        (Route::Trial(a), Route::Trial(b)) => a == b,
        (Route::Holding(a), Route::Holding(b)) => a == b,
        (Route::Instrument(a, x), Route::Instrument(b, y)) => a.id() == b.id() && x == y,
        _ => false,
    }
}

enum Detail {
    Hours { view: Entity<ui::hours::Hours>, _navigation: Subscription },
    Recap(Entity<ui::recap::Recap>),
    Changes(Entity<ui::changes::Changes>),
    Alerts(Entity<ui::alarms::Monitor>),
    Comparison(Entity<MarketView>),
    Market { view: Entity<ui::breadth::Overview>, _navigation: Subscription },
    Chart(Entity<ChartView>),
    Holdings { view: Entity<HoldingsView>, _navigation: Subscription },
}

pub struct Workspace {
    app: App,
    route: Route,
    back: history::History,
    forward: history::History,
    detail: Detail,
    selection: Entity<Selection>,
    sidebar: Entity<Sidebar>,
    sidebar_open: bool,
    keymap: ui::keymap::State,
    /// Holds the keyboard where no child takes it (the holdings), so the
    /// workspace's keys still reach its context.
    focus: gpui_kit::FocusHandle,
    _subscriptions: Vec<Subscription>,
    _observers: Vec<Task<()>>,
}

impl Workspace {
    pub fn new(app: App, route: Route, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let selection = Selection::new(&app);
        Self::build(app, route, selection, window, cx)
    }

    pub(crate) fn comparison(
        app: App,
        items: Vec<crate::model::Instrument>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let selection = Selection::comparison(items);
        Self::build(app, Route::Comparison, selection, window, cx)
    }

    pub(super) fn build(
        app: App,
        route: Route,
        selection: Selection,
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
            if let Route::Instrument(instrument, mark) = &this.route {
                this.route =
                    Route::Instrument(crate::api::current_instrument(&this.app, instrument), *mark);
                window.set_window_title(&title(&this.route));
            }
        }));
        let selection = cx.new(|_| selection);
        let sidebar = cx.new(|cx| Sidebar::new(app.clone(), selection.clone(), window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&sidebar, window, |this, _, event: &SidebarEvent, window, cx| {
                match event {
                    SidebarEvent::Open(route) => this.navigate(route.clone(), window, cx),
                    SidebarEvent::OpenNew(route) => {
                        let _ = window::show_new(&this.app, route.clone());
                    }
                    SidebarEvent::Controls => {
                        if Self::controls_allowed(window) {
                            this.keymap.toggle(window, cx);
                        } else {
                            let _ =
                                window::open_settings_page(&this.app, ui::settings::Page::Guide);
                        }
                    }
                    SidebarEvent::Search => this.open_palette(window, cx),
                    SidebarEvent::Compare(id) => {
                        this.selection.update(cx, |selection, cx| {
                            if selection.slot(id).is_none() || this.route == Route::Comparison {
                                selection.toggle(id, cx);
                            }
                        });
                        this.navigate(Route::Comparison, window, cx);
                    }
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    window::workspace_activated(cx, window.window_handle());
                } else if this.keymap.visible() {
                    this.keymap.hide();
                    cx.notify();
                }
            }),
        ];
        let detail = Self::detail_for(&app, &route, &selection, window, cx);
        sidebar.update(cx, |sidebar, cx| sidebar.select(Selected::of(&route), cx));
        let focus = cx.focus_handle();
        Self {
            focus,
            app,
            route,
            back: Default::default(),
            forward: Default::default(),
            detail,
            selection,
            sidebar,
            sidebar_open: true,
            keymap: Default::default(),
            _subscriptions: subscriptions,
            _observers: observers,
        }
    }

    /// A workspace around a prepared chart, for the offscreen renderer: no
    /// feed starts.
    #[cfg(feature = "test-support")]
    pub fn with_chart(
        app: App,
        chart: Entity<ui::chart::model_state::ChartModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let instrument = chart.read(cx).instrument().cloned().expect("a chart instrument");
        let mut workspace = Self::new(app.clone(), Route::Portfolio, window, cx);
        workspace.route = Route::chart(instrument);
        workspace.detail =
            Detail::Chart(cx.new(|cx| ChartView::with_model(app, chart, window, cx)));
        let selected = Selected::of(&workspace.route);
        workspace.sidebar.update(cx, |sidebar, cx| sidebar.select(selected, cx));
        workspace
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn trial_state(&self, cx: &gpui_kit::App) -> (usize, i32, Option<f64>) {
        let Detail::Holdings { view, .. } = &self.detail else { panic!("holdings expected") };
        view.read(cx).trial_state()
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn clock_target(&self, cx: &gpui_kit::App) -> ui::hours::Target {
        let Detail::Hours { view, .. } = &self.detail else { panic!("trading clock expected") };
        view.read(cx).target()
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn overview<'a>(&self, cx: &'a gpui_kit::App) -> &'a ui::breadth::Overview {
        let Detail::Market { view, .. } = &self.detail else { panic!("market expected") };
        view.read(cx)
    }
    pub fn route(&self) -> &Route {
        &self.route
    }

    fn detail_for(
        app: &App,
        route: &Route,
        selection: &Entity<Selection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Detail {
        match route {
            Route::Hours(target) => {
                let view =
                    cx.new(|cx| ui::hours::Hours::new(app.clone(), *target, false, window, cx));
                let nav =
                    cx.subscribe_in(&view, window, |this, _, event: &ui::hours::Event, w, cx| {
                        if matches!(event, ui::hours::Event::Return) {
                            if this.back.is_empty() {
                                this.navigate(Route::Market, w, cx);
                            } else {
                                this.go_back(&actions::Back, w, cx);
                            }
                        }
                    });
                Detail::Hours { view, _navigation: nav }
            }
            Route::Changes(start) => Detail::Changes(
                cx.new(|cx| ui::changes::Changes::new(app.clone(), *start, window, cx)),
            ),
            Route::Recap(target) => Detail::Recap(
                cx.new(|cx| ui::recap::Recap::new(app.clone(), target.as_ref(), window, cx)),
            ),
            Route::Alerts => {
                Detail::Alerts(cx.new(|cx| ui::alarms::Monitor::new(app.clone(), window, cx)))
            }
            Route::Market => {
                let view = cx.new(|cx| ui::breadth::Overview::new(app.clone(), window, cx));
                let nav = cx.subscribe_in(&view, window, |this, _, route: &Route, w, cx| {
                    this.navigate(route.clone(), w, cx);
                });
                Detail::Market { view, _navigation: nav }
            }
            Route::Comparison => Detail::Comparison(
                cx.new(|cx| MarketView::new(app.clone(), selection.clone(), window, cx)),
            ),
            Route::Instrument(instrument, mark) => Detail::Chart(
                cx.new(|cx| ChartView::new(app.clone(), instrument.clone(), *mark, window, cx)),
            ),
            Route::Portfolio | Route::Holding(_) | Route::Trial(_) => {
                let view = cx.new(|cx| HoldingsView::new(app.clone(), window, cx));
                view.update(cx, |view, cx| view.show(route, window, cx));
                let nav = cx.subscribe_in(
                    &view,
                    window,
                    |this, _, event: &ui::holdings::Explore, w, cx| {
                        use ui::holdings::Explore;
                        match event {
                            Explore::Trial(start) => {
                                this.navigate(Route::Trial(start.clone()), w, cx)
                            }
                            Explore::CloseTrial => {
                                if matches!(
                                    this.back.last(),
                                    Some(Route::Portfolio | Route::Holding(_))
                                ) {
                                    this.go_back(&actions::Back, w, cx)
                                } else {
                                    this.navigate(Route::Portfolio, w, cx)
                                }
                            }
                            Explore::Changes => this.navigate(Route::Changes(None), w, cx),
                            Explore::Asset(id) => this.navigate(Route::Holding(id.clone()), w, cx),
                            Explore::Symbol(item, mark) => {
                                this.navigate(Route::Instrument(item.clone(), *mark), w, cx)
                            }
                            Explore::Overview if this.back.last() == Some(&Route::Portfolio) => {
                                this.go_back(&actions::Back, w, cx)
                            }
                            Explore::Overview => this.navigate(Route::Portfolio, w, cx),
                        }
                    },
                );
                Detail::Holdings { view, _navigation: nav }
            }
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keymap.hide();
        match (&self.route, &self.detail) {
            (Route::Instrument(instrument, mark), Detail::Chart(chart)) => {
                let instrument = instrument.clone();
                chart.update(cx, |chart, cx| chart.show(instrument, *mark, window, cx));
            }
            (
                route @ (Route::Portfolio | Route::Holding(_) | Route::Trial(_)),
                Detail::Holdings { view, .. },
            ) => view.update(cx, |view, cx| view.show(route, window, cx)),
            (route, _) => {
                self.detail = Self::detail_for(&self.app, route, &self.selection, window, cx)
            }
        }
        let selected = Selected::of(&self.route);
        self.sidebar.update(cx, |sidebar, cx| sidebar.select(selected, cx));
        window.set_window_title(&title(&self.route));
        window::workspace_routed(&self.app, cx, window.window_handle(), &self.route);
        cx.notify();
    }

    pub fn open_palette(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let _ = window::Screen::at(w, cx).search(&self.app);
    }

    fn search(&mut self, _: &actions::Search, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(window, cx);
    }

    fn toggle_sidebar(
        &mut self,
        _: &actions::ToggleSidebar,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_open = !self.sidebar_open;
        self.sidebar.update(cx, |sidebar, cx| sidebar.present(self.sidebar_open, w, cx));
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

    fn title_bar(&self, palette: Palette, width: f32, cx: &mut Context<Self>) -> TitleBar {
        let (name, detail) = match &self.route {
            Route::Hours(_) => (t!("hours.title").to_owned(), String::new()),
            Route::Trial(_) => (t!("trial.title").to_owned(), String::new()),
            Route::Changes(_) => (t!("changes.title").to_owned(), String::new()),
            Route::Recap(_) => (t!("recap.title").to_owned(), String::new()),
            Route::Alerts => (t!("watch.alarm").to_owned(), String::new()),
            Route::Market => (t!("watch.market").to_owned(), String::new()),
            Route::Comparison => (t!("study.title").to_owned(), String::new()),
            Route::Holding(_) => (t!("capital.details").to_owned(), String::new()),
            Route::Portfolio => (t!("workspace.holdings").to_owned(), String::new()),
            Route::Instrument(instrument, _) => {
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
            Detail::Changes(_) => Button::new("changes-book")
                .small()
                .ghost()
                .icon(IconName::Wallet)
                .label(t!("workspace.holdings"))
                .on_click(cx.listener(|this, _, w, cx| {
                    if this.back.last() == Some(&Route::Portfolio) {
                        this.go_back(&actions::Back, w, cx);
                    } else {
                        this.navigate(Route::Portfolio, w, cx);
                    }
                }))
                .into_any_element(),
            Detail::Alerts(_)
            | Detail::Hours { .. }
            | Detail::Market { .. }
            | Detail::Comparison(_)
            | Detail::Recap(_) => div()
                .flex()
                .items_center()
                .when(matches!(&self.detail, Detail::Market { .. }), |b| {
                    b.child(
                        Button::new("desk-hours")
                            .small()
                            .ghost()
                            .icon(IconName::Clock)
                            .when(width > 727., |b| b.label(t!("hours.title")))
                            .tooltip(format!("{}   T", t!("hours.title")))
                            .accessibility_label(t!("hours.title"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                if let Detail::Market { view, .. } = &this.detail {
                                    let route = view.read(cx).clock();
                                    this.navigate(route, w, cx);
                                }
                            })),
                    )
                })
                .when(
                    matches!(
                        &self.detail,
                        Detail::Recap(_) | Detail::Comparison(_) | Detail::Hours { .. }
                    ),
                    |b| {
                        b.child(
                            Button::new("desk-market")
                                .small()
                                .ghost()
                                .icon(IconName::ChartNoAxesCombined)
                                .tooltip(t!("watch.market"))
                                .accessibility_label(t!("watch.market"))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.navigate(Route::Market, w, cx)
                                })),
                        )
                    },
                )
                .when(matches!(&self.detail, Detail::Market { .. } | Detail::Recap(_)), |b| {
                    b.child(
                        Button::new("desk-compare")
                            .small()
                            .ghost()
                            .icon(IconName::Layers)
                            .label(t!("study.title"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.navigate(Route::Comparison, w, cx)
                            })),
                    )
                })
                .when(matches!(&self.detail, Detail::Market { .. } | Detail::Comparison(_)), |b| {
                    b.child(
                        Button::new("desk-recap")
                            .small()
                            .ghost()
                            .icon(IconName::RotateCcwClock)
                            .tooltip(t!("recap.title"))
                            .label(t!("breadth.recent"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.navigate(Route::Recap(None), w, cx)
                            })),
                    )
                })
                .child(
                    Button::new("desk-search")
                        .small()
                        .ghost()
                        .icon(IconName::Search)
                        .label(t!("workspace.search"))
                        .on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx))),
                )
                .into_any_element(),
            Detail::Chart(chart) => {
                chart.update(cx, |chart, cx| chart.title_items(cx).into_any_element())
            }
            Detail::Holdings { view: holdings, .. } => {
                holdings.update(cx, |holdings, cx| holdings.title_items(cx).into_any_element())
            }
        };
        TitleBar::new()
            .bg(gpui_kit::transparent_black())
            .border_color(gpui_kit::transparent_black())
            .child(
                div()
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .when(self.sidebar_open, |leading| {
                        leading.w(px(sidebar::WIDTH - platform::window::TITLE_BAR_LEADING))
                    })
                    .child(toggle)
                    .when(self.sidebar_open, |b| {
                        b.child(div().flex_1()).child(
                            div()
                                .pr_3()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .child(ui::optics::mark(19., palette))
                                .child(
                                    div()
                                        .text_size(px(if crate::app::PREVIEW { 10.5 } else { 12. }))
                                        .whitespace_nowrap()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(crate::app::NAME),
                                ),
                        )
                    }),
            )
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
            .child(div().h_full().flex_shrink_0().flex().items_center().pr_2().child(items))
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(&self.app, cx);
        let sidebar_width = if self.sidebar_open { sidebar::WIDTH } else { 0. };
        let width = f32::from(window.viewport_size().width) - sidebar_width;
        match &self.detail {
            Detail::Hours { view, .. } => view.update(cx, |desk, cx| desk.set_width(width, cx)),
            Detail::Recap(desk) => desk.update(cx, |desk, cx| desk.set_width(width, cx)),
            Detail::Alerts(desk) => desk.update(cx, |desk, cx| desk.set_width(width, cx)),
            Detail::Changes(view) => view.update(cx, |desk, cx| desk.set_width(width, cx)),
            Detail::Market { view, .. } => view.update(cx, |desk, cx| desk.set_width(width, cx)),
            Detail::Comparison(desk) => desk.update(cx, |desk, cx| desk.set_width(width, cx)),
            Detail::Chart(chart) => chart.update(cx, |chart, cx| chart.set_width(width, cx)),
            Detail::Holdings { view: holdings, .. } => {
                holdings.update(cx, |holdings, cx| holdings.set_width(width, cx))
            }
        }
        let detail: AnyElement = match &self.detail {
            Detail::Hours { view, .. } => view.clone().into_any_element(),
            Detail::Recap(desk) => desk.clone().into_any_element(),
            Detail::Changes(desk) => desk.clone().into_any_element(),
            Detail::Alerts(desk) => desk.clone().into_any_element(),
            Detail::Market { view, .. } => view.clone().into_any_element(),
            Detail::Comparison(desk) => desk.clone().into_any_element(),
            Detail::Chart(chart) => chart.clone().into_any_element(),
            Detail::Holdings { view: holdings, .. } => holdings.clone().into_any_element(),
        };
        let open = self.sidebar_open;
        let root = div()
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
            .on_action(cx.listener(|this, _: &actions::Guide, _, _| {
                let _ = window::open_settings_page(&this.app, ui::settings::Page::Guide);
            }))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::go_back))
            .on_action(cx.listener(Self::go_forward))
            .on_action(cx.listener(Self::show_holdings))
            .on_action(cx.listener(|this, _: &actions::ShowRecap, w, cx| {
                this.navigate(Route::Recap(None), w, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::ShowAlerts, w, cx| {
                this.navigate(Route::Alerts, w, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::ShowComparison, w, cx| {
                this.navigate(Route::Comparison, w, cx)
            }))
            .on_action(cx.listener(|this, _: &actions::ShowMarket, w, cx| {
                this.navigate(Route::Market, w, cx)
            }))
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
            .child(self.title_bar(palette, width, cx))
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
            );
        ui::keymap::attach(self, root, palette, window, cx)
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
        KeyBinding::new(primary!("/"), actions::Guide, Some("Workspace")),
        KeyBinding::new(primary!("n"), actions::NewWindow, Some("Workspace")),
        KeyBinding::new(
            platform::window::TOGGLE_SIDEBAR,
            actions::ToggleSidebar,
            Some("Workspace"),
        ),
        KeyBinding::new(primary!("["), actions::Back, Some("Workspace")),
        KeyBinding::new(primary!("]"), actions::Forward, Some("Workspace")),
        KeyBinding::new(primary!("shift-a"), actions::ShowAlerts, Some("Workspace")),
        KeyBinding::new(primary!("shift-r"), actions::ShowRecap, Some("Workspace")),
        KeyBinding::new(primary!("shift-m"), actions::ShowMarket, Some("Workspace")),
        KeyBinding::new(primary!("shift-c"), actions::ShowComparison, Some("Workspace")),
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
