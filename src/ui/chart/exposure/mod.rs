//! Look between consecutive ticker messages without synthesizing trades,
//! equating receipt with execution, or changing the provider's statistics.
mod plot;
mod record;
mod view;

use super::{
    ChartView, Study, StudyEvent,
    market::pulses::{self, Pulse},
    model_state::ChartModel,
};
use crate::{
    app::{App, Topic},
    format,
    market::TradeDirection,
    model::Instrument,
    ui::{
        self,
        optics::{self, Align, Plate, Tween},
        prism::Prism,
        theme::Palette,
    },
};
use candlewick_prism::exposure::{BASE, FLOOR, INSET, Pose, ROOF, Scale, Strip};
use gpui_kit::{
    AppContext as _, Bounds, Context, CursorStyle, Div, Entity, EventEmitter, FocusHandle,
    FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, Render,
    StatefulInteractiveElement as _, Styled, Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use record::{Record, Span};
use std::{cell::Cell, rc::Rc, sync::Arc};

impl ChartView {
    pub(super) fn open_exposure(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let Some(item) = m.instrument().filter(|v| v.provider.is_exchange()).cloned() else {
            return;
        };
        if self.bands.visible() || self.study.is_some() || m.disconnected() {
            return;
        }
        let panel = cx.new(|cx| Panel::new(self.app.clone(), self.model.clone(), item, w, cx));
        self.present(panel, Study::Exposure, w, cx);
    }
}

#[derive(Clone, Copy)]
struct Screen {
    plot: Bounds<Pixels>,
    rail: Bounds<Pixels>,
    pose: Pose,
}

struct Edition {
    record: Rc<Record>,
    selected: usize,
    zoom: Option<Span>,
    from: Scale,
    progress: Tween,
}

impl Edition {
    fn new(record: Rc<Record>, cx: &gpui_kit::App) -> Self {
        let full = record.full();
        Self {
            selected: record.choose(full),
            zoom: None,
            from: record.scale(full),
            progress: Tween::fixed(1., cx),
            record,
        }
    }
    fn span(&self) -> Span {
        self.zoom.unwrap_or_else(|| self.record.full())
    }
    fn section(&self) -> Span {
        self.zoom.unwrap_or_else(|| self.record.section(self.selected))
    }
    fn projection(&self, t: f32) -> Scale {
        let mut next = self.record.scale(self.span());
        // The same ordinate and quantity scale survives the opening of
        // an interval. Only the time base changes.
        next.high = self.from.high;
        next.low = self.from.low;
        next.largest = self.from.largest;
        self.from.mix(next, t)
    }
    fn show(&mut self, span: Option<Span>, cx: &gpui_kit::App) {
        if span == self.zoom {
            return;
        }
        self.from = self.projection(self.progress.sample(cx));
        self.progress = Tween::new(0., 1., 435., cx);
        self.zoom = span;
        if !self.span().all().contains(&self.selected) {
            self.selected = self.record.choose(self.span());
        }
    }
}

pub(super) struct Panel {
    app: App,
    model: Entity<ChartModel>,
    item: Instrument,
    edition: Option<Edition>,
    screen: Rc<Cell<Option<Screen>>>,
    lens: Prism,
    locked: bool,
    drag: Option<bool>,
    held: bool,
    split: bool,
    open: Tween,
    focus: FocusHandle,
    _events: Vec<Task<()>>,
    _activation: Subscription,
}

impl EventEmitter<StudyEvent> for Panel {}

impl Panel {
    fn new(
        app: App,
        model: Entity<ChartModel>,
        item: Instrument,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let edition = Record::read(model.read(cx)).map(|r| Edition::new(r, cx));
        let events = [Topic::Settings, Topic::Locale]
            .into_iter()
            .map(|t| ui::observe(&app, t, cx, |_, _| {}))
            .collect();
        let activation = cx.observe_window_activation(w, |this: &mut Self, w, cx| {
            if !w.is_window_active() {
                this.drag = None;
                this.hold(false, cx);
            }
        });
        Self {
            app,
            model,
            item,
            edition,
            screen: Default::default(),
            lens: Prism::default(),
            locked: false,
            drag: None,
            held: false,
            split: false,
            open: Tween::fixed(0., cx),
            focus,
            _events: events,
            _activation: activation,
        }
    }

    pub(super) fn commands(&self) -> ui::keymap::Deck {
        use ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("chart.exposure.title"));
        d.add(Tap("z"), t!("map.backChart"));
        if self.edition.is_some() {
            d.add(Hold("space"), t!("chart.exposure.separate"));
            d.add(Pair("left", "right"), t!("chart.exposure.step"));
            d.add(Pair("[", "]"), t!("chart.exposure.slice"));
            d.add(Pair("h", "l"), t!("chart.exposure.extremes"));
            d.add(Tap("d"), t!("chart.exposure.difference"));
            d.add(Tap("m"), t!("chart.exposure.largest"));
            d.add(Tap("enter"), t!("chart.exposure.isolate"));
        }
        d.add(Tap("r"), t!("map.refresh"));
        d
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.edition = Record::read(self.model.read(cx)).map(|r| Edition::new(r, cx));
        self.screen.set(None);
        self.locked = false;
        self.drag = None;
        cx.notify();
    }
    fn expanded(&self) -> bool {
        self.held || self.split
    }
    fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        self.held = held;
        self.open.to(f32::from(self.expanded()), 540., cx);
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.edition {
            let zoom = if e.zoom.is_some() { None } else { Some(e.section()) };
            e.show(zoom, cx);
            self.locked = true;
            cx.notify();
        }
    }
    fn step(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(e) = &mut self.edition else { return };
        let r = &e.record;
        let span = e.span();
        let next = match key {
            "left" => e.selected.saturating_sub(1).max(span.start),
            "right" => (e.selected + 1).min(span.end),
            "[" | "]" => {
                let next = r.neighbor(e.section(), key == "]");
                let selected = r.choose(next);
                e.show(Some(next), cx);
                selected
            }
            _ => r.metric(span, key).unwrap_or(e.selected),
        };
        e.selected = next;
        self.locked = true;
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        let key = e.keystroke.key.as_str();
        match key {
            "escape" if self.edition.as_ref().is_some_and(|e| e.zoom.is_some()) => self.toggle(cx),
            "escape" if self.locked => {
                self.locked = false;
                cx.notify();
            }
            "escape" | "z" if !e.is_held => cx.emit(StudyEvent::Back),
            "space" if !e.is_held => self.hold(true, cx),
            "enter" if !e.is_held => self.toggle(cx),
            "r" if !e.is_held => self.refresh(cx),
            "h" | "l" | "m" | "d" | "left" | "right" | "[" | "]" => self.step(key, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
    fn up(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "space" && self.held {
            self.hold(false, cx);
        }
    }

    fn point(&mut self, pos: Point<Pixels>, rail: bool, press: bool, cx: &mut Context<Self>) {
        let (Some(layout), Some(e)) = (self.screen.get(), &mut self.edition) else { return };
        let b = if rail { layout.rail } else { layout.plot };
        let x = f32::from(pos.x - b.left());
        let y = f32::from(pos.y - b.top());
        let width = f32::from(b.size.width);
        let height = f32::from(b.size.height);
        let r = &e.record;
        if rail {
            let pose = Pose { range: r.scale(r.full()), open: 0. };
            let j = r.nearest(r.full(), pose, width, 0., x, 0.);
            let slice = r.section(j);
            if e.zoom != Some(slice) {
                let selected = r.choose(slice);
                e.show(Some(slice), cx);
                e.selected = selected;
                self.locked = true;
                cx.notify();
            }
            return;
        }
        let index = r.nearest(e.span(), layout.pose, width, height, x, y);
        let lock = if press { !(self.locked && e.selected == index) } else { self.drag.is_some() };
        if index != e.selected || lock != self.locked {
            e.selected = index;
            self.locked = lock;
            cx.notify();
        }
    }

    fn down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.screen.get() else { return };
        let rail = s.rail.contains(&e.position);
        if rail || s.plot.contains(&e.position) {
            w.focus(&self.focus, cx);
            w.prevent_default();
            self.drag = Some(rail);
            self.point(e.position, rail, true, cx);
        }
    }
    fn motion(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
        }
        if let Some(rail) = self.drag {
            self.point(e.position, rail, false, cx)
        } else if !self.locked && self.screen.get().is_some_and(|s| s.plot.contains(&e.position)) {
            self.point(e.position, false, false, cx);
        }
    }
}
