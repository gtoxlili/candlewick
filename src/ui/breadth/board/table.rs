use super::*;
use gpui_kit::{
    App as Gpui, SharedString,
    component::table::{Column, TableDelegate},
};

pub(super) struct Grid {
    pub app: App,
    pub rows: Vec<Entry>,
    pub order: Order,
    widths: Vec<f32>,
}
impl Grid {
    pub fn new(market: &Overview, order: Order, w: &Window) -> Self {
        let mut rows =
            (0..market.watch.rows.len()).map(|i| Entry::snapshot(market, i)).collect::<Vec<_>>();
        order.sort(&mut rows);
        let mut grid = Grid { app: market.app.clone(), rows, order, widths: vec![] };
        grid.measure(w);
        grid
    }
    pub fn measure(&mut self, w: &Window) {
        self.widths = Field::ALL
            .into_iter()
            .map(|field| {
                let head = optics::text_width(w, field.name(false), 12.) + 26.;
                let mut width = head;
                for line in &self.rows {
                    let text = line.text(field, false);
                    let size = if field.number() { 12.5 } else { 11.5 };
                    width = width.max(optics::text_width(w, text, size) + 28.);
                }
                if field == Field::Instrument {
                    width.clamp(118., 182.)
                } else if field.number() {
                    width.max(83.)
                } else {
                    width.clamp(72., 266.)
                }
            })
            .collect();
    }
    pub fn index(&self, original: usize) -> usize {
        self.rows.iter().position(|row| row.index == original).unwrap_or(0)
    }
}
impl TableDelegate for Grid {
    fn columns_count(&self, _: &Gpui) -> usize {
        Field::ALL.len()
    }
    fn rows_count(&self, _: &Gpui) -> usize {
        self.rows.len()
    }
    fn column(&self, j: usize, _: &Gpui) -> Column {
        let field = Field::ALL[j];
        let width = px(self.widths[j].ceil());
        let col = Column::new(format!("{field:?}"), field.name(false))
            .selectable(true)
            .movable(false)
            .min_width(width)
            .width(width);
        if field == Field::Instrument {
            col.fixed_left()
        } else if field.number() {
            col.text_right()
        } else {
            col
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
        let row = &self.rows[i];
        let field = Field::ALL[j];
        let value = row.text(field, false);
        let ink = row.ink(field, p);
        let cell = div()
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .h(px(20.))
            .text_size(px(11.5))
            .text_color(ink);
        let cell = if field == Field::Instrument {
            cell.child(div().w(px(2.)).h(px(11.)).rounded_sm().bg(row.ink(Field::Return, p))).child(
                div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(value),
            )
        } else {
            cell.when(field == Field::Price, |s| s.font_weight(FontWeight::MEDIUM))
                .child(ui::grid::visible_text(value, ink, field.number()))
        };
        #[cfg(feature = "test-support")]
        return cell.id(SharedString::from(format!("board-cell-{i}-{j}"))).test_support();
        #[cfg(not(feature = "test-support"))]
        cell
    }
    fn cell_text(&self, i: usize, j: usize, _: &Gpui) -> String {
        self.rows[i].text(Field::ALL[j], true)
    }
    fn cell_label(&self, i: usize, j: usize, _: &Gpui) -> Option<SharedString> {
        Some(self.rows[i].text(Field::ALL[j], false).into())
    }
}
