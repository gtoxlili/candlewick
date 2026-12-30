//! Analysis drawings and chart input.

mod paint;

use super::{
    analysis::{Press, Tool},
    datum::{self, Datum},
    geometry::{self, Frame, HitPart, Point},
    model_state::ChartModel,
    ruler, volume,
};
use crate::{format, ui::theme::Palette};
use gpui_kit::{
    App as GpuiApp, Bounds, Context, CursorStyle, Entity, EntityId, FocusHandle,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, PinchEvent, Pixels, Render, ScrollEvent, StatefulInteractiveElement, Styled,
    TestSupportExt as _, Window, canvas, div, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

struct Pan {
    start: f64,
    dragging: bool,
    samples: [(f64, Option<Instant>); 8],
    next: usize,
}

impl Pan {
    fn new(start: f64) -> Self {
        Self { start, dragging: false, samples: [(0., None); 8], next: 0 }
    }

    fn moved(&mut self, x: f64, at: Instant) -> Option<(bool, f64)> {
        let started = !self.dragging;
        if started {
            if (x - self.start).abs() < 4. {
                return None;
            }
            self.dragging = true;
            self.start = x;
        }
        self.samples[self.next % 8] = (x, Some(at));
        self.next += 1;
        Some((started, x - self.start))
    }
}

#[derive(Debug, PartialEq)]
enum WheelAction {
    Scroll(f64),
    Zoom(f64),
}

fn wheel_action(dx: f64, dy: f64, control: bool) -> WheelAction {
    if control {
        WheelAction::Zoom((dy * 0.01).exp())
    } else if dx.abs() > dy.abs() {
        WheelAction::Scroll(dx)
    } else {
        WheelAction::Zoom((dy * 0.002).exp())
    }
}

fn candle_at(
    candles: &[crate::market::Candle],
    time: f64,
    interval: f64,
) -> Option<crate::market::Candle> {
    let index = candles.partition_point(|c| c.time <= time).checked_sub(1)?;
    let candle = candles[index];
    (time < candle.time + interval).then_some(candle)
}

pub(super) struct Aim(pub f64);
impl gpui_kit::EventEmitter<Aim> for Overlay {}

pub struct Overlay {
    marks: Rc<[(f64, crate::alerts::Direction)]>,
    model: Entity<ChartModel>,
    peers: Option<[EntityId; 2]>,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    cache: Rc<RefCell<paint::TextCache>>,
    pan: Option<Pan>,
    anchor: Option<ruler::Stamp>,
    volume_scrub: Option<f64>,
    calibrating: Option<u64>,
    last_drag: Option<Instant>,
    free: bool,
}

impl Overlay {
    pub fn new(model: Entity<ChartModel>, cx: &mut Context<Self>) -> Self {
        Self {
            model,
            peers: None,
            marks: Default::default(),
            focus: cx.focus_handle(),
            bounds: Rc::new(Cell::new(Bounds::default())),
            cache: Rc::new(RefCell::new(paint::TextCache::default())),
            pan: None,
            anchor: None,
            volume_scrub: None,
            calibrating: None,
            last_drag: None,
            free: false,
        }
    }
    pub(super) fn observe_alerts(
        &mut self,
        panel: &Entity<super::alerts::AlertsPanel>,
        cx: &mut Context<Self>,
    ) {
        self.marks = panel.read(cx).marks().into();
        cx.observe(panel, |overlay, panel, cx| {
            let next = panel.read(cx).marks();
            if &*overlay.marks != next.as_slice() {
                overlay.marks = next.into();
                cx.notify();
            }
        })
        .detach();
    }

    fn aim(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let point = self.local(e.position);
        let Some(frame) = Self::frame_at(model, point) else {
            return;
        };
        let map = geometry::dated(&frame, model.analysis().candles());
        if frame.settled < 0.98 || !map.plot().contains(point) {
            return;
        }
        let anchor = geometry::snap(&frame, &map, point, frame.candle_width, e.modifiers.alt);
        if crate::alerts::valid_price(anchor.price) {
            cx.emit(Aim(anchor.price));
            cx.stop_propagation();
        }
    }

    pub fn set_peers(&mut self, peers: [EntityId; 2]) {
        self.peers = Some(peers);
    }
    fn notify_peers(&self, cx: &mut GpuiApp) {
        if let Some(peers) = self.peers {
            for peer in peers {
                GpuiApp::notify(cx, peer);
            }
        }
    }
    fn local(&self, p: gpui_kit::Point<Pixels>) -> Point {
        let origin = self.bounds.get().origin;
        Point { x: f32::from(p.x - origin.x) as f64, y: f32::from(p.y - origin.y) as f64 }
    }
    fn frame_at(model: &ChartModel, p: Point) -> Option<Frame> {
        let mut frame = model.frame.get()?;
        let map = geometry::dated(&frame, model.analysis().candles());
        if map.plot().contains(p) {
            let candles = model.analysis().candles();
            let interval = model.market().map_or(60., |m| f64::from(m.interval()));
            let time = map.time(p.x);
            frame.hover = if frame.spacing > 0. {
                map.hover(p.x)
            } else {
                candle_at(candles, time, interval)
            };
        } else {
            frame.hover = None;
        }
        Some(frame)
    }
    fn stamp(&self, p: Point, cx: &GpuiApp) -> Option<ruler::Stamp> {
        let model = self.model.read(cx);
        let a = model.analysis();
        if self.pan.is_some() || a.tool != Tool::Cursor || a.dragging() || a.drafting() {
            return None;
        }
        let frame = Self::frame_at(model, p)?;
        if frame.settled < 0.98 {
            return None;
        }
        ruler::Stamp::at(model, frame.hover?)
    }
    pub(super) fn release_ruler(&mut self, cx: &mut Context<Self>) {
        let held = self.anchor.take().is_some();
        ruler::leave(self.model.entity_id(), cx);
        if held {
            cx.notify();
        }
    }
    fn probe(&self, p: Option<Point>, cx: &mut Context<Self>) {
        if let Some(end) = p.and_then(|p| self.stamp(p, cx)) {
            ruler::preview(self.model.entity_id(), self.anchor.unwrap_or(end), end, cx);
        } else {
            ruler::leave(self.model.entity_id(), cx);
        }
    }
    fn shift(
        &mut self,
        e: &gpui_kit::ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.anchor.is_some() {
            return;
        }
        let mods = e.modifiers;
        let point = if mods.shift && !mods.alt && !mods.control && !mods.platform {
            self.model.read(cx).analysis().pointer
        } else {
            None
        };
        self.probe(point, cx);
    }
    fn down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.free = e.modifiers.alt;
        let p = self.local(e.position);
        let mods = e.modifiers;
        if mods.shift
            && !mods.alt
            && !mods.platform
            && !mods.control
            && self.model.read(cx).analysis().tool == Tool::Cursor
        {
            self.anchor = self.stamp(p, cx);
            self.probe(Some(p), cx);
            cx.notify();
            return;
        }
        self.release_ruler(cx);
        self.volume_scrub = None;
        self.calibrating = None;
        if !mods.shift && !mods.control && !mods.platform && datum::rail(self.model.read(cx), p) {
            self.calibrating = Some(self.model.read(cx).generation());
            self.calibrate(p, cx);
            cx.stop_propagation();
            return;
        }
        if !mods.modified()
            && let Some(hit) = volume::hit(self.model.read(cx), p)
        {
            self.model.update(cx, |m, cx| volume::click(m, hit, cx));
            if let volume::Hit::Bar(time) = hit {
                self.volume_scrub = Some(time);
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let double = e.click_count >= 2
            && self.last_drag.is_none_or(|t| t.elapsed() > Duration::from_millis(500));
        let press = self.model.update(cx, |model, cx| {
            model.analysis_mut().panning = false;
            model.update_clock(epoch_now());
            let frame = Self::frame_at(model, p);
            let interval = model.market().map_or(60., |m| f64::from(m.interval()));
            if double && model.analysis().tool == Tool::Cursor && model.analysis().hovered.is_none()
            {
                if model.presentation() == crate::market::Presentation::Trading {
                    model.viewport_mut().reset();
                    model.viewport_changed(cx);
                } else {
                    model.select_overview_range(90, cx);
                }
                return Press::Draw;
            }
            let press =
                model.analysis_mut().pointer_down(p, frame.as_ref(), interval, e.modifiers.alt);
            model.analysis_changed(cx);
            press
        });
        self.pan = (press == Press::Pan).then(|| Pan::new(p.x));
        cx.notify();
    }
    fn calibrate(&mut self, p: Point, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        if self.calibrating != Some(m.generation()) {
            self.calibrating = None;
            return;
        }
        let Some(frame) = Self::frame_at(m, p) else {
            return;
        };
        let Some(value) = Datum::pick(m, frame, p, self.free, &self.marks) else {
            return;
        };
        self.model.update(cx, |m, cx| {
            m.analysis_mut().pointer_leave();
            if m.datum != Some(value) {
                m.datum = Some(value);
                cx.notify();
            }
        });
        self.notify_peers(cx);
        cx.notify();
    }
    fn moved(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.free = e.modifiers.alt;
        let p = self.local(e.position);
        if self.calibrating.is_some() {
            if e.pressed_button == Some(MouseButton::Left) {
                self.calibrate(p, cx);
                return;
            }
            self.calibrating = None;
        }
        if let Some(prev) = self.volume_scrub {
            self.volume_scrub = (e.pressed_button == Some(MouseButton::Left))
                .then(|| self.model.update(cx, |m, cx| volume::drag(m, p, prev, cx)));
        }
        if self.anchor.is_some() && e.pressed_button != Some(MouseButton::Left) {
            self.release_ruler(cx);
        }
        let mods = e.modifiers;
        if self.anchor.is_some() || (mods.shift && !mods.alt && !mods.control && !mods.platform) {
            self.probe(Some(p), cx);
        } else {
            ruler::leave(self.model.entity_id(), cx);
        }
        let has_peers = self.peers.is_some();
        self.model.update(cx, |model, cx| {
            let frame = Self::frame_at(model, p);
            let interval = model.market().map_or(60., |m| f64::from(m.interval()));
            model.analysis_mut().pointer_move(p, frame.as_ref(), interval, e.modifiers.alt);
            model.analysis_changed(cx);
            if !has_peers {
                cx.notify();
            }
        });
        if let Some(pan) = &mut self.pan
            && let Some((started, dx)) = pan.moved(p.x, Instant::now())
        {
            if started {
                self.model.update(cx, |m, cx| {
                    m.analysis_mut().panning = true;
                    m.update_clock(epoch_now());
                    m.viewport_mut().drag_start();
                    m.viewport_changed(cx);
                });
            }
            self.model.update(cx, |m, cx| {
                let (viewport, dates) = m.timeline();
                viewport.drag_to(dx, dates);
                m.viewport_changed(cx);
            });
        }
        self.notify_peers(cx);
        cx.notify();
    }
    fn up(&mut self, e: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.calibrating.is_some() {
            self.free = e.modifiers.alt;
            self.calibrate(self.local(e.position), cx);
            self.calibrating = None;
            cx.notify();
            return;
        }
        if self.volume_scrub.take().is_some() {
            if !self.bounds.get().contains(&e.position) {
                self.model.update(cx, |m, cx| {
                    m.analysis_mut().pointer_leave();
                    m.analysis_changed(cx);
                });
                self.notify_peers(cx);
            }
            cx.notify();
            return;
        }
        if let Some(a) = self.anchor.take() {
            if let Some(b) = self.stamp(self.local(e.position), cx) {
                ruler::pin(self.model.entity_id(), a, b, cx);
            } else {
                ruler::leave(self.model.entity_id(), cx);
            }
            cx.notify();
            return;
        }
        if self.pan.is_none() && !self.model.read(cx).analysis().dragging() {
            return;
        }
        let p = self.local(e.position);
        self.model.update(cx, |m, cx| {
            m.analysis_mut().panning = false;
            if m.analysis().dragging() {
                let frame = Self::frame_at(m, p);
                let interval = m.market().map_or(60., |market| f64::from(market.interval()));
                m.analysis_mut().pointer_move(p, frame.as_ref(), interval, e.modifiers.alt);
                m.analysis_mut().pointer_up();
            }
            if !self.bounds.get().contains(&e.position) {
                m.analysis_mut().pointer_leave();
            }
            m.analysis_changed(cx);
            cx.notify();
        });
        if let Some(pan) = self.pan.take()
            && pan.dragging
        {
            self.last_drag = Some(Instant::now());
            let now = Instant::now();
            let earliest = pan
                .samples
                .iter()
                .filter_map(|(x, t)| t.map(|t| (*x, t)))
                .filter(|(_, t)| now.duration_since(*t) <= Duration::from_millis(100))
                .min_by_key(|(_, t)| *t);
            let speed = earliest.map_or(0., |(x, t)| {
                let ms = now.duration_since(t).as_secs_f64() * 1000.;
                if ms > 0. { (p.x - x) / ms } else { 0. }
            });
            let glide = self.model.update(cx, |m, cx| {
                m.update_clock(epoch_now());
                let glide = m.viewport_mut().drag_end(speed);
                m.viewport_changed(cx);
                glide
            });
            if glide {
                Self::glide(window, cx);
            }
        }
        cx.notify();
    }
    fn glide(window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, window, cx| {
            let again = this.model.update(cx, |m, cx| {
                m.update_clock(epoch_now());
                let (viewport, dates) = m.timeline();
                let again = viewport.glide_tick(dates);
                m.viewport_changed(cx);
                again
            });
            if again {
                Self::glide(window, cx);
            }
        });
    }
    fn scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = e.delta.pixel_delta(px(16.));
        let dx = -(f32::from(delta.x) as f64);
        let dy = -(f32::from(delta.y) as f64);
        let x = self.local(e.position).x;
        self.model.update(cx, |m, cx| {
            m.update_clock(epoch_now());
            let (viewport, dates) = m.timeline();
            match wheel_action(dx, dy, e.modifiers.control) {
                WheelAction::Scroll(dx) => viewport.scroll_by(dx, dates),
                WheelAction::Zoom(factor) => viewport.zoom(factor, x, dates),
            }
            m.viewport_changed(cx);
        });
        cx.stop_propagation();
    }
    fn pinch(&mut self, e: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let x = self.local(e.position).x;
        self.model.update(cx, |m, cx| {
            m.update_clock(epoch_now());
            let (viewport, dates) = m.timeline();
            viewport.zoom(1. / (1. + f64::from(e.delta)).max(0.01), x, dates);
            m.viewport_changed(cx);
        });
        cx.stop_propagation();
    }
    /// The handle the chart window keeps focused, so its keys reach the
    /// window's element tree.
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }
}

fn epoch_now() -> f64 {
    crate::calendar::now().as_secs_f64()
}

impl Render for Overlay {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.clone();
        let state = model.read(cx);
        let palette = Palette::current(state.app(), cx);
        let cursor = if self.calibrating.is_some()
            || state.analysis().pointer.is_some_and(|p| datum::rail(state, p))
        {
            CursorStyle::ResizeUpDown
        } else if self.volume_scrub.is_some()
            || self.pan.as_ref().is_some_and(|p| p.dragging)
            || state.analysis().dragging()
        {
            CursorStyle::ClosedHand
        } else if state
            .analysis()
            .pointer
            .and_then(|p| volume::hit(state, p))
            .is_some_and(|hit| hit != volume::Hit::Empty)
        {
            CursorStyle::PointingHand
        } else if state.analysis().tool != Tool::Cursor {
            CursorStyle::Crosshair
        } else if let Some(hit) = &state.analysis().hovered {
            if hit.part == HitPart::Body {
                CursorStyle::PointingHand
            } else {
                CursorStyle::OpenHand
            }
        } else {
            CursorStyle::Crosshair
        };
        let cache = self.cache.clone();
        let marks = self.marks.clone();
        let bounds = self.bounds.clone();
        let panning = self.pan.as_ref().is_some_and(|p| p.dragging);
        let pressed = self.pan.is_some()
            || self.calibrating.is_some()
            || self.volume_scrub.is_some()
            || self.anchor.is_some()
            || state.analysis().dragging();
        let free = self.free;
        // Drawings and indicators sit in the frame's coordinates: they step
        // aside while the chart re-forms into another interval.
        let settled = state.frame.get().map_or(1.0, |frame| frame.settled) as f32;
        let pulse = ruler::phase(w, cx);
        let weak = cx.weak_entity();
        div()
            .id("Overlay")
            .test_support()
            .size_full()
            .opacity(settled)
            .track_focus(&self.focus)
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::aim))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::up))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .on_modifiers_changed(cx.listener(Self::shift))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered && this.pan.is_none() && !this.model.read(cx).analysis().dragging() {
                    ruler::leave(this.model.entity_id(), cx);
                    let has_peers = this.peers.is_some();
                    this.model.update(cx, |m, cx| {
                        m.analysis_mut().pointer_leave();
                        m.analysis_changed(cx);
                        if !has_peers {
                            cx.notify();
                        }
                    });
                    this.notify_peers(cx);
                    cx.notify();
                }
            }))
            .child({
                let prepaint_model = model.clone();
                let peers = self.peers;
                canvas(
                    move |rect, _, cx| {
                        bounds.set(rect);
                        let mut hover_changed = false;
                        prepaint_model.update(cx, |model, cx| {
                            let Some(mut frame) = model.frame.get() else {
                                return;
                            };
                            let interval = model.market().map_or(60., |m| f64::from(m.interval()));
                            if let Some(pointer) = model.analysis().pointer
                                && let Some(next) = Self::frame_at(model, pointer)
                            {
                                frame.hover = next.hover;
                                let before =
                                    (model.analysis().snapped, model.analysis().hovered_candle);
                                model.analysis_mut().pointer_move(
                                    pointer,
                                    Some(&frame),
                                    interval,
                                    free,
                                );
                                let after =
                                    (model.analysis().snapped, model.analysis().hovered_candle);
                                model.analysis_changed(cx);
                                hover_changed = before != after;
                                if hover_changed && peers.is_none() {
                                    cx.notify();
                                }
                            }
                            // A rail or margin can have a horizontal time without a
                            // price hit. Only the canvas owns the shared frame. Writing
                            // the overlay’s filtered result back would invalidate the
                            // same stationary pointer on every tick.
                        });
                        if hover_changed && let Some([_, hover_id]) = peers {
                            GpuiApp::notify(cx, hover_id);
                        }
                    },
                    move |bounds, _, window, cx| {
                        if pressed {
                            let weak = weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase == gpui_kit::DispatchPhase::Bubble
                                        && !bounds.contains(&event.position)
                                    {
                                        let _ = weak
                                            .update(cx, |this, cx| this.moved(event, window, cx));
                                    }
                                },
                            );
                        }
                        model.update(cx, |model, cx| {
                            let Some(mut frame) = model.frame.get() else {
                                return;
                            };
                            if let Some(pointer) = model.analysis().pointer
                                && let Some(next) = Self::frame_at(model, pointer)
                            {
                                frame.hover = next.hover;
                            }
                            let interval = model.market().map_or(60., |m| f64::from(m.interval()));
                            let decimals = format::decimals(
                                model.market().and_then(|m| m.stats()).map_or(0., |s| s.last),
                                model.instrument().and_then(|i| i.decimals),
                            );
                            let day_offset = model.spec().map_or(0, |s| s.date_offset());
                            volume::draw(model, frame, bounds, palette, window, cx);
                            paint::paint(
                                bounds,
                                frame,
                                model.analysis(),
                                paint::PaintOptions {
                                    palette,
                                    interval,
                                    decimals,
                                    day_offset,
                                    panning,
                                    cost: model.cost_basis(),
                                    decline: if model.inspect_decline {
                                        super::panels::profile::decline(
                                            model.visible_observations(true),
                                        )
                                    } else {
                                        None
                                    },
                                    marks: &marks,
                                    located: model.located,
                                    link: ruler::Reading::read(model, cx).map(|r| (r, pulse)),
                                },
                                &mut cache.borrow_mut(),
                                window,
                                cx,
                            );
                        });
                    },
                )
                .size_full()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_gestures_pan_horizontally_and_zoom_vertically() {
        assert_eq!(wheel_action(-24., 3., false), WheelAction::Scroll(-24.));
        let WheelAction::Zoom(factor) = wheel_action(0., 100., false) else { panic!() };
        assert!((factor - 1.221_402_758_160_169_9).abs() < 1e-12);
        let WheelAction::Zoom(pinch) = wheel_action(0., -10., true) else { panic!() };
        assert!((pinch - 0.904_837_418_035_959_5).abs() < 1e-12);
    }

    #[test]
    fn pointer_slop_does_not_move_the_view_before_a_drag_starts() {
        let now = Instant::now();
        let mut pan = Pan::new(100.);
        assert_eq!(pan.moved(103., now), None);
        assert_eq!(pan.moved(104., now), Some((true, 0.)));
        assert_eq!(pan.moved(144., now), Some((false, 40.)));
    }

    #[test]
    fn hover_finds_the_candle_covering_time_and_leaves_gaps_empty() {
        let candle = |time| crate::market::Candle {
            time,
            open: 1.,
            high: 1.,
            low: 1.,
            close: 1.,
            turnover: Default::default(),
            origin: Default::default(),
        };
        let candles = [candle(100.), candle(220.)];
        let at = |time| candle_at(&candles, time, 60.).map(|c| c.time);
        assert_eq!(at(99.), None);
        assert_eq!(at(100.), Some(100.));
        assert_eq!(at(159.9), Some(100.));
        assert_eq!(at(160.), None);
        assert_eq!(at(220.), Some(220.));
        assert_eq!(at(280.), None);
    }
}
