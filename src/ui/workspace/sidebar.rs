//! The workspace's sidebar: the holdings, the watchlist with live prices, and
//! the Tonghuashun watchlist while signed in. A row opens what it names; the
//! watchlist reorders by dragging and edits through each row's menu.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AppContext as _, ClickEvent, Context, Entity,
    EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement as _, Styled, Task, Window,
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
        scroll::ScrollableElement as _,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    api,
    app::{App, Topic},
    format::{self, Direction},
    model::{Instrument, MAX_INSTRUMENTS, Session},
    portfolio::Portfolio,
    ui::{self, theme::Palette},
    window::Route,
};

pub const WIDTH: f32 = 236.;

/// What a click in the sidebar asks the workspace for.
pub enum SidebarEvent {
    Open(Route),
    OpenNew(Route),
    Search,
}

/// Which row stands for the workspace's route.
#[derive(Clone, PartialEq, Eq)]
pub enum Selected {
    Portfolio,
    Instrument(String),
}

impl Selected {
    pub fn of(route: &Route) -> Self {
        match route {
            Route::Portfolio => Self::Portfolio,
            Route::Instrument(instrument) => Self::Instrument(instrument.id()),
        }
    }
}

/// One instrument row, laid out ahead of rendering.
#[derive(Clone)]
struct Row {
    instrument: Instrument,
    id: String,
    name: String,
    detail: String,
    price: String,
    change: Option<(String, Direction)>,
    session: Option<&'static str>,
    /// The price may be old: its feed reconnects or waits for credentials.
    stale: bool,
    pinned: bool,
    /// An alert of it waits for its price.
    alerted: bool,
}

/// The holdings row: the total in the display currency and how it moved.
struct Holdings {
    total: Option<String>,
    change: Option<(String, Direction)>,
    any: bool,
}

/// A watchlist row being dragged.
#[derive(Clone)]
struct DraggedRow {
    id: String,
    name: String,
}

struct DragPreview {
    name: String,
    palette: Palette,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .px_3()
            .py_1()
            .rounded(px(8.))
            .border_1()
            .border_color(p.border)
            .bg(p.popover)
            .shadow_md()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.foreground)
            .child(self.name.clone())
    }
}

pub struct Sidebar {
    app: App,
    selected: Option<Selected>,
    rows: Vec<Row>,
    synced: Vec<(Option<String>, Vec<Row>)>,
    synced_open: bool,
    holdings: Holdings,
    caption: String,
    /// Each price's last value and how many times it moved, so a move
    /// flashes once in its direction.
    ticks: HashMap<String, (f64, u32, bool)>,
    _observers: Vec<Task<()>>,
}

impl EventEmitter<SidebarEvent> for Sidebar {}

impl Sidebar {
    pub fn new(app: App, cx: &mut Context<Self>) -> Self {
        let observers = vec![
            ui::observe(&app, Topic::Quotes, cx, |this, _| this.refresh_rows()),
            ui::observe(&app, Topic::Settings, cx, |this, _| this.refresh_rows()),
            ui::observe(&app, Topic::Ths, cx, |this, _| this.refresh_rows()),
            ui::observe(&app, Topic::Alerts, cx, |this, _| this.refresh_rows()),
            ui::observe(&app, Topic::Locale, cx, |this, _| {
                this.refresh_rows();
                this.refresh_holdings();
            }),
            ui::observe(&app, Topic::Portfolio, cx, |this, _| this.refresh_holdings()),
        ];
        let mut sidebar = Self {
            app,
            selected: None,
            rows: Vec::new(),
            synced: Vec::new(),
            synced_open: true,
            holdings: Holdings { total: None, change: None, any: false },
            caption: String::new(),
            ticks: HashMap::new(),
            _observers: observers,
        };
        sidebar.refresh_rows();
        sidebar.refresh_holdings();
        sidebar
    }

    pub fn select(&mut self, selected: Selected, cx: &mut Context<Self>) {
        if self.selected.as_ref() != Some(&selected) {
            self.selected = Some(selected);
            cx.notify();
        }
    }

    /// The route `delta` rows away from the selected one, in the order the
    /// sidebar lists them.
    pub fn step(&self, delta: isize) -> Option<Route> {
        let mut order = vec![Route::Portfolio];
        order.extend(self.rows.iter().map(|row| Route::Instrument(row.instrument.clone())));
        if self.synced_open {
            for (_, rows) in &self.synced {
                order.extend(rows.iter().map(|row| Route::Instrument(row.instrument.clone())));
            }
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|selected| order.iter().position(|route| Selected::of(route) == *selected))
            .unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, order.len() as isize - 1);
        (next != current).then(|| order.swap_remove(next as usize))
    }

    /// The watchlist entry at `index` (from 0), for the number shortcuts.
    pub fn watchlist_route(&self, index: usize) -> Option<Route> {
        self.rows.get(index).map(|row| Route::Instrument(row.instrument.clone()))
    }

    fn refresh_rows(&mut self) {
        let alerted: std::collections::HashSet<String> = api::get_alerts(&self.app)
            .unwrap_or_default()
            .into_iter()
            .filter(|alert| alert.triggered.is_none())
            .map(|alert| alert.instrument.id())
            .collect();
        let shared = self.app.shared();
        let model = shared.model();
        let row = |instrument: &Instrument| {
            let quote = model.quotes.get(&instrument.id());
            let (name, detail) = instrument.row_label();
            let feed = model.feeds.get(&instrument.provider);
            Row {
                id: instrument.id(),
                name,
                detail: detail.trim().trim_start_matches('/').to_owned(),
                price: quote.map_or_else(
                    || "—".to_owned(),
                    |q| format::price(q.last, format::decimals(q.last, instrument.decimals)),
                ),
                change: quote
                    .and_then(|q| format::change_pct(q.last, q.open))
                    .map(|pct| (format::change_signed(pct), format::direction(pct))),
                session: quote.and_then(|q| q.session).map(Session::label),
                stale: quote.is_some()
                    && (feed.is_some_and(|feed| feed.stale)
                        || model.quote_predates_feed(&instrument.id(), instrument.provider)),
                pinned: instrument.pinned && !model.settings.holdings_in_bar,
                alerted: alerted.contains(&instrument.id()),
                instrument: instrument.clone(),
            }
        };
        self.rows = model.settings.watchlist.iter().map(row).collect();
        self.synced = model.synced.as_ref().map_or_else(Vec::new, |synced| {
            std::iter::once((None, synced.instruments.iter().map(row).collect::<Vec<_>>()))
                .chain(synced.groups.iter().map(|group| {
                    (Some(group.name.clone()), group.instruments.iter().map(row).collect())
                }))
                .filter(|(_, rows)| !rows.is_empty())
                .collect()
        });
        self.caption = crate::bar::caption(&model);
        for (id, quote) in &model.quotes {
            match self.ticks.get_mut(id) {
                Some((last, count, up)) if *last != quote.last => {
                    *up = quote.last > *last;
                    *last = quote.last;
                    *count = count.wrapping_add(1);
                }
                Some(_) => {}
                None => {
                    self.ticks.insert(id.clone(), (quote.last, 0, true));
                }
            }
        }
    }

    fn refresh_holdings(&mut self) {
        let portfolio: Arc<Portfolio> = Arc::new(api::get_portfolio(&self.app));
        let decimals = portfolio.valuation.currency.decimals();
        let symbol = portfolio.valuation.currency.symbol();
        self.holdings = Holdings {
            total: portfolio
                .total
                .map(|total| format!("{symbol}{}", format::price(total, decimals))),
            change: portfolio.total.zip(portfolio.change).and_then(|(total, change)| {
                let pct = format::change_pct(total, total - change)?;
                Some((format::change_signed(pct), format::direction(pct)))
            }),
            any: !portfolio.accounts.is_empty() || !portfolio.manual_holdings.is_empty(),
        };
    }

    fn open(&mut self, route: Route, event: &ClickEvent, cx: &mut Context<Self>) {
        let new_window = event.modifiers().secondary(cx);
        cx.emit(if new_window { SidebarEvent::OpenNew(route) } else { SidebarEvent::Open(route) });
    }

    fn row_menu(
        app: &App,
        row: &Row,
        listed: bool,
        sidebar: Entity<Self>,
        menu: PopupMenu,
    ) -> PopupMenu {
        let instrument = row.instrument.clone();
        let id = row.id.clone();
        let new_window = {
            let sidebar = sidebar.clone();
            let instrument = instrument.clone();
            PopupMenuItem::new(t!("workspace.openInNewWindow")).icon(IconName::AppWindow).on_click(
                move |_, _, cx| {
                    sidebar.update(cx, |_, cx| {
                        cx.emit(SidebarEvent::OpenNew(Route::Instrument(instrument.clone())))
                    })
                },
            )
        };
        let menu = menu.item(new_window).separator();
        if !listed {
            let app = app.clone();
            return menu.item(
                PopupMenuItem::new(t!("workspace.addToWatchlist")).icon(IconName::Plus).on_click(
                    move |_, _, _| {
                        if let Err(error) = api::add_to_watchlist(&app, instrument.clone()) {
                            log::warn!("cannot add to the watchlist: {error}");
                        }
                    },
                ),
            );
        }
        let pin = {
            let app = app.clone();
            let id = id.clone();
            PopupMenuItem::new(t!("workspace.showInBar"))
                .icon(IconName::Pin)
                .checked(row.pinned)
                .on_click(move |_, _, _| {
                    if let Err(error) = api::pin(&app, &id) {
                        log::warn!("cannot pin: {error}");
                    }
                })
        };
        let remove = {
            let app = app.clone();
            PopupMenuItem::new(t!("workspace.removeFromWatchlist")).on_click(move |_, _, _| {
                if let Err(error) = api::remove_from_watchlist(&app, &id) {
                    log::warn!("cannot remove from the watchlist: {error}");
                }
            })
        };
        menu.item(pin).separator().item(remove)
    }

    fn render_row(
        &self,
        row: &Row,
        index: Option<usize>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.selected.as_ref() == Some(&Selected::Instrument(row.id.clone()));
        let route = Route::Instrument(row.instrument.clone());
        let (change_text, change_color) = match &row.change {
            Some((text, direction)) => (text.clone(), direction_color(*direction, palette)),
            None => (String::new(), palette.muted),
        };
        let price_color = if row.stale { palette.faint } else { palette.foreground };
        let tick = self.ticks.get(&row.id).copied();
        let price = ui::tabular(div().whitespace_nowrap().child(row.price.clone()));
        let price: AnyElement = match tick {
            Some((_, count, up)) if count > 0 && !row.stale && !cx.reduce_motion() => {
                let flash = if up { palette.up } else { palette.down };
                price
                    .with_animation(
                        SharedString::from(format!("tick-{}-{count}", row.id)),
                        Animation::new(Duration::from_millis(900)).with_easing(ui::ease_out),
                        move |price, t| {
                            price.text_color(ui::mix_color(flash, price_color, f64::from(t)))
                        },
                    )
                    .into_any_element()
            }
            _ => price.text_color(price_color).into_any_element(),
        };
        let sidebar = cx.entity();
        let app = self.app.clone();
        let menu_row = row.clone();
        let listed = index.is_some();
        let element = div()
            .id(SharedString::from(format!("row-{}", row.id)))
            .mx_2()
            .px_2()
            .py(px(5.))
            .rounded(px(8.))
            .flex()
            .flex_col()
            .gap(px(1.))
            .when(selected, |row| row.bg(palette.fill_strong))
            .when(!selected, |row| row.hover(move |row| row.bg(palette.fill)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(row.name.clone()),
                            )
                            .when(row.pinned, |name| {
                                name.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_color(palette.faint)
                                        .child(Icon::new(IconName::Pin).size(px(11.))),
                                )
                            })
                            .when(row.alerted, |name| {
                                name.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_color(palette.amber)
                                        .child(Icon::new(IconName::Bell).size(px(11.))),
                                )
                            }),
                    )
                    .child(price),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(11.))
                    .text_color(palette.muted)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(match row.session {
                                Some(session) if !row.detail.is_empty() => {
                                    format!("{} · {session}", row.detail)
                                }
                                Some(session) => session.to_owned(),
                                None => row.detail.clone(),
                            }),
                    )
                    .child(ui::tabular(
                        div().whitespace_nowrap().text_color(change_color).child(change_text),
                    )),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.open(route.clone(), event, cx)
            }))
            .when_some(index, |element, index| {
                let dragged = DraggedRow { id: row.id.clone(), name: row.name.clone() };
                element
                    .on_drag(dragged, move |row, _, _, cx| {
                        cx.new(|_| DragPreview { name: row.name.clone(), palette })
                    })
                    .drag_over::<DraggedRow>(move |style, _, _, _| {
                        style.bg(palette.glow.alpha(0.12))
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedRow, _, _| {
                        this.move_row(&dragged.id, index);
                    }))
            });
        element
            .context_menu(move |menu, _, _| {
                Self::row_menu(&app, &menu_row, listed, sidebar.clone(), menu)
            })
            .into_any_element()
    }

    /// Drops `id` onto the row now at `target`: it takes that row's place,
    /// whichever way it came from.
    fn move_row(&self, id: &str, target: usize) {
        if let Err(error) = api::move_in_watchlist(&self.app, id, target) {
            log::warn!("cannot reorder the watchlist: {error}");
        }
    }

    fn render_holdings(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selected.as_ref() == Some(&Selected::Portfolio);
        let (change, color) = match &self.holdings.change {
            Some((text, direction)) => (text.clone(), direction_color(*direction, palette)),
            None => (String::new(), palette.muted),
        };
        div()
            .id("row-portfolio")
            .mx_2()
            .px_2()
            .py(px(6.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_2()
            .when(selected, |row| row.bg(palette.fill_strong))
            .when(!selected, |row| row.hover(move |row| row.bg(palette.fill)))
            .child(
                div()
                    .size(px(26.))
                    .flex_shrink_0()
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(palette.glow.alpha(0.14))
                    .text_color(palette.glow)
                    .child(Icon::new(IconName::Wallet).size(px(14.))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(13.))
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .whitespace_nowrap()
                                    .child(t!("workspace.holdings")),
                            )
                            .children(
                                self.holdings.total.clone().map(|total| {
                                    ui::tabular(div().whitespace_nowrap().child(total))
                                }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(11.))
                            .text_color(palette.muted)
                            .child(div().flex_1().min_w_0().whitespace_nowrap().child(
                                if self.holdings.any {
                                    t!("workspace.holdingsCaption")
                                } else {
                                    t!("workspace.holdingsEmpty")
                                },
                            ))
                            .child(ui::tabular(
                                div().whitespace_nowrap().text_color(color).child(change),
                            )),
                    ),
            )
            .on_click(
                cx.listener(|this, event: &ClickEvent, _, cx| {
                    this.open(Route::Portfolio, event, cx)
                }),
            )
    }
}

fn direction_color(direction: Direction, palette: Palette) -> gpui_kit::Hsla {
    match direction {
        Direction::Up => palette.up,
        Direction::Down => palette.down,
        Direction::Flat => palette.muted,
    }
}

fn section_header(label: impl Into<SharedString>, palette: Palette) -> gpui_kit::Div {
    div()
        .h(px(28.))
        .mt_3()
        .px_4()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.muted)
        .child(div().flex_1().whitespace_nowrap().child(label.into()))
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(&self.app, cx);
        let search_key = gpui_kit::component::kbd::Kbd::binding_for_action(
            &super::actions::Search,
            Some("Workspace"),
            window,
        );
        let search = div()
            .id("sidebar-search")
            .mx_2()
            .h(px(30.))
            .px_2()
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_2()
            .bg(palette.fill)
            .text_size(px(13.))
            .text_color(palette.muted)
            .hover(move |row| row.bg(palette.fill_strong))
            .child(Icon::new(IconName::Search).size(px(14.)))
            .child(div().flex_1().whitespace_nowrap().child(t!("workspace.search")))
            .children(search_key.map(|key| key.appearance(false)))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::Search)));

        let count = self.rows.len();
        let full = count >= MAX_INSTRUMENTS;
        let add = Button::new("watchlist-add")
            .ghost()
            .xsmall()
            .icon(IconName::Plus)
            .disabled(full)
            .tooltip(if full {
                t!("error.watchlistFull", max = MAX_INSTRUMENTS)
            } else {
                t!("workspace.addInstrument").to_owned()
            })
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::Search)));
        let watchlist_header = section_header(t!("workspace.watchlist"), palette)
            .child(ui::tabular(div().child(format!("{count}/{MAX_INSTRUMENTS}"))))
            .child(add);

        let mut list = div()
            .id("sidebar-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .flex()
            .flex_col()
            .pb_2()
            .child(self.render_holdings(palette, cx))
            .child(watchlist_header);
        if self.rows.is_empty() {
            list = list.child(
                div()
                    .mx_4()
                    .py_2()
                    .text_size(px(12.))
                    .text_color(palette.muted)
                    .whitespace_normal()
                    .child(t!("workspace.watchlistEmpty")),
            );
        }
        let rows: Vec<AnyElement> = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| self.render_row(row, Some(index), palette, cx))
            .collect();
        list = list.children(rows).child(
            // Dropping below the last row puts an entry at the end.
            div()
                .id("watchlist-end")
                .mx_2()
                .h(px(10.))
                .rounded(px(4.))
                .drag_over::<DraggedRow>(move |style, _, _, _| style.bg(palette.glow.alpha(0.12)))
                .on_drop(cx.listener(move |this, dragged: &DraggedRow, _, _| {
                    this.move_row(&dragged.id, count);
                })),
        );
        if !self.synced.is_empty() {
            let open = self.synced_open;
            list = list.child(
                section_header(t!("tray.thsWatchlist"), palette)
                    .id("synced-toggle")
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(px(12.)),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.synced_open = !this.synced_open;
                        cx.notify();
                    })),
            );
            if open {
                let groups: Vec<AnyElement> = self
                    .synced
                    .iter()
                    .flat_map(|(name, rows)| {
                        let label = name.clone().map(|name| {
                            div()
                                .px_4()
                                .pt_2()
                                .pb_1()
                                .text_size(px(11.))
                                .text_color(palette.faint)
                                .child(name)
                                .into_any_element()
                        });
                        let rows: Vec<AnyElement> = rows
                            .iter()
                            .map(|row| self.render_row(row, None, palette, cx))
                            .collect();
                        label.into_iter().chain(rows)
                    })
                    .collect();
                list = list.children(groups);
            }
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .pt_1()
            .text_color(palette.foreground)
            .child(search)
            .child(div().h_2())
            .child(list)
            .child(
                div()
                    .px_2()
                    .py_1()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_t_1()
                    .border_color(palette.border)
                    .text_size(px(11.))
                    .text_color(palette.muted)
                    .child(div().flex_1().min_w_0().flex().items_center().gap_2().px_2().when(
                        !self.caption.is_empty(),
                        |status| {
                            status
                                .child(ui::widgets::status_dot(ui::widgets::Status::Busy, palette))
                                .child(
                                    div().flex_1().min_w_0().truncate().child(self.caption.clone()),
                                )
                        },
                    ))
                    .child({
                        let app = self.app.clone();
                        Button::new("open-settings")
                            .ghost()
                            .small()
                            .icon(IconName::Settings)
                            .accessibility_label(t!("tray.settings"))
                            .tooltip(t!("tray.settings"))
                            .on_click(move |_, _, _| {
                                let _ = crate::window::open_settings(&app);
                            })
                    }),
            )
    }
}
