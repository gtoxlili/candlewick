//! The search palette (⌘K): every source at once, by code or name. An empty
//! query lists the holdings and the watchlist, so it doubles as a switcher.
//! A result opens in the window, in a new window, or joins the watchlist,
//! whether or not it is on the watchlist already.

use std::{collections::HashSet, time::Duration};

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _,
    IntoElement, KeyBinding, ParentElement, Render, SharedString, Styled, Task, WeakEntity, Window,
    component::{
        IndexPath, Sizable as _, WindowExt as _,
        command::{Command, CommandGroup, CommandItem, CommandState},
        kbd::Kbd,
        tag::Tag,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    api,
    app::App,
    market::{Candidate, ProviderId, Search},
    model::{Instrument, MAX_INSTRUMENTS},
    ui::{self, chart::header::InstrumentName, theme::Palette},
    window::Route,
};

pub enum PaletteEvent {
    Open(Route),
    OpenNew(Route),
}

mod actions {
    gpui_kit::actions!(palette, [OpenInNewWindow, AddToWatchlist]);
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

pub struct SearchPalette {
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
    open: bool,
}

impl EventEmitter<PaletteEvent> for SearchPalette {}

impl SearchPalette {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        if !cx.has_global::<KeysBound>() {
            cx.set_global(KeysBound);
            cx.bind_keys([
                KeyBinding::new(primary!("enter"), actions::OpenInNewWindow, Some("SearchPalette")),
                KeyBinding::new("alt-enter", actions::AddToWatchlist, Some("SearchPalette")),
            ]);
        }
        let state = cx.new(|cx| CommandState::new(window, cx));
        let mut palette = Self {
            app,
            state,
            query: String::new(),
            results: None,
            generation: 0,
            task: None,
            groups: Vec::new(),
            yours: false,
            listed: HashSet::new(),
            open: false,
        };
        palette.regroup();
        palette
    }

    /// Opens the palette over the window, with an empty query.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open && window.has_active_dialog(cx) {
            self.state.update(cx, |state, cx| state.focus(window, cx));
            return;
        }
        self.open = true;
        self.query.clear();
        self.results = None;
        self.state.update(cx, |state, cx| state.set_query("", window, cx));
        self.regroup();
        let palette = cx.entity();
        let closed = cx.entity().downgrade();
        let app = self.app.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let palette = palette.clone();
            let closed = closed.clone();
            dialog
                .entrance(gpui_kit::component::dialog::DialogEntrance::Fade)
                .w(px(600.))
                .bg(Palette::current(&app, cx).popover.alpha(1.))
                .p_0()
                .margin_top(px(96.))
                .close_button(false)
                .on_close(move |_, _, cx| {
                    let _ = closed.update(cx, |palette, _| {
                        palette.open = false;
                        palette.task = None;
                    });
                })
                .content(move |content, _, _| content.child(palette.clone()))
        });
        let state = self.state.clone();
        window.defer(cx, move |window, cx| state.update(cx, |state, cx| state.focus(window, cx)));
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
        self.task = Some(cx.spawn_in(window, async move |palette, cx| {
            timer.await;
            let io = app.clone();
            let found =
                ui::run(&app, async move { api::search_instruments(&io, query).await }).await;
            let _ = palette.update_in(cx, |palette, window, cx| {
                if palette.generation != generation {
                    return;
                }
                palette.results = Some(found.unwrap_or_default());
                palette.state.update(cx, |state, cx| state.set_loading(false, window, cx));
                palette.regroup();
                cx.notify();
            });
        }));
    }

    /// Lays the entries out in the order the palette shows them: what the
    /// user has first, then each source's results.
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
        let mut yours: Vec<Entry> = Vec::new();
        if query.is_empty() || t!("workspace.holdings").to_lowercase().contains(&query) {
            yours.push(Entry::Holdings);
        }
        for instrument in model.settings.watchlist.iter().filter(|i| matches(i)) {
            seen.insert(instrument.id());
            yours.push(Entry::Instrument { instrument: instrument.clone(), liquidity: None });
        }
        self.yours = !yours.is_empty();
        if self.yours {
            groups.push((t!("workspace.yours").into(), yours));
        }
        drop(model);
        if let Some(results) = &self.results {
            let mut by_source: Vec<(ProviderId, Vec<Entry>)> = Vec::new();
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

    fn selected(&self, cx: &gpui_kit::App) -> Option<Entry> {
        self.state.read(cx).selected_index().and_then(|index| self.entry(index).cloned())
    }

    fn confirm(
        &mut self,
        index: IndexPath,
        new_window: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.entry(index).cloned() else { return };
        window.close_dialog(cx);
        let route = entry.route();
        cx.emit(if new_window { PaletteEvent::OpenNew(route) } else { PaletteEvent::Open(route) });
    }

    fn open_in_new_window(
        &mut self,
        _: &actions::OpenInNewWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.state.read(cx).selected_index() {
            self.confirm(index, true, window, cx);
        }
    }

    fn add_to_watchlist(
        &mut self,
        _: &actions::AddToWatchlist,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Entry::Instrument { instrument, .. }) = self.selected(cx) else { return };
        match api::add_to_watchlist(&self.app, instrument) {
            Ok(_) => {
                self.regroup();
                cx.notify();
            }
            Err(error) => {
                use gpui_kit::component::notification::Notification;
                window.push_notification(Notification::error(error.to_string()), cx);
            }
        }
    }

    fn item(&self, entry: &Entry, yours: bool, palette: Palette) -> CommandItem {
        match entry {
            Entry::Holdings => {
                CommandItem::new().label(t!("workspace.holdings")).child(move |_, _| {
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Wallet)
                                .size(px(14.))
                                .text_color(palette.glow),
                        )
                        .child(
                            div().font_weight(FontWeight::MEDIUM).child(t!("workspace.holdings")),
                        )
                })
            }
            Entry::Instrument { instrument, liquidity } => {
                let name = InstrumentName::of(instrument);
                let listed = !yours && self.listed.contains(&instrument.id());
                let label = format!("{}{}", name.name, name.detail);
                let liquidity = liquidity.map(|value| {
                    t!("settings.watchlist.liquidity", value = crate::format::compact(value))
                });
                let quote = self.app.shared().model().quotes.get(&instrument.id()).copied();
                let price = quote.map(|quote| {
                    crate::format::price(
                        quote.last,
                        crate::format::decimals(quote.last, instrument.decimals),
                    )
                });
                CommandItem::new().label(label).child(move |_, _| {
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .when(!name.detail.starts_with('/'), |name| name.gap(px(6.)))
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .whitespace_nowrap()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(name.name.clone()),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .text_color(palette.muted)
                                        .child(name.detail.trim().to_owned()),
                                )
                                .children(
                                    name.venue
                                        .clone()
                                        .map(|venue| Tag::secondary().small().child(venue)),
                                ),
                        )
                        .children(liquidity.clone().map(|liquidity| {
                            div().text_size(px(12.)).text_color(palette.muted).child(liquidity)
                        }))
                        .children(price.clone().map(|price| {
                            ui::tabular(
                                div().text_size(px(12.)).text_color(palette.muted).child(price),
                            )
                        }))
                        .when(listed, |row| {
                            row.child(
                                gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Check)
                                    .size(px(13.))
                                    .text_color(palette.glow),
                            )
                        })
                })
            }
        }
    }
}

struct KeysBound;
impl gpui_kit::Global for KeysBound {}

impl Render for SearchPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(&self.app, cx);
        let weak: WeakEntity<Self> = cx.entity().downgrade();
        let query_owner = weak.clone();
        let confirm_owner = weak.clone();
        let full = self.listed.len() >= MAX_INSTRUMENTS;
        let groups = self.groups.iter().enumerate().map(|(index, (label, entries))| {
            let yours = index == 0 && self.yours;
            CommandGroup::new()
                .label(label.clone())
                .items(entries.iter().map(|entry| self.item(entry, yours, palette)))
        });
        let notes: Vec<String> =
            self.results.as_ref().map(|results| results.notes.clone()).unwrap_or_default();
        let searching = !self.query.trim().is_empty();
        let hint = |keys: &'static str, label: &'static str| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .children(gpui_kit::Keystroke::parse(keys).ok().map(|key| Kbd::new(key).outline()))
                .child(label)
        };
        let _ = window;
        let mut command = Command::new(&self.state)
            .bordered(false)
            .filterable(false)
            .placeholder(t!("workspace.searchPlaceholder"))
            .max_h(px(400.))
            .on_query(move |query, window, cx| {
                let query = query.to_owned();
                let _ = query_owner.update(cx, |palette, cx| palette.search(query, window, cx));
            })
            .on_confirm(move |index, window, cx| {
                let _ = confirm_owner
                    .update(cx, |palette, cx| palette.confirm(index, false, window, cx));
            })
            .empty(move |_, _, _| {
                div().py_6().flex().justify_center().text_color(palette.muted).child(if searching {
                    t!("workspace.noResults")
                } else {
                    t!("workspace.searchHint")
                })
            })
            .footer(move |_, _, _| {
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(palette.border)
                    .text_size(px(11.))
                    .text_color(palette.muted)
                    .child(hint("enter", t!("workspace.hintOpen")))
                    .child(hint(primary!("enter"), t!("workspace.hintNewWindow")))
                    .when(!full, |row| row.child(hint("alt-enter", t!("workspace.hintAdd"))))
                    .children(notes.first().cloned().map(|note| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_ellipsis()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(note)
                    }))
            });
        for group in groups {
            command = command.group(group);
        }
        div()
            .key_context("SearchPalette")
            .on_action(cx.listener(Self::open_in_new_window))
            .on_action(cx.listener(Self::add_to_watchlist))
            .child(command)
    }
}
