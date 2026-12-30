//! An on-demand five-day observation of the Au99.99 night and day
//! sessions. Keep the underlying chart (including range and focus) alive.
mod book;
mod plot;
mod view;
use super::{ChartView, StudyEvent, StudyEvent::Back};
use crate::{
    app::{App, Topic},
    calendar::Civil,
    format,
    market::{gold::Record, hours::Venue},
    ui::{
        self,
        optics::{self, Align, Plate, Tween},
        prism::Prism,
        theme::Palette,
    },
};
use book::{Cursor, Table};
use candlewick_prism::bullion::{Plane, Pose};
use gpui_kit::{
    AppContext as _, Bounds, Context, Div, EventEmitter, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, Render, StatefulInteractiveElement as _, Styled,
    Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{cell::Cell, rc::Rc, sync::Arc};

type Geometry = Rc<Cell<Option<(Bounds<Pixels>, Pose)>>>;

pub(super) struct Panel {
    app: App,
    table: Option<Rc<Table>>,
    selected: Cursor,
    pressed: bool,
    error: Option<String>,
    plane: Tween,
    front: Tween,
    compare: Tween,
    flat: bool,
    held: bool,
    shift: bool,
    synced: bool,
    magnified: bool,
    area: Geometry,
    texture: Prism,
    focus: FocusHandle,
    request: Option<Task<()>>,
    _activation: Subscription,
    _events: Vec<Task<()>>,
    #[cfg(feature = "test-support")]
    sample: bool,
}
impl EventEmitter<StudyEvent> for Panel {}

impl ChartView {
    pub(super) fn gold_button(
        &self,
        full: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = t!("gold.title");
        Button::new("gold-open")
            .small()
            .ghost()
            .icon(IconName::SunMoon)
            .text_color(p.brass)
            .when(full, |b| b.label(label))
            .tooltip(format!("{label}   S"))
            .accessibility_label(label)
            .on_click(cx.listener(|this, _, w, cx| this.open_gold(w, cx)))
    }
    pub(super) fn open_gold(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let panel = cx.new(|cx| Panel::new(self.app.clone(), w, cx));
        #[cfg(feature = "test-support")]
        if self.model.read(cx).sample_time.is_some() {
            panel.update(cx, |panel, _| panel.sample = true);
        }
        panel.update(cx, |this, cx| this.fetch(cx));
        self.present(panel, super::Study::Gold, w, cx);
    }
}

fn civil(t: i64) -> Civil {
    Venue::Gold.local(t)
}
fn date(t: i64) -> String {
    let at = civil(t);
    format!("{}/{}", at.month, at.day)
}
fn clock(t: i64) -> String {
    let at = civil(t);
    format!("{:02}:{:02}", at.hour, at.minute)
}
fn full(t: i64) -> String {
    let at = civil(t);
    format!(
        "{}/{:02}/{:02}  {:02}:{:02}:{:02}",
        at.year, at.month, at.day, at.hour, at.minute, at.second
    )
}

impl Panel {
    fn new(app: App, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let activation = cx.observe_window_activation(w, |this: &mut Self, w, cx| {
            if !w.is_window_active() {
                this.held = false;
                this.shift = false;
                this.pressed = false;
                this.angle(cx);
            }
        });
        let events = vec![
            ui::observe(&app, Topic::Locale, cx, |_, _| {}),
            ui::observe(&app, Topic::Settings, cx, |_, _| {}),
        ];
        Self {
            app,
            table: None,
            selected: Cursor::default(),
            pressed: false,
            error: None,
            plane: Tween::fixed(0., cx),
            front: Tween::fixed(0., cx),
            compare: Tween::fixed(0., cx),
            flat: false,
            held: false,
            shift: false,
            synced: false,
            magnified: false,
            area: Default::default(),
            texture: Default::default(),
            focus,
            request: None,
            _activation: activation,
            _events: events,
            #[cfg(feature = "test-support")]
            sample: false,
        }
    }
    fn replace(&mut self, record: Record, cx: &mut Context<Self>) {
        let first = self.table.is_none();
        let table = Table::new(record);
        if table.rows.is_empty() {
            self.error = Some(t!("gold.empty").into());
            return;
        }
        let newest = table.rows.len() - 1;
        let mut selected = table.rows[newest].last(newest);
        if let Some(previous) = &self.table {
            let key = previous.rows[self.selected.row].instant(self.selected);
            if let Some(i) =
                table.rows.iter().position(|p| key.is_some() && p.instant(self.selected) == key)
                && (self.selected.row + 1 != previous.rows.len()
                    || self.selected != previous.rows[self.selected.row].last(self.selected.row)
                    || self.pressed
                    || self.front.target > 0.)
            {
                selected = Cursor { row: i, ..self.selected };
            }
        }
        self.selected = selected;
        self.table = Some(Rc::new(table));
        self.error = None;
        if first {
            self.plane =
                Tween::new(0., f32::from(!self.held && !self.flat && !self.matched()), 710., cx);
        }
        cx.notify();
    }
    fn fetch(&mut self, cx: &mut Context<Self>) {
        if self.request.is_some() {
            return;
        }
        self.error = None;
        #[cfg(feature = "test-support")]
        if self.sample {
            self.replace(crate::market::gold::specimen(), cx);
            return;
        }
        let task = ui::run(&self.app, crate::market::gold::minutes(true));
        self.request = Some(cx.spawn(async move |weak, cx| {
            let reply = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.request = None;
                match reply {
                    Ok(Ok(data)) => this.replace(data, cx),
                    Ok(Err(e)) => this.error = Some(e.to_string()),
                    Err(_) => this.error = Some(t!("gold.empty").into()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn cursor(&self, table: &Table) -> Cursor {
        if self.matched() { table.cutoff(self.selected) } else { self.selected }
    }

    fn matched(&self) -> bool {
        self.shift || self.synced
    }
    fn angle(&mut self, cx: &mut Context<Self>) {
        self.plane.to(if self.held || self.flat || self.matched() { 0. } else { 1. }, 420., cx);
        self.compare.to(f32::from(self.matched()), 245., cx);
        self.front.to(f32::from(self.magnified && !self.matched()), 460., cx);
        cx.notify();
    }
    fn isolate(&mut self, cx: &mut Context<Self>) {
        self.synced = false;
        self.magnified = self.front.target == 0.;
        self.angle(cx);
    }
    fn choose(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(table) = &self.table else { return };
        let Some(pair) = table.rows.get(row) else { return };
        self.selected =
            if self.matched() { Cursor { row, ..self.cursor(table) } } else { pair.last(row) };
        cx.notify();
    }
    fn locate(&self, x: Pixels, y: Pixels) -> Option<Cursor> {
        let (bounds, pose) = self.area.get()?;
        let table = self.table.as_ref()?;
        (pose.selected < table.rows.len()).then(|| {
            table.find(
                (bounds.size.width.into(), bounds.size.height.into()),
                pose,
                (x - bounds.left()).into(),
                (y - bounds.top()).into(),
            )
        })
    }
    fn down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        if let Some(c) = self.locate(e.position.x, e.position.y) {
            self.selected = c;
            self.pressed = true;
            if e.click_count == 2 {
                self.isolate(cx)
            }
            cx.notify();
        }
    }
    fn moved(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.pressed = false;
        }
        if self.pressed
            && let Some(c) = self.locate(e.position.x, e.position.y)
            && self.selected != c
        {
            self.selected = c;
            cx.notify();
        }
    }
    pub(super) fn commands(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("gold.title"));
        d.add(Tap("s"), t!("map.backChart"));
        if self.table.is_some() {
            d.add(Pair("up", "down"), t!("map.time"));
            d.add(Pair("left", "right"), t!("map.minuteTrade"));
            d.add(Pair("h", "l"), t!("map.highLow"));
            d.add(Tap("m"), t!("map.largest"));
            if !self.flat {
                d.add(Hold("space"), t!("gold.amounts"));
            }
            d.add(Tap("t"), t!("map.sync"));
            d.add(Tap("enter"), if self.magnified { t!("gold.all") } else { t!("gold.isolate") });
        }
        if self.request.is_none() {
            d.add(Tap("r"), t!("trial.refresh"));
        }
        d
    }
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        if m.alt || m.control || m.platform {
            return;
        }
        let key = e.keystroke.key.as_str();
        match key {
            "escape" if self.synced => {
                self.synced = false;
                self.angle(cx);
            }
            "t" if !e.is_held => {
                self.synced = !self.synced;
                self.angle(cx);
            }
            "escape" if self.front.target > 0. => self.isolate(cx),
            "s" | "escape" if !e.is_held => cx.emit(Back),
            "r" if !e.is_held => self.fetch(cx),
            "space" if !e.is_held => {
                self.held = true;
                self.angle(cx);
            }
            "enter" if !e.is_held => self.isolate(cx),
            "[" | "up" => self.choose(self.selected.row.saturating_sub(1), cx),
            "]" | "down" => self.choose(self.selected.row + 1, cx),
            "left" | "right" | "h" | "l" | "m" => {
                let Some(table) = &self.table else { return };
                let found = if matches!(key, "left" | "right") {
                    table.step(self.selected, key == "right")
                } else {
                    table.rows[self.selected.row].largest(self.selected.row, key)
                };
                if let Some(c) = found {
                    self.selected = c;
                    cx.notify();
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
    fn lift(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "space" && self.held {
            self.held = false;
            self.angle(cx);
        }
    }
}
