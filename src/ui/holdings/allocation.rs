//! Lift an asset out of the portfolio. Curved and straight views use the
//! same sectors, order, start angles and values. Vertical drag unrolls,
//! horizontal drag rotates, and Space gives a momentary precise reading.

use super::*;
use candlewick_prism::capital::{Geometry, Lens, Sector};
use gpui_kit::{
    Bounds, CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Point,
};
use optics::{Align, Plate};
use std::{cell::RefCell, f32::consts::TAU, rc::Rc};
use summary::{Cause, Name};

const REST: f32 = 1.85;
const PITCH: f32 = 0.555;

use optics::Tween;

impl Name {
    pub(super) fn label(&self) -> &str {
        match self {
            Self::Asset(code) => code,
            Self::Others => t!("common.holdings.others"),
            Self::Stablecoins => t!("holdings.stablecoins"),
        }
    }
}

impl Cause {
    fn label(&self) -> &str {
        match self {
            Self::Asset { name, .. } => name,
            Self::Contracts => t!("common.holdings.positions"),
            Self::Remainder => t!("capital.otherNet"),
        }
    }
}

#[derive(Clone, Copy)]
struct Drag {
    at: Point<Pixels>,
    angle: f32,
    phase: f32,
    moved: bool,
    vertical: bool,
}

#[derive(Default)]
struct Map {
    bounds: Bounds<Pixels>,
    lens: Option<(Geometry, Lens)>,
    labels: Vec<(Bounds<Pixels>, usize)>,
}

impl Map {
    fn pick(&self, pt: Point<Pixels>) -> Option<usize> {
        if let Some((_, index)) = self.labels.iter().find(|(rect, _)| rect.contains(&pt)) {
            return Some(*index);
        }
        let (space, lens) = self.lens.as_ref()?;
        let p = pt - self.bounds.origin;
        space.hit(lens, p.x.into(), p.y.into())
    }
}

pub(in crate::ui) struct Instrument {
    glass: Prism,
    map: Rc<RefCell<Map>>,
    angle: f32,
    opening: Tween,
    lifts: [Tween; 7],
    bars: bool,
    held: bool,
    drag: Option<Drag>,
    hover: Option<usize>,
}

impl Instrument {
    pub(super) fn pose(&self) -> (f32, bool) {
        (self.angle, self.bars)
    }

    pub(super) fn restore(&mut self, (angle, bars): (f32, bool), cx: &gpui_kit::App) {
        self.angle = angle;
        self.bars = bars;
        self.opening = Tween::fixed(f32::from(bars), cx);
    }

    pub fn hit(&self, p: Point<Pixels>) -> Option<usize> {
        self.map.borrow().pick(p)
    }
    pub fn render(
        &mut self,
        shares: &[summary::Share],
        active: Option<Series>,
        p: Palette,
        phase: f32,
        w: &Window,
        cx: &gpui_kit::App,
    ) -> AnyElement {
        let meter = self;
        let spread = meter.opening.frame(w, cx);
        let mut labels = Vec::new();
        let mut start = 0.;
        let slices = shares
            .iter()
            .enumerate()
            .map(|(i, share)| {
                let name = share.name.label().to_owned();
                let ink = series_color(share.series, p);
                let code = if share.name == Name::Stablecoins {
                    Some(t!("capital.stableShort").to_owned())
                } else {
                    share.code.clone()
                };
                let value = summary::weight(share.pct, shares.len(), false);
                labels.push(Label { name, code, value, ink });
                let lift = &mut meter.lifts[i];
                lift.to(f32::from(active == Some(share.series)), 215., cx);
                let fraction = (share.pct / 100.) as f32;
                let slice = Sector {
                    start,
                    share: fraction,
                    rgb: ui::prism::rgb(ink),
                    lift: lift.frame(w, cx),
                };
                start += fraction;
                slice
            })
            .collect();
        let lens = Lens { slices, spread };
        let glass = meter.glass.clone();
        let inputs = meter.map.clone();
        let angle = meter.angle;
        optics::plate(move |g, cx| {
            let space = Geometry::new(g.w, g.h, angle, PITCH, phase, &lens);
            let mut map = Map { bounds: g.bounds, ..Default::default() };
            glass.capital(g, lens.clone(), p.dark, angle, PITCH, phase);
            spokes(g, &mut map, &lens, space, &labels, p, cx);
            map.lens = Some((space, lens));
            *inputs.borrow_mut() = map;
        })
        .size_full()
        .into_any_element()
    }

    pub fn new(cx: &gpui_kit::App) -> Self {
        let rest = Tween::fixed(0., cx);
        Self {
            glass: Prism::default(),
            map: Default::default(),
            angle: REST,
            opening: rest,
            lifts: [rest; 7],
            bars: false,
            held: false,
            drag: None,
            hover: None,
        }
    }

    fn sync<V: 'static>(&mut self, cx: &mut Context<V>) {
        self.opening.to(f32::from(self.bars || self.held), 532., cx);
        cx.notify();
    }
    pub fn hold<V: 'static>(&mut self, held: bool, cx: &mut Context<V>) {
        if self.held != held {
            self.held = held;
            self.sync(cx);
        }
    }
    pub fn deactivate<V: 'static>(&mut self, cx: &mut Context<V>) {
        self.hover = None;
        self.drag = None;
        self.held = false;
        self.sync(cx);
    }
    pub fn reset<V: 'static>(&mut self, cx: &mut Context<V>) {
        self.bars = false;
        self.angle = REST;
        self.deactivate(cx);
    }
}

struct Label {
    name: String,
    code: Option<String>,
    value: String,
    ink: Hsla,
}

impl Label {
    // The sector and its leader keep their pigment. Small type on the
    // glass needs some of the foreground ink, especially the violet.
    fn text(&self, p: Palette) -> Hsla {
        ui::mix_color(self.ink, p.foreground, 0.42)
    }
}

fn spokes(
    g: &mut Plate,
    map: &mut Map,
    lens: &Lens,
    space: Geometry,
    labels: &[Label],
    p: Palette,
    cx: &mut gpui_kit::App,
) {
    let flat = lens.spread;
    if flat > 0.67 {
        let opacity = ((flat - 0.67) / 0.33).min(1.);
        let (left, w) = space.bar_area();
        for tick in 0..=4 {
            let x = left + tick as f32 * w / 4.;
            let ink = if tick == 0 { p.faint } else { p.border };
            g.fill(x, 15., 0.72, g.h - 23., ink.opacity(opacity));
            g.label(
                (x, 7.),
                format!("{}%", tick * 25),
                10.,
                p.muted.opacity(opacity),
                Align::Center,
                cx,
            );
        }
        for (index, label) in labels.iter().enumerate() {
            let y = space.row(index);
            g.fill(left, y, w, 0.7, p.border.opacity(opacity));
            g.fit(
                (left - 12., y),
                label.name.clone(),
                (11., left - 14.),
                label.text(p).opacity(opacity),
                Align::End,
                cx,
            );
            g.label(
                (g.w - 4., y),
                label.value.clone(),
                11.,
                p.foreground.opacity(opacity),
                Align::End,
                cx,
            );
        }
        return;
    }
    if flat > 0.25 {
        return;
    }
    let alpha = (1. - flat * 4.).max(0.);
    let mid = g.w * 0.5;
    let margin = mid - space.outer_radius();
    for left in [false, true] {
        let mut side = Vec::with_capacity(labels.len());
        let mut heights = Vec::new();
        for (index, &slice) in lens.slices.iter().enumerate() {
            let origin = space.point(slice, index, 0.5, 0.98, 0.);
            if (origin.0 < mid) != left {
                continue;
            }
            side.push((index, origin));
            heights.push(origin.1);
        }
        let dense = heights.len() as f32 * 29. > g.h;
        let pad = if dense { 10. } else { 18. };
        let arranged =
            optics::layout_labels(&heights, pad, g.h - pad, if dense { 20. } else { 34. });
        for ((index, (x, y)), target) in side.into_iter().zip(arranged) {
            let label = &labels[index];
            let ink = label.ink;
            let width = margin.clamp(43., 124.);
            let (sign, edge, align, text) = if left {
                (-1., width, Align::End, width - 4.)
            } else {
                (1., g.w - width, Align::Start, g.w - width + 4.)
            };
            let elbow = (x + sign * ((x - edge).abs() * 0.33).min(13.), y);
            g.stroke(
                [(x, y), elbow, (edge - 6. * sign, target), (edge, target)],
                0.88,
                ink.opacity(0.69 * alpha),
            );
            g.dot((x, y), 2.35, ink.opacity(alpha));
            g.dot((x, y), 1.08, p.background.opacity(alpha));
            if dense {
                g.label(
                    (text, target),
                    label.value.clone(),
                    10.,
                    label.text(p).opacity(alpha),
                    align,
                    cx,
                );
            } else {
                let name = if let Some(code) = &label.code
                    && optics::text_width(g.window, label.name.clone(), 9.5) > width - 4.
                {
                    code
                } else {
                    &label.name
                };
                g.fit(
                    (text, target - 7.),
                    name.clone(),
                    (11., width - 4.),
                    label.text(p).opacity(alpha),
                    align,
                    cx,
                );
                g.fit(
                    (text, target + 7.),
                    label.value.clone(),
                    (11., width - 4.),
                    p.foreground.opacity(alpha),
                    align,
                    cx,
                );
            }
            let x = if left { 0. } else { g.w - width };
            map.labels.push((g.rect(x, target - pad + 2., width, 2. * pad - 3.), index));
        }
    }
}

impl HoldingsView {
    fn pick_share(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.sort == Sort::Change {
            if let Some(row) = self.overview.drivers.get(i) {
                match &row.cause {
                    Cause::Asset { key, .. } => cx.emit(Explore::Asset(key.clone())),
                    Cause::Contracts => self.tab(Tab::Positions, w, cx),
                    Cause::Remainder => self.tab(Tab::Assets, w, cx),
                }
            }
            return;
        }
        if let Some(part) = self.overview.shares.get(i) {
            let group = part.series;
            if matches!(part.name, Name::Asset(_)) {
                if let Some((key, _)) = self.overview.series.iter().find(|(_, s)| **s == group) {
                    cx.emit(Explore::Asset(key.clone()));
                }
            } else {
                let prior = self.emphasis;
                self.tab(Tab::Assets, w, cx);
                self.emphasis = (prior != Some(group)).then_some(group);
                if let Some(index) = self.overview.rows.iter().position(|r| r.group == group) {
                    self.scroll.scroll_to_item(index, ScrollStrategy::Center);
                } else if self.overview.dust > 0 {
                    self.small = true;
                    self.rebuild();
                    if let Some(index) = self.overview.rows.iter().position(|r| r.group == group) {
                        self.scroll.scroll_to_item(index, ScrollStrategy::Center);
                    }
                }
            }
        }
    }

    pub(super) fn highlighted(&self) -> Option<Series> {
        if self.sort != Sort::Value {
            return None;
        }
        if let Some(i) = self.allocation.hover {
            return self.overview.shares.get(i).map(|s| s.series);
        }
        if let Some(key) = &self.hover
            && self
                .book
                .funds
                .assets
                .iter()
                .any(|a| a.id == *key && a.value.is_some_and(|v| v > 0.))
        {
            return self.overview.series.get(key).copied();
        }
        self.emphasis
    }

    pub(super) fn selected_driver(&self) -> Option<&Cause> {
        if self.sort != Sort::Change {
            return None;
        }
        self.overview.drivers.get(self.allocation.hover?).map(|v| &v.cause)
    }

    fn down(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        if self.sort == Sort::Value && event.click_count >= 2 {
            self.allocation.reset(cx);
            return;
        }
        let meter = &mut self.allocation;
        meter.drag = Some(Drag {
            at: event.position,
            angle: meter.angle,
            phase: meter.opening.sample(cx),
            moved: false,
            vertical: false,
        });
        cx.notify();
    }

    fn motion(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let meter = &mut self.allocation;
        if let Some(drag) = meter.drag.as_mut()
            && e.pressed_button == Some(MouseButton::Left)
            && self.sort == Sort::Value
        {
            let d = e.position - drag.at;
            let x = f32::from(d.x);
            let y = f32::from(d.y);
            if !drag.moved && x.abs().max(y.abs()) > 3. {
                drag.moved = true;
                drag.vertical = y.abs() > x.abs() || drag.phase > 0.5;
            }
            if drag.moved {
                meter.hover = None;
                if drag.vertical {
                    let open = (drag.phase + y / 119.).clamp(0., 1.);
                    meter.opening = Tween::fixed(open, cx);
                } else {
                    meter.angle = drag.angle + x * 0.012;
                }
                cx.notify();
            }
            return;
        }
        let index = meter.map.borrow().pick(e.position);
        if index != meter.hover {
            meter.hover = index;
            cx.notify();
        }
    }

    fn up(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.allocation.drag.take() else { return };
        if drag.moved {
            if drag.vertical {
                self.allocation.bars = self.allocation.opening.target > 0.5;
                self.allocation.sync(cx);
            } else {
                self.allocation.angle = self.allocation.angle.rem_euclid(TAU);
            }
        } else {
            let pick = self.allocation.map.borrow().pick(e.position);
            if let Some(i) = pick {
                self.pick_share(i, w, cx);
            }
        }
        cx.notify();
    }

    fn readings(&self) -> String {
        let unit = self.currency().code();
        if self.sort == Sort::Value {
            let shares = &self.overview.shares;
            shares
                .iter()
                .map(|part| {
                    format!(
                        "{}  {}  {} {unit}",
                        part.name.label(),
                        summary::weight(part.pct, shares.len(), true),
                        self.amount(Some(part.value))
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            self.overview
                .drivers
                .iter()
                .map(|row| {
                    format!("{}  {} {unit}", row.cause.label(), self.movement(Some(row.change)))
                })
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    pub(super) fn distribution(
        &mut self,
        h: f32,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let reading = self.sort == Sort::Value;
        let phase = self.entered.phase(715., w, cx);
        let pressed = self.allocation.bars || self.allocation.held;
        let note = if reading {
            let sum = summary::positive(&self.book.funds.assets);
            format!(
                "{}   {} {}\n{}",
                t!("capital.positive"),
                self.amount(Some(sum)),
                self.currency().code(),
                t!("capital.equityHint")
            )
        } else {
            t!("capital.moveHint").to_owned()
        };
        let title = if reading { t!("capital.group") } else { t!("capital.drivers") };
        let mut header = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .h(px(32.))
            .child(
                div()
                    .id("capital-why")
                    .role(Role::Label)
                    .aria_label(title)
                    .aria_value(note.clone())
                    .test_support()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .tooltip(move |w, cx| Tooltip::new(note.clone()).build(w, cx))
                    .child(title)
                    .child(Icon::new(IconName::Info).size(px(11.))),
            )
            .child(div().flex_1());
        if reading {
            for (flat, id, label, icon) in [
                (false, "coil", t!("capital.coil"), IconName::RotateCcw),
                (true, "unroll", t!("capital.ranks"), IconName::Layers),
            ] {
                header = header.child(
                    Button::new(id)
                        .xsmall()
                        .ghost()
                        .icon(icon)
                        .label(label)
                        .accessibility_label(label)
                        .tooltip(t!("capital.rotate"))
                        .when(pressed == flat, |s| s.text_color(p.glow).bg(p.glow.alpha(0.105)))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            let meter = &mut this.allocation;
                            meter.bars = flat;
                            if !flat {
                                meter.angle = REST;
                            }
                            w.focus(&this.focus, cx);
                            meter.sync(cx);
                        })),
                );
            }
        } else {
            header = header
                .child(div().text_size(px(11.)).text_color(p.muted).child(self.currency().code()));
        }
        let empty = if reading {
            self.overview.shares.is_empty()
        } else {
            self.overview.drivers.is_empty()
        };
        let block =
            div().flex_1().min_w_0().h(px(h)).pr(px(19.)).pt_2().flex().flex_col().child(header);
        if empty {
            let msg = if reading { t!("capital.noValue") } else { t!("capital.noneMoved") };
            return block.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div().flex_1().min_h_0().w_full().child(
                            self.emblem
                                .element(candlewick_prism::Glass::Mark, p, phase, (-0.5, 0.33))
                                .size_full(),
                        ),
                    )
                    .child(div().text_size(px(11.)).text_color(p.muted).child(msg)),
            );
        }
        let chart =
            if reading { self.allocation(p, phase, w, cx) } else { self.contributors(p, phase) };
        block.child(
            div()
                .id("capital-view")
                .when(w.is_a11y_active(), |el| {
                    el.role(Role::Image).aria_label(title).aria_description(self.readings())
                })
                .test_support()
                .flex_1()
                .min_h_0()
                .cursor(if !reading || pressed {
                    CursorStyle::PointingHand
                } else if self.allocation.drag.is_some() {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
                .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
                .on_mouse_move(cx.listener(Self::motion))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::up))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::up))
                .on_hover(cx.listener(|this, inset: &bool, _, cx| {
                    if !*inset {
                        this.allocation.hover = None;
                        cx.notify();
                    }
                }))
                .child(chart),
        )
    }

    fn allocation(
        &mut self,
        p: Palette,
        phase: f32,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.allocation.render(&self.overview.shares, self.highlighted(), p, phase, w, cx)
    }

    fn contributors(&self, p: Palette, phase: f32) -> AnyElement {
        let labels: Vec<_> = self
            .overview
            .drivers
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let active = matches!(&row.cause, Cause::Asset { key, .. } if self.hover.as_ref() == Some(key));
                let name = row.cause.label().to_owned();
                (
                    name,
                    row.change,
                    self.movement(Some(row.change)),
                    active || self.allocation.hover == Some(i),
                )
            })
            .collect();
        let map = self.allocation.map.clone();
        optics::plate(move |g, cx| {
            let mut links = Map { bounds: g.bounds, ..Default::default() };
            let max = labels.iter().map(|(_, v, _, _)| v.abs()).fold(0., f64::max);
            let spacing = (g.h / labels.len() as f32).min(47.);
            let y0 = (g.h - spacing * labels.len() as f32) * 0.5;
            let left = (g.w * 0.246).min(129.);
            let right = g.w - (g.w * 0.242).min(116.);
            let mid = (left + right) * 0.5;
            let gain = (right - left) * 0.5;
            g.fill(mid - 0.5, y0, 0.9, g.h - 2. * y0, p.faint);
            for (i, (name, change, value, active)) in labels.iter().enumerate() {
                let y = y0 + (i as f32 + 0.5) * spacing;
                let ink = p.amount(Some(*change));
                let length = gain * (*change / max) as f32;
                let x = mid + length;
                let top = y - spacing * 0.5;
                if *active {
                    g.fill(0., top, g.w, spacing, ink.alpha(0.066));
                }
                g.fit(
                    (0., y),
                    name.clone(),
                    (11., left - 6.),
                    if *active { ink } else { p.foreground },
                    Align::Start,
                    cx,
                );
                g.label((g.w - 2., y), value.clone(), 11., ink, Align::End, cx);
                g.fill(left, y, right - left, 0.75, p.border);
                let beam = if *active { 6.5 } else { 5. };
                g.fill(
                    x.min(mid),
                    y - beam,
                    length.abs(),
                    2. * beam,
                    optics::gradient(180., ink.alpha(0.69), ink.alpha(0.08)),
                );
                g.fill(x.min(mid), y - beam, length.abs(), 1., ink.opacity(0.94));
                g.fill(x.min(mid), y + beam, length.abs(), 0.75, ink.opacity(0.47));
                for j in 0..(length.abs() / 3.7) as usize {
                    let along = j as f32 * 3.7;
                    g.fill(
                        mid + length.signum() * along,
                        y - beam,
                        0.65,
                        beam * 2.,
                        ink.opacity(0.45),
                    );
                }
                g.bloom((x, y), 9., ink.opacity(0.66));
                g.fill(x - 0.8, y - beam - 2., 1.6, beam * 2. + 4., ink);
                let sweep = phase * 1.49 - i as f32 * 0.071;
                if (0.0..1.).contains(&sweep) {
                    g.sparkle((mid + length * sweep, y - beam), 4., ink);
                }
                links.labels.push((g.rect(0., top, g.w, spacing), i));
            }
            *map.borrow_mut() = links;
        })
        .size_full()
        .into_any_element()
    }
}
