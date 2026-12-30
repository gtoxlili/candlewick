//! Numerical grids share the actual Kit selection model, clipboard
//! semantics, and rules for a price crossing a frozen column boundary.

use super::{
    optics::{self, Align},
    theme::Palette,
};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled, Task, TestSupportExt as _, Window,
    assets::IconName,
    component::{
        Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        table::{TableDelegate, TableState},
        tooltip::Tooltip,
    },
    div, px,
};

/// Share the vertical budget between a price preview and the Kit table.
/// Fit the initial and last visible row to whole device pixels. Give
/// sub-row remainders to the preview, keeping both at their normal scale.
pub(super) fn fit_rows(w: &Window, preview: f32, fixed: f32) -> (f32, f32) {
    let frame = f32::from(gpui_kit::component::TITLE_BAR_HEIGHT);
    // Two borders and the column headers consume the other 32 points.
    let pool = f32::from(w.viewport_size().height) - frame - fixed - 32.;
    let scale = w.scale_factor();
    let rows = ((pool - preview) / 30.).round().max(1.);
    let line = (((pool - preview) / rows * scale).round() / scale).clamp(27., 34.);
    ((pool - rows * line).clamp(52., 138.), line)
}

pub(super) fn new<D: TableDelegate>(
    grid: D,
    row: usize,
    col: usize,
    w: &mut Window,
    cx: &mut Context<TableState<D>>,
) -> TableState<D> {
    let mut table = TableState::new(grid, w, cx)
        .cell_selectable(true)
        .row_header(false)
        .multiple(true)
        .row_selectable(false)
        .col_selectable(false)
        .col_movable(false)
        .sortable(false)
        .loop_selection(false);
    table.set_selected_cell(row, col, cx);
    table.scroll_to_row(row.saturating_sub(3), cx);
    table.scroll_to_col(col, cx);
    table
}

pub(super) fn icon(p: Palette) -> impl IntoElement {
    optics::plate(move |g, _| {
        for i in 0..4 {
            for j in 0..3 {
                let x = j as f32 * 5.5;
                let y = i as f32 * 3.7;
                let ink = if i == 0 {
                    p.glow
                } else if (1..=2).contains(&i) && j == 1 {
                    p.brass
                } else {
                    p.muted.opacity(0.81)
                };
                g.fill(x, y, 4.25, 1.98, ink);
            }
        }
    })
    .w(px(15.5))
    .h(px(14.))
}

/// A price partially behind the frozen dates can look like a different
/// number. Paint it only when the full run is visible, sign included.
pub(super) fn visible_text(value: String, ink: gpui_kit::Hsla, number: bool) -> impl IntoElement {
    optics::plate(move |g, cx| {
        let visible = g.window.content_mask().bounds;
        let x0 = f32::from(visible.left() - g.bounds.left());
        let x1 = f32::from(visible.right() - g.bounds.left());
        let value = SharedString::from(value);
        let y = g.h * 0.5;
        let size = if number { 12.5 } else { 11.5 };
        let half = px((size + 3.) * 0.5);
        let mid = g.bounds.top() + px(y);
        if mid - half < visible.top() - px(0.25) || mid + half > visible.bottom() + px(0.25) {
            return;
        }
        if x0 > 0.25 || x1 + 0.25 < g.w {
            let width = optics::text_width(g.window, value.clone(), size);
            let left = if number { g.w - width } else { 0. };
            if x0 <= left + 0.25 && x1 + 0.25 >= left + width {
                g.label((left, y), value, size, ink, Align::Start, cx);
                return;
            }
            if x1 - x0 > 11. {
                let left = x0 > 0.25;
                let (x, dx) = if left { (x0 + 5., 3.) } else { (x1 - 5., -3.) };
                g.stroke([(x + dx, y - 3.), (x, y), (x + dx, y + 3.)], 1.1, ink.opacity(0.62));
            }
            return;
        }
        let (x, align) = if number { (g.w, Align::End) } else { (0., Align::Start) };
        if number {
            g.numeral((x, y), value, (size, g.w), ink, align, cx);
        } else {
            g.fit((x, y), value, (size, g.w), ink, align, cx);
        }
    })
    .h(px(20.))
    .w_full()
}

/// Kit propagates Copy on a rectangle of blanks. Replace any stale
/// clipboard value with the actual (empty) selection, including delimiters.
pub(super) fn blank_selection<D: TableDelegate>(
    table: &TableState<D>,
    cx: &gpui_kit::App,
) -> Option<String> {
    let (rows, cols) = table.selected_cells()?;
    if cols.is_empty()
        || rows.is_empty()
        || rows
            .clone()
            .any(|i| cols.clone().any(|j| !table.delegate().cell_text(i, j, cx).is_empty()))
    {
        return None;
    }
    Some(vec!["\t".repeat(cols.len() - 1); rows.len()].join("\n"))
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Export {
    Columns,
    Values,
}

/// The two mouse actions mirror Kit's native shortcut, including TSV
/// escaping and missing data. The upper button adds localized headings.
pub(super) fn contents<D: TableDelegate>(
    table: &TableState<D>,
    cx: &gpui_kit::App,
    mode: Export,
    title: impl Fn(usize) -> String,
) -> Option<String> {
    fn append(out: &mut String, cell: &str) {
        if cell.contains(['\t', '\n', '\r']) || cell.starts_with('"') {
            out.push('"');
            out.push_str(&cell.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(cell);
        }
    }
    let (rows, cols) = table.selected_cells()?;
    if rows.is_empty() || cols.is_empty() {
        return None;
    }
    let mut out = String::new();
    if mode == Export::Columns {
        for j in cols.clone() {
            if j > cols.start {
                out.push('\t');
            }
            append(&mut out, &title(j));
        }
    }
    for i in rows.clone() {
        if mode == Export::Columns || i > rows.start {
            out.push('\n');
        }
        for j in cols.clone() {
            if j > cols.start {
                out.push('\t');
            }
            append(&mut out, &table.delegate().cell_text(i, j, cx));
        }
    }
    Some(out)
}

#[derive(Default)]
pub(super) struct Receipt {
    copied: Option<Export>,
    timer: Option<Task<()>>,
}

impl Receipt {
    pub fn clear(&mut self) {
        self.copied = None;
        self.timer = None;
    }

    pub fn headings(&self) -> bool {
        self.copied == Some(Export::Columns)
    }

    pub fn confirm<V: 'static>(
        &mut self,
        mode: Export,
        cx: &mut Context<V>,
        state: fn(&mut V) -> Option<&mut Self>,
    ) {
        self.copied = Some(mode);
        self.timer = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1360)).await;
            let _ = weak.update(cx, |view, cx| {
                if let Some(receipt) = state(view) {
                    receipt.copied = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub fn button(&self, enabled: bool, p: Palette) -> Button {
        let copied = self.copied == Some(Export::Values);
        let label = if copied {
            t!("chart.sheet.copied")
        } else if cfg!(target_os = "macos") {
            "⌘ C"
        } else {
            "Ctrl+C"
        };
        Button::new("grid-values")
            .xsmall()
            .ghost()
            .label(label)
            .icon(if copied { IconName::Check } else { IconName::Copy })
            .text_color(p.glow)
            .disabled(!enabled)
            .tooltip(t!("chart.sheet.direct"))
            .accessibility_label(t!("chart.sheet.direct"))
    }
}

/// Keep the full value of the active cell available while selecting a
/// rectangle. The grid rounds prices, this line reads the exported text.
pub(super) fn readout(field: String, value: String, p: Palette) -> impl IntoElement {
    let plain = if value.is_empty() { "—".to_owned() } else { value };
    let detail = format!("{field}   {plain}");
    div()
        .id("grid-readout")
        .role(Role::Label)
        .aria_label(field.clone())
        .aria_value(plain.clone())
        .test_support()
        .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx))
        .flex_1()
        .min_w_0()
        .h_full()
        .child(
            optics::plate(move |g, cx| {
                let mid = g.h * 0.5;
                let measured = optics::text_width(g.window, plain.clone(), 12.5);
                let caption = optics::text_width(g.window, field.clone(), 11.);
                let x = if g.w > measured + caption + 10. {
                    g.label((0., mid), field, 11., p.muted, Align::Start, cx);
                    caption + 9.
                } else {
                    g.fit((0., mid - 8.), field, (10.5, g.w), p.muted, Align::Start, cx);
                    0.
                };
                let pos = (x, if x > 0. { mid } else { mid + 7. });
                if plain.parse::<f64>().is_ok() {
                    g.numeral(pos, plain, (12.5, g.w - x), p.foreground, Align::Start, cx);
                } else {
                    g.fit(pos, plain, (12.5, g.w - x), p.foreground, Align::Start, cx);
                }
            })
            .size_full(),
        )
}
