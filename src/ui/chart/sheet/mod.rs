//! The numerical counterpart to the plot. The source and row order are
//! immutable while the sheet is open, including across locale changes.
//! Only a deliberate SGE report lookup can fill missing turnover cells.
mod data;
mod table;
mod view;

use super::{ChartView, Study, StudyEvent, header, interval_label, model_state::ChartModel, ruler};
use crate::{
    app::{App, Topic},
    format,
    market::{Candle, Presentation},
    ui::{
        self,
        optics::{self, Align},
        theme::Palette,
    },
};
use data::{Data, Field};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled, Subscription, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Disableable as _, FocusableExt as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        table::{DataTable, TableState},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{ops::Range, rc::Rc};
use table::Grid;
use ui::grid::{Export, Receipt};

impl ChartView {
    pub(super) fn sheet_button(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .id("data-open")
            .test_support()
            .w(px(29.))
            .h(px(24.))
            .rounded(px(6.))
            .flex_none()
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(p.fill))
            .tooltip(|w, cx| Tooltip::new(format!("{}    X", t!("chart.sheet.title"))).build(w, cx))
            .on_click(cx.listener(|this, _, w, cx| this.open_sheet(w, cx)))
            .child(ui::grid::icon(p))
    }

    pub(super) fn open_sheet(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        if !Self::can_study(model) {
            return;
        }
        let Some(data) = Data::read(model) else { return };
        let time = ruler::Reading::read(model, cx).and_then(|r| r.selected());
        let panel = cx.new(|cx| Panel::new(self.app.clone(), Rc::new(data), time, w, cx));
        self.present(panel, Study::Sheet, w, cx);
    }
}
pub(super) struct Panel {
    app: App,
    data: Rc<Data>,
    table: Entity<TableState<Grid>>,
    bounds: Rc<std::cell::Cell<gpui_kit::Bounds<gpui_kit::Pixels>>>,
    tracking: bool,
    request: Option<Task<()>>,
    reports: Option<bool>,
    receipt: Receipt,
    _events: Vec<Task<()>>,
    _selection: Subscription,
}
impl EventEmitter<StudyEvent> for Panel {}
impl Panel {
    fn new(
        app: App,
        data: Rc<Data>,
        start: Option<f64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let row = data
            .rows
            .iter()
            .position(|row| Some(row.candle.time) == start)
            .unwrap_or(data.rows.len() - 1);
        let col = data.fields.iter().position(|v| *v == Field::Close).unwrap();
        let grid = Grid::new(app.clone(), data.clone(), w);
        let table = cx.new(|cx| ui::grid::new(grid, row, col, w, cx));
        let selection = cx.subscribe(
            &table.read(cx).selection_events().clone(),
            |this: &mut Self, _, _, cx| {
                this.receipt.clear();
                cx.notify();
            },
        );
        w.focus(&table.focus_handle(cx), cx);
        let events = vec![
            ui::observe_in(&app, Topic::Locale, w, cx, |this: &mut Self, w, cx| {
                this.table.update(cx, |t, cx| {
                    t.delegate_mut().measure(w);
                    t.refresh(cx)
                });
            }),
            ui::observe(&app, Topic::Settings, cx, |this: &mut Self, cx| {
                gpui_kit::App::notify(cx, this.table.entity_id())
            }),
        ];
        Self {
            app,
            table,
            data,
            bounds: Default::default(),
            tracking: false,
            request: None,
            reports: None,
            receipt: Receipt::default(),
            _events: events,
            _selection: selection,
        }
    }
    fn check(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.request.is_some() || !self.data.archive {
            return;
        }
        #[cfg(feature = "test-support")]
        if self.data.sample {
            return;
        }
        let missing: Vec<_> = self.data.missing_reports().collect();
        if missing.is_empty() {
            return;
        }
        w.focus(&self.table.focus_handle(cx), cx);
        let read = ui::run(&self.app, async move { crate::api::gold_reports(&missing).await });
        self.request = Some(cx.spawn_in(w, async move |weak, cx| {
            let reply = read.await;
            let _ = weak.update_in(cx, |this, w, cx| {
                this.request = None;
                this.reports = Some(matches!(reply, Ok(Ok(_))));
                if let Ok(Ok(reports)) = reply
                    && Rc::make_mut(&mut this.data).insert_reports(&reports) > 0
                {
                    this.table.update(cx, |t, cx| {
                        let grid = t.delegate_mut();
                        grid.data = this.data.clone();
                        grid.measure(w);
                        t.refresh(cx);
                    });
                    this.receipt.clear();
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn link(&self, cx: &mut Context<Self>) {
        if let Some((rows, _)) = self.table.read(cx).selected_cells() {
            let time = |i: usize| self.data.rows[i].candle.time;
            cx.emit(StudyEvent::Link(time(rows.start), time(rows.end - 1)))
        }
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() || e.is_held {
            return;
        }
        match e.keystroke.key.as_str() {
            "x" | "escape" => cx.emit(StudyEvent::Back),
            "enter" | "g" => self.link(cx),
            "r" if self.data.archive => self.check(w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn commands(&self) -> ui::keymap::Deck {
        use ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("chart.sheet.title"));
        d.add(Tap("x"), t!("map.backChart"));
        d.add(Gesture(t!("guide.drag")), t!("chart.sheet.cells"));
        d.add(Tap(primary!("c")), t!("chart.sheet.direct"));
        d.add(Tap("g"), t!("chart.sheet.link"));
        if self.data.archive && self.data.missing_reports().next().is_some() {
            d.add(Tap("r"), t!("chart.sge.check"));
        }
        d.add(Tap("escape"), t!("chart.sheet.hide"));
        d
    }
}
