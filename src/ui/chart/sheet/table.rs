use super::*;
use gpui_kit::App as Gpui;
use gpui_kit::component::table::{Column, TableDelegate};

pub(super) struct Grid {
    pub app: App,
    pub data: Rc<Data>,
    pub width: Vec<f32>,
}

impl Grid {
    pub fn new(app: App, data: Rc<Data>, w: &Window) -> Self {
        let mut grid = Self { app, data, width: vec![] };
        grid.measure(w);
        grid
    }
    pub fn measure(&mut self, w: &Window) {
        self.width = self
            .data
            .fields
            .iter()
            .map(|&field| {
                use Field::*;
                let header = optics::text_width(w, self.data.title(field, false), 12.).ceil() + 27.;
                let size = match field {
                    Stamp => {
                        if self.data.interval < 60 {
                            133.
                        } else {
                            112.
                        }
                    }
                    Source | Status => {
                        // Measure each distinct flag combination just once, including
                        // the last provisional row after an outage.
                        let mut flags = [false; 16];
                        self.data
                            .rows
                            .iter()
                            .enumerate()
                            .filter_map(|(i, row)| {
                                let key = 8 * usize::from(row.candle.turnover.amount().is_some())
                                    + 4 * usize::from(
                                        row.candle.origin != self.data.rows[0].candle.origin,
                                    )
                                    + 2 * usize::from(row.live)
                                    + usize::from(row.gap);
                                if std::mem::replace(&mut flags[key], true) {
                                    return None;
                                }
                                Some(
                                    optics::text_width(w, self.data.text(i, field, false), 12.)
                                        .ceil()
                                        + 29.,
                                )
                            })
                            .fold(85., f32::max)
                    }
                    _ => {
                        let count = (0..self.data.rows.len())
                            .map(|i| self.data.text(i, field, false).chars().count())
                            .max()
                            .unwrap_or(0);
                        26. + 7.9 * count as f32
                    }
                };
                header.max(size).max(82.)
            })
            .collect()
    }
}

impl TableDelegate for Grid {
    fn columns_count(&self, _: &Gpui) -> usize {
        self.data.fields.len()
    }
    fn rows_count(&self, _: &Gpui) -> usize {
        self.data.rows.len()
    }
    fn column(&self, j: usize, _: &Gpui) -> Column {
        let field = self.data.fields[j];
        let w = self.width[j];
        let c = Column::new(format!("{field:?}"), self.data.title(field, false))
            .selectable(true)
            .min_width(px(w))
            .width(px(w))
            .movable(false);
        match field {
            Field::Stamp => c.fixed_left(),
            Field::Status | Field::Source => c,
            _ => c.text_right(),
        }
    }
    fn fill_column(&self, j: usize, _: &Gpui) -> bool {
        j > 0
    }
    fn render_td(
        &mut self,
        i: usize,
        j: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let col = self.data.fields[j];
        let value = self.data.text(i, col, false);
        let row = self.data.rows[i];
        let num = !matches!(col, Field::Stamp | Field::Status | Field::Source);
        let ink = if value == "—" {
            p.faint
        } else {
            match col {
                Field::Change | Field::Delta => row.change().map_or(p.faint, |v| p.measured(v)),
                Field::Stamp | Field::Status if row.live || row.gap => p.brass,
                Field::Close => p.glow,
                Field::Source | Field::Status | Field::Drawdown | Field::Stamp => p.muted,
                _ => p.foreground,
            }
        };
        let content = if col == Field::Stamp {
            value.into_any_element()
        } else {
            ui::grid::visible_text(value, ink, num).into_any_element()
        };
        let cell = div()
            .w_full()
            .flex()
            .items_center()
            .text_color(ink)
            .when(num, |s| s.justify_end())
            .text_size(px(if num { 12.5 } else { 11.5 }))
            .when(col == Field::Close, |s| s.font_weight(FontWeight::MEDIUM))
            .child(content)
            .when(col == Field::Stamp && (row.live || row.gap), |s| {
                s.child(
                    optics::plate(move |g, _| {
                        let x = g.w - 6.;
                        let y = g.h * 0.5;
                        if row.live {
                            g.bloom((x, y), 6., p.brass.opacity(0.58));
                            g.dot((x, y), 3., p.brass);
                            g.dot((x, y), 1.4, p.plot);
                        }
                        if row.gap {
                            let x = if row.live { x - 10. } else { x };
                            for i in [x - 3., x + 0.5] {
                                g.stroke([(i - 0.5, y + 3.5), (i + 2., y - 3.5)], 1., p.brass);
                            }
                        }
                    })
                    .h(px(18.))
                    .flex_1(),
                )
            });
        #[cfg(feature = "test-support")]
        return cell.id(SharedString::from(format!("sheet-cell-{i}-{j}"))).test_support();
        #[cfg(not(feature = "test-support"))]
        cell
    }
    fn cell_text(&self, i: usize, j: usize, _: &Gpui) -> String {
        self.data.text(i, self.data.fields[j], true)
    }
    fn cell_label(&self, i: usize, j: usize, _: &Gpui) -> Option<SharedString> {
        Some(self.data.text(i, self.data.fields[j], false).into())
    }
}

impl Panel {
    /// Kit propagates Copy if every cell is empty. Preserve the selected
    /// rectangle of blanks instead of leaving stale prices on the pasteboard.
    pub(super) fn copy_blanks(
        &mut self,
        _: &gpui_kit::component::input::Copy,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let table = self.table.read(cx);
        if table.focus_handle(cx).is_focused(w)
            && let Some(text) = ui::grid::blank_selection(table, cx)
        {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            self.receipt.confirm(Export::Values, cx, |s| Some(&mut s.receipt));
        } else {
            cx.propagate();
        }
    }

    /// The native table shortcut copies unformatted values only. The
    /// explicit button can additionally carry the field names and units.
    pub(super) fn copy(&mut self, mode: Export, w: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = ui::grid::contents(self.table.read(cx), cx, mode, |j| {
            self.data.title(self.data.fields[j], true)
        }) else {
            return;
        };
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        w.focus(&self.table.focus_handle(cx), cx);
        self.receipt.confirm(mode, cx, |s| Some(&mut s.receipt));
    }
}
