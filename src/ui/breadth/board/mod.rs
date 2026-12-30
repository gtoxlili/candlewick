//! Quote snapshot. A sort is an operation on this frozen grid only.
//! Keep the sidebar, subscriptions and the user's original order intact.
mod data;
mod table;
mod view;

use super::*;
use data::{Entry, Field, Order};
use gpui_kit::{
    AppContext as _, Entity, Focusable as _,
    component::{
        FocusableExt as _,
        table::{DataTable, TableState},
    },
};
use table::Grid;
use ui::grid::{Export, Receipt};

pub(super) struct Board {
    table: Entity<TableState<Grid>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    drag: bool,
    at: u64,
    receipt: Receipt,
    _selection: Subscription,
}

impl Board {
    pub(super) fn locale(&self, w: &Window, cx: &mut Context<Overview>) {
        self.table.update(cx, |t, cx| {
            t.delegate_mut().measure(w);
            t.refresh(cx);
        });
    }
}
impl Overview {
    pub(super) fn board_commands(&self) -> ui::keymap::Deck {
        use ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("board.title"));
        d.add(Tap("x"), t!("map.back"));
        d.add(Gesture(t!("guide.drag")), t!("chart.sheet.cells"));
        d.add(Tap(primary!("c")), t!("chart.sheet.direct"));
        d.add(Tap("enter"), t!("map.openChart"));
        if self.section.sweep.is_none() {
            d.add(Tap("r"), t!("map.refresh"));
        }
        for (i, order) in Order::ALL.into_iter().enumerate() {
            d.add(Tap(["1", "2", "3", "4"][i]), order.title());
        }
        d
    }
    pub(super) fn open_board(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.watch.rows.is_empty() {
            return;
        }
        // Freeze the origin actually shown, including a held H or L. Key-up
        // must not move the axis under the snapshot. Restore it on return.
        self.pressed.clear();
        self.hold(false, cx);
        self.dragging = None;
        self.cursor = None;
        self.over = None;
        self.locked |= self.probe.is_some();
        let old = self.board.take();
        let mut order = Order::Watch;
        let mut col = 1;
        if let Some(b) = old {
            let t = b.table.read(cx);
            order = t.delegate().order;
            col = t.selected_cell().map_or(1, |(_, j)| j);
            self.sync(cx);
        }
        if self.watch.rows.is_empty() {
            w.focus(&self.focus, cx);
            return;
        }
        let grid = Grid::new(self, order, w);
        let row = grid.index(self.selected);
        let table = cx.new(|cx| ui::grid::new(grid, row, col, w, cx));
        let events = table.read(cx).selection_events().clone();
        let selection = cx.subscribe(&events, |this, _, _, cx| {
            if let Some(b) = &mut this.board {
                b.receipt.clear();
                let t = b.table.read(cx);
                if let Some((i, _)) = t.selected_cell()
                    && let Some(row) = t.delegate().rows.get(i)
                {
                    this.selected = row.index;
                }
                cx.notify();
            }
        });
        w.focus(&table.focus_handle(cx), cx);
        self.board = Some(Board {
            table,
            bounds: Default::default(),
            drag: false,
            at: crate::portfolio::now_ms() as u64,
            receipt: Receipt::default(),
            _selection: selection,
        });
        cx.notify();
    }
    pub(super) fn close_board(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.board = None;
        self.realign(cx);
        w.focus(&self.focus, cx);
        if self.section.sweep.is_none() {
            self.sync(cx)
        } else {
            cx.notify();
        }
    }
    fn reorder(&mut self, order: Order, w: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &mut self.board else { return };
        b.receipt.clear();
        b.table.update(cx, |t, cx| {
            let col = t.selected_cell().map_or(1, |(_, c)| c);
            let grid = t.delegate_mut();
            order.sort(&mut grid.rows);
            grid.order = order;
            let row = grid.index(self.selected);
            t.refresh(cx);
            t.set_selected_cell(row, col, cx);
            t.scroll_to_row(row.saturating_sub(3), cx);
        });
        w.focus(&b.table.focus_handle(cx), cx);
        cx.notify();
    }

    fn copied(&mut self, text: String, mode: Export, w: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &mut self.board else { return };
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        w.focus(&b.table.focus_handle(cx), cx);
        b.receipt.confirm(mode, cx, |this| this.board.as_mut().map(|b| &mut b.receipt));
    }
    fn copy(&mut self, mode: Export, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(board) = &self.board
            && let Some(text) = ui::grid::contents(board.table.read(cx), cx, mode, |j| {
                Field::ALL[j].name(true).to_owned()
            })
        {
            self.copied(text, mode, w, cx);
        }
    }
    pub(super) fn board_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let primary = e.keystroke.modifiers.secondary(cx);
        if e.is_held || e.keystroke.modifiers.modified() && !(key == "enter" && primary) {
            return;
        }
        match key {
            "x" | "escape" => self.close_board(w, cx),
            "r" if self.section.sweep.is_none() => self.open_board(w, cx),
            "enter" => self.enter(primary, cx),
            "1" | "2" | "3" | "4" => {
                self.reorder(Order::ALL[usize::from(key.as_bytes()[0] - b'1')], w, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
