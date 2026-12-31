//! One locally valued book. The overview, allocation, contribution view,
//! source ledger and per-asset audit all consume one snapshot per update.

mod allocation;
pub(in crate::ui) use allocation::Instrument as CapitalLens;
mod assets;
mod detail;
mod hero;
use super::widgets::Ledger;
pub mod registration;
mod sources;
pub mod summary;
mod trial;

#[cfg(feature = "test-support")]
pub mod fixtures;
#[cfg(test)]
mod tests;

use crate::{
    app::{App, Topic},
    bar,
    currency::{Currency, ExchangeRates},
    format,
    model::Instrument,
    portfolio::{self, Asset, Portfolio},
    ui::{
        self,
        optics::{self, Reveal},
        prism::Prism,
        theme::Palette,
        widgets,
    },
    window::{self, Route},
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, EventEmitter, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, KeyUpEvent, ParentElement, Pixels, Render, Role, ScrollStrategy,
    SharedString, StatefulInteractiveElement as _, Styled, Subscription, Task, TestSupportExt as _,
    UniformListScrollHandle, Window,
    assets::IconName,
    component::{
        Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{collections::HashMap, sync::Arc};
use summary::{Series, Sort};

pub enum Explore {
    Trial(portfolio::trial::Start),
    CloseTrial,
    Overview,
    Changes,
    Asset(String),
    Symbol(Instrument, Option<ui::chart::Bookmark>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Assets,
    Accounts,
    Positions,
}

struct Book {
    funds: Portfolio,
    hide_below_usd: u32,
    requested: Currency,
    rates: ExchangeRates,
    note: Option<String>,
    trace: Option<detail::Trace>,
}

impl Book {
    fn read(app: &App, override_unit: Option<Currency>, asset: Option<&str>) -> Self {
        let model = app.shared().model();
        let requested = override_unit.unwrap_or(model.settings.currency);
        let funds = model.portfolio_in(requested);
        let note = bar::Indicator::portfolio(&model, &funds).note;
        let trace = asset.map(|key| detail::Trace::of(&model, &funds, key));
        Self {
            funds,
            hide_below_usd: model.settings.hide_below_usd,
            requested,
            rates: model.exchange_rates.clone(),
            note,
            trace,
        }
    }
}

struct Overview {
    shares: Vec<summary::Share>,
    series: HashMap<String, Series>,
    figures: summary::Figures,
    sources: Vec<sources::Line>,
    drivers: Vec<summary::Driver>,
    unpriced: usize,
    costed: bool,
    rows: Arc<Vec<assets::Row>>,
    dust: usize,
    first_dust: Option<usize>,
    dust_value: f64,
}

impl Overview {
    fn new(book: &Book, sort: Sort, expanded: bool, pending: bool) -> Self {
        let funds = &book.funds;
        let assets = &funds.assets;
        let mut allocation = summary::allocation(funds, book.hide_below_usd, expanded);
        let figures = summary::figures(funds);
        let drivers = summary::drivers(funds, &allocation.shown, figures.positions_change);
        allocation.sort(assets, sort);
        let shown = allocation.shown.iter().map(|entry| (&assets[entry.index], entry.series));
        let series = shown.clone().map(|(asset, group)| (asset.id.clone(), group)).collect();
        let several = funds.accounts.len() > 1 || !funds.manual_holdings.is_empty();
        let stale: std::collections::HashSet<_> = funds
            .manual_holdings
            .iter()
            .filter(|v| v.price_cached || v.conversion_cached)
            .map(|v| v.metadata.asset_id.as_str())
            .chain(funds.accounts.iter().flat_map(|a| a.cached_assets.iter().map(String::as_str)))
            .collect();
        let failed: std::collections::HashSet<_> =
            funds.accounts.iter().filter(|v| v.error.is_some()).map(|v| v.exchange).collect();
        let gross = summary::positive(assets);
        let widest = shown.clone().filter_map(|(a, _)| a.change).map(f64::abs).fold(0., f64::max);
        let first_dust = if expanded {
            shown.clone().position(|(a, _)| a.below_usd(book.hide_below_usd, funds.valuation.rate))
        } else {
            None
        };
        let unpriced = assets.iter().filter(|a| a.partial || a.value.is_none()).count();
        let costed = shown.clone().any(|(a, _)| a.cost.is_some() || a.pnl.is_some());
        let rows = shown
            .filter(|(asset, _)| {
                !pending || unpriced == 0 || asset.partial || asset.value.is_none()
            })
            .map(|(asset, group)| {
                let old = stale.contains(asset.id.as_str())
                    || asset.held.iter().any(|held| {
                        if let portfolio::HoldingSource::Exchange { exchange, .. } = held.source {
                            failed.contains(&exchange)
                        } else {
                            false
                        }
                    });
                assets::Row::new(
                    asset,
                    group,
                    several,
                    old,
                    gross,
                    widest,
                    funds.valuation.currency,
                )
            })
            .collect();
        Self {
            series,
            figures,
            sources: sources::group(funds),
            drivers,
            shares: allocation.shares,
            rows: Arc::new(rows),
            costed,
            unpriced,
            first_dust,
            dust: allocation.small,
            dust_value: allocation.small_value,
        }
    }
}

/// Each workspace owns its viewpoint, temporary currency and disclosure.
/// The small-asset cutoff is shared. Expanding the folded rows is local.
pub struct HoldingsView {
    app: App,
    book: Book,
    overview: Overview,
    unit: Option<Currency>,
    trial: Option<Box<trial::Session>>,
    inspected: Option<String>,
    width: f32,
    tab: Tab,
    sort: Sort,
    small: bool,
    pending: bool,
    scroll: UniformListScrollHandle,
    account_scroll: UniformListScrollHandle,
    trace_scroll: UniformListScrollHandle,
    position_scroll: UniformListScrollHandle,
    allocation: allocation::Instrument,
    hover: Option<String>,
    emphasis: Option<Series>,
    flash: Option<(Reveal, bool)>,
    entered: Reveal,
    emblem: Prism,
    focus: gpui_kit::FocusHandle,
    _activation: Subscription,
    _portfolio: Subscription,
    _observers: Vec<Task<()>>,
}

impl EventEmitter<Explore> for HoldingsView {}

/// Keep the viewpoint when a trip to a chart releases this view. No
/// balances, quotes, estimates or account credentials live in history.
pub(in crate::ui) struct Position {
    unit: Option<Currency>,
    tab: Tab,
    sort: Sort,
    expanded_below: Option<u32>,
    pending: bool,
    allocation: (f32, bool),
    offsets: [Pixels; 4],
}

impl HoldingsView {
    fn lists(&self) -> [&UniformListScrollHandle; 4] {
        [&self.scroll, &self.trace_scroll, &self.account_scroll, &self.position_scroll]
    }

    pub(in crate::ui) fn position(&self) -> Position {
        Position {
            unit: self.unit,
            tab: self.tab,
            sort: self.sort,
            expanded_below: self.small.then_some(self.book.hide_below_usd),
            pending: self.pending,
            allocation: self.allocation.pose(),
            offsets: self.lists().map(|list| list.0.borrow().base_handle.offset().y),
        }
    }

    pub(in crate::ui) fn restore(&mut self, pos: Position, cx: &mut Context<Self>) {
        self.tab = pos.tab;
        self.unit = pos.unit;
        self.sort = pos.sort;
        self.small = pos.expanded_below == Some(self.book.hide_below_usd);
        self.pending = pos.pending;
        self.allocation.restore(pos.allocation, cx);
        self.refresh(false, cx);
        for (list, y) in self.lists().into_iter().zip(pos.offsets) {
            list.0.borrow().base_handle.set_offset(gpui_kit::point(px(0.), y));
        }
    }

    pub fn new(app: App, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let portfolio = ui::while_visible(&app, Topic::Portfolio, w, cx, |this, cx| {
            this.refresh(true, cx);
            cx.notify();
        });
        let observers = [Topic::Locale, Topic::Settings].map(|topic| {
            ui::observe(&app, topic, cx, |this: &mut Self, cx| this.refresh(false, cx))
        });
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let activation = cx.observe_window_activation(w, |this: &mut Self, w, cx| {
            if !w.is_window_active() {
                this.allocation.deactivate(cx);
                if let Some(trial) = &mut this.trial {
                    trial.deactivate(cx);
                }
            }
        });
        let book = Book::read(&app, None, None);
        let overview = Overview::new(&book, Sort::Value, false, false);
        Self {
            app,
            book,
            overview,
            unit: None,
            trial: None,
            inspected: None,
            width: f32::from(w.viewport_size().width),
            tab: Tab::Assets,
            sort: Sort::Value,
            small: false,
            pending: false,
            scroll: UniformListScrollHandle::new(),
            trace_scroll: UniformListScrollHandle::new(),
            account_scroll: UniformListScrollHandle::new(),
            position_scroll: UniformListScrollHandle::new(),
            allocation: allocation::Instrument::new(cx),
            hover: None,
            emphasis: None,
            flash: None,
            entered: Reveal::start(cx),
            emblem: Prism::default(),
            focus,
            _activation: activation,
            _portfolio: portfolio,
            _observers: observers.into(),
        }
    }

    fn refresh(&mut self, market: bool, cx: &mut Context<Self>) {
        if let Some(session) = &mut self.trial {
            if session.invalidated(&self.app) {
                session.reload(&self.app, false, cx);
            }
            return;
        }
        let next = Book::read(&self.app, self.unit, self.inspected.as_deref());
        let prior = &self.book.funds;
        if market && prior.valuation == next.funds.valuation && prior.partial == next.funds.partial
        {
            if let (Some(a), Some(b)) = (prior.total, next.funds.total)
                && (a - b).abs() >= 10_f64.powi(-(prior.valuation.currency.decimals() as i32)) * 0.5
            {
                self.flash = Some((Reveal::start(cx), b > a));
            }
        } else {
            self.flash = None;
        }
        if self.book.hide_below_usd != next.hide_below_usd {
            self.small = false;
            self.hover = None;
            self.emphasis = None;
            self.allocation.deactivate(cx);
            self.scroll = UniformListScrollHandle::new();
        }
        self.book = next;
        self.rebuild();
        cx.notify();
    }

    fn rebuild(&mut self) {
        self.overview = Overview::new(&self.book, self.sort, self.small, self.pending);
        self.small &= self.overview.dust > 0;
        self.pending &= self.overview.unpriced > 0;
        if self.hover.as_ref().is_some_and(|id| !self.overview.series.contains_key(id)) {
            self.hover = None;
        }
    }

    pub(in crate::ui) fn commands(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("workspace.holdings"));

        if self.trial.is_some() {
            return self.trial_controls();
        }
        if self.inspected.is_some() {
            d.add(Tap(primary!("0")), t!("workspace.holdings"));
        } else {
            if self.tab == Tab::Assets && !self.overview.rows.is_empty() {
                d.add(Pair("up", "down"), t!("map.asset"));
                if self.hover.is_some() {
                    d.add(Tap("enter"), t!("capital.details"));
                } else {
                    d.add(Gesture(t!("map.click")), t!("capital.details"));
                }
            }
            if self.sort == Sort::Value && !self.overview.shares.is_empty() {
                d.add(Hold("space"), t!("map.straight"));
            }
        }
        if !self.book.funds.assets.is_empty() || !self.book.funds.positions.is_empty() {
            d.add(Tap("s"), t!("trial.title"));
        }
        d.add(Tap("r"), t!("changes.title"));
        d.add(Tap(primary!("k")), t!("workspace.search"));
        d
    }

    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            cx.notify();
        }
    }

    pub fn show(&mut self, route: &Route, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        if let Route::Trial(start) = route {
            self.allocation.deactivate(cx);
            self.trial = Some(Box::new(trial::Session::new(&self.app, self.currency(), start, cx)));
            cx.notify();
            return;
        }
        let key = route.asset();
        if self.trial.take().is_some() || self.inspected.as_deref() != key {
            self.inspected = key.map(str::to_owned);
            self.trace_scroll = UniformListScrollHandle::new();
            self.allocation.deactivate(cx);
            self.hover = None;
            self.entered = Reveal::start(cx);
            self.refresh(false, cx);
        }
    }

    fn currency(&self) -> Currency {
        self.book.funds.valuation.currency
    }

    fn amount(&self, value: Option<f64>) -> String {
        value
            .map(|n| format::measured_value(n, self.currency().decimals()))
            .unwrap_or_else(|| "—".into())
    }

    fn movement(&self, value: Option<f64>) -> String {
        value
            .map(|n| format::measured_delta(n, self.currency().decimals()))
            .unwrap_or_else(|| "—".into())
    }

    fn keys(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.trial.is_some() {
            self.trial_key(e, cx);
            return;
        }
        if e.keystroke.modifiers.modified() {
            return;
        }
        match e.keystroke.key.as_str() {
            "s" if !e.is_held => self.begin_trial(cx),
            "r" if !e.is_held => cx.emit(Explore::Changes),
            "escape" if self.inspected.is_some() => cx.emit(Explore::Overview),
            _ if self.inspected.is_some() => return,
            "escape" => {
                if self.pending {
                    self.pending = false;
                    self.rebuild();
                }
                self.emphasis = None;
                self.hover = None;
                self.allocation.reset(cx);
                cx.notify();
            }
            "space" if self.sort == Sort::Value => self.allocation.hold(true, cx),
            "up" | "down" if self.tab == Tab::Assets => {
                let rows = &self.overview.rows;
                let up = e.keystroke.key == "up";
                let current = rows.iter().position(|r| self.hover.as_ref() == Some(&r.key));
                let next = match current {
                    Some(i) if up => i.saturating_sub(1),
                    Some(i) => (i + 1).min(rows.len().saturating_sub(1)),
                    // Picking up the keyboard after scrolling should
                    // start from the first/last complete visible row.
                    None => self.asset_edge(up),
                };
                if let Some(row) = rows.get(next) {
                    self.hover = Some(row.key.clone());
                    self.emphasis = None;
                    self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "enter" if let Some(key) = self.hover.clone() => cx.emit(Explore::Asset(key)),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn released(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "space" {
            if let Some(session) = &mut self.trial {
                session.hold(false, cx);
            } else {
                self.allocation.hold(false, cx);
            }
        }
    }

    fn tab(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        self.tab = tab;
        if self.pending {
            self.pending = false;
            self.rebuild();
        }
        self.hover = None;
        self.emphasis = None;
        cx.notify();
    }

    fn sort(&mut self, sort: Sort, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        if sort == self.sort {
            return;
        }
        self.sort = sort;
        self.hover = None;
        self.emphasis = None;
        self.allocation.deactivate(cx);
        self.scroll = UniformListScrollHandle::new();
        self.entered = Reveal::start(cx);
        self.rebuild();
        cx.notify();
    }

    pub fn title_items(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if self.trial.is_some() {
            return self.trial_title(cx);
        }
        let app = self.app.clone();
        div()
            .flex()
            .items_center()
            .when(
                !self.book.funds.assets.is_empty() || !self.book.funds.positions.is_empty(),
                |s| {
                    s.child(
                        Button::new("price-trial")
                            .ghost()
                            .small()
                            .icon(IconName::Ruler)
                            .when(self.width > 706., |b| b.label(t!("trial.title")))
                            .accessibility_label(t!("trial.title"))
                            .tooltip(format!("{}   S", t!("trial.title")))
                            .on_click(cx.listener(|this, _, _, cx| this.begin_trial(cx))),
                    )
                },
            )
            .child(
                Button::new("changes")
                    .ghost()
                    .small()
                    .icon(IconName::ChartNoAxesGantt)
                    .label(t!("changes.title"))
                    .tooltip(format!("{}   R", t!("changes.title")))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Explore::Changes))),
            )
            .child(
                Button::new("register-holding")
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .label(t!("holdings.manual.title"))
                    .accessibility_label(t!("holdings.manual.title"))
                    .on_click(move |_, w, cx| {
                        registration::open(&app, registration::Target::New, w, cx);
                    }),
            )
    }

    fn navigation(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let f = &self.book.funds;
        let accounts = f.accounts.len()
            + f.manual_holdings
                .iter()
                .map(|v| &v.holding.input.platform)
                .collect::<std::collections::HashSet<_>>()
                .len();
        let mut strip = div().flex_shrink_0().h(px(43.)).mx(px(18.)).flex().items_center().gap_1();
        for (tab, name, n, id) in [
            (Tab::Assets, t!("common.holdings.assets"), f.assets.len(), "capital-assets"),
            (Tab::Accounts, t!("common.holdings.accounts"), accounts, "capital-accounts"),
            (
                Tab::Positions,
                t!("common.holdings.positions"),
                f.positions.len(),
                "capital-positions",
            ),
        ] {
            let selected = self.tab == tab;
            strip = strip.child(
                div()
                    .id(id)
                    .role(Role::Tab)
                    .aria_label(name)
                    .aria_value(n.to_string())
                    .aria_selected(selected)
                    .test_support()
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_color(if selected { p.glow } else { p.muted })
                    .when(selected, |s| s.bg(p.glow.alpha(0.105)))
                    .hover(move |s| s.bg(p.fill_strong))
                    .child(div().font_weight(FontWeight::MEDIUM).whitespace_nowrap().child(name))
                    .when(n > 0, |s| {
                        s.child(ui::tabular(div().text_size(px(11.)).child(n.to_string())))
                    })
                    .on_click(cx.listener(move |this, _, w, cx| this.tab(tab, w, cx))),
            );
        }
        strip = strip.child(div().flex_1());
        if self.tab == Tab::Positions
            && !f.positions.is_empty()
            && f.accounts.iter().any(|a| a.incomplete_positions())
        {
            strip = strip.child(
                div()
                    .id("positions-coverage")
                    .role(Role::Button)
                    .aria_label(t!("accounts.uncertain"))
                    .cursor_pointer()
                    .text_size(px(11.))
                    .text_color(p.amber)
                    .truncate()
                    .child(t!("accounts.uncertain"))
                    .on_click(cx.listener(|this, _, w, cx| this.tab(Tab::Accounts, w, cx))),
            );
        }
        if self.tab == Tab::Assets {
            for (id, sort, label) in [
                ("sort-value", Sort::Value, t!("holdings.byValue")),
                ("sort-change", Sort::Change, t!("holdings.byChange")),
            ] {
                let selected = sort == self.sort;
                strip = strip.child(
                    Button::new(id)
                        .xsmall()
                        .ghost()
                        .label(label)
                        .accessibility_label(label)
                        .when(selected, |s| s.text_color(p.glow).bg(p.glow.alpha(0.1)))
                        .on_click(cx.listener(move |this, _, w, cx| this.sort(sort, w, cx))),
                );
            }
        }
        strip
    }

    fn empty(&self, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let add = self.app.clone();
        let settings = self.app.clone();
        let t = self.entered.phase(820., w, cx);
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .px(px(30.))
            .pb(px(28.))
            .text_center()
            .child(
                div().flex_1().min_h_0().max_h(px(325.)).w(px(474.)).child(
                    self.emblem
                        .element(
                            candlewick_prism::Glass::Mark,
                            p,
                            t,
                            (-0.28 - (1. - t) * 0.28, 0.24),
                        )
                        .size_full(),
                ),
            )
            .child(
                div()
                    .text_size(px(21.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t!("holdings.emptyTitle")),
            )
            .child(
                div().w(px(420.)).whitespace_normal().text_size(px(13.)).text_color(p.muted).child(
                    if crate::app::PREVIEW {
                        t!("settings.preview.manual")
                    } else {
                        t!("holdings.emptyDetail")
                    },
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .mt_2()
                    .child(
                        Button::new("add-manual")
                            .primary()
                            .label(t!("holdings.manual.title"))
                            .icon(IconName::Plus)
                            .on_click(move |_, w, cx| {
                                registration::open(&add, registration::Target::New, w, cx);
                            }),
                    )
                    .child(
                        Button::new("open-settings")
                            .ghost()
                            .label(if crate::app::PREVIEW {
                                t!("settings.preview.title")
                            } else {
                                t!("holdings.openSettings")
                            })
                            .small()
                            .on_click(move |_, _, _| {
                                let _ = window::open_settings_page(
                                    &settings,
                                    ui::settings::Page::Accounts,
                                );
                            }),
                    ),
            )
    }
}

impl Render for HoldingsView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let f = &self.book.funds;
        let mut root = div()
            .id("holdings")
            .role(Role::Group)
            .aria_label(t!("workspace.holdings"))
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .text_color(p.foreground)
            .text_size(px(13.))
            .on_key_down(cx.listener(Self::keys))
            .on_key_up(cx.listener(Self::released))
            .child(optics::ground(p, (0.716, 0.24)).absolute().inset_0());
        if let Some(trial) = &self.trial {
            return root.child(trial.panel(self.width, p, w, cx));
        }
        root = root.children(f.manual_error.clone().map(|error| {
            div()
                .px_5()
                .py_1()
                .text_size(px(11.))
                .text_color(p.red)
                .whitespace_normal()
                .child(error)
        }));
        if let Some(key) = self.inspected.clone() {
            return root.child(self.detail(&key, p, w, cx));
        }
        if f.accounts.is_empty() && f.manual_holdings.is_empty() {
            return root.child(self.empty(p, w, cx));
        }
        let height = (f32::from(w.viewport_size().height) * 0.415).clamp(217., 427.);
        let head = self.hero(height, p, w, cx);
        root = root.child(head).child(self.navigation(p, cx));
        let lower = match self.tab {
            Tab::Assets => self.assets(p, cx),
            Tab::Accounts => self.accounts(p, cx),
            Tab::Positions => self.positions(p, cx),
        };
        root.child(lower).child(self.status(p, cx))
    }
}

pub(in crate::ui) fn series_color(series: Series, p: Palette) -> Hsla {
    match series {
        Series::One => p.glow,
        Series::Two => p.violet,
        Series::Three => p.mint,
        Series::Four => p.brass,
        Series::Five => p.series[4],
        Series::Rest => p.faint,
        Series::Cash => p.series[6],
    }
}
