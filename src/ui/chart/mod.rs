//! An instrument's chart: live candles or published values, the order book
//! and trades, and the analysis drawn over them. A workspace shows it.

mod access;
pub mod alerts;
pub mod analysis;
mod bookmark;
pub(crate) use bookmark::Bookmark;
mod bullion;
pub mod canvas;
mod dates;
mod datum;
mod distribution;
mod exposure;
pub mod geometry;
pub mod header;
mod horizon;
pub mod indicators;
pub mod labels;
pub mod market;
pub mod model;
pub mod model_state;
pub mod overlay;
pub mod panels;
mod ruler;
pub(super) mod scale;
mod sheet;
pub mod toolbar;
mod turnover;
pub mod viewport;
mod volume;

use crate::{
    app::{App, Topic},
    market::Presentation,
    model::Instrument,
    ui::{prefs::SideTab, theme::Palette, widgets},
};
use canvas::PriceCanvas;
use gpui_kit::{
    AnyElement, AppContext, Context, Entity, Global, InteractiveElement as _, IntoElement,
    KeyBinding, ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled, Task,
    TestSupportExt as _, Window, component::Sizable as _, component::button::ButtonVariants as _,
    div, prelude::FluentBuilder as _, px,
};
use header::{Hero, LiveBadge, ModeToggle};
use model::DrawingKind;
use model_state::ChartModel;
use overlay::Overlay;
use panels::{FlowHeader, OrderBookPanel, ProfilePanel, Readout, TradesPanel};
use toolbar::AnalysisBar;

/// What the chart window's keys do, whatever element has focus.
pub mod actions {
    pub use gpui_kit::component::input::{Redo, Undo};
    gpui_kit::actions!(
        chart,
        [Cancel, DeleteDrawing, ToolCursor, ToolLevel, ToolTrend, ToolFib, ToolMeasure]
    );
}

enum StudyEvent {
    Back,
    Locate(f64, f64),
    Link(f64, f64),
}

enum Study {
    Gold(Entity<bullion::Panel>),
    Turnover(Entity<turnover::Panel>),
    Horizon(Entity<horizon::Panel>),
    Sheet(Entity<sheet::Panel>),
    Exposure(Entity<exposure::Panel>),
}

pub struct ChartView {
    app: App,
    model: Entity<ChartModel>,
    canvas: Entity<PriceCanvas>,
    bands: distribution::Lens,
    study: Option<(Study, gpui_kit::Subscription)>,
    offline: Option<access::Placeholder>,
    overlay: Entity<Overlay>,
    hero: Entity<Hero>,
    mode: Entity<ModeToggle>,
    live: Entity<LiveBadge>,
    order_book: Entity<OrderBookPanel>,
    trades: Entity<TradesPanel>,
    readout: Entity<Readout>,
    flow: Entity<FlowHeader>,
    toolbar: Entity<AnalysisBar>,
    profile: Entity<ProfilePanel>,
    bell: Entity<alerts::Bell>,
    width: f32,
    drawer: Option<super::optics::Reveal>,
    _observers: Vec<Task<()>>,
}

const BOOK_WIDTH: f32 = 820.;
const SIDE: f32 = 296.;
const ONE_ROW_WIDTH: f32 = 613.;
impl ChartView {
    pub fn new(
        app: App,
        instrument: Instrument,
        bookmark: Option<Bookmark>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = cx.new(|cx| ChartModel::new(app.clone(), instrument, bookmark, window, cx));
        Self::with_model(app, model, window, cx)
    }

    pub(in crate::ui) fn bookmark(&self, cx: &gpui_kit::App) -> Option<Bookmark> {
        self.model.read(cx).bookmark
    }

    /// Shows `instrument` in this chart.
    pub fn show(
        &mut self,
        instrument: Instrument,
        bookmark: Option<Bookmark>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_study(window, cx);
        self.overlay.update(cx, |o, cx| o.release_ruler(cx));
        self.drawer = None;
        self.bands = Default::default();
        self.model.update(cx, |model, cx| model.show(instrument, bookmark, cx));
    }

    /// The same chart stays in the background, retaining its navigation,
    /// live stream and analysis tools. A study has its own keyboard scope.
    fn present<V: Render + gpui_kit::EventEmitter<StudyEvent>>(
        &mut self,
        panel: Entity<V>,
        kind: fn(Entity<V>) -> Study,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlay.update(cx, |o, cx| o.release_ruler(cx));
        self.drawer = None;
        self.bands = Default::default();
        let back = cx.subscribe_in(&panel, w, |this, _, event: &StudyEvent, w, cx| {
            match *event {
                StudyEvent::Back => {}
                StudyEvent::Locate(a, b) => {
                    this.model.update(cx, |model, cx| model.locate(a, b, cx))
                }
                StudyEvent::Link(a, b) => this.model.update(cx, |model, cx| {
                    ruler::link(cx.entity_id(), model, [a, b], cx);
                    cx.notify();
                }),
            }
            this.close_study(w, cx);
        });
        self.study = Some((kind(panel), back));
        cx.notify();
    }

    fn close_study(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.study.take().is_some() {
            w.focus(&self.overlay.read(cx).focus_handle(), cx);
            self.notify_header(cx);
            cx.notify();
        }
    }

    fn can_study(m: &ChartModel) -> bool {
        m.market().is_some_and(|market| {
            let s = market.current();
            s.ready()
                && (!s.candles().is_empty()
                    || (m.presentation() == Presentation::NetAssetValue && s.live().is_some()))
        })
    }
    pub(in crate::ui) fn commands(&self, cx: &gpui_kit::App) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        if self.model.read(cx).disconnected() {
            let mut d = Deck::new(t!("chart.sourceOff"));
            d.add(Tap("enter"), super::closes::source_action());
            return d;
        }
        if let Some((study, _)) = &self.study {
            return match study {
                Study::Gold(panel) => panel.read(cx).commands(),
                Study::Turnover(panel) => panel.read(cx).commands(),
                Study::Horizon(panel) => panel.read(cx).commands(),
                Study::Sheet(panel) => panel.read(cx).commands(),
                Study::Exposure(panel) => panel.read(cx).commands(),
            };
        }
        if self.bands.visible() {
            let mut d = Deck::new(t!("chart.bands.title"));
            d.add(Pair("up", "down"), t!("map.band"));
            d.add(Gesture(t!("map.hover")), t!("map.inspect"));
            return d;
        }
        let mut d = Deck::new(t!("map.price"));
        let model = self.model.read(cx);
        let mode = model.presentation();
        if model.instrument().is_some_and(crate::ui::holdings::registration::eligible) {
            d.add(Tap("p"), t!("holdings.manual.here"));
        }
        if self.can_link_bookmark(cx) {
            d.add(Tap("g"), t!("bookmark.link"));
        }
        let market = model.market();
        if !model.analysis().candles().is_empty() {
            d.add(
                Tap("l"),
                if model.logarithmic {
                    t!("chart.calibration.linear")
                } else {
                    t!("chart.calibration.log")
                },
            );
            d.add(
                Tap("0"),
                if model.datum.is_some() {
                    t!("chart.calibration.clear")
                } else {
                    t!("chart.calibration.start")
                },
            );
        }
        if model.volume.available() {
            d.add(Tap("q"), t!("chart.activity.switch"));
            if model.volume.shown() {
                d.add(Tap("j"), t!("chart.activity.pin"));
                if model.volume.pinned() {
                    d.add(Pair("[", "]"), t!("chart.activity.step"));
                }
            }
        }
        if Self::can_study(model) {
            d.add(Hold("space"), t!("chart.bands.title"));
            d.add(Tap("w"), t!("chart.horizon.title"));
            d.add(Tap("x"), t!("chart.sheet.title"));
            if model.analysis().tool == analysis::Tool::Cursor {
                d.add(Gesture(t!("map.shiftDrag")), t!("chart.ruler.title"));
            }
            if mode != Presentation::NetAssetValue {
                d.add(Tap("v"), t!("chart.turnover.title"));
            }
        }
        if model.spec().is_some_and(|s| s.source.is_exchange()) {
            d.add(Tap("z"), t!("chart.exposure.title"));
        }
        if mode == Presentation::Commodity {
            d.add(Tap("s"), t!("gold.title"));
        } else if market.and_then(|m| m.sessions()).is_some_and(|q| q.extended()) {
            d.add(Tap("s"), t!("map.sessions"));
        }
        if mode == Presentation::Trading {
            d.add(Tap("alt-m"), t!("chart.tool.measure"));
            d.add(Tap("alt-h"), t!("chart.tool.level"));
            d.add(Tap("alt-t"), t!("chart.tool.trend"));
            d.add(Tap("alt-f"), t!("chart.tool.fib"));
            d.add(Tap("alt-v"), t!("chart.tool.cursor"));
        } else {
            d.add(Tap("t"), t!("map.dateAxis"));
        }
        if market.and_then(|m| m.current().fault()).is_some_and(|f| !f.limited()) {
            d.add(Tap("r"), t!("map.retry"));
        }
        d.add(Gesture(t!("guide.rightClick")), t!("map.newAlert"));
        if mode == Presentation::Trading
            && (self.width >= BOOK_WIDTH || self.drawer.is_some())
            && (model.spec().is_some_and(|s| s.source.is_exchange())
                || market.is_some_and(|m| m.has_deep_book()))
        {
            d.add(Gesture(t!("map.dragUp")), t!("map.replay"));
            d.add(Gesture(t!("map.dragLeft")), t!("map.weigh"));
        }
        d
    }

    /// The workspace laid the chart out `width` wide.
    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            if width >= BOOK_WIDTH {
                self.drawer = None;
            }
            cx.notify();
        }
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
            .children(header::holding_button(&self.app, &self.model, cx))
            .child(self.bell.clone())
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
        let readout = cx.new(|_| Readout::new(model.clone()));
        let canvas =
            cx.new(|_| PriceCanvas::new(model.clone(), [overlay.entity_id(), readout.entity_id()]));
        overlay.update(cx, |overlay, _| {
            overlay.set_peers([canvas.entity_id(), readout.entity_id()]);
        });
        bind_keys(cx);
        // The chart takes the keyboard while the window is up: with nothing
        // focused, a key event would never reach the window's element tree.
        window.focus(&overlay.read(cx).focus_handle(), cx);
        let alerts = cx.new(|cx| alerts::AlertsPanel::new(app.clone(), model.clone(), window, cx));
        let bell = cx.new(|cx| alerts::Bell::new(alerts.clone(), cx));
        overlay.update(cx, |overlay, cx| overlay.observe_alerts(&alerts, cx));
        cx.subscribe_in(&overlay, window, move |_, _, aim: &overlay::Aim, w, cx| {
            alerts.update(cx, |panel, cx| panel.aim(aim.0, w, cx));
        })
        .detach();
        let view = Self {
            app,
            canvas,
            bands: Default::default(),
            study: None,
            offline: None,
            overlay,
            hero: cx.new(|_| Hero {
                model: model.clone(),
                resident: None,
                listener: None,
                price_width: 436.,
                width: 640.,
                ticker: Default::default(),
            }),
            mode: cx.new(|_| ModeToggle { model: model.clone() }),
            live: cx.new(|_| LiveBadge { model: model.clone() }),
            order_book: cx.new(|_| OrderBookPanel::new(model.clone())),
            trades: cx.new(|_| TradesPanel::new(model.clone())),
            readout,
            flow: cx.new(|_| FlowHeader::new(model.clone())),
            toolbar: cx.new(|cx| AnalysisBar::new(model.clone(), window, cx)),
            profile: cx.new(|_| ProfilePanel::new(model.clone())),
            bell,
            width: f32::MAX,
            drawer: None,
            model,
            _observers: observers,
        };
        cx.subscribe_in(&view.hero, window, |this, _, _: &header::ShowExposure, w, cx| {
            this.open_exposure(w, cx)
        })
        .detach();
        ruler::subscribe(&view, window, cx);
        cx.observe_window_activation(window, |view, w, cx| {
            if !w.is_window_active() {
                view.leave_temporary_bands(cx);
                view.overlay.update(cx, |o, cx| o.release_ruler(cx));
            }
        })
        .detach();
        let mut access = view.model.read(cx).access();
        cx.observe_in(&view.model, window, move |view, model, w, cx| {
            let next = model.read(cx).access();
            if access != next {
                access = next;
                view.close_study(w, cx);
                view.drawer = None;
                view.bands = Default::default();
                view.overlay.update(cx, |o, cx| o.release_ruler(cx));
            }
            if view.study.is_some() {
                view.live.update(cx, |_, cx| cx.notify());
                return;
            }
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
        self.readout.update(cx, |_, cx| cx.notify());
    }
    fn cancel(&mut self, _: &actions::Cancel, _: &mut Window, cx: &mut Context<Self>) {
        if self.drawer.take().is_some() {
            cx.notify();
            return;
        }
        if self.close_bands(cx) {
            return;
        }
        if self.model.read(cx).analysis().dragging() {
            self.model.update(cx, |m, cx| {
                m.analysis_mut().cancel_drag();
                m.analysis_changed(cx);
            });
            return;
        }
        if self.model.read(cx).analysis().tool == analysis::Tool::Cursor && ruler::clear(cx) {
            self.overlay.update(cx, |o, cx| o.release_ruler(cx));
            return;
        }
        self.model.update(cx, |model, cx| {
            if model.analysis().tool == analysis::Tool::Cursor
                && model.analysis().selected.is_none()
                && model.datum.take().is_some()
            {
                cx.notify();
                return;
            }
            if model.analysis().tool == analysis::Tool::Cursor && model.volume.clear() {
                cx.notify();
                return;
            }
            if model.bookmark.is_some()
                && model.analysis().tool == analysis::Tool::Cursor
                && model.analysis().selected.is_none()
            {
                model.dismiss_bookmark(cx);
                return;
            }
            model.located = None;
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
    fn redo(&mut self, _: &actions::Redo, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            model.analysis_mut().redo();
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
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.model.read(cx).disconnected() {
            return div().id("chart-offline").size_full().child(self.unavailable(w, cx));
        }
        self.offline = None;
        if let Some((panel, _)) = &self.study {
            return div().id("chart-study").size_full().child(match panel {
                Study::Gold(panel) => panel.clone().into_any_element(),
                Study::Turnover(panel) => panel.clone().into_any_element(),
                Study::Horizon(panel) => panel.clone().into_any_element(),
                Study::Sheet(panel) => panel.clone().into_any_element(),
                Study::Exposure(panel) => panel.clone().into_any_element(),
            });
        }
        let palette = Palette::current(&self.app, cx);
        let bands = self.bands_layer(palette, w, cx);
        let width = self.width.min(f32::from(w.viewport_size().width));
        let narrow = width < BOOK_WIDTH;
        let main = if narrow { width } else { width - SIDE };
        let model = self.model.read(cx);
        let tools = header::Tools::fit(main, model.presentation(), Self::can_study(model), w);
        let band_button = self.bands_button(tools.bands, palette, cx);
        self.hero.update(cx, |hero, cx| {
            if hero.price_width != tools.price_width || hero.width != main {
                hero.price_width = tools.price_width;
                hero.width = main;
                cx.notify();
            }
        });
        let model = self.model.read(cx);
        let presentation = model.presentation();
        let can_study = Self::can_study(model);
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
        let inspector = narrow.then(|| {
            let label = if profile {
                t!("chart.panel")
            } else if has_depth {
                t!("chart.marketPanel")
            } else {
                t!("chart.trades")
            };
            div()
                .id("chart-inspector")
                .test_support()
                .h(px(26.))
                .flex()
                .items_center()
                .gap(px(5.))
                .px(px(8.))
                .rounded(px(6.))
                .bg(palette.fill)
                .hover(|d| d.bg(palette.fill_strong))
                .cursor_pointer()
                .text_size(px(12.))
                .text_color(palette.glow)
                .whitespace_nowrap()
                .on_click(cx.listener(|this, _, w, cx| {
                    this.drawer = Some(super::optics::Reveal::start(cx));
                    w.focus(&this.overlay.read(cx).focus_handle(), cx);
                    cx.notify();
                }))
                .child(label)
                .child("›")
                .into_any_element()
        });
        let side =
            (!narrow || self.drawer.is_some()).then(|| self.side(profile, has_depth, palette, cx));
        let calendar = if model.equal_dates() {
            t!("chart.overview.observations")
        } else {
            t!("chart.overview.calendar")
        };
        let tabs = if presentation != Presentation::Trading {
            let ranges = [
                (30_u32, t!("chart.overview.month")),
                (90_u32, t!("chart.overview.quarter")),
                (180_u32, t!("chart.overview.halfYear")),
                (365_u32, t!("chart.overview.year")),
            ];
            let selected = ranges
                .iter()
                .position(|(days, _)| Some(*days) == model.overview_days())
                .unwrap_or(usize::MAX);
            let labels: Vec<SharedString> =
                ranges.iter().map(|(_, label)| (*label).into()).collect();
            let entity = self.model.clone();
            Some(
                widgets::pill_tabs("overview-range", labels, selected, move |index, _, cx| {
                    if let Some((days, _)) = ranges.get(*index) {
                        entity.update(cx, |model, cx| model.select_overview_range(*days, cx));
                    }
                })
                .underline()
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
                    .underline()
                    .small(),
                )
            })
        };
        let controls = if presentation == Presentation::Trading {
            controls_row(
                tabs,
                self.toolbar.clone(),
                self.mode.clone(),
                narrow || main < ONE_ROW_WIDTH,
                inspector,
            )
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
                .child(div().flex_1())
                .child(
                    gpui_kit::component::button::Button::new("date-axis")
                        .small()
                        .ghost()
                        .label(calendar)
                        .tooltip(t!("chart.overview.scaleHint"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |model, cx| model.switch_dates(cx));
                        })),
                )
                .children(inspector)
                .when(presentation == Presentation::Commodity, |row| {
                    row.child(div().w(px(70.)).h_full().flex_shrink_0().child(self.mode.clone()))
                })
                .into_any_element()
        };
        let axes = (!model.analysis().candles().is_empty()).then(|| self.axis_keys(palette, cx));
        let bookmark = self.bookmark_strip(palette, cx);
        div()
            .id("chart-window")
            .relative()
            .key_context("Chart")
            .size_full()
            .flex()
            .flex_col()
            .pt_2()
            .text_color(palette.foreground)
            .on_key_down(cx.listener(Self::press))
            .on_key_up(cx.listener(Self::lift))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::delete_drawing))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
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
                            .gap(px(8.))
                            .pb(px(6.))
                            .child(
                                div()
                                    .relative()
                                    .h(px(70.))
                                    .flex_shrink_0()
                                    .child(self.hero.clone())
                                    .child(
                                        div()
                                            .absolute()
                                            .top(px(8.))
                                            .right(px(14.))
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .when(presentation == Presentation::Commodity, |s| {
                                                s.child(self.gold_button(tools.gold, palette, cx))
                                            })
                                            .when(
                                                can_study
                                                    && presentation != Presentation::NetAssetValue,
                                                |s| {
                                                    s.child(self.turnover_button(
                                                        tools.turnover,
                                                        palette,
                                                        cx,
                                                    ))
                                                },
                                            )
                                            .when(can_study, |s| {
                                                s.child(self.horizon_button(
                                                    tools.horizon,
                                                    palette,
                                                    cx,
                                                ))
                                                .child(band_button)
                                                .child(self.sheet_button(palette, cx))
                                            }),
                                    ),
                            )
                            .child(controls)
                            .children(bookmark)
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
                                        .children(axes)
                                        .children(bands),
                                    palette,
                                )
                                .mx_4()
                                .flex_1()
                                .min_h_0(),
                            )
                            .child(
                                div().h(px(61.)).flex_shrink_0().px_4().child(self.readout.clone()),
                            ),
                    )
                    .when_some(side, |body, side| {
                        if narrow {
                            let t = self.drawer.map_or(1., |phase| phase.phase(224., w, cx));
                            let ease = 1. - (1. - t).powi(3);
                            let scrim = div()
                                .absolute()
                                .inset_0()
                                .id("chart-dismiss")
                                .test_support()
                                .occlude()
                                .bg(gpui_kit::black().opacity(0.19 * ease))
                                .on_mouse_down(
                                    gpui_kit::MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.drawer = None;
                                        cx.notify();
                                    }),
                                );
                            let tray = div()
                                .id("chart-sheet")
                                .test_support()
                                .occlude()
                                .absolute()
                                .right(px(-SIDE * (1. - ease)))
                                .top_0()
                                .bottom_0()
                                .w(px(SIDE))
                                .flex()
                                .flex_col()
                                .bg(palette.popover)
                                .child(
                                    div()
                                        .flex_none()
                                        .h(px(32.))
                                        .flex()
                                        .justify_end()
                                        .items_center()
                                        .px_2()
                                        .child(
                                            div()
                                                .id("chart-close-sheet")
                                                .test_support()
                                                .cursor_pointer()
                                                .px_2()
                                                .text_color(palette.glow)
                                                .text_size(px(12.))
                                                .child(t!("chart.panelClose"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.drawer = None;
                                                    cx.notify();
                                                })),
                                        ),
                                )
                                .child(div().min_h_0().flex_1().child(side));
                            body.child(scrim).child(tray)
                        } else {
                            body.child(side)
                        }
                    }),
            )
    }
}

impl ChartView {
    fn side(
        &self,
        profile: bool,
        has_depth: bool,
        p: Palette,
        cx: &gpui_kit::App,
    ) -> gpui_kit::Div {
        let panel = div()
            .w(px(SIDE))
            .h_full()
            .min_h_0()
            .flex_none()
            .border_l_1()
            .border_color(p.border)
            .pt_2()
            .flex()
            .flex_col();
        if profile {
            return panel.child(self.profile.clone());
        }
        let model = self.model.read(cx);
        let selected = usize::from(model.side_tab() == SideTab::Trades);
        let entity = self.model.clone();
        let head = if has_depth {
            div()
                .id("chart-side-tabs")
                .test_support()
                .pb(px(9.))
                .child(
                    widgets::pill_tabs(
                        "chart-side-tab",
                        [t!("chart.book").into(), t!("chart.trades").into()],
                        selected,
                        move |index, _, cx| {
                            let tab = if *index == 0 { SideTab::Book } else { SideTab::Trades };
                            entity.update(cx, |model, cx| model.set_side_tab(tab, cx));
                        },
                    )
                    .underline(),
                )
                .into_any_element()
        } else {
            self.flow.clone().into_any_element()
        };
        let content = if has_depth && selected == 0 {
            self.order_book.clone().into_any_element()
        } else {
            self.trades.clone().into_any_element()
        };
        panel
            .child(div().flex_none().px_3().child(head))
            .child(div().flex_1().min_h_0().child(content))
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
        KeyBinding::new("cmd-shift-z", actions::Redo, Some("Chart")),
        KeyBinding::new("ctrl-shift-z", actions::Redo, Some("Chart")),
        KeyBinding::new("ctrl-y", actions::Redo, Some("Chart")),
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
    inspector: Option<AnyElement>,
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
                    .children(inspector)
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
