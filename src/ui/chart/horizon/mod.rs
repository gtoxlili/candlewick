//! Unfold a price line into all past start–end pairs. The capture is
//! invariant under live quotes. Only dates leave the study when linking.
mod axis;
mod plot;
mod rail;
mod record;
mod view;

use super::{ChartView, Study, StudyEvent, interval_label, labels, model_state::ChartModel, ruler};
use crate::{
    app::{App, Topic},
    format,
    market::{HistorySource, Presentation, ProviderId},
    model::Instrument,
    ui::{
        self,
        optics::{self, Align, Plate, Tween},
        prism::{self, Prism},
        theme::Palette,
    },
};
use axis::{Axis, Line};
use candlewick_prism::horizon::{Pair, Pose, Projection};
use gpui_kit::{
    AppContext as _, Bounds, Context, CursorStyle, Div, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render,
    StatefulInteractiveElement as _, Styled, Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use record::{Record, Section};
use std::{cell::Cell, rc::Rc};

const REST: f32 = 0.53;

impl ChartView {
    pub(super) fn horizon_button(
        &self,
        full: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = t!("chart.horizon.title");
        div()
            .id("horizon-open")
            .test_support()
            .h(px(24.))
            .px(px(7.))
            .rounded(px(6.))
            .flex()
            .flex_none()
            .gap(px(5.))
            .items_center()
            .cursor_pointer()
            .hover(move |s| s.bg(p.fill))
            .whitespace_nowrap()
            .text_size(px(11.5))
            .text_color(p.muted)
            .tooltip(move |w, cx| Tooltip::new(format!("{name}   W")).build(w, cx))
            .on_click(cx.listener(|this, _, w, cx| this.open_horizon(w, cx)))
            .child(
                optics::plate(move |g, _| {
                    for d in 0..4 {
                        for i in 0..4 - d {
                            let x = 2. + (i as f32 + 0.5 * d as f32) * 3.8;
                            let y = 12.1 - d as f32 * 3.1;
                            let ink = if i == 1 && d == 1 {
                                p.brass
                            } else {
                                p.glow.opacity(0.57 + 0.143 * d as f32)
                            };
                            g.shape(
                                [(x - 1.66, y), (x, y - 1.7), (x + 1.66, y), (x, y + 1.7)],
                                ink,
                            );
                        }
                    }
                })
                .w(px(15.5))
                .h(px(15.)),
            )
            .when(full, |s| s.child(name))
    }
    pub(super) fn open_horizon(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        if !Self::can_study(model) {
            return;
        }
        let preferred = ruler::Reading::read(model, cx).and_then(|r| r.endpoints());
        let Some(capture) = Capture::read(model) else {
            return;
        };
        let panel = cx.new(|cx| Panel::new(self.app.clone(), capture, preferred, w, cx));
        self.present(panel, Study::Horizon, w, cx);
    }
}

struct Capture {
    item: Instrument,
    interval: u32,
    offset: i64,
    unit: String,
    kind: Presentation,
    timed: bool,
    sge: bool,
    primary: bool,
    record: Option<Rc<Record>>,
}

impl Capture {
    fn read(model: &ChartModel) -> Option<Self> {
        let item = model.instrument()?.clone();
        let spec = model.spec()?;
        let interval = model.market()?.interval();
        let timed = interval < 86400
            || item.provider.is_exchange()
            || item.provider == ProviderId::DexScreener;
        let rows = model.visible_observations(true);
        let sge = rows.iter().any(|r| r.origin == HistorySource::ShanghaiGold);
        let record = Record::read(rows, timed.then_some(interval)).map(Rc::new);
        Some(Self {
            item,
            interval,
            offset: spec.date_offset(),
            unit: spec.turnover_unit.clone(),
            kind: spec.presentation,
            timed,
            sge,
            primary: rows.iter().any(|r| r.origin == HistorySource::Provider),
            record,
        })
    }
    fn nav(&self) -> bool {
        self.kind == Presentation::NetAssetValue
    }
    fn price(&self, v: f64) -> String {
        format::quote(v, self.item.decimals)
    }
    fn stamp(&self, time: f64) -> String {
        labels::candle_label(time, self.interval, self.offset)
    }
    fn length(&self, n: usize) -> String {
        if self.nav() {
            t!("chart.horizon.publications", n = n)
        } else if self.timed {
            format!("{} × {}", n, interval_label(self.interval))
        } else {
            t!("chart.horizon.steps", n = n)
        }
    }
}

#[derive(Clone, Copy)]
enum Drag {
    Row(Line),
    Turn(f32, f32),
    Start(usize),
    Strip(Line),
}

type Sheet = (Bounds<Pixels>, Projection);

pub(super) struct Panel {
    app: App,
    source: Capture,
    selected: Option<Pair>,
    rejected: Option<Pair>,
    axis: Axis,
    trace: Option<optics::Reveal>,
    held: bool,
    flat: bool,
    locked: bool,
    tilt: Tween,
    turn: f32,
    glass: Prism,
    area: Rc<Cell<Option<Sheet>>>,
    strip: Rc<Cell<Bounds<Pixels>>>,
    ladder: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
    focus: FocusHandle,
    _events: Vec<Task<()>>,
    _activation: Subscription,
}

impl EventEmitter<StudyEvent> for Panel {}

impl Panel {
    fn new(
        app: App,
        source: Capture,
        preferred: Option<(f64, f64)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let record = source.record.as_ref();
        let initial = record.zip(preferred).and_then(|(r, times)| r.matching(times));
        let selected = record.map(|r| r.choose(initial));
        let rejected = initial.filter(|p| Some(*p) != selected);
        let locked = initial.is_some();
        let activation = cx.observe_window_activation(w, |this: &mut Self, w, cx| {
            if !w.is_window_active() {
                this.drag = None;
                this.hold(false, cx);
            }
        });
        let events = [Topic::Settings, Topic::Locale]
            .into_iter()
            .map(|topic| ui::observe(&app, topic, cx, |_, _| {}))
            .collect();
        Self {
            app,
            source,
            selected,
            rejected,
            axis: Axis::Span,
            trace: None,
            locked,
            drag: None,
            held: false,
            flat: false,
            tilt: Tween::new(0., 1., 713., cx),
            turn: REST,
            focus,
            glass: Prism::default(),
            area: Default::default(),
            strip: Default::default(),
            ladder: Default::default(),
            _events: events,
            _activation: activation,
        }
    }

    fn planar(&self) -> bool {
        self.held || self.flat
    }
    fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        self.held = held;
        self.tilt.to(f32::from(!self.planar()), 468., cx);
        cx.notify();
    }
    fn pick(&mut self, next: Pair, lock: bool, cx: &mut Context<Self>) {
        let Some(r) = &self.source.record else { return };
        if next.from >= next.to || next.to >= r.bars.len() {
            return;
        }
        if !r.valid(next) {
            if lock && self.rejected != Some(next) {
                self.rejected = Some(next);
                self.locked = true;
                cx.notify();
            }
            return;
        }
        if self.rejected.take().is_some() || self.selected != Some(next) || self.locked != lock {
            self.selected = Some(next);
            self.locked = lock;
            cx.notify();
        }
    }
    fn cut(&mut self, axis: Axis, cx: &mut Context<Self>) {
        if self.selected.is_none() {
            return;
        }
        if self.axis != axis {
            self.trace = Some(optics::Reveal::start(cx));
            self.axis = axis;
        }
        self.locked = true;
        self.rejected = None;
        self.drag = None;
        cx.notify();
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        self.rejected = None;
        self.locked = false;
        self.drag = None;
        cx.notify();
    }
    fn link(&self, cx: &mut Context<Self>) {
        if self.rejected.is_some() {
            return;
        }
        if let Some(r) = &self.source.record
            && let Some(p) = self.selected
        {
            cx.emit(StudyEvent::Link(r.bars[p.from].time, r.bars[p.to].time));
        }
    }
    pub(super) fn commands(&self) -> ui::keymap::Deck {
        use ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("chart.horizon.title"));
        d.add(Tap("w"), t!("map.backChart"));
        if self.rejected.is_some() {
            d.add(Tap("escape"), t!("chart.horizon.restore"));
        } else if self.selected.is_some() {
            d.add(Pair("a", "b"), t!("chart.horizon.pivot"));
            d.add(Tap("d"), t!("chart.horizon.along"));
            d.add(Pair("left", "right"), t!("chart.horizon.moveBy"));
            d.add(Pair("up", "down"), t!("chart.horizon.resize"));
            d.add(Pair("h", "l"), t!("chart.horizon.seek"));
            d.add(Tap("g"), t!("chart.horizon.link"));
            if !self.flat {
                d.add(Hold("space"), t!("chart.horizon.flat"));
            }
            d.add(Gesture(t!("guide.drag")), t!("chart.horizon.cut"));
        }
        d
    }
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        if e.keystroke.modifiers.modified() {
            return;
        }
        match key {
            "escape" if self.locked => self.release(cx),
            "escape" | "w" if !e.is_held => cx.emit(StudyEvent::Back),
            "space" if !e.is_held => self.hold(true, cx),
            "g" | "enter" if !e.is_held => self.link(cx),
            "a" if !e.is_held => self.cut(Axis::From, cx),
            "b" if !e.is_held => self.cut(Axis::To, cx),
            "d" if !e.is_held => self.cut(Axis::Span, cx),
            _ => {
                let (Some(r), Some(p)) = (&self.source.record, self.selected) else {
                    return;
                };
                let next = match key {
                    "left" | "right" => r.move_by(p, self.axis, key == "right"),
                    "up" | "down" => r.resize(p, self.axis, key == "up"),
                    "h" => r.section(p, self.axis).high,
                    "l" => r.section(p, self.axis).low,
                    _ => return,
                };
                self.pick(next, true, cx);
            }
        }
        cx.stop_propagation();
    }
    fn up(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "space" {
            self.hold(false, cx);
        }
    }
}
