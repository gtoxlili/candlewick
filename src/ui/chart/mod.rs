//! An instrument's chart: live candles or published values, the order book
//! and trades, and the analysis drawn over them. A workspace shows it.

pub mod alerts;
pub mod analysis;
pub mod canvas;
pub mod geometry;
pub mod header;
pub mod indicators;
pub mod labels;
pub mod market;
pub mod model;
pub mod model_state;
pub mod overlay;
pub mod panels;
pub mod toolbar;
pub mod viewport;

use crate::{
    app::{App, Topic},
    market::Presentation,
    model::Instrument,
    ui::{prefs::SideTab, theme::Palette, widgets},
};
use canvas::PriceCanvas;
use gpui_kit::{
    AppContext, Context, Entity, Global, InteractiveElement as _, IntoElement, KeyBinding,
    ParentElement, Render, SharedString, Styled, Task, TestSupportExt as _, Window,
    component::Sizable as _, div, prelude::FluentBuilder as _, px,
};
use header::{Hero, LiveBadge, ModeToggle};
use model::DrawingKind;
use model_state::ChartModel;
use overlay::Overlay;
use panels::{FlowHeader, HoverCard, OrderBookPanel, ProfilePanel, StatsGrid, TradesPanel};
use toolbar::AnalysisBar;

/// What the chart window's keys do, whatever element has focus.
pub mod actions {
    gpui_kit::actions!(
        chart,
        [Cancel, DeleteDrawing, Undo, ToolCursor, ToolLevel, ToolTrend, ToolFib, ToolMeasure]
    );
}

pub struct ChartView {
    app: App,
    model: Entity<ChartModel>,
    canvas: Entity<PriceCanvas>,
    overlay: Entity<Overlay>,
    hero: Entity<Hero>,
    mode: Entity<ModeToggle>,
    live: Entity<LiveBadge>,
    order_book: Entity<OrderBookPanel>,
    trades: Entity<TradesPanel>,
    hover: Entity<HoverCard>,
    stats: Entity<StatsGrid>,
    flow: Entity<FlowHeader>,
    toolbar: Entity<AnalysisBar>,
    profile: Entity<ProfilePanel>,
    alerts: Entity<alerts::AlertsPanel>,
    /// The width the workspace gives the chart: below `BOOK_WIDTH` the book
    /// and trades make way, below `ONE_ROW_WIDTH` the controls take two rows.
    width: f32,
    _observers: Vec<Task<()>>,
}

const BOOK_WIDTH: f32 = 760.;
const ONE_ROW_WIDTH: f32 = 900.;
impl ChartView {
    pub fn new(
        app: App,
        instrument: Instrument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = cx.new(|cx| ChartModel::new(app.clone(), instrument, cx));
        Self::with_model(app, model, window, cx)
    }

    /// Shows `instrument` in this chart.
    pub fn show(&mut self, instrument: Instrument, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.show(instrument, cx));
    }

    /// The workspace laid the chart out `width` wide.
    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        let class = |width: f32| (width < BOOK_WIDTH, width < ONE_ROW_WIDTH);
        if class(width) != class(self.width) {
            cx.notify();
        }
        self.width = width;
    }

    /// The feed's state, the watchlist toggle and the source's page, for
    /// the title bar.
    pub fn title_items(&self, cx: &mut gpui_kit::App) -> impl IntoElement {
        div()
            .h_full()
            .flex()
            .items_center()
            .gap_1()
            .child(div().pr_1().child(self.live.clone()))
            .child(alerts::bell(&self.alerts, Palette::current(&self.app, cx), cx))
            .children(header::watchlist_button(&self.app, &self.model, cx))
            .child(header::link_button(&self.model, cx))
    }

    /// Build a chart around a prepared model, without starting a feed.
    pub fn with_model(
        app: App,
        model: Entity<ChartModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observers = vec![
            super::observe(&app, Topic::Locale, cx, |view, cx| view.notify_header(cx)),
            super::observe(&app, Topic::Settings, cx, |view, cx| view.notify_header(cx)),
        ];
        let overlay = cx.new(|cx| Overlay::new(model.clone(), cx));
        let hover = cx.new(|_| HoverCard::new(model.clone()));
        let canvas =
            cx.new(|_| PriceCanvas::new(model.clone(), [overlay.entity_id(), hover.entity_id()]));
        overlay.update(cx, |overlay, _| {
            overlay.set_peers([canvas.entity_id(), hover.entity_id()]);
        });
        bind_keys(cx);
        // The chart takes the keyboard while the window is up: with nothing
        // focused, a key event would never reach the window's element tree.
        window.focus(&overlay.read(cx).focus_handle(), cx);
        let alerts_app = app.clone();
        let view = Self {
            app,
            canvas,
            overlay,
            hero: cx.new(|_| Hero { model: model.clone() }),
            mode: cx.new(|_| ModeToggle { model: model.clone() }),
            live: cx.new(|_| LiveBadge { model: model.clone() }),
            order_book: cx.new(|_| OrderBookPanel::new(model.clone())),
            trades: cx.new(|_| TradesPanel::new(model.clone())),
            hover,
            stats: cx.new(|_| StatsGrid::new(model.clone())),
            flow: cx.new(|_| FlowHeader::new(model.clone())),
            toolbar: cx.new(|cx| AnalysisBar::new(model.clone(), window, cx)),
            profile: cx.new(|_| ProfilePanel::new(model.clone())),
            alerts: cx.new(|cx| alerts::AlertsPanel::new(alerts_app, model.clone(), window, cx)),
            width: f32::MAX,
            model,
            _observers: observers,
        };
        cx.observe(&view.model, |view, _, cx| {
            view.notify_header(cx);
            cx.notify();
        })
        .detach();
        view
    }

    /// Mark the header's child views for rendering when the model, the
    /// language or the watchlist changes.
    fn notify_header(&self, cx: &mut gpui_kit::App) {
        self.hero.update(cx, |_, cx| cx.notify());
        self.mode.update(cx, |_, cx| cx.notify());
        self.live.update(cx, |_, cx| cx.notify());
        self.profile.update(cx, |_, cx| cx.notify());
        self.stats.update(cx, |_, cx| cx.notify());
    }
    fn cancel(&mut self, _: &actions::Cancel, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            model.analysis_mut().cancel();
            model.analysis_changed(cx);
        });
    }
    fn delete_drawing(
        &mut self,
        _: &actions::DeleteDrawing,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.model.update(cx, |model, cx| {
            if model.analysis().selected.is_some() {
                model.analysis_mut().remove_selected();
                model.analysis_changed(cx);
            }
        });
    }
    fn undo(&mut self, _: &actions::Undo, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            model.analysis_mut().undo();
            model.analysis_changed(cx);
        });
    }
    fn choose_tool(&mut self, tool: analysis::Tool, cx: &mut Context<Self>) {
        if self.model.read(cx).presentation() != crate::market::Presentation::Trading {
            return;
        }
        self.model.update(cx, |model, cx| {
            model.analysis_mut().set_tool(tool);
            model.analysis_changed(cx);
        });
    }
    fn tool_cursor(&mut self, _: &actions::ToolCursor, _: &mut Window, cx: &mut Context<Self>) {
        self.choose_tool(analysis::Tool::Cursor, cx);
    }
    fn tool_level(&mut self, _: &actions::ToolLevel, _: &mut Window, cx: &mut Context<Self>) {
        self.choose_tool(analysis::Tool::Drawing(DrawingKind::Level), cx);
    }
    fn tool_trend(&mut self, _: &actions::ToolTrend, _: &mut Window, cx: &mut Context<Self>) {
        self.choose_tool(analysis::Tool::Drawing(DrawingKind::Trend), cx);
    }
    fn tool_fib(&mut self, _: &actions::ToolFib, _: &mut Window, cx: &mut Context<Self>) {
        self.choose_tool(analysis::Tool::Drawing(DrawingKind::Fib), cx);
    }
    fn tool_measure(&mut self, _: &actions::ToolMeasure, _: &mut Window, cx: &mut Context<Self>) {
        self.choose_tool(analysis::Tool::Drawing(DrawingKind::Measure), cx);
    }
}
impl Render for ChartView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(&self.app, cx);
        let model = self.model.read(cx);
        let presentation = model.presentation();
        let has_book = model.spec().is_none_or(|s| s.book);
        // Crypto exchanges always deliver a full ladder; other feeds (such as
        // Longbridge, where US LV1 only has top-of-book while HK LV2 has ten
        // levels and CN LV1 has five) earn the ladder tab once depth arrives.
        let has_depth = has_book
            && (model.spec().is_none_or(|s| s.source.is_exchange())
                || model.market().is_some_and(market::Market::has_deep_book));
        // A tape and a book are what a crypto pair, a pool and a share with a
        // book are about; the rest show their own facts beside the chart.
        let profile = model.instrument().is_some_and(|instrument| {
            use crate::market::AssetClass;
            match instrument.metadata().asset_class {
                AssetClass::Crypto | AssetClass::Token => false,
                AssetClass::Stock | AssetClass::ListedFund => !has_book,
                AssetClass::Index | AssetClass::Fund | AssetClass::Gold => true,
            }
        });
        let show_book = has_depth && model.side_tab() == SideTab::Book;
        let tabs = if presentation != Presentation::Trading {
            let ranges = [
                (30_u32, t!("chart.overview.month")),
                (90_u32, t!("chart.overview.quarter")),
                (365_u32, t!("chart.overview.year")),
            ];
            let selected =
                ranges.iter().position(|(days, _)| *days == model.overview_days()).unwrap_or(1);
            let labels: Vec<SharedString> =
                ranges.iter().map(|(_, label)| (*label).into()).collect();
            let entity = self.model.clone();
            Some(
                widgets::pill_tabs("overview-range", labels, selected, move |index, _, cx| {
                    if let Some((days, _)) = ranges.get(*index) {
                        entity.update(cx, |model, cx| model.select_overview_range(*days, cx));
                    }
                })
                .small(),
            )
        } else {
            model.spec().and_then(|spec| {
                let current = model.market()?.interval();
                let intervals: Vec<u32> = spec.intervals.iter().map(|i| i.secs).collect();
                let selected = intervals.iter().position(|secs| *secs == current)?;
                let labels: Vec<SharedString> =
                    intervals.iter().map(|secs| interval_label(*secs).into()).collect();
                let entity = self.model.clone();
                Some(
                    widgets::pill_tabs("chart-interval", labels, selected, move |index, _, cx| {
                        if let Some(secs) = intervals.get(*index) {
                            entity.update(cx, |model, cx| model.select_interval(*secs, cx));
                        }
                    })
                    .small(),
                )
            })
        };
        let controls = if presentation == Presentation::Trading {
            controls_row(tabs, self.toolbar.clone(), self.mode.clone(), self.width < ONE_ROW_WIDTH)
                .into_any_element()
        } else {
            div()
                .id("asset-overview")
                .test_support()
                .h(px(28.))
                .px_4()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .children(tabs)
                .when(presentation == Presentation::Commodity, |row| {
                    row.child(div().w(px(70.)).h_full().flex_shrink_0().child(self.mode.clone()))
                })
                .into_any_element()
        };
        div()
            .id("chart-window")
            .key_context("Chart")
            .size_full()
            .flex()
            .flex_col()
            .pt_2()
            .text_color(palette.foreground)
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::delete_drawing))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::tool_cursor))
            .on_action(cx.listener(Self::tool_level))
            .on_action(cx.listener(Self::tool_trend))
            .on_action(cx.listener(Self::tool_fib))
            .on_action(cx.listener(Self::tool_measure))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .gap_3()
                            .pb_4()
                            .child(div().h(px(66.)).child(self.hero.clone()))
                            .child(controls)
                            .child(
                                widgets::panel(
                                    div()
                                        .relative()
                                        .size_full()
                                        .child(
                                            div().absolute().inset_0().child(self.canvas.clone()),
                                        )
                                        .child(
                                            div().absolute().inset_0().child(self.overlay.clone()),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .top_0()
                                                .left_0()
                                                .child(self.hover.clone()),
                                        ),
                                    palette,
                                )
                                .mx_4()
                                .flex_1()
                                .min_h_0(),
                            )
                            .child(div().h(px(60.)).px_4().child(self.stats.clone())),
                    )
                    .when(profile && self.width >= BOOK_WIDTH, |body| {
                        body.child(
                            div()
                                .w(px(280.))
                                .flex_shrink_0()
                                .min_h_0()
                                .border_l_1()
                                .border_color(palette.border)
                                .pt_2()
                                .child(self.profile.clone()),
                        )
                    })
                    .when(
                        !profile
                            && presentation == Presentation::Trading
                            && self.width >= BOOK_WIDTH,
                        |body| {
                            body.child(
                                div()
                                    .w(px(280.))
                                    .flex_shrink_0()
                                    .min_h_0()
                                    .border_l_1()
                                    .border_color(palette.border)
                                    .pt_2()
                                    .flex()
                                    .flex_col()
                                    .child(div().flex_shrink_0().px_3().child(if has_depth {
                                        let selected =
                                            usize::from(model.side_tab() == SideTab::Trades);
                                        let entity = self.model.clone();
                                        div()
                                            .id("chart-side-tabs")
                                            .test_support()
                                            .pb(px(10.))
                                            .child(widgets::pill_tabs(
                                                "chart-side-tab",
                                                [
                                                    t!("chart.book").into(),
                                                    t!("chart.trades").into(),
                                                ],
                                                selected,
                                                move |index, _, cx| {
                                                    let tab = if *index == 0 {
                                                        SideTab::Book
                                                    } else {
                                                        SideTab::Trades
                                                    };
                                                    entity.update(cx, |model, cx| {
                                                        model.set_side_tab(tab, cx)
                                                    });
                                                },
                                            ))
                                            .into_any_element()
                                    } else {
                                        self.flow.clone().into_any_element()
                                    }))
                                    .child(div().flex_1().min_h_0().child(if show_book {
                                        self.order_book.clone().into_any_element()
                                    } else {
                                        self.trades.clone().into_any_element()
                                    })),
                            )
                        },
                    ),
            )
    }
}

struct ChartKeysBound;
impl Global for ChartKeysBound {}

/// The chart window's keys. Registered once per `GpuiApp`; the chart's root
/// element carries the `Chart` context they are scoped to.
fn bind_keys(cx: &mut gpui_kit::App) {
    if cx.has_global::<ChartKeysBound>() {
        return;
    }
    cx.set_global(ChartKeysBound);
    cx.bind_keys([
        KeyBinding::new("escape", actions::Cancel, Some("Chart")),
        KeyBinding::new("backspace", actions::DeleteDrawing, Some("Chart")),
        KeyBinding::new("delete", actions::DeleteDrawing, Some("Chart")),
        KeyBinding::new("cmd-z", actions::Undo, Some("Chart")),
        KeyBinding::new("ctrl-z", actions::Undo, Some("Chart")),
        KeyBinding::new("alt-v", actions::ToolCursor, Some("Chart")),
        KeyBinding::new("alt-h", actions::ToolLevel, Some("Chart")),
        KeyBinding::new("alt-t", actions::ToolTrend, Some("Chart")),
        KeyBinding::new("alt-f", actions::ToolFib, Some("Chart")),
        KeyBinding::new("alt-m", actions::ToolMeasure, Some("Chart")),
    ]);
}

/// The interval, analysis and chart-type controls. At the narrowest window
/// width the analysis controls take a line of their own, so every interval
/// stays visible instead of sliding under an edge.
fn controls_row(
    tabs: Option<gpui_kit::component::tab::TabBar>,
    toolbar: Entity<AnalysisBar>,
    mode: Entity<ModeToggle>,
    two_rows: bool,
) -> gpui_kit::Div {
    let toolbar = || div().h_full().flex_shrink_0().child(toolbar.clone());
    let mode = || div().w(px(70.)).h_full().flex_shrink_0().child(mode.clone());
    if two_rows {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .h(px(28.))
                    .px_4()
                    .flex()
                    .items_center()
                    .child(div().flex_1().min_w_0().children(tabs)),
            )
            .child(
                div()
                    .h(px(28.))
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1())
                    .child(toolbar())
                    .child(mode()),
            )
    } else {
        div()
            .h(px(28.))
            .px_4()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().children(tabs))
            .child(toolbar())
            .child(mode())
    }
}

pub(crate) fn interval_label(secs: u32) -> String {
    if secs.is_multiple_of(604_800) {
        t!("interval.week", n = secs / 604_800).to_string()
    } else if secs.is_multiple_of(86_400) {
        t!("interval.day", n = secs / 86_400).to_string()
    } else if secs.is_multiple_of(3_600) {
        t!("interval.hour", n = secs / 3_600).to_string()
    } else if secs.is_multiple_of(60) {
        t!("interval.minute", n = secs / 60).to_string()
    } else {
        t!("interval.second", n = secs).to_string()
    }
}
