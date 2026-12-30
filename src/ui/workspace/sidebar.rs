//! Holdings and the live watchlist. Drag to reorder, right-click to edit.

use std::{collections::HashMap, time::Duration};

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AppContext as _, ClickEvent, Context, Entity,
    EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled, Subscription, Task, TestSupportExt as _,
    Window,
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
    model::MAX_INSTRUMENTS,
    ui::{
        self,
        study::{self, Selection},
        theme::Palette,
        watch::{self, Row, Watch},
    },
    window::Route,
};

pub const WIDTH: f32 = 244.;

/// What a click in the sidebar asks the workspace for.
pub enum SidebarEvent {
    Open(Route),
    OpenNew(Route),
    Compare(String),
    Controls,
    Search,
}

/// Which row stands for the workspace's route.
#[derive(Clone, PartialEq, Eq)]
pub enum Selected {
    Alerts,
    Market,
    Comparison,
    Portfolio,
    Instrument(String),
}

impl Selected {
    pub fn of(route: &Route) -> Self {
        match route {
            Route::Portfolio | Route::Holding(_) | Route::Changes(_) | Route::Trial(_) => {
                Self::Portfolio
            }
            Route::Market | Route::Recap(_) | Route::Hours(_) => Self::Market,
            Route::Comparison => Self::Comparison,
            Route::Alerts => Self::Alerts,
            Route::Instrument(instrument, _) => Self::Instrument(instrument.id()),
        }
    }
}

/// The holdings row: the total in the display currency and how it moved.
struct Holdings {
    total: Option<String>,
    change: Option<(String, Direction)>,
    caption: String,
    warning: bool,
}

/// A watchlist row being dragged.
#[derive(Clone)]
pub(crate) struct DraggedRow {
    pub id: String,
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
    watch: Watch,
    selection: Entity<Selection>,
    _selection: Subscription,
    holdings: Holdings,
    /// Each price's last value and how many times it moved, so a move
    /// flashes once in its direction.
    ticks: HashMap<String, (f64, u32, bool)>,
    readings: Option<[Subscription; 2]>,
    _observers: Vec<Task<()>>,
}

impl EventEmitter<SidebarEvent> for Sidebar {}

impl Sidebar {
    pub fn new(
        app: App,
        selection: Entity<Selection>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observers = vec![
            ui::observe(&app, Topic::Settings, cx, |this, cx| {
                this.refresh_rows();
                this.refresh_holdings();
                this.selection.update(cx, |sel, cx| sel.reconcile(&this.watch, cx));
            }),
            ui::observe(&app, Topic::Alerts, cx, |this, _| this.refresh_rows()),
            ui::observe(&app, Topic::Locale, cx, |this, _| {
                this.refresh_rows();
                this.refresh_holdings();
            }),
        ];
        let mut sidebar = Self {
            watch: Watch::read(&app),
            _selection: cx.observe(&selection, |_, _, cx| cx.notify()),
            selection,
            app,
            selected: None,
            holdings: Holdings {
                total: None,
                change: None,
                caption: String::new(),
                warning: false,
            },
            ticks: HashMap::new(),
            readings: None,
            _observers: observers,
        };
        sidebar.present(true, w, cx);
        sidebar
    }

    pub fn present(&mut self, open: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.readings = open.then(|| {
            [
                ui::while_visible(&self.app, Topic::Quotes, w, cx, |this, cx| {
                    this.refresh_rows();
                    cx.notify();
                }),
                ui::while_visible(&self.app, Topic::Portfolio, w, cx, |this, cx| {
                    this.refresh_holdings();
                    cx.notify();
                }),
            ]
        });
        if open {
            self.refresh_rows();
            self.refresh_holdings();
            cx.notify();
        }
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
        let market = if self.selected == Some(Selected::Comparison) {
            Route::Comparison
        } else {
            Route::Market
        };
        let mut order = vec![market, Route::Portfolio, Route::Alerts];
        order.extend(self.watch.rows.iter().map(|row| Route::chart(row.instrument.clone())));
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
        self.watch.rows.get(index).map(|row| Route::chart(row.instrument.clone()))
    }

    fn refresh_rows(&mut self) {
        self.watch = Watch::read(&self.app);
        self.ticks.retain(|id, _| self.watch.rows.iter().any(|row| &row.id == id));
        for row in &self.watch.rows {
            let Some(quote) = row.quote else { continue };
            let state = self.ticks.entry(row.id.clone()).or_insert((quote.last, 0, true));
            if state.0 != quote.last {
                state.2 = quote.last > state.0;
                state.0 = quote.last;
                state.1 = state.1.wrapping_add(1);
            }
        }
    }

    fn refresh_holdings(&mut self) {
        let model = self.app.shared().model();
        if model.settings.cover_balances {
            self.holdings = Holdings {
                total: None,
                change: None,
                caption: t!("watch.shielded").into(),
                warning: false,
            };
            return;
        }
        let portfolio = model.portfolio();
        let decimals = portfolio.valuation.currency.decimals();
        let unit = portfolio.valuation.currency.code();
        let any = !portfolio.accounts.is_empty() || !portfolio.manual_holdings.is_empty();
        let status = crate::bar::Indicator::portfolio(&model, &portfolio);
        let warning = status.note.is_some() && any;
        let caption = if !any {
            if crate::app::PREVIEW {
                t!("holdings.manual.title")
            } else {
                t!("workspace.holdingsEmpty")
            }
            .to_owned()
        } else if portfolio.partial && portfolio.total.is_some() {
            format!("{}   ·   {unit}", t!("watch.subtotal"))
        } else if warning {
            status.note.unwrap_or_default()
        } else {
            format!("{}   ·   {unit}", t!("workspace.holdingsCaption"))
        };
        self.holdings = Holdings {
            total: portfolio.total.map(|total| format::measured_value(total, decimals)),
            change: portfolio
                .movement()
                .pct
                .map(|pct| (format::change_signed(pct), format::direction(pct))),
            caption,
            warning,
        };
    }

    fn open(&mut self, route: Route, event: &ClickEvent, cx: &mut Context<Self>) {
        let new_window = event.modifiers().secondary(cx);
        cx.emit(if new_window { SidebarEvent::OpenNew(route) } else { SidebarEvent::Open(route) });
    }

    fn row_menu(app: &App, row: &Row, sidebar: Entity<Self>, menu: PopupMenu) -> PopupMenu {
        let id = row.id.clone();
        let new_window = {
            let sidebar = sidebar.clone();
            let instrument = row.instrument.clone();
            PopupMenuItem::new(t!("workspace.openInNewWindow")).icon(IconName::AppWindow).on_click(
                move |_, _, cx| {
                    sidebar.update(cx, |_, cx| {
                        cx.emit(SidebarEvent::OpenNew(Route::chart(instrument.clone())))
                    })
                },
            )
        };
        let menu = menu
            .accessibility_label(format!("{} {}", row.name, row.detail))
            .item(new_window)
            .separator();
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
            PopupMenuItem::new(t!("workspace.removeFromWatchlist")).danger().on_click(
                move |_, _, _| {
                    if let Err(error) = api::remove_from_watchlist(&app, &id) {
                        log::warn!("cannot remove from the watchlist: {error}");
                    }
                },
            )
        };
        menu.item(pin).separator().item(remove)
    }

    fn render_row(
        &self,
        row: &Row,
        index: usize,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.selected.as_ref() == Some(&Selected::Instrument(row.id.clone()));
        let route = Route::chart(row.instrument.clone());
        let (change_text, change_color) = (row.change(false), row.color(false, palette));
        let selecting = self.selected == Some(Selected::Comparison);
        let plan = self.selection.read(cx);
        let slot = plan.slot(&row.id);
        let full = slot.is_none() && plan.full();
        let compare = row.id.clone();
        let swatch = slot.map(|i| study::color(i, palette)).unwrap_or(palette.faint);
        let price_color = if row.stale { palette.faint } else { palette.foreground };
        let tick = self.ticks.get(&row.id).copied();
        let price = ui::tabular(div().whitespace_nowrap().child(row.price.clone()));
        let price: AnyElement = match tick {
            Some((_, count, up)) if count > 0 && !row.stale && !cx.reduce_motion() => {
                let flash = if up { palette.up } else { palette.down };
                price
                    .with_animation(
                        SharedString::from(format!("tick-{}-{count}", row.id)),
                        Animation::new(Duration::from_millis(365)).with_easing(ui::ease_out),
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
        let compare_id = row.id.clone();
        let dragged = DraggedRow { id: row.id.clone(), name: row.name.clone() };
        let caption = if row.show_source {
            let source = row.instrument.source_label();
            let detail = if row.stale { t!("watch.old") } else { &row.detail };
            format!("{source} · {detail}")
        } else if row.stale {
            t!("watch.old").into()
        } else if let Some(session) = row.session {
            format!("{} · {session}", row.detail)
        } else if row.detail.is_empty() {
            row.instrument.provider.name().to_owned()
        } else {
            row.detail.clone()
        };
        let chosen = selected || selecting && slot.is_some();
        let glyph = if slot.is_some() {
            t!("study.remove")
        } else if full {
            t!("study.full")
        } else {
            t!("study.add")
        };
        div()
            .id(SharedString::from(format!("row-{}", row.id)))
            .when(window.is_a11y_active(), |s| {
                s.role(Role::Button)
                    .aria_label(format!(
                        "{}  {}",
                        row.instrument.pair_label(),
                        row.instrument.provider.name()
                    ))
                    .aria_selected(selected)
                    .aria_value(format!("{} {}  {change_text}", row.price, row.instrument.quote))
                    .aria_description(format!("{caption}, {}", row.stamp()))
            })
            .test_support()
            .mx(px(8.))
            .px(px(9.))
            .h(px(54.))
            .flex_shrink_0()
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap(px(7.))
            .cursor_pointer()
            .when(chosen, |r| {
                r.bg(ui::optics::gradient(
                    90.,
                    if selecting { swatch.alpha(0.122) } else { palette.glow.alpha(0.13) },
                    palette.fill.opacity(0.38),
                ))
            })
            .hover(move |r| r.bg(palette.fill_strong))
            .when(selecting, |r| {
                r.child(
                    div()
                        .id(("slot", index))
                        .role(Role::Button)
                        .aria_label(format!("{glyph}  {}", row.name))
                        .aria_disabled(full)
                        .aria_toggled(slot.is_some().into())
                        .test_support()
                        .size(px(19.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(if slot.is_some() {
                            swatch.opacity(0.6)
                        } else {
                            palette.input
                        })
                        .bg(swatch.alpha(0.075))
                        .text_color(swatch)
                        .when_some(slot, |r, i| {
                            r.child(div().text_size(px(10.)).child(format!("{}", i + 1)))
                        })
                        .when(slot.is_none(), |r| r.child(Icon::new(IconName::Plus).size(px(11.))))
                        .tooltip(move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(glyph).build(w, cx)
                        })
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            if !full {
                                cx.emit(SidebarEvent::Compare(compare.clone()));
                            }
                        })),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(row.name.clone()),
                            )
                            .when(row.pinned, |r| {
                                r.child(
                                    Icon::new(IconName::Pin)
                                        .size(px(10.))
                                        .text_color(palette.faint),
                                )
                            })
                            .when(row.alerted, |r| {
                                r.child(
                                    Icon::new(IconName::BellRing)
                                        .size(px(11.))
                                        .text_color(palette.brass),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(if row.stale { palette.amber } else { palette.muted })
                            .truncate()
                            .child(caption),
                    ),
            )
            .when(!selecting && !row.samples.is_empty() && row.price.len() < 13, |r| {
                r.child(
                    watch::trail(
                        row,
                        self.watch.now,
                        self.watch.history_span,
                        if selected { palette.glow } else { palette.faint },
                        None,
                    )
                    .w(px(45.))
                    .h(px(20.)),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(2.))
                    .text_size(px(if row.price.len() > 14 { 11. } else { 13. }))
                    .child(price)
                    .child(ui::tabular(
                        div()
                            .text_size(px(11.))
                            .whitespace_nowrap()
                            .text_color(change_color)
                            .child(change_text),
                    )),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.modifiers().shift {
                    if !full {
                        cx.emit(SidebarEvent::Compare(compare_id.clone()));
                    }
                } else {
                    this.open(route.clone(), event, cx);
                }
            }))
            .on_drag(dragged, move |row, _, _, cx| {
                cx.new(|_| DragPreview { name: row.name.clone(), palette })
            })
            .drag_over::<DraggedRow>(move |style, _, _, _| style.bg(palette.glow.alpha(0.12)))
            .on_drop(cx.listener(move |this, dragged: &DraggedRow, _, _| {
                this.move_row(&dragged.id, index);
            }))
            .context_menu(move |menu, _, _| Self::row_menu(&app, &menu_row, sidebar.clone(), menu))
            .into_any_element()
    }

    /// Drops `id` onto the row now at `target`: it takes that row's place,
    /// whichever way it came from.
    fn move_row(&self, id: &str, target: usize) {
        if let Err(error) = api::move_in_watchlist(&self.app, id, target) {
            log::warn!("cannot reorder the watchlist: {error}");
        }
    }

    fn breadth(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut counts = [0_usize; 4];
        let readings = self
            .watch
            .rows
            .iter()
            .map(|row| {
                let trend = row.trend();
                counts[match trend {
                    Some(Direction::Up) => 0,
                    Some(Direction::Down) => 1,
                    Some(Direction::Flat) => 2,
                    None => 3,
                }] += 1;
                trend.and_then(|_| row.movement(false))
            })
            .collect::<Vec<_>>();
        let [up, down, flat, missing] = counts;
        let note = t!("watch.breadth", up = up, down = down, flat = flat, missing = missing);
        let max = readings.iter().flatten().map(|n| n.abs()).fold(0.01, f64::max);
        ui::tabular(
            div()
                .id("watch-breadth")
                .role(Role::Button)
                .aria_label(t!("watch.market"))
                .aria_value(note.clone())
                .test_support()
                .cursor_pointer()
                .w_full()
                .h(px(22.))
                .flex()
                .items_center()
                .gap_2()
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(note.clone()).build(w, cx)
                })
                .child(div().text_color(p.up).child(format!("↑ {up}")))
                .child(div().text_color(p.down).child(format!("↓ {down}")))
                .child(
                    ui::optics::plate(move |g, _| {
                        let n = readings.len().max(1) as f32;
                        let spacing = (g.w / n).min(10.);
                        let left = (g.w - n * spacing) * 0.5;
                        let mid = g.h * 0.5;
                        g.fill(0., mid, g.w, 0.75, p.border);
                        for (index, pct) in readings.iter().enumerate() {
                            let x = left + (index as f32 + 0.5) * spacing;
                            if let Some(pct) = *pct {
                                let y = mid - (mid - 1.) * (pct / max) as f32;
                                let width = (spacing * 0.54).clamp(1., 4.);
                                let ink = p.movement(Some(pct));
                                g.fill(
                                    x - width * 0.5,
                                    y.min(mid),
                                    width,
                                    (mid - y).abs().max(1.),
                                    ink.opacity(0.74),
                                );
                                g.fill(x - width * 0.5, y - 0.5, width, 1., ink);
                            } else {
                                g.dot((x, mid), 1., p.faint);
                            }
                        }
                    })
                    .flex_1()
                    .h(px(18.)),
                )
                .on_click(
                    cx.listener(|this, e: &ClickEvent, _, cx| this.open(Route::Market, e, cx)),
                ),
        )
        .into_any_element()
    }

    fn render_holdings(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selected.as_ref() == Some(&Selected::Portfolio);
        let (change, color) = match &self.holdings.change {
            Some((text, direction)) => (text.clone(), direction_color(*direction, palette)),
            None => (String::new(), palette.muted),
        };
        div()
            .id("row-portfolio")
            .role(Role::Button)
            .aria_label(t!("workspace.holdings"))
            .aria_selected(selected)
            .aria_description(self.holdings.caption.clone())
            .when_some(self.holdings.total.as_ref(), |s, amount| {
                s.aria_value(format!("{amount} {change}"))
            })
            .test_support()
            .cursor_pointer()
            .flex_shrink_0()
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
                                    .flex_shrink_0()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .whitespace_nowrap()
                                    .child(t!("workspace.holdings")),
                            )
                            .children(self.holdings.total.clone().map(|total| {
                                ui::optics::numeric_line(
                                    total,
                                    palette.foreground,
                                    13.,
                                    ui::optics::Align::End,
                                )
                                .flex_1()
                                .min_w_0()
                            })),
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
                                    .truncate()
                                    .text_color(if self.holdings.warning {
                                        palette.amber
                                    } else {
                                        palette.muted
                                    })
                                    .child(self.holdings.caption.clone()),
                            )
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
            .role(Role::Button)
            .aria_label(t!("workspace.search"))
            .aria_keyshortcuts(primary!("k"))
            .test_support()
            .cursor_pointer()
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

        let count = self.watch.rows.len();
        let full = count >= MAX_INSTRUMENTS;
        let add = Button::new("watchlist-add")
            .ghost()
            .xsmall()
            .icon(IconName::Plus)
            .disabled(full)
            .accessibility_label(t!("workspace.addInstrument"))
            .tooltip(if full {
                t!("error.watchlistFull", max = MAX_INSTRUMENTS)
            } else {
                t!("workspace.addInstrument").to_owned()
            })
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::Search)));
        let watchlist_header = section_header(t!("workspace.watchlist"), palette)
            .child(ui::tabular(div().child(format!("{count}/{MAX_INSTRUMENTS}"))))
            .child(add);

        let selected = matches!(self.selected, Some(Selected::Market | Selected::Comparison));
        let market = div()
            .id("row-market")
            .role(Role::Button)
            .aria_label(t!("watch.market"))
            .aria_selected(selected)
            .aria_keyshortcuts(primary!("shift-m"))
            .test_support()
            .h(px(37.))
            .mx(px(8.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(8.))
            .cursor_pointer()
            .flex_shrink_0()
            .when(selected, |s| s.bg(palette.glow.alpha(0.12)).text_color(palette.glow))
            .hover(move |s| s.bg(palette.fill_strong))
            .child(Icon::new(IconName::ChartNoAxesCombined).size(px(16.)))
            .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(t!("watch.market")))
            .child(
                div()
                    .text_color(palette.faint)
                    .text_size(px(11.))
                    .child(if cfg!(target_os = "macos") { "⇧⌘M" } else { "Ctrl+Shift+M" }),
            )
            .on_click(cx.listener(|this, e: &ClickEvent, _, cx| this.open(Route::Market, e, cx)));
        let active = self.selected == Some(Selected::Alerts);
        let armed = self.watch.armed;
        let alerts = div()
            .id("row-alerts")
            .role(Role::Button)
            .aria_label(t!("watch.alarm"))
            .aria_selected(active)
            .aria_keyshortcuts(primary!("shift-a"))
            .aria_value(armed.to_string())
            .test_support()
            .h(px(36.))
            .mx_2()
            .px(px(11.))
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(8.))
            .cursor_pointer()
            .flex_shrink_0()
            .when(active, |s| s.bg(palette.glow.alpha(0.12)).text_color(palette.glow))
            .hover(move |s| s.bg(palette.fill_strong))
            .child(
                Icon::new(if armed > 0 { IconName::BellRing } else { IconName::Bell })
                    .size(px(15.))
                    .text_color(if armed > 0 { palette.brass } else { palette.muted }),
            )
            .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(t!("watch.alarm")))
            .when(armed > 0, |s| {
                s.child(div().text_size(px(11.)).text_color(palette.brass).child(armed.to_string()))
            })
            .child(
                div()
                    .text_color(palette.faint)
                    .text_size(px(11.))
                    .child(if cfg!(target_os = "macos") { "⇧⌘A" } else { "Ctrl+Shift+A" }),
            )
            .on_click(cx.listener(|this, e: &ClickEvent, _, cx| this.open(Route::Alerts, e, cx)));
        let mut list = div()
            .id("sidebar-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .flex()
            .flex_col()
            .pb_2()
            .child(market)
            .child(self.render_holdings(palette, cx))
            .child(alerts)
            .child(watchlist_header);
        if self.watch.rows.is_empty() {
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
            .watch
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| self.render_row(row, index, palette, window, cx))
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
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .when(
                                self.watch.caption.is_empty() && !self.watch.rows.is_empty(),
                                |status| status.child(self.breadth(palette, cx)),
                            )
                            .when(!self.watch.caption.is_empty(), |status| {
                                status
                                    .child(ui::widgets::status_dot(
                                        ui::widgets::Status::Busy,
                                        palette,
                                    ))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(self.watch.caption.clone()),
                                    )
                            }),
                    )
                    .child(
                        Button::new("desk-controls")
                            .small()
                            .ghost()
                            .icon(IconName::Keyboard)
                            .accessibility_label(t!("map.open"))
                            .tooltip(t!("map.open"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::Controls))),
                    )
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
