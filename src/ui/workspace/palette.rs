//! The search window (⌘K, and «Search Markets…» in the bar's menu): a
//! floating panel of its own, over whatever is in front, so finding an
//! instrument needs no workspace open. Every source answers at once; an empty
//! query lists the holdings and the watchlist, so it doubles as a switcher.
//! Rows read like the sidebar's: name and price, then where it trades and how
//! it moved. A result opens in the workspace used last, in a new one, or
//! joins the watchlist; Escape or clicking elsewhere closes the panel.

use std::{collections::HashSet, time::Duration};

use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement, KeyBinding,
    ParentElement, Render, SharedString, Styled, Subscription, Task, WeakEntity, Window,
    assets::IconName,
    component::{
        Icon, IndexPath, Sizable as _,
        command::{Command, CommandGroup, CommandItem, CommandState},
        tag::Tag,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    api,
    app::App,
    format::{self, Direction},
    market::{Candidate, Search},
    model::{Instrument, MAX_INSTRUMENTS},
    ui::{self, chart::header::InstrumentName, theme::Palette},
    window::{self, Route},
};

pub const WIDTH: f32 = 640.;
pub const HEIGHT: f32 = 460.;

mod actions {
    gpui_kit::actions!(search_window, [OpenInNewWindow, AddToWatchlist]);
}

#[derive(Clone)]
enum Entry {
    Holdings,
    Instrument { instrument: Instrument, liquidity: Option<f64> },
}

impl Entry {
    fn route(&self) -> Route {
        match self {
            Self::Holdings => Route::Portfolio,
            Self::Instrument { instrument, .. } => Route::Instrument(instrument.clone()),
        }
    }
}

/// A row as it reads: name and price, then the detail and the move.
#[derive(Clone)]
struct Line {
    name: String,
    detail: String,
    source: String,
    price: Option<String>,
    change: Option<(String, Direction)>,
    listed: bool,
}

pub struct SearchWindow {
    app: App,
    state: Entity<CommandState>,
    query: String,
    results: Option<Search>,
    generation: u64,
    task: Option<Task<()>>,
    groups: Vec<(SharedString, Vec<Entry>)>,
    /// The first group is the user's own entries, not a source's results.
    yours: bool,
    listed: HashSet<String>,
    _subscriptions: Vec<Subscription>,
    _observers: Vec<Task<()>>,
}

struct KeysBound;
impl gpui_kit::Global for KeysBound {}

impl SearchWindow {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        if !cx.has_global::<KeysBound>() {
            cx.set_global(KeysBound);
            cx.bind_keys([
                KeyBinding::new(primary!("enter"), actions::OpenInNewWindow, Some("SearchWindow")),
                KeyBinding::new("alt-enter", actions::AddToWatchlist, Some("SearchWindow")),
            ]);
        }
        let mut observers = ui::setup(&app, window, cx);
        observers.push(ui::observe(&app, crate::app::Topic::Locale, cx, |this, _| this.regroup()));
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |state, cx| state.focus(window, cx));
        let activation = cx.observe_window_activation(window, |_, window, _| {
            // A panel: clicking anywhere else puts it away.
            if !window.is_window_active() {
                window.remove_window();
            }
        });
        let mut search = Self {
            app,
            state,
            query: String::new(),
            results: None,
            generation: 0,
            task: None,
            groups: Vec::new(),
            yours: false,
            listed: HashSet::new(),
            _subscriptions: vec![activation],
            _observers: observers,
        };
        search.regroup();
        search
    }

    /// The panel was asked for again while open: start over.
    pub fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state.set_query("", window, cx);
            state.focus(window, cx);
        });
    }

    fn search(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        self.query = query;
        self.generation = self.generation.wrapping_add(1);
        self.results = None;
        self.task = None;
        let query = self.query.trim().to_owned();
        let searching = !query.is_empty();
        self.state.update(cx, |state, cx| state.set_loading(searching, window, cx));
        self.regroup();
        cx.notify();
        if !searching {
            return;
        }
        let generation = self.generation;
        let app = self.app.clone();
        let timer = cx.background_executor().timer(Duration::from_millis(180));
        self.task = Some(cx.spawn_in(window, async move |search, cx| {
            timer.await;
            let io = app.clone();
            let found =
                ui::run(&app, async move { api::search_instruments(&io, query).await }).await;
            let _ = search.update_in(cx, |search, window, cx| {
                if search.generation != generation {
                    return;
                }
                search.results = Some(found.unwrap_or_default());
                search.state.update(cx, |state, cx| state.set_loading(false, window, cx));
                search.regroup();
                cx.notify();
            });
        }));
    }

    /// The entries in the order the panel lists them: what the user has
    /// first, then each source's results.
    fn regroup(&mut self) {
        let model = self.app.shared().model();
        self.listed = model.settings.watchlist.iter().map(Instrument::id).collect();
        let query = self.query.trim().to_lowercase();
        let matches = |instrument: &Instrument| {
            query.is_empty()
                || [&instrument.base, &instrument.symbol, &instrument.pair_label()]
                    .into_iter()
                    .chain(instrument.name.as_ref())
                    .any(|text| text.to_lowercase().contains(&query))
        };
        let mut groups: Vec<(SharedString, Vec<Entry>)> = Vec::new();
        let mut seen = HashSet::new();
        let mut yours = Vec::new();
        if query.is_empty() || t!("workspace.holdings").to_lowercase().contains(&query) {
            yours.push(Entry::Holdings);
        }
        for instrument in model.settings.watchlist.iter().filter(|i| matches(i)) {
            seen.insert(instrument.id());
            yours.push(Entry::Instrument { instrument: instrument.clone(), liquidity: None });
        }
        drop(model);
        self.yours = !yours.is_empty();
        if self.yours {
            groups.push((t!("workspace.yours").into(), yours));
        }
        if let Some(results) = &self.results {
            let mut by_source: Vec<(crate::market::ProviderId, Vec<Entry>)> = Vec::new();
            for Candidate { instrument, liquidity, .. } in &results.candidates {
                if !seen.insert(instrument.id()) {
                    continue;
                }
                let entry =
                    Entry::Instrument { instrument: instrument.clone(), liquidity: *liquidity };
                match by_source.iter_mut().find(|(source, _)| *source == instrument.provider) {
                    Some((_, entries)) => entries.push(entry),
                    None => by_source.push((instrument.provider, vec![entry])),
                }
            }
            groups.extend(
                by_source.into_iter().map(|(source, entries)| (source.name().into(), entries)),
            );
        }
        self.groups = groups;
    }

    fn entry(&self, index: IndexPath) -> Option<&Entry> {
        self.groups.get(index.section)?.1.get(index.row)
    }

    fn confirm(&mut self, index: IndexPath, new_window: bool, window: &mut Window) {
        let Some(entry) = self.entry(index) else { return };
        let route = entry.route();
        let _ = if new_window {
            window::show_new(&self.app, route)
        } else {
            window::show(&self.app, route)
        };
        window.remove_window();
    }

    fn open_in_new_window(
        &mut self,
        _: &actions::OpenInNewWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.state.read(cx).selected_index() {
            self.confirm(index, true, window);
        }
    }

    fn add_to_watchlist(
        &mut self,
        _: &actions::AddToWatchlist,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected =
            self.state.read(cx).selected_index().and_then(|index| self.entry(index).cloned());
        let Some(Entry::Instrument { instrument, .. }) = selected else { return };
        if let Err(error) = api::add_to_watchlist(&self.app, instrument) {
            log::warn!("cannot add to the watchlist: {error}");
        }
        self.regroup();
        cx.notify();
    }

    fn line(&self, instrument: &Instrument, liquidity: Option<f64>, yours: bool) -> Line {
        let name = InstrumentName::of(instrument);
        let quote = self.app.shared().model().quotes.get(&instrument.id()).copied();
        let mut source = vec![instrument.provider.name().to_owned()];
        source.extend(name.venue.clone());
        source.extend(liquidity.map(|value| {
            t!("settings.watchlist.liquidity", value = format::compact(value)).to_owned()
        }));
        Line {
            detail: name.detail.trim().trim_start_matches('/').to_owned(),
            name: name.name,
            source: source.join(" · "),
            price: quote
                .map(|q| format::price(q.last, format::decimals(q.last, instrument.decimals))),
            change: quote
                .and_then(|q| format::change_pct(q.last, q.open))
                .map(|pct| (format::change_signed(pct), format::direction(pct))),
            listed: !yours && self.listed.contains(&instrument.id()),
        }
    }

    fn item(&self, entry: &Entry, yours: bool, palette: Palette) -> CommandItem {
        let tone = move |direction: Direction| match direction {
            Direction::Up => palette.up,
            Direction::Down => palette.down,
            Direction::Flat => palette.muted,
        };
        match entry {
            Entry::Holdings => {
                let portfolio = api::get_portfolio(&self.app);
                let currency = portfolio.valuation.currency;
                let total = portfolio.total.map(|total| {
                    format!("{}{}", currency.symbol(), format::price(total, currency.decimals()))
                });
                let change = portfolio.total.zip(portfolio.change).and_then(|(total, change)| {
                    let pct = format::change_pct(total, total - change)?;
                    Some((format::change_signed(pct), format::direction(pct)))
                });
                CommandItem::new().label(t!("workspace.holdings")).child(move |_, _| {
                    row(
                        div()
                            .size(px(26.))
                            .flex_shrink_0()
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(palette.glow.alpha(0.14))
                            .text_color(palette.glow)
                            .child(Icon::new(IconName::Wallet).size(px(14.)))
                            .into_any_element(),
                        t!("workspace.holdings").to_owned(),
                        String::new(),
                        t!("workspace.holdingsCaption").to_owned(),
                        total.clone(),
                        change.clone().map(|(text, direction)| (text, tone(direction))),
                        false,
                        palette,
                    )
                })
            }
            Entry::Instrument { instrument, liquidity } => {
                let line = self.line(instrument, *liquidity, yours);
                let keywords = [instrument.symbol.clone(), instrument.base.clone()];
                CommandItem::new()
                    .label(format!("{} {}", line.name, line.detail))
                    .keywords(keywords)
                    .child(move |_, _| {
                        row(
                            div().w(px(0.)).into_any_element(),
                            line.name.clone(),
                            line.detail.clone(),
                            line.source.clone(),
                            line.price.clone(),
                            line.change.clone().map(|(text, direction)| (text, tone(direction))),
                            line.listed,
                            palette,
                        )
                    })
            }
        }
    }
}

/// A two-line row in the sidebar's shape.
#[allow(clippy::too_many_arguments)]
fn row(
    leading: gpui_kit::AnyElement,
    name: String,
    detail: String,
    source: String,
    price: Option<String>,
    change: Option<(String, gpui_kit::Hsla)>,
    listed: bool,
    palette: Palette,
) -> gpui_kit::Div {
    div().w_full().py(px(3.)).flex().items_center().gap_2().child(leading).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(6.))
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.foreground)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(palette.muted)
                                    .child(detail),
                            )
                            .when(listed, |name| {
                                name.child(
                                    Tag::secondary().small().child(t!("workspace.watchlist")),
                                )
                            }),
                    )
                    .children(price.map(|price| {
                        ui::tabular(
                            div()
                                .whitespace_nowrap()
                                .text_size(px(14.))
                                .text_color(palette.foreground)
                                .child(price),
                        )
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(11.))
                    .text_color(palette.muted)
                    .child(div().flex_1().min_w_0().truncate().child(source))
                    .children(change.map(|(text, color)| {
                        ui::tabular(div().whitespace_nowrap().text_color(color).child(text))
                    })),
            ),
    )
}

impl Render for SearchWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(&self.app, cx);
        let weak: WeakEntity<Self> = cx.entity().downgrade();
        let query_owner = weak.clone();
        let confirm_owner = weak.clone();
        let full = self.listed.len() >= MAX_INSTRUMENTS;
        let searching = !self.query.trim().is_empty();
        let notes: Vec<String> =
            self.results.as_ref().map(|results| results.notes.clone()).unwrap_or_default();
        let mut command = Command::new(&self.state)
            .bordered(false)
            .filterable(false)
            .aria_label(t!("workspace.search"))
            .placeholder(t!("workspace.searchPlaceholder"))
            // `Command` defaults to the nearly opaque `popover` fill, which
            // would hide the window's translucent glass material.
            .bg(gpui_kit::transparent_black())
            .flex_1()
            .min_h_0()
            .w_full()
            .max_h(px(HEIGHT))
            .on_query(move |query, window, cx| {
                let query = query.to_owned();
                let _ = query_owner.update(cx, |search, cx| search.search(query, window, cx));
            })
            .on_confirm(move |index, window, cx| {
                let _ = confirm_owner.update(cx, |search, _| search.confirm(index, false, window));
            })
            .on_cancel(|window, _| window.remove_window())
            .empty(move |_, _, _| {
                div().py_8().flex().justify_center().text_color(palette.muted).child(if searching {
                    t!("workspace.noResults")
                } else {
                    t!("workspace.searchHint")
                })
            })
            .footer(move |_, _, _| {
                let hint = |key: &'static str, label: &'static str| {
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().text_color(palette.foreground).child(key))
                        .child(label)
                };
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(palette.border)
                    .text_size(px(11.))
                    .text_color(palette.muted)
                    .child(hint("↵", t!("workspace.hintOpen")))
                    .child(hint(
                        if cfg!(target_os = "macos") { "⌘↵" } else { "Ctrl ↵" },
                        t!("workspace.hintNewWindow"),
                    ))
                    .when(!full, |row| {
                        row.child(hint(
                            if cfg!(target_os = "macos") { "⌥↵" } else { "Alt ↵" },
                            t!("workspace.hintAdd"),
                        ))
                    })
                    .children(
                        notes
                            .first()
                            .cloned()
                            .map(|note| div().flex_1().min_w_0().truncate().child(note)),
                    )
            });
        for (index, (label, entries)) in self.groups.iter().enumerate() {
            let yours = index == 0 && self.yours;
            command = command.group(
                CommandGroup::new()
                    .label(label.clone())
                    .items(entries.iter().map(|entry| self.item(entry, yours, palette))),
            );
        }
        div()
            .key_context("SearchWindow")
            .on_action(cx.listener(Self::open_in_new_window))
            .on_action(cx.listener(Self::add_to_watchlist))
            .size_full()
            .flex()
            .flex_col()
            .pt_1()
            .bg(ui::theme::glass(cx))
            .text_color(palette.foreground)
            .child(command)
    }
}
