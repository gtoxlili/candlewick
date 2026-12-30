//! An intentional step between reading a quote and opening a workspace.
//! Data and input capture live only as long as this inspection.

mod plot;
mod record;
mod view;

use super::*;
use crate::{
    market::{Candle, ProviderId},
    model::Instrument,
    ui::{closes, optics::Tween},
};
use gpui_kit::KeyUpEvent;
use record::Record;
pub(super) use record::Span;
use std::{collections::VecDeque, sync::Arc, time::Duration};

/// Exclusive test source. A missing replay is an unavailable history,
/// never a request for a real account.
#[cfg(feature = "test-support")]
pub(in crate::ui) struct Replay {
    pub at: i64,
    pub rows: std::collections::HashMap<(String, i64), Vec<Candle>>,
}

struct Stored {
    symbol: String,
    provider: ProviderId,
    access: crate::model::SourceAccess,
    span: Span,
    at: i64,
    rows: Arc<[Candle]>,
}

#[derive(Default)]
enum State {
    #[default]
    Waiting,
    Unavailable(closes::Problem),
    Disconnected,
    Empty,
    Ready(Record),
}

pub(super) struct Viewer {
    pub(super) id: String,
    span: Span,
    state: State,
    access: Option<crate::model::SourceAccess>,
    task: Option<Task<()>>,
    cache: VecDeque<Stored>,
    hover: Option<usize>,
    hole: bool,
    pinned: Option<usize>,
    drag: Option<usize>,
    flipped: bool,
    held: bool,
    turn: Tween,
    eye: Tween,
    open: Reveal,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    glass: Prism,
}

impl Viewer {
    fn new(row: &Row, cx: &gpui_kit::App) -> Self {
        Self {
            id: row.id.clone(),
            span: Span::options(row.class)[0],
            state: State::Waiting,
            access: None,
            task: None,
            cache: VecDeque::new(),
            hover: None,
            hole: false,
            pinned: None,
            drag: None,
            flipped: false,
            held: false,
            turn: Tween::fixed(0., cx),
            eye: Tween::fixed(0.5, cx),
            open: Reveal::start(cx),
            bounds: Default::default(),
            glass: Prism::default(),
        }
    }

    pub(super) fn disconnected(&self) -> bool {
        matches!(self.state, State::Disconnected)
    }

    pub(super) fn loaded(&self) -> bool {
        matches!(self.state, State::Ready(_))
    }
    pub(super) fn bookmark(&self, row: &Row) -> Option<ui::chart::Bookmark> {
        let State::Ready(data) = &self.state else {
            return None;
        };
        if self.id != row.id || self.hole && self.pinned.is_none() {
            return None;
        }
        let b = data.page.end;
        let a = self.start().min(b);
        ui::chart::Bookmark::closes(data.span.step(), data.points[a], data.points[b])
    }

    fn start(&self) -> usize {
        self.pinned.or(self.hover).unwrap_or(0)
    }
    pub(super) fn back(&self) -> bool {
        self.flipped ^ self.held
    }
    fn flip(&mut self, cx: &mut Context<Glance>) {
        self.turn.to(f32::from(self.back()), 460., cx);
        cx.notify();
    }
    fn reset(&mut self) {
        self.pinned = None;
        self.hover = None;
        self.hole = false;
        self.drag = None;
        if let State::Ready(r) = &mut self.state {
            r.finish(r.last());
        }
    }
    fn receive(
        &mut self,
        item: &Instrument,
        at: i64,
        data: Result<Arc<[Candle]>, closes::Problem>,
        cx: &mut Context<Glance>,
    ) {
        self.task = None;
        self.open = Reveal::start(cx);
        self.state = match data {
            Ok(rows) => match Record::read(item, self.span, &rows, at) {
                Some(record) => {
                    let entry = Stored {
                        symbol: self.id.clone(),
                        provider: item.provider,
                        access: self.access.expect("checked before request"),
                        span: self.span,
                        at,
                        rows,
                    };
                    self.cache.retain(|s| s.symbol != self.id || s.span != self.span);
                    self.cache.push_front(entry);
                    self.cache.truncate(8);
                    State::Ready(record)
                }
                None => State::Empty,
            },
            Err(reason) => State::Unavailable(reason),
        };
        cx.notify();
    }

    fn load(
        &mut self,
        row: &Row,
        span: Span,
        force: bool,
        app: &App,
        #[cfg(feature = "test-support")] replay: Option<&Replay>,
        cx: &mut Context<Glance>,
    ) {
        self.task = None;
        self.reset();
        self.id = row.id.clone();
        self.span = span;
        self.state = State::Waiting;
        self.open = Reveal::start(cx);
        let item = row.instrument.clone();
        let access = app.shared().control.borrow().access(item.provider);
        self.access = Some(access);
        if !access.enabled {
            self.state = State::Disconnected;
            cx.notify();
            return;
        }
        #[cfg(feature = "test-support")]
        if let Some(source) = replay {
            let rows = source
                .rows
                .get(&(self.id.clone(), span.step()))
                .map(|rows| Arc::from(rows.as_slice()));
            self.receive(&item, source.at, rows.ok_or(closes::Problem::Unavailable), cx);
            return;
        }
        let at = (crate::portfolio::now_ms() / 1000.) as i64;
        if !force
            && let Some(stored) = self.cache.iter().find(|s| {
                s.symbol == self.id
                    && s.access == access
                    && s.span == span
                    && span.key(s.at) == span.key(at)
                    && (0..90).contains(&(at - s.at))
            })
        {
            // The original fetch time governs expiry even if the user
            // keeps switching back and forth between two symbols.
            self.receive(&item, stored.at, Ok(stored.rows.clone()), cx);
            return;
        }
        let app = app.clone();
        let count = span.load_count(row.class);
        let settle = cx.background_executor().timer(Duration::from_millis(95));
        self.task = Some(cx.spawn(async move |view, cx| {
            settle.await;
            if app.shared().control.borrow().access(item.provider) != access {
                return;
            }
            let data = ui::run(&app, closes::load(item.clone(), span.step(), count))
                .await
                .unwrap_or(Err(closes::Problem::Unavailable));
            let _ = view.update(cx, move |this, cx| {
                if let Some(v) = &mut this.rewind
                    && v.id == item.id()
                    && v.span == span
                    && app.shared().control.borrow().access(item.provider) == access
                {
                    v.receive(&item, at, data.map(Arc::from), cx);
                }
            });
        }));
        cx.notify();
    }
}

impl Glance {
    pub(super) fn history_access(&mut self, source: ProviderId, cx: &mut Context<Self>) {
        let active = self.watch.rows.get(self.active());
        let Some(view) = &mut self.rewind else {
            return;
        };
        view.cache.retain(|entry| entry.provider != source);
        if active.is_some_and(|r| r.instrument.provider == source)
            && view.access != Some(self.app.shared().control.borrow().access(source))
        {
            let span = view.span;
            self.load_record(span, true, cx);
        }
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn replay_closes(&mut self, replay: Replay) {
        self.replay = Some(replay);
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn rewind_state(&self) -> Option<(usize, usize, bool)> {
        let v = self.rewind.as_ref()?;
        let State::Ready(data) = &v.state else { return None };
        Some((v.start(), data.page.end, v.back()))
    }
    pub(super) fn inspect_history(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.watch.rows.get(self.active()) else {
            return;
        };
        self.inspect_period(Span::options(row.class)[0], w, cx);
    }

    pub(super) fn inspect_period(&mut self, span: Span, w: &mut Window, cx: &mut Context<Self>) {
        if self.wallet.visible || self.account.peek().is_some() {
            return;
        }
        let Some(row) = self.watch.rows.get(self.active()) else {
            return;
        };
        self.dragging = None;
        self.turning = false;
        self.cursor = None;
        self.rewind = Some(Viewer::new(row, cx));
        w.focus(&self.focus, cx);
        self.load_record(span, false, cx);
    }
    fn return_to_quotes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.rewind = None;
        self.entered = Reveal::start(cx);
        self.changed = None;
        w.focus(&self.focus, cx);
        cx.notify();
    }
    fn load_record(&mut self, span: Span, force: bool, cx: &mut Context<Self>) {
        let Some(row) = self.watch.rows.get(self.active()) else {
            return;
        };
        let Some(view) = &mut self.rewind else {
            return;
        };
        view.load(
            row,
            span,
            force,
            &self.app,
            #[cfg(feature = "test-support")]
            self.replay.as_ref(),
            cx,
        );
    }

    fn adjacent(&mut self, next: bool, cx: &mut Context<Self>) {
        let active = self.active();
        let index = if next { active + 1 } else { active.saturating_sub(1) };
        if active == index || index >= self.watch.rows.len() {
            return;
        }
        self.select(index, cx);
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        let choices = Span::options(self.watch.rows[index].class);
        let Some(view) = &self.rewind else {
            return;
        };
        let span = if choices.contains(&view.span) { view.span } else { choices[0] };
        self.load_record(span, false, cx);
    }

    fn step_record(&mut self, next: bool, end: bool, cx: &mut Context<Self>) {
        let Some(view) = &mut self.rewind else {
            return;
        };
        let from = view.start();
        let State::Ready(r) = &mut view.state else {
            return;
        };
        let index = if end { r.page.end } else { from };
        let i = if next { index + 1 } else { index.saturating_sub(1) };
        if end {
            r.finish(i.max(from + 1));
            view.pinned = Some(from);
        } else {
            view.pinned = Some(i.min(r.page.end));
        }
        cx.notify();
    }

    fn seek_extreme(&mut self, high: bool, cx: &mut Context<Self>) {
        if let Some(view) = &mut self.rewind
            && let State::Ready(r) = &view.state
        {
            view.pinned = Some(if high { r.active.high } else { r.active.low });
            cx.notify();
        }
    }

    pub(super) fn rewind_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let modifiers = e.keystroke.modifiers;
        if modifiers.secondary(cx) && matches!(key, "k" | "f") {
            self.search(w);
            cx.stop_propagation();
            return;
        }
        if key == "enter" && !e.is_held {
            if let Some(route) = self.selected_chart() {
                self.open(route, modifiers.secondary(cx), w);
            }
            cx.stop_propagation();
            return;
        }
        if modifiers.modified() && !(modifiers.shift && matches!(key, "left" | "right")) {
            return;
        }
        let active = self.active();
        let Some(view) = &mut self.rewind else {
            return;
        };
        match key {
            "space" if !e.is_held => {
                view.held = true;
                view.flip(cx);
            }
            "escape" if view.pinned.is_some() => {
                view.reset();
                cx.notify();
            }
            "escape" | "d" if !e.is_held => self.return_to_quotes(w, cx),
            "up" | "down" => self.adjacent(key == "down", cx),
            "left" | "right" => self.step_record(key == "right", modifiers.shift, cx),
            "h" | "l" => self.seek_extreme(key == "h", cx),
            "r" if !e.is_held && !view.disconnected() => {
                let span = view.span;
                self.load_record(span, true, cx);
            }
            "[" | "]" => {
                let options = Span::options(self.watch.rows[active].class);
                let i = options.iter().position(|s| *s == view.span).unwrap_or_default();
                let j =
                    if key == "[" { i.saturating_sub(1) } else { (i + 1).min(options.len() - 1) };
                if i != j {
                    self.load_record(options[j], false, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn rewind_up(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "space"
            && let Some(view) = &mut self.rewind
            && view.held
        {
            view.held = false;
            view.flip(cx);
            cx.stop_propagation();
        }
    }
}
