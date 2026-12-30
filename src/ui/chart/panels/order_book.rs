//! A depth display and its ledger, both probing one received book. The
//! pointer moves between the stairs and the printed rows in either direction.

mod quantity;

use quantity::{Cost, Quantity};
use std::{cell::RefCell, rc::Rc};

use super::{
    PRICE_COLUMN, TRAILING_COLUMN, app_of, bar_share, bid_share, deepest,
    depth::{self, Probe, Scope},
    format_qty, price_decimals, step_decimals, totals, whole_qty,
};
use crate::{
    format,
    market::Book,
    ui::{
        chart::{market::depth::Depth, model_state::ChartModel},
        optics::{self, Align, Plate},
        tabular,
        theme::Palette,
    },
};
use gpui_kit::{
    Bounds, Context, CursorStyle, Div, Entity, FontWeight, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point,
    Render, SharedString, StatefulInteractiveElement, Styled, TestSupportExt as _, Window,
    component::tooltip::Tooltip, div, prelude::FluentBuilder, px, relative,
};

const MIDDLE: f32 = 36.;
const ROW: f32 = 20.;
const HEADER: f32 = 24.;

/// Hit testing uses the very snapshot painted in the last frame.
#[derive(Default)]
struct Painted {
    bounds: Bounds<Pixels>,
    row: f32,
    shots: Rc<Depth>,
    step: usize,
}

impl Painted {
    fn level(&self, y: f32) -> Option<Probe> {
        let h = f32::from(self.bounds.size.height);
        let top = depth::HEIGHT + HEADER;
        let center = (h + top) / 2.;
        let delta = (y - center).abs() - MIDDLE / 2.;
        if !(top..=h).contains(&y) || delta < 0. || self.row < ROW {
            return None;
        }
        let index = (delta / self.row) as usize;
        (MIDDLE / 2. + self.row * (index + 1) as f32 <= center - top + 0.01)
            .then_some(Probe::Level { bid: y > center, index })
    }
}

struct Rewind {
    origin: Point<Pixels>,
    quantity: Option<Quantity>,
    shots: Rc<Depth>,
    index: usize,
}

pub struct OrderBookPanel {
    pub model: Entity<ChartModel>,
    generation: u64,
    held: Option<Rewind>,
    layout: Rc<RefCell<Painted>>,
    probe: Option<Probe>,
}

impl OrderBookPanel {
    pub fn new(model: Entity<ChartModel>) -> Self {
        Self { model, generation: 0, held: None, layout: Default::default(), probe: None }
    }

    fn probe(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let painted = self.layout.borrow();
        let b = painted.bounds;
        let x = f32::from(position.x - b.origin.x);
        let y = f32::from(position.y - b.origin.y);
        let old = self.probe;
        self.probe = if self.held.as_ref().is_some_and(|h| h.quantity.is_some()) {
            None
        } else if self.held.is_some() || (21. ..=depth::HEIGHT).contains(&y) {
            Some(Probe::Cursor(x))
        } else {
            painted.level(y)
        };
        if old != self.probe {
            cx.notify();
        }
    }

    fn start(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let painted = self.layout.borrow();
        let y = f32::from(e.position.y - painted.bounds.origin.y);
        let quantity = if y > depth::HEIGHT {
            if painted.step != 0 {
                return;
            }
            let Some(Probe::Level { bid, index }) = painted.level(y) else { return };
            let Some(book) = painted.shots.frames.front().and_then(|f| f.books.first()) else {
                return;
            };
            let Some(qty) = Quantity::through(book, bid, index) else { return };
            Some(qty)
        } else {
            None
        };
        self.held =
            Some(Rewind { origin: e.position, shots: painted.shots.clone(), index: 0, quantity });
        drop(painted);
        self.probe(e.position, cx);
        cx.notify();
    }

    fn motion(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) && self.held.take().is_some() {
            cx.notify();
        }
        if let Some(h) = &mut self.held {
            let progress = if h.quantity.is_some() {
                f32::from(h.origin.x - e.position.x) / 176.
            } else {
                f32::from(h.origin.y - e.position.y) / 96.
            }
            .clamp(0., 1.);
            let index = h.shots.closest(progress * h.shots.span());
            if index != h.index {
                h.index = index;
                cx.notify();
            }
        }
        self.probe(e.position, cx);
    }

    fn release(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.held.take().is_some() {
            if self.layout.borrow().bounds.contains(&e.position) {
                self.probe(e.position, cx);
            } else {
                self.probe = None;
            }
            cx.notify();
        }
    }
}

impl Render for OrderBookPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = app_of(&self.model, cx);
        let p = Palette::current(&app, cx);
        let model = self.model.read(cx);
        let spec = model.spec();
        let market = model.market();
        if self.generation != model.generation() || market.is_none_or(|m| m.depth.frames.is_empty())
        {
            self.generation = model.generation();
            self.held = None;
            self.probe = None;
        }
        let steps = spec.map(|s| s.book_steps.as_slice()).unwrap_or_default();
        let step = model.book_step().min(steps.len().saturating_sub(1));
        let last = market.and_then(|m| m.stats()).map(|s| s.last);
        let decimals = price_decimals(model.instrument(), last);
        let whole = whole_qty(model.instrument());
        let row_decimals =
            steps.get(step).map_or(decimals, |size| decimals.min(step_decimals(*size)));
        let unit = spec
            .and_then(|s| s.volume_unit.clone())
            .unwrap_or_else(|| t!("chart.shares").to_owned());
        let price_unit = spec.map(|s| s.turnover_unit.clone()).unwrap_or_default();
        let column =
            div().id("OrderBookPanel").relative().size_full().flex().flex_col().text_size(px(12.));
        let held = self.held.is_some();
        let quantity = self.held.as_ref().and_then(|h| h.quantity);
        let (d, index) = if let Some(h) = &self.held {
            (h.shots.clone(), h.index)
        } else {
            (Rc::new(market.map(|m| m.depth.clone()).unwrap_or_default()), 0)
        };
        let Some(frame) = d.frames.get(index) else {
            return column.items_center().justify_center().text_color(p.muted).child(loading());
        };
        let Some(book) =
            frame.books.get(step).filter(|b| held || !b.asks.is_empty() || !b.bids.is_empty())
        else {
            return column
                .items_center()
                .justify_center()
                .text_color(p.muted)
                .child(t!("chart.noOrders"));
        };
        let probe = self.probe;
        let layout = self.layout.clone();
        let price = if held { frame.last } else { last.or(frame.last) };
        let middle = middle_row(
            &self.model,
            price,
            if held { 0 } else { model.last_direction() },
            book,
            decimals,
            steps,
            step,
            p,
        );
        let paint = optics::plate(move |g, cx| {
            let book = &d.frames[index].books[step];
            let top = depth::HEIGHT + HEADER;
            let center = (g.h + top) * 0.5;
            let space = center - top - MIDDLE / 2.;
            // Use five- and ten-level ledgers at their natural height.
            // A level disappearing on one side must not move every row.
            let target = book.asks.len().max(book.bids.len()).max(5).next_multiple_of(5);
            let row = (space / target as f32).floor().clamp(ROW, 40.);
            *layout.borrow_mut() = Painted { bounds: g.bounds, row, shots: d.clone(), step };
            let scope = Scope { depth: &d, index, step, decimals, whole, held, probe };
            let mut costs = None;
            let focus = if let Some(size) = quantity {
                costs = size.paint(&scope, &unit, g, p, cx);
                None
            } else if bid_share(book).is_some() {
                scope.paint(g, p, cx)
            } else {
                g.label(
                    (g.w * 0.5, depth::HEIGHT * 0.5),
                    t!("chart.depth.unavailable").to_owned(),
                    12.,
                    p.muted,
                    Align::Center,
                    cx,
                );
                None
            };
            let pos = depth::HEIGHT + HEADER / 2.;
            let qty_x = g.w - 13. - (g.w - 26.) * TRAILING_COLUMN;
            g.fill(13., depth::HEIGHT, g.w - 26., 0.7, p.border);
            g.label(
                (13., pos),
                t!("chart.priceIn", unit = price_unit),
                10.5,
                p.muted,
                Align::Start,
                cx,
            );
            g.label((qty_x, pos), t!("chart.sizeIn", unit = unit), 10.5, p.muted, Align::End, cx);
            g.label((g.w - 13., pos), t!("chart.total").to_owned(), 10.5, p.muted, Align::End, cx);
            let limit = (space / row).floor() as usize;
            let asks = totals(&book.asks);
            let bids = totals(&book.bids);
            let max = deepest(&asks, &bids);
            let mut ledger = Ledger {
                g,
                p,
                whole,
                decimals: row_decimals,
                qty_x,
                center,
                max,
                limit,
                focus,
                row,
                costs,
            };
            ledger.side(&book.asks, &asks, false, cx);
            ledger.side(&book.bids, &bids, true, cx);
        })
        .size_full();
        column
            .child(
                div()
                    .id("depth-history")
                    .cursor(if held { CursorStyle::ClosedHand } else { CursorStyle::Crosshair })
                    .test_support()
                    .absolute()
                    .inset_0()
                    .on_mouse_move(cx.listener(Self::motion))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::start))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
                    .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                        if !*inside && this.held.is_none() && this.probe.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .child(paint),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(70.))
                    .right(px(70.))
                    .h(px(21.))
                    .id(if quantity.is_some() {
                        "depth-quantity"
                    } else if held {
                        "depth-archived"
                    } else {
                        "depth-legend"
                    })
                    .test_support()
                    .tooltip(|w, cx| Tooltip::new(t!("chart.depth.help")).build(w, cx)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(depth::HEIGHT + HEADER))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(middle),
            )
    }
}

struct Ledger<'a, 'w> {
    g: &'a mut Plate<'w>,
    p: Palette,
    whole: bool,
    decimals: usize,
    qty_x: f32,
    center: f32,
    max: f64,
    limit: usize,
    row: f32,
    costs: Option<[Cost; 2]>,
    focus: Option<(bool, usize)>,
}

impl Ledger<'_, '_> {
    fn side(
        &mut self,
        levels: &[crate::market::Level],
        cum: &[f64],
        bid: bool,
        cx: &mut gpui_kit::App,
    ) {
        let p = self.p;
        let g = &mut *self.g;
        let ink = if bid { p.up } else { p.down };
        let sign = if bid { 1. } else { -1. };
        let cost = self.costs.map(|values| values[usize::from(!bid)]);
        let focus = cost
            .filter(|c| c.mean.is_some())
            .map(|c| c.last)
            .or_else(|| self.focus.filter(|(side, _)| *side == bid).map(|(_, i)| i));
        let skip = focus.map_or(0, |i| (i + 1).saturating_sub(self.limit));
        for (i, (level, total)) in levels.iter().zip(cum).enumerate().skip(skip).take(self.limit) {
            let y =
                self.center + sign * (MIDDLE / 2. + (i - skip) as f32 * self.row + self.row * 0.5);
            let half = (self.row * 0.5 - 1.).min(17.);
            let w = bar_share(*total, self.max) * g.w;
            let lit = focus == Some(i);
            g.fill(
                g.w - w,
                y - half,
                w,
                half * 2.,
                optics::gradient(90., ink.opacity(0.115), ink.opacity(0.035)),
            );
            g.fill(g.w - w, y + half - 1., w, 0.68, ink.opacity(0.25));
            if let Some(c) = cost.filter(|c| i <= c.last) {
                let covered = if i == c.last { c.fraction } else { 1. };
                g.fill(self.qty_x - 60., y + half - 3., 60. * covered, 1.3, p.brass);
            }
            if lit {
                g.fill(0., y - half - 1., g.w, half * 2. + 2., ink.opacity(0.16));
                g.fill(2., y - 7., 2., 14., ink);
            }
            let price = format::price(level.price, self.decimals);
            let qty = format_qty(level.qty, self.whole);
            let sum = format_qty(*total, self.whole);
            let size = if price.len() + qty.len() > 22 || sum.len() > 11 { 10.5 } else { 12. };
            g.label((13., y), price, size, ink, Align::Start, cx);
            g.label((self.qty_x, y), qty, size, p.foreground, Align::End, cx);
            g.label(
                (g.w - 13., y),
                sum,
                size,
                if lit { p.foreground } else { p.muted },
                Align::End,
                cx,
            );
        }
    }
}

/// Waiting for a feed must not keep a background window animating.
pub(crate) fn loading() -> impl IntoElement {
    div().text_size(px(12.)).child(t!("chart.awaiting"))
}

/// The column heads: what the prices and sizes count.
pub(crate) fn header_row(
    price_unit: SharedString,
    volume_unit: SharedString,
    trailing: String,
    palette: Palette,
) -> Div {
    let price_label: SharedString = if price_unit.is_empty() {
        t!("chart.price").to_owned().into()
    } else {
        t!("chart.priceIn", unit = price_unit).into()
    };
    let size_label: SharedString = if volume_unit.is_empty() {
        t!("chart.size").to_owned().into()
    } else {
        t!("chart.sizeIn", unit = volume_unit).into()
    };
    div()
        .h(px(24.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .px_3()
        .text_size(px(10.))
        .text_color(palette.muted)
        .child(div().w(relative(PRICE_COLUMN)).flex_none().whitespace_nowrap().child(price_label))
        .child(div().flex_1().text_right().whitespace_nowrap().child(size_label))
        .child(
            div()
                .w(relative(TRAILING_COLUMN))
                .flex_none()
                .text_right()
                .whitespace_nowrap()
                .child(trailing),
        )
}

/// The last price between the sides, with how it last moved, and either the
/// grouping picker or the spread.
#[allow(clippy::too_many_arguments)]
fn middle_row(
    model: &Entity<ChartModel>,
    last: Option<f64>,
    direction: i8,
    book: &Book,
    decimals: usize,
    steps: &[f64],
    step: usize,
    palette: Palette,
) -> Div {
    let text = last.map(|last| format::price(last, decimals)).unwrap_or_else(|| "—".to_owned());
    let (arrow, trend_color) = match direction.signum() {
        1 => ("↑", palette.up),
        -1 => ("↓", palette.down),
        _ => ("", palette.foreground),
    };
    let trailing: gpui_kit::AnyElement = if steps.len() > 1 {
        step_picker(model, steps, step, palette).into_any_element()
    } else {
        spread_pill(book, decimals, palette).into_any_element()
    };
    div()
        .h(px(MIDDLE))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_1()
        .px_3()
        .child(
            div()
                .text_size(px(if text.len() > 14 { 12. } else { 16. }))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(trend_color)
                .whitespace_nowrap()
                .child(tabular(div().child(text))),
        )
        .child(div().text_size(px(12.)).text_color(trend_color).child(arrow))
        .child(div().ml_auto().child(trailing))
}

pub(crate) fn spread_pill(book: &Book, decimals: usize, palette: Palette) -> Div {
    let spread = depth::spread(book);
    div().when_some(spread, |row, spread| {
        row.rounded_full()
            .px_2()
            .py(px(2.))
            .bg(palette.fill)
            .text_size(px(10.))
            .text_color(palette.muted)
            .whitespace_nowrap()
            .child(tabular(
                div().child(t!("chart.spread", value = format::price(spread, decimals))),
            ))
    })
}

/// The step the book is grouped by, opening a menu of the others.
fn step_picker(
    model: &Entity<ChartModel>,
    steps: &[f64],
    selected: usize,
    palette: Palette,
) -> impl IntoElement {
    use gpui_kit::component::popover::Popover;
    let label = steps
        .get(selected)
        .map(|step| format::price(*step, step_decimals(*step)))
        .unwrap_or_default();
    let entity = model.clone();
    let steps: Vec<f64> = steps.to_vec();
    Popover::new("book-step")
        .anchor(gpui_kit::Anchor::BottomRight)
        // The list sits 4px from the edge, as the instrument picker's does.
        .p(px(4.))
        .trigger(
            gpui_kit::component::button::Button::new("book-step-trigger")
                .outline()
                .label(label.clone())
                .text_size(px(10.))
                .px_2()
                .py(px(2.))
                .text_color(palette.muted),
        )
        .content(move |_, _, _| {
            let entity = entity.clone();
            div().flex().flex_col().min_w(px(90.)).children(steps.iter().enumerate().map(
                |(i, step)| {
                    let entity = entity.clone();
                    div()
                        .id(gpui_kit::ElementId::Name(format!("book-step-{i}").into()))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .text_size(px(12.))
                        .when(i == selected, |row| row.bg(palette.fill))
                        .whitespace_nowrap()
                        .on_click(move |_, _, cx| {
                            entity.update(cx, |model, cx| model.set_book_step(i, cx));
                        })
                        .child(tabular(div().child(format::price(*step, step_decimals(*step)))))
                },
            ))
        })
}
