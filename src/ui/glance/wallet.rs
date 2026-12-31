//! A glance at the same book as the full desk. The currency here always
//! follows the bar; a temporary unit in a workspace is deliberately local.

use super::*;
use crate::{
    portfolio::Portfolio,
    ui::holdings::{
        self,
        summary::{self, Series},
    },
};
use gpui_kit::{
    KeyUpEvent, ScrollStrategy, UniformListScrollHandle, component::scroll::ScrollableElement as _,
    uniform_list,
};

const ENTRY: f32 = 43.;
const TOTAL: f32 = 74.;
const CHANGE: f32 = 30.;
const HEADING: f32 = 32.;

// The right amount of room for the lens is what remains after the
// nearest number of complete asset lines. Peeking has its own footer.
fn lens_height(h: f32, peek: bool, changes: bool) -> f32 {
    let head = layout::FRAME + layout::HEADER + TOTAL + HEADING;
    let space = h
        - head
        - if peek { layout::VEIL } else { layout::FOOTER }
        - if changes { CHANGE } else { 0. };
    let preferred = (h * 0.342).clamp(148., 240.);
    let rows = ((space - preferred) / ENTRY).round().max(1.);
    (space - rows * ENTRY).max(96.)
}

pub(super) struct Summary {
    funds: Portfolio,
    allocation: summary::Allocation,
}

impl Summary {
    pub fn new(funds: Portfolio, minimum: u32) -> Self {
        Self { allocation: summary::allocation(&funds, minimum, false), funds }
    }

    fn row(&self, index: usize) -> Option<(&crate::portfolio::Asset, Series)> {
        let entry = self.allocation.shown.get(index)?;
        Some((&self.funds.assets[entry.index], entry.series))
    }
}

pub(super) struct Wallet {
    pub visible: bool,
    selected: Option<String>,
    hover: Option<Series>,
    lens: holdings::CapitalLens,
    scroll: UniformListScrollHandle,
}
impl Wallet {
    pub fn new(visible: bool, cx: &gpui_kit::App) -> Self {
        Self {
            visible,
            selected: None,
            hover: None,
            lens: holdings::CapitalLens::new(cx),
            scroll: UniformListScrollHandle::new(),
        }
    }
    fn index(&self, b: &Summary) -> Option<usize> {
        let key = self.selected.as_ref()?;
        b.allocation.shown.iter().position(|e| b.funds.assets[e.index].id == *key)
    }
    fn active(&self, book: &Summary) -> Option<Series> {
        self.hover.or_else(|| {
            let (asset, group) = book.row(self.index(book)?)?;
            asset.value.is_some_and(|v| v > 0.).then_some(group)
        })
    }
}

impl Glance {
    pub(super) fn toggle_wallet(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.account.shown().is_none() {
            self.open(Route::Portfolio, false, w);
            return;
        }
        self.wallet.visible = !self.wallet.visible;
        self.wallet.hover = None;
        self.wallet.selected = None;
        self.wallet.lens.deactivate(cx);
        self.entered = Reveal::start(cx);
        self.changed = None;
        self.dragging = None;
        self.unpin(cx);
        w.focus(&self.focus, cx);
    }

    pub(super) fn wallet_input(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(balance) = self.account.shown() else { return false };
        let book = &balance.book;
        match e.keystroke.key.as_str() {
            "space" => self.wallet.lens.hold(true, cx),
            "left" | "right" => self.toggle_wallet(w, cx),
            "up" | "down" => {
                let i = self.wallet.index(book);
                let last = book.allocation.shown.len().saturating_sub(1);
                let next = match (i, e.keystroke.key.as_str()) {
                    (Some(i), "up") => i.saturating_sub(1),
                    (Some(i), _) => (i + 1).min(last),
                    (None, "up") => last,
                    _ => 0,
                };
                if let Some((asset, _)) = book.row(next) {
                    self.wallet.selected = Some(asset.id.clone());
                    self.wallet.hover = None;
                    self.wallet.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "enter" => {
                let route = self
                    .wallet
                    .index(book)
                    .and_then(|i| book.row(i))
                    .map_or(Route::Portfolio, |(asset, _)| Route::Holding(asset.id.clone()));
                self.open(route, e.keystroke.modifiers.secondary(cx), w);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn wallet_release(
        &mut self,
        e: &KeyUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if e.keystroke.key == "v" {
            self.cover(Peek::Keyboard, cx);
        }
        if e.keystroke.key == "space" {
            self.wallet.lens.hold(false, cx);
        }
    }

    fn piece(&self, at: Point<Pixels>) -> Option<Series> {
        let book = &self.account.shown()?.book;
        let index = self.wallet.lens.hit(at)?;
        book.allocation.shares.get(index).map(|v| v.series)
    }

    fn line(&self, i: usize, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(balance) = self.account.shown() else { return div().into_any_element() };
        let book = &balance.book;
        let Some((asset, group)) = book.row(i) else { return div().into_any_element() };
        let id = asset.id.clone();
        let peek = self.account.peek().is_some();
        let focus = id.clone();
        let current = Some(&id) == self.wallet.selected.as_ref()
            || Some(group) == self.wallet.hover && asset.value.is_some_and(|v| v > 0.);
        let decimals = book.funds.valuation.currency.decimals();
        let value = asset
            .value
            .map_or_else(|| "—".into(), |amount| format::measured_value(amount, decimals));
        let change =
            asset.change.map_or_else(|| "—".into(), |n| format::measured_delta(n, decimals));
        let part = if asset.partial {
            t!("capital.incomplete").to_owned()
        } else {
            format::number(asset.amount)
        };
        let ink = if asset.value.is_some_and(|v| v > 0.) {
            holdings::series_color(group, p)
        } else {
            p.faint
        };
        ui::tabular(
            div()
                .id(("brief-asset", i))
                .role(if peek { Role::Label } else { Role::Button })
                .aria_label(asset.asset.clone())
                .aria_value(format!(
                    "{}   {}   {} {}   {} {}",
                    part,
                    value,
                    book.funds.valuation.currency.code(),
                    t!("capital.knownMove"),
                    change,
                    book.funds.valuation.currency.code()
                ))
                .when(current, |s| s.aria_selected(true))
                .test_support()
                .cursor_pointer()
                .w_full()
                .h(px(ENTRY))
                .px(px(10.))
                .flex()
                .items_center()
                .gap_2()
                .rounded(px(7.))
                .hover(move |s| s.bg(p.fill_strong))
                .when(current, |s| s.bg(optics::gradient(90., ink.alpha(0.146), p.fill)))
                .child(div().size(px(6.)).rounded_full().flex_shrink_0().bg(ink))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(asset.asset.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(if asset.partial { p.amber } else { p.muted })
                                .truncate()
                                .child(part),
                        ),
                )
                .child(
                    optics::numeric_line(value, p.foreground, 13., optics::Align::End).w(px(118.)),
                )
                .child(
                    optics::numeric_line(change, p.amount(asset.change), 13., optics::Align::End)
                        .w(px(98.)),
                )
                .when(!peek, |row| {
                    row.on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                        if *inside {
                            this.wallet.selected = Some(focus.clone());
                        } else if this.wallet.selected.as_ref() == Some(&focus) {
                            this.wallet.selected = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(
                        move |this, e: &ClickEvent, w, cx| {
                            this.open(Route::Holding(id.clone()), e.modifiers().secondary(cx), w)
                        },
                    ))
                }),
        )
        .into_any_element()
    }

    pub(super) fn wallet_view(&mut self, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let balance = self.account.shown().unwrap();
        let book = &balance.book;
        let funds = &book.funds;
        let unit = funds.valuation.currency;
        let total =
            funds.total.map_or_else(|| "—".into(), |n| format::measured_value(n, unit.decimals()));
        let movement = funds.movement();
        let change = movement.known.map(|n| format::measured_delta(n, unit.decimals()));
        let pct = balance.pct.map(format::measured_pct);
        let active = self.wallet.active(book);
        let t = self.entered.phase(650., w, cx);
        let lens = if book.allocation.shares.is_empty() {
            self.lens
                .element(candlewick_prism::Glass::Mark, p, t, (-0.21, 0.2))
                .size_full()
                .into_any_element()
        } else {
            self.wallet.lens.render(&book.allocation.shares, active, p, t, w, cx)
        };
        let peek = self.account.peek().is_some();
        let difference = balance.difference.filter(|_| !peek);
        let height = lens_height(self.space.height, peek, difference.is_some());
        let title = div()
            .id("brief-total")
            .role(if peek { Role::Label } else { Role::Button })
            .aria_label(balance.caption.clone())
            .aria_value(format!(
                "{}   {} {}",
                balance.amount,
                t!("capital.knownMove"),
                change.as_deref().unwrap_or("—")
            ))
            .test_support()
            .cursor_pointer()
            .mx(px(INSET))
            .h(px(TOTAL))
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_color(p.muted).text_size(px(12.)).child(format!(
                        "{}   ·   {}",
                        balance.caption,
                        unit.code()
                    )))
                    .child(ui::tabular(div().min_w_0().font_weight(FontWeight::MEDIUM).child(
                        optics::numeric_line(total, p.foreground, 29., optics::Align::Start),
                    ))),
            )
            .child(ui::tabular(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap_1()
                    .w(px(130.))
                    .flex_shrink_0()
                    .text_color(p.amount(movement.known))
                    .when(!movement.complete && change.is_some(), |b| {
                        b.child(
                            div()
                                .text_size(px(11.))
                                .text_color(p.muted)
                                .child(t!("capital.knownMove")),
                        )
                    })
                    .children(pct.map(|v| {
                        optics::numeric_line(v, p.amount(movement.known), 13., optics::Align::End)
                    }))
                    .children(change.map(|v| {
                        optics::numeric_line(v, p.amount(movement.known), 13., optics::Align::End)
                    })),
            ))
            .when(!peek, |el| {
                el.child(Icon::new(IconName::ArrowUpRight).size(px(14.)).text_color(p.muted))
                    .on_click(cx.listener(|this, e: &ClickEvent, w, cx| {
                        this.open(Route::Portfolio, e.modifiers().secondary(cx), w)
                    }))
            });
        let graph = div()
            .id("brief-lens")
            .test_support()
            .mx(px(12.))
            .h(px(height))
            .flex_shrink_0()
            .cursor_pointer()
            .child(lens)
            .when(!peek, |s| {
                s.on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                    let hit = this.piece(e.position);
                    if hit != this.wallet.hover {
                        this.wallet.hover = hit;
                        cx.notify();
                    }
                }))
                .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                    if !*inside {
                        this.wallet.hover = None;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(|this, e: &ClickEvent, w, cx| {
                    let id = this.wallet.hover.and_then(|s| {
                        if matches!(s, Series::Rest | Series::Cash) {
                            return None;
                        }
                        let book = &this.account.shown()?.book;
                        let row = book.allocation.shown.iter().find(|entry| entry.series == s)?;
                        Some(book.funds.assets[row.index].id.clone())
                    });
                    this.open(
                        id.map_or(Route::Portfolio, Route::Holding),
                        e.modifiers().secondary(cx),
                        w,
                    );
                }))
            });
        let view = cx.entity();
        let list =
            uniform_list("brief-assets", book.allocation.shown.len(), move |range, _, cx| {
                view.update(cx, |view, cx| range.map(|i| view.line(i, p, cx)).collect())
            })
            .track_scroll(&self.wallet.scroll)
            .size_full();
        let full = balance.problem.clone().unwrap_or_else(|| t!("capital.group").to_owned());
        let hint =
            if funds.accounts.iter().all(|a| a.error.is_none()) && funds.manual_error.is_none() {
                funds
                    .accounts
                    .iter()
                    .find_map(|a| {
                        let summary = crate::portfolio::Receipt::summary(&a.receipts)?;
                        Some(format!("{}  ·  {summary}", a.exchange.name()))
                    })
                    .unwrap_or_else(|| full.clone())
            } else {
                full.clone()
            };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(title)
            .children(difference.map(|(at, change, partial)| {
                let time = ui::chart::labels::candle_label(at as f64 / 1000., 1, 0);
                let label = if partial { t!("changes.partial") } else { t!("changes.valued") };
                let help = t!("changes.net");
                ui::tabular(
                    div()
                        .id("brief-changes")
                        .role(Role::Button)
                        .aria_label(format!(
                            "{label}  {time}  {} {}",
                            format::measured_delta(change, unit.decimals()),
                            unit.code()
                        ))
                        .aria_description(help)
                        .test_support()
                        .cursor_pointer()
                        .h(px(CHANGE))
                        .mx(px(12.))
                        .px_2()
                        .flex_shrink_0()
                        .flex()
                        .gap_2()
                        .items_center()
                        .rounded(px(7.))
                        .bg(p.fill)
                        .hover(move |s| s.bg(p.fill_strong))
                        .text_size(px(11.5))
                        .text_color(p.muted)
                        .tooltip(move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(format!("{help}   R"))
                                .build(w, cx)
                        })
                        .on_click(cx.listener(|this, e: &ClickEvent, w, cx| {
                            this.recap(e.modifiers().secondary(cx), w)
                        }))
                        .child(
                            Icon::new(IconName::ChartNoAxesGantt).size(px(13.)).text_color(p.glow),
                        )
                        .child(
                            div().flex_1().min_w_0().truncate().child(format!(
                                "{}   ·   {label}",
                                t!("watch.sinceAt", time = time)
                            )),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.measured(change))
                                .child(format!(
                                    "{} {}",
                                    format::measured_delta(change, unit.decimals()),
                                    unit.code()
                                )),
                        )
                        .child(Icon::new(IconName::ArrowUpRight).size(px(11.))),
                )
            }))
            .child(graph)
            .child(
                div()
                    .flex_shrink_0()
                    .h(px(HEADING))
                    .px(px(INSET))
                    .border_b_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .when(balance.problem.is_some(), |s| s.text_color(p.amber))
                            .id("brief-coverage")
                            .role(Role::Label)
                            .aria_value(hint.clone())
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(full.clone())
                                    .build(w, cx)
                            })
                            .child(hint),
                    )
                    .child(
                        div()
                            .w(px(107.))
                            .text_right()
                            .child(t!("holdings.value", currency = unit.code())),
                    )
                    .child(
                        div()
                            .w(px(98.))
                            .text_right()
                            .truncate()
                            .child(t!("common.holdings.dayPnl")),
                    ),
            )
            .when(book.allocation.shown.is_empty() && book.allocation.small > 0, |s| {
                s.child(
                    div()
                        .id("brief-hidden")
                        .role(Role::Label)
                        .aria_label(t!("holdings.smallHidden", count = book.allocation.small))
                        .test_support()
                        .mx(px(INSET))
                        .py_3()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(t!("holdings.smallHidden", count = book.allocation.small)),
                )
            })
            .child(
                div()
                    .relative()
                    .mx(px(9.))
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .vertical_scrollbar(&self.wallet.scroll),
            )
    }
}
