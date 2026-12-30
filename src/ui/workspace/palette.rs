//! System-wide search and temporary market comparisons. Local results
//! are synchronous, then matching venues arrive in parallel. Neither
//! query changes nor previews subscribe a new symbol to the watchlist.

mod preview;

use std::{collections::HashSet, time::Duration};

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    KeyBinding, ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled,
    Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Icon, IndexPath,
        command::{Command, CommandGroup, CommandItem, CommandState},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    api,
    app::{App, Topic},
    format,
    market::{self, Candidate, Search},
    model::{Instrument, MAX_INSTRUMENTS},
    portfolio::Portfolio,
    ui::{
        self,
        chart::{header::InstrumentName, panels::profile::class_name},
        optics::{self, Reveal},
        prism::{Gauge, Prism},
        study,
        theme::Palette,
        watch::{self, Row},
    },
    window::{self, Route},
};

pub const WIDTH: f32 = 730.;
pub const HEIGHT: f32 = 492.;
const DOCK: f32 = 78.;
const FOOTER: f32 = 35.;

fn pitch(w: &Window, sections: bool) -> f32 {
    let rem = f32::from(w.rem_size());
    // Kit reserves space for the query, list insets and (when searching
    // across sources) the first group heading. Staging displaces exactly
    // one row without changing the spacing between remaining choices.
    let available = f32::from(w.viewport_size().height)
        - FOOTER
        - (if compact(w) { DOCK } else { 0. })
        - (if sections { 4.75 } else { 2.75 }) * rem;
    ui::widgets::row_pitch(available, w.scale_factor(), 46., 50.).0
}

fn compact(w: &Window) -> bool {
    let size = w.viewport_size();
    size.width < px(575.) || size.height < px(410.)
}

mod actions {
    gpui_kit::actions!(search_window, [OpenInNewWindow, AddToWatchlist, Stage, Compare]);
}

#[derive(Clone)]
enum Entry {
    Holdings,
    Instrument(Candidate),
}

impl Entry {
    fn route(&self) -> Route {
        match self {
            Self::Holdings => Route::Portfolio,
            Self::Instrument(candidate) => Route::chart(candidate.instrument.clone()),
        }
    }

    fn instrument(&self) -> Option<&Instrument> {
        match self {
            Self::Instrument(c) => Some(&c.instrument),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Basket(Vec<Instrument>);

impl Basket {
    fn index(&self, item: &Instrument) -> Option<usize> {
        self.0.iter().position(|v| v.provider == item.provider && v.symbol == item.symbol)
    }
    fn toggle(&mut self, item: &Instrument) -> bool {
        if let Some(i) = self.index(item) {
            self.0.remove(i);
        } else if self.0.len() < study::LIMIT {
            self.0.push(item.clone());
        } else {
            return false;
        }
        true
    }
}

pub struct SearchWindow {
    app: App,
    state: Entity<CommandState>,
    query: String,
    results: Search,
    /// Snapshot local matches for one query so saving a result does not
    /// move it to another group while the user adds the next venue.
    local: Vec<Candidate>,
    navigated: bool,
    generation: u64,
    task: Option<Task<()>>,
    groups: Vec<(SharedString, Vec<Entry>)>,
    listed: HashSet<String>,
    funds: Option<Portfolio>,
    basket: Basket,
    message: Option<String>,
    preview: preview::Preview,
    _subscriptions: Vec<Subscription>,
    _observers: Vec<Task<()>>,
    #[cfg(feature = "test-support")]
    pub(crate) fixture: Option<Search>,
}

struct KeysBound;
impl gpui_kit::Global for KeysBound {}

impl SearchWindow {
    fn portfolio(app: &App) -> Option<Portfolio> {
        let m = app.shared().model();
        (!m.settings.cover_balances).then(|| m.portfolio())
    }
    pub fn new(app: App, w: &mut Window, cx: &mut Context<Self>) -> Self {
        if !cx.has_global::<KeysBound>() {
            cx.set_global(KeysBound);
            cx.bind_keys([
                KeyBinding::new(primary!("enter"), actions::OpenInNewWindow, Some("SearchWindow")),
                KeyBinding::new("alt-enter", actions::AddToWatchlist, Some("SearchWindow")),
                KeyBinding::new(primary!("j"), actions::Stage, Some("SearchWindow")),
                KeyBinding::new(primary!("shift-enter"), actions::Compare, Some("SearchWindow")),
            ]);
        }
        let mut observers = ui::setup(&app, w, cx);
        observers.push(ui::observe(&app, Topic::Locale, cx, |this, _| this.regroup()));
        observers.push(ui::observe(&app, Topic::Quotes, cx, |_, _| {}));
        observers.push(ui::observe(&app, Topic::Portfolio, cx, |this, _| {
            this.refresh_portfolio();
        }));
        observers.push(ui::observe(&app, Topic::Settings, cx, |this, _| {
            this.refresh_portfolio();
            if this.query.trim().is_empty() {
                this.refresh_local();
            }
            this.regroup();
        }));
        let state = cx.new(|cx| CommandState::new(w, cx));
        state.update(cx, |s, cx| s.focus(w, cx));
        let activation = cx.observe_window_activation(w, |_, w, _| {
            if !w.is_window_active() {
                w.remove_window();
            }
        });
        let mut search = Self {
            funds: Self::portfolio(&app),
            app,
            state,
            query: String::new(),
            results: Search::default(),
            local: Vec::new(),
            navigated: false,
            generation: 0,
            task: None,
            groups: Vec::new(),
            listed: HashSet::new(),
            basket: Basket::default(),
            message: None,
            preview: preview::Preview::new(cx),
            _subscriptions: vec![activation],
            _observers: observers,
            #[cfg(feature = "test-support")]
            fixture: None,
        };
        search.refresh_local();
        search.regroup();
        search
    }

    pub fn restart(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.basket.0.clear();
        self.message = None;
        self.state.update(cx, |s, cx| {
            s.set_query("", w, cx);
            s.focus(w, cx);
        });
        cx.notify();
    }

    fn search(&mut self, query: String, w: &mut Window, cx: &mut Context<Self>) {
        self.query = query;
        self.generation = self.generation.wrapping_add(1);
        self.results = Search::default();
        self.refresh_local();
        self.navigated = false;
        self.task = None;
        self.message = None;
        let query = self.query.trim().to_owned();
        let lookup = market::Lookup::parse(&query);
        self.state.update(cx, |s, cx| s.set_loading(!lookup.term.is_empty(), w, cx));
        self.regroup();
        cx.notify();
        if lookup.term.is_empty() {
            return;
        }
        let generation = self.generation;
        let app = self.app.clone();
        let timer = cx.background_executor().timer(Duration::from_millis(165));
        #[cfg(feature = "test-support")]
        let sample = self.fixture.clone();
        self.task = Some(cx.spawn_in(w, async move |search, cx| {
            timer.await;
            #[cfg(feature = "test-support")]
            if let Some(found) = sample {
                let _ =
                    search.update_in(cx, |this, w, cx| this.accept(generation, found, true, w, cx));
                return;
            }
            let mut sources = ui::discovery::Sources::query(&app, &query);
            while let Some((found, done)) = sources.next().await {
                if search
                    .update_in(cx, |this, w, cx| this.accept(generation, found, done, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn accept(
        &mut self,
        generation: u64,
        mut found: Search,
        done: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.generation {
            return;
        }
        self.results.candidates.append(&mut found.candidates);
        self.results.notes.append(&mut found.notes);
        // Command preserves row indices, not quote identities. Append only
        // once the user moves the cursor, even if another venue is slow.
        if !self.navigated {
            market::Lookup::parse(&self.query).rank(&mut self.results.candidates);
        }
        if done {
            self.state.update(cx, |s, cx| s.set_loading(false, w, cx));
        }
        self.regroup();
        cx.notify();
    }

    fn refresh_portfolio(&mut self) {
        let funds = Self::portfolio(&self.app);
        if funds.is_some() != self.funds.is_some() {
            self.refresh_local();
            self.regroup();
        }
        self.funds = funds;
    }

    fn refresh_local(&mut self) {
        let m = self.app.shared().model();
        self.local = ui::discovery::local(&m, &self.query, !m.settings.cover_balances);
    }

    fn regroup(&mut self) {
        self.listed =
            self.app.shared().model().settings.watchlist.iter().map(Instrument::id).collect();
        let query = self.query.trim().to_lowercase();
        let mut seen = HashSet::new();
        let mut owned = Vec::new();
        let mut groups: Vec<(SharedString, Vec<Entry>)> = Vec::new();
        if query.is_empty() || t!("workspace.holdings").to_lowercase().contains(&query) {
            owned.push(Entry::Holdings);
        }
        for candidate in &self.local {
            seen.insert(candidate.instrument.id());
            owned.push(Entry::Instrument(candidate.clone()));
        }
        if !owned.is_empty() {
            groups.push((t!("workspace.yours").into(), owned));
        }
        let markets: Vec<_> = self
            .results
            .candidates
            .iter()
            .filter(|c| seen.insert(c.instrument.id()))
            .cloned()
            .map(Entry::Instrument)
            .collect();
        if !markets.is_empty() {
            groups.push((t!("finder.markets").into(), markets));
        }
        self.groups = groups;
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn listings(&self, cx: &gpui_kit::App) -> Option<&[Candidate]> {
        (!self.state.read(cx).is_loading()).then_some(&self.results.candidates)
    }

    fn entry(&self, i: IndexPath) -> Option<&Entry> {
        self.groups.get(i.section)?.1.get(i.row)
    }
    fn cursor(&self, cx: &gpui_kit::App) -> IndexPath {
        self.state
            .read(cx)
            .selected_index()
            .filter(|&i| self.entry(i).is_some())
            .unwrap_or_else(|| IndexPath::new(0))
    }

    fn selected(&self, cx: &gpui_kit::App) -> Option<&Entry> {
        self.entry(self.cursor(cx))
    }

    fn confirm(&mut self, entry: &Entry, new: bool, w: &mut Window, cx: &mut Context<Self>) {
        let result = window::Screen::at(w, cx).show(&self.app, entry.route(), new);
        self.finish(result, w, cx);
    }
    fn finish(&mut self, result: std::io::Result<()>, w: &mut Window, cx: &mut Context<Self>) {
        match result {
            Ok(()) => w.remove_window(),
            Err(e) => {
                self.message = Some(e.to_string());
                cx.notify();
            }
        }
    }

    fn open_in_new_window(
        &mut self,
        _: &actions::OpenInNewWindow,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = self.selected(cx).cloned() {
            self.confirm(&entry, true, w, cx);
        }
    }
    fn add_to_watchlist(
        &mut self,
        _: &actions::AddToWatchlist,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(item) = self.selected(cx).and_then(Entry::instrument).cloned() {
            if self.listed.contains(&item.id()) {
                return;
            }
            self.navigated = true;
            self.message = api::add_to_watchlist(&self.app, item).err().map(|e| e.to_string());
            self.regroup();
            cx.notify();
        }
    }

    fn stage(&mut self, _: &actions::Stage, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.selected(cx).and_then(Entry::instrument).cloned() {
            self.navigated = true;
            let opening = self.basket.0.is_empty();
            self.message =
                if self.basket.toggle(&item) { None } else { Some(t!("study.full").to_owned()) };
            self.state.update(cx, |s, cx| {
                if opening {
                    // A preserved index alone does not issue a scroll
                    // when the results viewport loses a row.
                    let selected = s.selected_index();
                    s.set_selected_index(None, w, cx);
                    s.set_selected_index(selected, w, cx);
                }
                s.focus(w, cx);
            });
            cx.notify();
        }
    }

    fn compare(&mut self, _: &actions::Compare, w: &mut Window, cx: &mut Context<Self>) {
        if self.basket.0.len() >= 2 {
            self.finish(window::Screen::at(w, cx).compare(&self.app, self.basket.0.clone()), w, cx);
        }
    }
}

struct Line {
    name: String,
    detail: String,
    origin: String,
    cut: Option<candlewick_prism::Cut>,
    price: Option<String>,
    change: Option<(String, gpui_kit::Hsla)>,
    staged: bool,
    warning: bool,
}

impl Line {
    fn render(&self, p: Palette, height: f32, selected: bool) -> impl IntoElement + use<> {
        let icon = match self.cut {
            Some(cut) => optics::emblem(cut, p, 26.).into_any_element(),
            None => div()
                .size(px(26.))
                .flex()
                .justify_center()
                .items_center()
                .text_color(p.glow)
                .child(Icon::new(IconName::Wallet).size(px(18.)))
                .into_any_element(),
        };
        let line = || div().flex().items_baseline().gap(px(6.)).min_w_0();
        let reading = |value: String, color| {
            ui::tabular(div().flex_shrink_0().whitespace_nowrap().text_color(color).child(value))
        };
        div()
            .w_full()
            .h(px(height))
            .pr(px(5.))
            .flex()
            .items_center()
            .gap(px(11.))
            .child(div().flex_shrink_0().child(icon))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        line()
                            .text_size(px(14.))
                            .child(
                                line()
                                    .flex_1()
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.foreground)
                                            .child(self.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(p.muted)
                                            .text_size(px(12.))
                                            .child(self.detail.clone()),
                                    ),
                            )
                            .children(self.price.clone().map(|value| {
                                reading(value, if self.warning { p.muted } else { p.foreground })
                            })),
                    )
                    .child(
                        line()
                            .text_size(px(11.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(if self.warning {
                                        p.amber
                                    } else if selected && self.cut.is_some() {
                                        p.glow
                                    } else {
                                        p.muted
                                    })
                                    .child(self.origin.clone()),
                            )
                            .when(self.staged, |b| {
                                b.child(
                                    div()
                                        .text_color(p.glow)
                                        .whitespace_nowrap()
                                        .child(t!("finder.staged")),
                                )
                            })
                            .children(
                                self.change.clone().map(|(value, color)| reading(value, color)),
                            ),
                    ),
            )
    }
}

impl SearchWindow {
    fn item(&self, entry: &Entry, p: Palette, height: f32, selected: bool) -> CommandItem {
        let (line, keywords) = match entry {
            Entry::Holdings => {
                let partial = self.funds.as_ref().is_some_and(|f| f.partial && f.total.is_some());
                let price = self.funds.as_ref().and_then(|f| {
                    let unit = f.valuation.currency;
                    Some(format!("{} {}", unit.code(), format::price(f.total?, unit.decimals())))
                });
                let origin = match (partial, price.is_some()) {
                    _ if self.funds.is_none() => t!("watch.shielded"),
                    (true, _) => t!("watch.subtotal"),
                    (_, true) => t!("workspace.holdingsCaption"),
                    _ => t!("workspace.holdingsEmpty"),
                };
                (
                    Line {
                        name: t!("workspace.holdings").into(),
                        detail: String::new(),
                        origin: origin.into(),
                        cut: None,
                        price,
                        change: None,
                        staged: false,
                        warning: partial,
                    },
                    Vec::new(),
                )
            }
            Entry::Instrument(c) => {
                let item = &c.instrument;
                let name = InstrumentName::of(item);
                let id = item.id();
                let quote = {
                    let m = self.app.shared().model();
                    m.quotes
                        .contains_key(&id)
                        .then(|| Row::read(&m, item, crate::portfolio::now_ms() as u64))
                };
                let stale = quote.as_ref().is_some_and(|r| r.stale);
                let mut origin = vec![item.source_label()];
                if item.provider == market::ProviderId::DexScreener {
                    if let Some(venue) = item.venue.as_ref() {
                        origin.insert(0, venue.chain.clone());
                    }
                } else {
                    origin.extend(name.venue);
                }
                if c.manual {
                    origin.push(t!("finder.manual").into());
                }
                if stale {
                    origin.push(t!("watch.old").into());
                }
                if let Some(l) = c.liquidity {
                    origin.push(
                        t!("settings.watchlist.liquidity", value = format::compact(l)).to_owned(),
                    );
                }
                let line = Line {
                    name: name.name,
                    detail: name.detail.trim().trim_start_matches('/').to_owned(),
                    origin: origin.join("  ·  "),
                    cut: Some(quote.as_ref().map_or_else(|| ui::prism::identity(item), |r| r.cut)),
                    price: quote.as_ref().map(|row| row.price.clone()),
                    change: quote
                        .as_ref()
                        .filter(|r| r.movement(false).is_some())
                        .map(|r| (r.change(false), r.color(false, p))),
                    staged: self.basket.index(item).is_some(),
                    warning: stale || c.manual,
                };
                (line, vec![item.symbol.clone(), item.base.clone()])
            }
        };
        CommandItem::new()
            .label({
                let mut fields =
                    vec![line.name.as_str(), line.detail.as_str(), line.origin.as_str()];
                if let Some(value) = &line.price {
                    fields.push(value);
                }
                if let Some((change, _)) = &line.change {
                    fields.push(change);
                }
                if line.staged {
                    fields.push(t!("finder.staged"));
                }
                fields.retain(|s| !s.is_empty());
                fields.join("  ")
            })
            .keywords(keywords)
            .child(move |_, _| line.render(p, height, selected))
    }

    fn choices(
        &self,
        p: Palette,
        narrow: bool,
        pitch: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let n = self.basket.0.len();
        let mut row = div()
            .px(px(if narrow { 7. } else { 13. }))
            .h(px(pitch))
            .flex_shrink_0()
            .border_t_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .gap(px(if narrow { 3. } else { 6. }))
            .text_size(px(if narrow { 11. } else { 12. }));
        for (i, item) in self.basket.0.iter().cloned().enumerate() {
            let label = item.quote_label();
            let color = study::color(i, p);
            row = row.child(
                div()
                    .id(("drop-choice", i))
                    .test_support()
                    .role(gpui_kit::Role::Button)
                    .aria_label(format!("{}  {label}", t!("finder.unstage")))
                    .when(narrow, |s| s.flex_auto())
                    .flex()
                    .items_center()
                    .gap(px(if narrow { 3. } else { 6. }))
                    .min_w_0()
                    .rounded(px(7.))
                    .px(px(if narrow { 5. } else { 9. }))
                    .h(px(27.))
                    .bg(color.alpha(0.1))
                    .hover(move |s| s.bg(color.alpha(0.20)))
                    .cursor_pointer()
                    .child(div().size(px(5.)).flex_shrink_0().rounded_full().bg(color))
                    .child(div().min_w_0().truncate().child(item.compact_label(&self.basket.0)))
                    .child(div().text_color(p.muted).child("×"))
                    .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.basket.toggle(&item);
                        this.message = None;
                        this.state.update(cx, |s, cx| s.focus(w, cx));
                        cx.notify();
                    })),
            );
        }
        let label = if n >= 2 { t!("finder.launch", n = n) } else { t!("finder.pickMore").into() };
        row.when(!narrow, |b| b.child(div().flex_1())).child(
            div()
                .id("launch-comparison")
                .test_support()
                .role(gpui_kit::Role::Button)
                .aria_label(label.clone())
                .aria_disabled(n < 2)
                .aria_description(t!("finder.separate"))
                .aria_keyshortcuts(primary!("shift-enter"))
                .flex_shrink_0()
                .flex()
                .gap(px(11.))
                .items_center()
                .h(px(30.))
                .rounded(px(7.))
                .px(px(if narrow { 8. } else { 12. }))
                .whitespace_nowrap()
                .text_color(p.muted)
                .when(n >= 2, |b| {
                    b.bg(p.glow)
                        .text_color(p.primary_foreground)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.glow.opacity(0.84)))
                        .on_click(
                            cx.listener(|this, _, w, cx| this.compare(&actions::Compare, w, cx)),
                        )
                })
                .child(label)
                .when(n >= 2 && !narrow, |b| {
                    b.child(div().text_size(px(11.)).child(if cfg!(target_os = "macos") {
                        "⇧⌘↵"
                    } else {
                        "Ctrl+Shift+Enter"
                    }))
                }),
        )
    }

    fn actions(
        &self,
        item: &Instrument,
        p: Palette,
        docked: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let staged = self.basket.index(item).is_some();
        let listed = self.listed.contains(&item.id());
        let can_add = self.listed.len() < MAX_INSTRUMENTS && !listed;
        let command =
            |id: &'static str, name: &'static str, shortcut: &'static str, checked: bool| {
                div()
                    .id(id)
                    .test_support()
                    .role(gpui_kit::Role::Button)
                    .aria_label(name)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(12.))
                    .w_full()
                    .h(px(30.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .whitespace_nowrap()
                    .child(div().min_w_0().truncate().child(name))
                    .when(checked, |s| s.child(Icon::new(IconName::Check).size(px(13.))))
                    .when(!docked && !checked, |s| {
                        s.child(div().flex_none().text_size(px(11.)).child(shortcut))
                    })
            };
        div()
            .when(docked, |s| s.w(px(152.)).px(px(6.)))
            .when(!docked, |s| s.w_full().px(px(15.)).pb(px(11.)))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(5.))
            .child(
                command(
                    "stage-item",
                    if staged { t!("finder.unstage") } else { t!("finder.stage") },
                    if cfg!(target_os = "macos") { "⌘ J" } else { "Ctrl+J" },
                    false,
                )
                .aria_keyshortcuts(primary!("j"))
                .aria_description(t!("finder.separate"))
                .bg(if staged { p.glow.alpha(0.20) } else { p.fill })
                .text_color(p.glow)
                .cursor_pointer()
                .tooltip(|w, cx| Tooltip::new(t!("finder.separate")).build(w, cx))
                .hover(move |s| s.bg(p.glow.alpha(0.23)))
                .on_click(cx.listener(|this, _, w, cx| this.stage(&actions::Stage, w, cx))),
            )
            .child(
                command(
                    "watch-item",
                    if listed {
                        t!("workspace.watchlist")
                    } else if can_add {
                        t!("workspace.hintAdd")
                    } else {
                        t!("finder.full")
                    },
                    if !can_add {
                        ""
                    } else if cfg!(target_os = "macos") {
                        "⌥ ↵"
                    } else {
                        "Alt+Enter"
                    },
                    listed,
                )
                .aria_disabled(!can_add)
                .aria_description(item.quote_label())
                .aria_keyshortcuts("Alt+Enter")
                .text_color(p.muted)
                .when(can_add, |b| {
                    b.bg(p.fill)
                        .text_color(p.foreground)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.fill_strong))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.add_to_watchlist(&actions::AddToWatchlist, w, cx)
                        }))
                }),
            )
    }
}

impl Render for SearchWindow {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let owner = cx.entity().downgrade();
        let query_owner = owner.clone();
        let confirm_owner = owner.clone();
        let pending = self.state.read(cx).is_loading();
        let mut command = Command::new(&self.state)
            .bordered(false)
            .filterable(false)
            .aria_label(t!("workspace.search"))
            .placeholder(t!("workspace.searchPlaceholder"))
            .bg(gpui_kit::transparent_black())
            .flex_1()
            .min_h_0()
            .w_full()
            .max_h(px(HEIGHT))
            .on_query(move |query, w, cx| {
                let _ = query_owner.update(cx, |this, cx| this.search(query.to_owned(), w, cx));
            })
            .on_confirm(move |index, w, cx| {
                let _ = confirm_owner.update(cx, |this, cx| {
                    if let Some(entry) = this.entry(index).cloned() {
                        this.confirm(&entry, false, w, cx);
                    }
                });
            })
            .on_select(move |_, _, cx| {
                let _ = owner.update(cx, |this, cx| {
                    this.navigated = true;
                    cx.notify();
                });
            })
            .on_cancel(|w, _| w.remove_window())
            .empty(move |_, _, _| {
                div()
                    .py_8()
                    .flex()
                    .justify_center()
                    .text_color(p.muted)
                    .child(t!("workspace.noResults"))
            });
        let sections = !self.query.is_empty() || self.groups.len() > 1;
        let pitch = pitch(w, sections);
        // Command supplies 0.375 rem of padding on each side.
        let height = pitch - 0.75 * f32::from(w.rem_size());
        let cursor = self.cursor(cx);
        for (section, (label, entries)) in self.groups.iter().enumerate() {
            command = command.group({
                let group =
                    CommandGroup::new().items(entries.iter().enumerate().map(|(row, e)| {
                        self.item(e, p, height, cursor == IndexPath::new(row).section(section))
                    }));
                if sections { group.label(label.clone()) } else { group }
            });
        }

        let entry = self.entry(cursor).cloned();
        let instrument = entry.as_ref().and_then(Entry::instrument);
        let docked = compact(w);
        let narrow = w.viewport_size().width < px(575.);
        let actions = instrument.map(|i| self.actions(i, p, docked, cx));
        let art = self.preview.render(&self.app, self.funds.as_ref(), entry.as_ref(), p, w, cx);
        let hint = |key: &'static str, text: &'static str| {
            div()
                .flex_shrink_0()
                .flex()
                .gap(px(6.))
                .child(div().text_color(p.foreground).child(key))
                .child(text)
        };
        let note = self.message.clone().or_else(|| self.results.notes.first().cloned());
        div()
            .key_context("SearchWindow")
            .on_action(cx.listener(Self::open_in_new_window))
            .on_action(cx.listener(Self::add_to_watchlist))
            .on_action(cx.listener(Self::stage))
            .on_action(cx.listener(Self::compare))
            .size_full()
            .flex()
            .flex_col()
            .bg(ui::theme::glass(cx))
            .text_color(p.foreground)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(docked, |b| b.flex_col())
                    .child(
                        div()
                            .id("finder-list")
                            .test_support()
                            .flex_1()
                            .relative()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .pt_1()
                            .child(command)
                            .when(pending && self.groups.is_empty(), |b| {
                                b.child(
                                    div()
                                        .absolute()
                                        .top(px(66.))
                                        .left(px(15.))
                                        .text_size(px(12.))
                                        .text_color(p.muted)
                                        .child(t!("finder.sources")),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("finder-preview")
                            .test_support()
                            .flex_shrink_0()
                            .relative()
                            .overflow_hidden()
                            .flex()
                            .when(docked, |b| b.border_t_1().w_full().items_center().h(px(DOCK)))
                            .when(!docked, |b| b.border_l_1().flex_col().w(px(245.)))
                            .bg(p.plot.opacity(if p.dark { 0.48 } else { 0.43 }))
                            .border_color(p.border)
                            .child(optics::ground(p, (0.48, 0.34)).absolute().inset_0())
                            .child(art)
                            .children(actions),
                    ),
            )
            .when(!self.basket.0.is_empty(), |b| b.child(self.choices(p, narrow, pitch, cx)))
            .child(
                div()
                    .h(px(FOOTER))
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .px_4()
                    .items_center()
                    .gap_4()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(hint(
                        if cfg!(windows) { "Enter" } else { "↵" },
                        t!("workspace.hintOpen"),
                    ))
                    .child(hint(
                        if cfg!(target_os = "macos") { "⌘ ↵" } else { "Ctrl+Enter" },
                        t!("workspace.hintNewWindow"),
                    ))
                    .child(div().flex_1().min_w_0())
                    .when_some(note.clone(), |b, text| {
                        b.child(
                            div()
                                .id("source-note")
                                .min_w_0()
                                .truncate()
                                .text_color(p.amber)
                                .child(text.clone())
                                .tooltip(move |w, cx| Tooltip::new(text.clone()).build(w, cx)),
                        )
                    })
                    .when(note.is_none() && !narrow, |b| {
                        b.child(div().min_w_0().truncate().child(if self.basket.0.is_empty() {
                            t!("workspace.searchHint")
                        } else {
                            t!("finder.separate")
                        }))
                    }),
            )
    }
}
