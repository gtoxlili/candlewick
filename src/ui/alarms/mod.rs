//! Every local alert, even after its symbol leaves the watchlist.
//! The list has a stable order, while the closest target follows the feed.
//! No history request or additional stream is needed here.

pub(crate) mod editor;
mod field;
mod ledger;

use crate::{
    alerts::{Alert, Direction},
    api,
    app::{App, Topic},
    format,
    model::{Instrument, Quote},
    ui::{
        self,
        optics::{self, Reveal},
        prism::Prism,
        theme::Palette,
        watch,
        workspace::sidebar::DraggedRow,
    },
    window::{self, Route},
};
use gpui_kit::{
    AnyElement, AppContext as _, Bounds, Context, Div, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement, Pixels, Render,
    ScrollStrategy, StatefulInteractiveElement as _, Styled, Subscription, Task,
    TestSupportExt as _, UniformListScrollHandle, Window,
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{cell::Cell, rc::Rc};

struct Reading {
    alert: Alert,
    current: Option<Quote>,
}

impl Reading {
    fn gap(&self) -> Option<f64> {
        let now = self.current?.last;
        if self.alert.triggered.is_some() || self.alert.reached(now) {
            return None;
        }
        format::change_pct(self.alert.target, now)
    }
    fn ink(&self, p: Palette) -> Hsla {
        match self.alert.direction {
            Direction::Above => p.up,
            Direction::Below => p.down,
        }
    }
    fn target(&self) -> String {
        let sign = match self.alert.direction {
            Direction::Above => "≥",
            Direction::Below => "≤",
        };
        format!("{sign} {}", format::threshold(self.alert.target, self.alert.instrument.decimals))
    }
    fn last(&self) -> Option<f64> {
        self.alert.triggered.map(|v| v.price).or_else(|| self.current.map(|q| q.last))
    }
    fn price(&self) -> String {
        self.last()
            .map_or_else(|| "—".to_owned(), |v| format::quote(v, self.alert.instrument.decimals))
    }
    fn stamp(&self) -> String {
        let instrument = &self.alert.instrument;
        if let Some(hit) = self.alert.triggered {
            watch::stamp(instrument, hit.source_time, hit.fired_at)
        } else if let Some(q) = self.current {
            watch::quote_stamp(instrument, q)
        } else {
            t!("monitor.waiting").to_owned()
        }
    }
}

struct Creation {
    editor: Entity<editor::Editor>,
    _created: Subscription,
    _preview: Subscription,
    anchor: Option<(f64, field::Scale)>,
}

pub struct Monitor {
    app: App,
    watching: Vec<Instrument>,
    active: Vec<Reading>,
    fired: Vec<Reading>,
    archive: bool,
    pinned: Option<String>,
    hover: Option<String>,
    creation: Option<Creation>,
    confirm: Option<String>,
    load_error: Option<String>,
    problem: Option<String>,
    glass: Prism,
    intro: Reveal,
    scroll: UniformListScrollHandle,
    layout: Rc<Cell<Bounds<Pixels>>>,
    focus: gpui_kit::FocusHandle,
    width: f32,
    _observers: Vec<Task<()>>,
    _quotes: Subscription,
}

impl Monitor {
    pub fn new(app: App, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let quotes = ui::while_visible(&app, Topic::Quotes, w, cx, Self::refresh);
        let observers = vec![
            ui::observe(&app, Topic::Alerts, cx, |this, cx| this.reload(cx)),
            ui::observe(&app, Topic::Settings, cx, |this, cx| this.reload(cx)),
            ui::observe(&app, Topic::Locale, cx, |this, cx| this.reload(cx)),
        ];
        let mut view = Self {
            app,
            watching: vec![],
            active: vec![],
            fired: vec![],
            archive: false,
            pinned: None,
            hover: None,
            creation: None,
            confirm: None,
            load_error: None,
            problem: None,
            glass: Prism::default(),
            intro: Reveal::start(cx),
            scroll: UniformListScrollHandle::new(),
            layout: Default::default(),
            focus,
            width: 960.,
            _observers: observers,
            _quotes: quotes,
        };
        view.reload(cx);
        view.archive = view.active.is_empty() && !view.fired.is_empty();
        view
    }

    pub(in crate::ui) fn commands(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("watch.alarm"));

        if self.creation.is_none() {
            if self.rows().len() > 1 {
                d.add(Pair("up", "down"), t!("map.selectAlert"));
            }
            if !self.rows().is_empty() {
                d.add(Tap("enter"), t!("map.openChart"));
            }
            if !self.watching.is_empty() {
                d.add(Tap("a"), t!("map.newAlert"));
                d.add(Gesture(t!("guide.drag")), t!("map.dragAlert"));
            }
            d.add(Tap(primary!("k")), t!("workspace.search"));
        }
        d
    }

    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            cx.notify();
        }
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.watching = self.app.shared().model().settings.watchlist.clone();
        self.active.clear();
        self.fired.clear();
        self.load_error = None;
        match api::get_alerts(&self.app) {
            Ok(alerts) => {
                for alert in alerts {
                    let row = Reading { alert, current: None };
                    if row.alert.triggered.is_some() {
                        self.fired.push(row)
                    } else {
                        self.active.push(row)
                    }
                }
            }
            Err(e) => self.load_error = Some(e.to_string()),
        }
        self.fired.sort_by(|a, b| {
            b.alert.triggered.unwrap().fired_at.total_cmp(&a.alert.triggered.unwrap().fired_at)
        });
        let exists = |id: &str| self.active.iter().chain(&self.fired).any(|r| r.alert.id == id);
        if self.pinned.as_deref().is_some_and(|id| !exists(id)) {
            self.pinned = None;
        }
        if self.confirm.as_deref().is_some_and(|id| !exists(id)) {
            self.confirm = None;
        }
        if let Some(edit) = &self.creation
            && !self.watching.contains(&edit.editor.read(cx).instrument)
        {
            self.creation = None;
        }
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let model = self.app.shared().model();
        let paused = self.app.shared().control.borrow().paused != 0;
        let mut changed = false;
        for row in self.active.iter_mut().chain(&mut self.fired) {
            let item = &row.alert.instrument;
            let next = if paused { None } else { model.current_quote(item, &item.id()) };
            changed |= row.current.map(|q| (q.last, q.time.source, q.time.received))
                != next.map(|q| (q.last, q.time.source, q.time.received));
            row.current = next;
        }
        if changed {
            cx.notify();
        }
    }

    fn rows(&self) -> &[Reading] {
        if self.archive { &self.fired } else { &self.active }
    }

    fn selected(&self) -> Option<usize> {
        let rows = self.rows();
        let find = |id: &str| rows.iter().position(|r| r.alert.id == id);
        self.hover
            .as_deref()
            .and_then(find)
            .or_else(|| self.pinned.as_deref().and_then(find))
            .or_else(|| {
                rows.iter()
                    .enumerate()
                    .filter_map(|(i, r)| r.gap().map(|n| (i, n.abs())))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i)
            })
            .or_else(|| (!rows.is_empty()).then_some(0))
    }

    fn show(&mut self, archive: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.archive = archive;
        self.pinned = None;
        self.hover = None;
        self.confirm = None;
        self.creation = None;
        self.problem = None;
        self.intro = Reveal::start(cx);
        self.scroll = UniformListScrollHandle::new();
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn choose(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.rows().get(index) else { return };
        self.pinned = Some(entry.alert.id.clone());
        self.hover = None;
        self.confirm = None;
        self.problem = None;
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn create(&mut self, item: Instrument, w: &mut Window, cx: &mut Context<Self>) {
        self.archive = false;
        self.confirm = None;
        self.problem = None;
        let editor = cx.new(|cx| editor::Editor::new(self.app.clone(), item, None, w, cx));
        let created = cx.subscribe_in(&editor, w, |this, _, armed: &editor::Armed, w, cx| {
            this.show(false, w, cx);
            this.reload(cx);
            if let Some(index) = this.active.iter().position(|r| r.alert.id == armed.0) {
                this.choose(index, w, cx);
            }
        });
        let preview = cx.observe(&editor, |_, _, cx| cx.notify());
        self.creation =
            Some(Creation { editor, _created: created, _preview: preview, anchor: None });
        cx.notify();
    }

    fn add(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.creation.take().is_some() {
            w.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        let first = self
            .watching
            .iter()
            .find(|item| item.pinned)
            .or_else(|| self.watching.first())
            .cloned();
        if let Some(first) = first {
            self.create(first, w, cx);
        } else {
            let _ = window::Screen::at(w, cx).search(&self.app);
        }
    }

    fn keys(&mut self, key: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if key.keystroke.modifiers.modified() {
            return;
        }
        let at = self.selected().unwrap_or(0);
        match key.keystroke.key.as_str() {
            "escape" => {
                self.pinned = None;
                self.hover = None;
                self.confirm = None;
                self.creation = None;
                self.problem = None;
                w.focus(&self.focus, cx);
                cx.notify();
            }
            _ if self.creation.is_some() => return,
            "a" if !key.is_held && !self.watching.is_empty() => self.add(w, cx),
            "up" => self.choose(at.saturating_sub(1), w, cx),
            "down" => self.choose((at + 1).min(self.rows().len().saturating_sub(1)), w, cx),
            "enter" => {
                if let Some(row) = self.rows().get(at) {
                    let _ = window::show(&self.app, Route::alert(&row.alert));
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn tools(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let mut strip = div().flex().items_center().h(px(55.)).flex_shrink_0().mx(px(20.)).gap_2();
        for (archive, label, count) in [
            (false, t!("monitor.armed"), self.active.len()),
            (true, t!("monitor.fired"), self.fired.len()),
        ] {
            strip = strip.child(
                div()
                    .id(if archive { "reminders-fired" } else { "reminders-live" })
                    .test_support()
                    .rounded(px(8.))
                    .h(px(29.))
                    .px(px(11.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_color(p.muted)
                    .cursor_pointer()
                    .when(archive == self.archive, |s| s.bg(p.glow.alpha(0.115)).text_color(p.glow))
                    .hover(move |s| s.bg(p.fill_strong))
                    .child(div().font_weight(FontWeight::MEDIUM).child(label))
                    .child(ui::tabular(div().text_size(px(11.)).child(count.to_string())))
                    .on_click(cx.listener(move |this, _, w, cx| this.show(archive, w, cx))),
            );
        }
        let editing = self.creation.is_some();
        strip.child(div().flex_1()).child(
            Button::new("alert-create")
                .small()
                .ghost()
                .icon(if editing { IconName::Close } else { IconName::BellPlus })
                .label(if editing { t!("monitor.cancel") } else { t!("monitor.create") })
                .disabled(self.load_error.is_some())
                .when(!editing, |s| s.text_color(p.glow).bg(p.glow.alpha(0.09)))
                .on_click(cx.listener(|this, _, w, cx| this.add(w, cx))),
        )
    }

    fn compose(&self, entry: &Creation, p: Palette, cx: &mut Context<Self>) -> Div {
        let current = &entry.editor.read(cx).instrument;
        let mut instruments = div().flex().flex_col().gap(px(2.)).w_full();
        for (index, item) in self.watching.iter().enumerate() {
            let item = item.clone();
            instruments = instruments.child(
                div()
                    .id(("alert-pick", index))
                    .test_support()
                    .h(px(31.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .px_2()
                    .rounded(px(6.))
                    .when(&item == current, |s| s.text_color(p.glow).bg(p.glow.alpha(0.1)))
                    .hover(move |s| s.bg(p.fill_strong))
                    .child(div().flex_1().min_w_0().truncate().child(item.pair_label()))
                    .child(div().text_size(px(11.)).text_color(p.muted).child(item.provider.name()))
                    .on_click(cx.listener(move |this, _, w, cx| this.create(item.clone(), w, cx))),
            );
        }
        div()
            .mx(px(20.))
            .mb(px(11.))
            .px_3()
            .py_3()
            .h(px(207.))
            .rounded(px(12.))
            .bg(p.panel)
            .border_1()
            .border_color(p.border)
            .flex()
            .gap_5()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .pl_2()
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .child(t!("monitor.choose")),
                    )
                    .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(instruments)),
            )
            .child(div().w(px(1.)).bg(p.border))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(if self.width < 740. { 315. } else { 382. }))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(current.pair_label()),
                    )
                    .child(entry.editor.clone())
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .truncate()
                            .child(t!("monitor.dial")),
                    ),
            )
    }
}

impl Render for Monitor {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let empty = self.rows().is_empty();
        let head = if let Some(entry) = &self.creation {
            let available = f32::from(w.viewport_size().height);
            let height = if empty {
                (available - 404.).clamp(130., 310.)
            } else {
                (available - 485.).clamp(86., 206.)
            };
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .child(self.compose(entry, p, cx))
                .child(self.dial(entry, p, height, cx))
        } else if empty {
            self.silence(p, w, cx)
        } else if self.archive {
            self.record(p)
        } else {
            self.scope(p, w, cx)
        };
        div()
            .id("alert-monitor")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .text_color(p.foreground)
            .text_size(px(13.))
            .on_key_down(cx.listener(Self::keys))
            .drag_over::<DraggedRow>(move |s, _, _, _| s.bg(p.glow.alpha(0.07)))
            .on_drop(cx.listener(|this, drag: &DraggedRow, w, cx| {
                if let Some(item) = this.watching.iter().find(|item| item.id() == drag.id).cloned()
                {
                    this.create(item, w, cx);
                }
            }))
            .child(optics::ground(p, (0.5, 0.29)).absolute().inset_0())
            .child(self.tools(p, cx))
            .child(head)
            .children(self.problem.clone().or_else(|| self.load_error.clone()).map(|text| {
                div()
                    .px_5()
                    .py_1()
                    .text_size(px(12.))
                    .text_color(p.red)
                    .whitespace_normal()
                    .child(text)
            }))
            .when(!empty, |s| s.child(self.ledger(p, cx)))
            .when(empty && self.creation.is_some(), |s| s.child(div().flex_1()))
            .child(
                div()
                    .px_5()
                    .h(px(39.))
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(Icon::new(IconName::Info).size(px(13.)))
                    .child(div().flex_1().min_w_0().truncate().child(t!("chart.alertNote")))
                    .child(
                        Button::new("alerts-search")
                            .xsmall()
                            .ghost()
                            .icon(IconName::Search)
                            .label(t!("monitor.search"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                let _ = window::Screen::at(w, cx).search(&this.app);
                            })),
                    ),
            )
    }
}
