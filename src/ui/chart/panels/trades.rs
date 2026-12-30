//! Trade size by print, oldest on the left. The press gesture holds the
//! exact tape being inspected, even as new batches arrive in the market.

use super::{TRAILING_COLUMN, app_of, format_qty, header_row, loading, price_decimals, whole_qty};
use crate::{
    format,
    market::{FeedState, Trade, TradeDirection},
    ui::{
        chart::model_state::ChartModel,
        optics::{self, Align, Plate},
        tabular,
        theme::Palette,
    },
};
use gpui_kit::{
    AnyElement, Bounds, Context, CursorStyle, Entity, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render,
    ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled, Task,
    TestSupportExt as _, UniformListScrollHandle, Window,
    component::{scroll::ScrollableElement as _, tooltip::Tooltip},
    div,
    prelude::FluentBuilder,
    px, relative,
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

const FLASH: Duration = Duration::from_millis(360);
const PAD: f32 = 13.;

pub struct TradesPanel {
    model: Entity<ChartModel>,
    scroll: UniformListScrollHandle,
    generation: u64,
    layout: Rc<Cell<Bounds<Pixels>>>,
    hold: Option<(Rc<[Trade]>, usize)>,
    seen_through: Option<u64>,
    flash: Option<(u64, Instant, Task<()>)>,
}

impl TradesPanel {
    pub fn new(model: Entity<ChartModel>) -> Self {
        Self {
            model,
            scroll: UniformListScrollHandle::new(),
            generation: 0,
            layout: Default::default(),
            hold: None,
            seen_through: None,
            flash: None,
        }
    }

    fn watch(&mut self, trades: &[Trade], cx: &mut Context<Self>) -> Option<u64> {
        let now = cx.background_executor().now();
        if let Some(newest) = trades.first()
            && let Some(old) = self.seen_through.replace(newest.id)
            && newest.id > old
            && !cx.reduce_motion()
        {
            let timer = cx.spawn(async move |view, cx| {
                cx.background_executor().timer(FLASH).await;
                let _ = view.update(cx, |panel, cx| {
                    panel.flash = None;
                    cx.notify();
                });
            });
            self.flash = Some((old, now + FLASH, timer));
        }
        self.flash.as_ref().filter(|(_, until, _)| now < *until).map(|(id, _, _)| *id)
    }

    fn point(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Some((series, i)) = &mut self.hold {
            let b = self.layout.get();
            let ratio =
                (f32::from(x - b.origin.x) - PAD) / (f32::from(b.size.width) - 2. * PAD).max(1.);
            *i = ((1. - ratio).clamp(0., 1.) * series.len().saturating_sub(1) as f32).round()
                as usize;
            self.scroll.scroll_to_item(*i, ScrollStrategy::Center);
            cx.notify();
        }
    }

    fn resume(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.hold.take().is_some() {
            self.scroll.scroll_to_item(0, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn scope(
        &self,
        series: Rc<[Trade]>,
        style: Type,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let held = self.hold.as_ref().map(|h| h.1);
        let layout = self.layout.clone();
        let source = series.clone();
        div()
            .id("recent-prints")
            .test_support()
            .cursor(CursorStyle::ResizeLeftRight)
            .w_full()
            .h(px(108.))
            .flex_none()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.hold = Some((source.clone(), 0));
                    this.point(e.position.x, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    this.point(e.position.x, cx);
                } else if this.hold.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::resume))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::resume))
            .child(
                optics::plate(move |g, cx| {
                    layout.set(g.bounds);
                    impulses(g, style, &series, held, cx);
                })
                .size_full(),
            )
    }
}

#[derive(Clone, Copy)]
struct Type {
    decimals: usize,
    whole: bool,
    p: Palette,
}

fn action(trade: &Trade, p: Palette) -> (Hsla, &'static str) {
    match trade.direction {
        TradeDirection::Sell => (p.down, t!("chart.prints.sell")),
        TradeDirection::Buy => (p.up, t!("chart.prints.buy")),
        TradeDirection::Up => (p.up, t!("chart.prints.up")),
        TradeDirection::Down => (p.down, t!("chart.prints.down")),
        TradeDirection::Neutral => (p.muted, t!("chart.prints.neutral")),
    }
}

fn impulses(
    g: &mut Plate,
    style: Type,
    series: &[Trade],
    focus: Option<usize>,
    cx: &mut gpui_kit::App,
) {
    let p = style.p;
    let n = series.len();
    if n == 0 {
        return;
    }
    let peak = series.iter().map(|t| t.qty).fold(f64::MIN_POSITIVE, f64::max);
    let dx = (g.w - 2. * PAD) / (n - 1).max(1) as f32;
    let base = g.h - 27.;
    let bottom = g.h - 12.;
    g.fill(PAD, base, g.w - 2. * PAD, 0.6, p.faint);
    for (i, t) in series.iter().enumerate() {
        let x = g.w - PAD - i as f32 * dx;
        let size = (t.qty / peak).clamp(0., 1.) as f32;
        let y = base - size * (base - 28.);
        let ink = action(t, p).0;
        let weight = if Some(i) == focus || focus.is_none() { 1. } else { 0.49 };
        let w = (dx * 0.62).clamp(1., 5.);
        g.fill(
            x - w / 2.,
            y,
            w,
            base - y,
            optics::gradient(180., ink.opacity(weight * 0.88), ink.opacity(weight * 0.14)),
        );
        g.fill(x - 0.4, y, 0.8, base - y, ink.opacity(weight * 0.75));
        g.dot((x, y), 1.1, ink.opacity(weight));
        if size >= 0.45 {
            g.bloom((x, y), 6., ink.opacity(weight * 0.4));
        }
        if Some(i) == focus {
            g.fill(x - 0.4, 23., 0.8, base - 19., ink);
            g.dot((x, y), 3.2, ink);
            g.dot((x, y), 1.65, p.background);
        }
    }
    if let Some(i) = focus
        && let Some(t) = series.get(i)
    {
        let (ink, side) = action(t, p);
        let text = if t.extended {
            format!("{} · {}", side, t!("chart.prints.extended"))
        } else {
            side.to_owned()
        };
        g.label(
            (PAD, 11.),
            format!("{}   {text}", t!("chart.depth.hold")),
            11.,
            p.brass,
            Align::Start,
            cx,
        );
        g.label((g.w - PAD, 11.), format::clock(t.time), 11., p.muted, Align::End, cx);
        g.label((PAD, bottom), format::price(t.price, style.decimals), 11., ink, Align::Start, cx);
        g.label(
            (g.w - PAD, bottom),
            format_qty(t.qty, style.whole),
            11.,
            p.foreground,
            Align::End,
            cx,
        );
    } else {
        g.label((PAD, 11.), t!("chart.prints.summary", n = n), 11., p.muted, Align::Start, cx);
        g.label(
            (g.w - PAD, 11.),
            t!("chart.prints.review").to_owned(),
            10.5,
            p.muted,
            Align::End,
            cx,
        );
        if n > 1 {
            g.label(
                (PAD, bottom),
                format::clock(series[n - 1].time),
                10.5,
                p.muted,
                Align::Start,
                cx,
            );
        }
        g.label((g.w - PAD, bottom), format::clock(series[0].time), 10.5, p.muted, Align::End, cx);
    }
    g.fill(PAD, g.h - 0.7, g.w - PAD * 2., 0.7, p.border);
}

impl Render for TradesPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = app_of(&self.model, cx);
        let p = Palette::current(&app, cx);
        let model = self.model.read(cx);
        let market = model.market();
        let spec = model.spec();
        let style = Type {
            decimals: price_decimals(
                model.instrument(),
                market.and_then(|m| m.stats()).map(|s| s.last),
            ),
            whole: whole_qty(model.instrument()),
            p,
        };
        let volume_unit: SharedString = spec
            .and_then(|s| s.volume_unit.clone())
            .unwrap_or_else(|| t!("chart.shares").to_owned())
            .into();
        let price_unit: SharedString =
            spec.map(|s| s.turnover_unit.clone()).unwrap_or_default().into();
        let feed = market.map_or(FeedState::Connecting, |m| m.feed());
        if self.generation != model.generation() {
            self.generation = model.generation();
            self.scroll = UniformListScrollHandle::new();
            self.hold = None;
            self.flash = None;
            self.seen_through = None;
        }
        let live = market.map_or(&[][..], |m| m.trades());
        let rows = self.hold.as_ref().map_or_else(|| Rc::<[Trade]>::from(live), |h| h.0.clone());
        let focus = self.hold.as_ref().map(|h| h.1);
        let flash = if focus.is_none() { self.watch(&rows, cx) } else { None };
        let column = div().id("TradesPanel").flex().flex_col().size_full().text_size(px(12.));
        if rows.is_empty() {
            return column.items_center().justify_center().text_color(p.muted).child(
                if feed == FeedState::Connecting {
                    loading().into_any_element()
                } else {
                    div().child(t!("chart.noTrades")).into_any_element()
                },
            );
        }
        let scope = self.scope(rows.clone(), style, cx);
        let list = gpui_kit::uniform_list("trades", rows.len(), move |range, _, _| {
            range.map(|i| trade_row(i, &rows[i], focus, flash, style)).collect::<Vec<_>>()
        })
        .track_scroll(&self.scroll)
        .size_full();
        column
            .child(scope)
            .child(header_row(price_unit, volume_unit, t!("chart.time").to_owned(), p))
            .child(div().relative().flex_1().min_h_0().child(list).vertical_scrollbar(&self.scroll))
    }
}

fn trade_row(
    i: usize,
    t: &Trade,
    focus: Option<usize>,
    flash: Option<u64>,
    style: Type,
) -> AnyElement {
    let p = style.p;
    let (side, direction) = action(t, p);
    let tip = if t.extended {
        format!("{direction} · {}", t!("chart.prints.extended"))
    } else {
        direction.to_owned()
    };
    let price = format::price(t.price, style.decimals);
    let qty = format_qty(t.qty, style.whole);
    let font = if price.len() + qty.len() > 22 { 10.5 } else { 12. };
    div()
        .id(gpui_kit::ElementId::Name(format!("trade-{i}").into()))
        .h(px(21.))
        .w_full()
        .flex()
        .items_center()
        .px(px(PAD))
        .text_size(px(font))
        .when(focus == Some(i), |row| row.bg(side.opacity(0.17)))
        .when(flash.is_some_and(|old| t.id > old), |row| row.bg(side.opacity(0.09)))
        .when(t.extended, |row| row.border_l_2().border_color(p.brass))
        .hover(|row| row.bg(p.fill))
        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
        .child(tabular(div().text_color(side).whitespace_nowrap().child(price)))
        .child(tabular(div().flex_1().text_right().whitespace_nowrap().child(qty)))
        .child(tabular(
            div()
                .w(relative(TRAILING_COLUMN))
                .flex_none()
                .text_right()
                .whitespace_nowrap()
                .text_color(if t.extended { p.brass } else { p.muted })
                .child(format::clock(t.time)),
        ))
        .into_any_element()
}
