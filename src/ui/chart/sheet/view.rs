use super::*;
use gpui_kit::CursorStyle;

fn plot_width(w: f32) -> f32 {
    w - (w * 0.29).clamp(182., 236.).min(w * 0.6)
}

impl Panel {
    fn tools(
        &self,
        p: Palette,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let s = &self.data;
        let clock = format::clock(s.captured as f64);
        let unit = header::price_unit(&s.unit, s.presentation);
        let detail = format!("{}    ·    {}    ·    {}", s.name, interval_label(s.interval), unit);
        let calculation =
            if s.nav { t!("chart.sheet.navNote") } else { t!("chart.sheet.calculation") };
        let info = format!(
            "{}\n{}\n{}\n{}\n{}",
            detail,
            t!("chart.sheet.captured", clock = clock),
            t!("chart.sheet.scope"),
            calculation,
            t!("chart.sheet.empty")
        );
        let label =
            if self.receipt.headings() { t!("chart.sheet.copied") } else { t!("chart.sheet.copy") };
        div()
            .flex()
            .items_center()
            .h(px(44.))
            .flex_shrink_0()
            .px(px(12.))
            .gap_1()
            .child(
                Button::new("sheet-exit")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .tooltip(format!("{}    X", t!("chart.turnover.back")))
                    .accessibility_label(t!("chart.turnover.back"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(StudyEvent::Back))),
            )
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t!("chart.sheet.title")),
            )
            .child(
                Button::new("sheet-info")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Info)
                    .accessibility_label(t!("chart.sheet.info"))
                    .tooltip(info),
            )
            .child(
                div()
                    .ml_2()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(p.muted)
                    .child(detail),
            )
            .when(s.archive, |row| {
                let missing = s.missing_reports().count();
                let busy = self.request.is_some();
                let (id, caption, ink) = if busy {
                    ("sheet-checking", t!("chart.turnover.checking").to_owned(), p.muted)
                } else if missing == 0 {
                    ("sheet-checked", t!("chart.sge.verified").to_owned(), p.mint)
                } else {
                    match self.reports {
                        None => ("sheet-check", t!("chart.sge.check").to_owned(), p.glow),
                        Some(true) => {
                            ("sheet-incomplete", t!("chart.sge.pending", n = missing), p.brass)
                        }
                        Some(false) => {
                            ("sheet-failed", t!("chart.sge.unavailable").to_owned(), p.brass)
                        }
                    }
                };
                let info = t!("chart.sge.checkHint");
                row.child(
                    div().id(id).test_support().child(
                        Button::new("sheet-report")
                            .small()
                            .ghost()
                            .icon(if missing == 0 { IconName::Check } else { IconName::RefreshCw })
                            .label(caption)
                            .accessibility_label(t!("chart.sge.check"))
                            .tooltip(if missing == 0 { info.into() } else { format!("{info}   R") })
                            .text_color(ink)
                            .disabled(busy || missing == 0)
                            .on_click(cx.listener(|this, _, w, cx| this.check(w, cx))),
                    ),
                )
            })
            .child(
                Button::new("sheet-copy")
                    .small()
                    .ghost()
                    .icon(if self.receipt.headings() { IconName::Check } else { IconName::Copy })
                    .disabled(!selected)
                    .label(label)
                    .accessibility_label(t!("chart.sheet.copy"))
                    .on_click(cx.listener(|this, _, w, cx| this.copy(Export::Columns, w, cx))),
            )
            .child(
                Button::new("sheet-link")
                    .ghost()
                    .small()
                    .icon(IconName::Crosshair)
                    .label(t!("chart.sheet.link"))
                    .disabled(!selected)
                    .text_color(p.glow)
                    .tooltip(format!("{}    G", t!("chart.sheet.link")))
                    .on_click(cx.listener(|this, _, _, cx| this.link(cx))),
            )
    }

    fn preview(
        &self,
        rows: Option<Range<usize>>,
        p: Palette,
        h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let d = self.data.clone();
        let bounds = self.bounds.clone();
        let art = optics::plate(move |g, cx| {
            bounds.set(g.bounds);
            let n = d.rows.len();
            let region = rows.clone().unwrap_or(0..n);
            let picked = &d.rows[region.clone()];
            let a = picked[0].candle;
            let b = picked[picked.len() - 1].candle;
            let highest = |list: &[data::Row]| {
                list.iter().map(|r| r.candle.high).fold(f64::NEG_INFINITY, f64::max)
            };
            let lowest = |list: &[data::Row]| {
                list.iter().map(|r| r.candle.low).fold(f64::INFINITY, f64::min)
            };
            let (hi, lo) = (highest(&d.rows), lowest(&d.rows));
            let (w, h) = (g.w, g.h);
            let plot = plot_width(w);
            let step = plot / n as f32;
            let x = |i: usize| step * (i as f32 + 0.5);
            let y = |v: f64| {
                if hi > lo { 7. + (h - 20.) * ((hi - v) / (hi - lo)) as f32 } else { h * 0.5 }
            };
            let left = region.start as f32 * step;
            let right = region.end as f32 * step;
            if rows.is_some() {
                g.fill(
                    left,
                    0.,
                    right - left,
                    h - 5.,
                    optics::gradient(90., p.brass.opacity(0.15), p.glow.opacity(0.15)),
                );
                for (x, ink) in [(left, p.brass), (right, p.glow)] {
                    g.fill(x - 0.45, 0., 0.9, h - 4., ink.opacity(0.8));
                    g.shape([(x - 3., 0.), (x, 4.), (x + 3., 0.)], ink);
                }
            }
            for (i, v) in d.rows.iter().enumerate() {
                let c = v.candle;
                let selected = region.contains(&i);
                let stroke = if v.live {
                    p.brass
                } else if selected {
                    p.glow
                } else {
                    p.series[1].opacity(0.68)
                };
                let width = (step * 0.54).clamp(0.84, 6.);
                let at = x(i);
                if v.gap {
                    g.fill(i as f32 * step, 4., 0.8, h - 13., p.brass.opacity(0.55));
                }
                if !d.nav {
                    g.fill(
                        at - 0.39,
                        y(c.high),
                        0.78,
                        (y(c.low) - y(c.high)).max(0.72),
                        stroke.opacity(0.88),
                    );
                    g.fill(
                        at - width * 0.5,
                        y(c.open.max(c.close)),
                        width,
                        (y(c.open) - y(c.close)).abs().max(0.75),
                        stroke.opacity(0.75),
                    );
                }
                if !v.gap && i > 0 {
                    let prev = (x(i - 1), y(d.rows[i - 1].candle.close));
                    let thickness = if d.nav { 1.39 } else { 0.96 };
                    g.stroke([prev, (at, y(c.close))], thickness, stroke);
                }
                if v.live || i == region.start || i + 1 == region.end {
                    let point = (at, y(c.close));
                    let tone = if i + 1 == region.end { p.glow } else { p.brass };
                    g.bloom(point, 9., tone.opacity(0.7));
                    g.dot(point, 3.2, tone);
                    g.dot(point, 1.5, p.plot);
                }
                let tail = if (i + 1).is_multiple_of(10) { 5. } else { 2.5 };
                g.fill(at - 0.39, h - 3. - tail, 0.78, tail, p.faint.opacity(0.69));
            }
            let start = plot + 16.;
            let missing = picked[1..].iter().any(|r| r.gap);
            let delta = format::change_pct(b.close, a.close);
            let (caption, text, ink) = if picked.len() == 1 {
                let close = if picked[0].live {
                    t!("chart.sheet.forming")
                } else {
                    t!("chart.sheet.single")
                };
                (close, d.price(b.close), p.glow)
            } else if missing {
                (t!("chart.sheet.endToEnd"), t!("chart.sheet.missing").into(), p.brass)
            } else {
                (
                    t!("chart.sheet.endToEnd"),
                    delta.map_or_else(|| "—".into(), format::measured_pct),
                    delta.map_or(p.muted, |v| p.measured(v)),
                )
            };
            let col = (w - start).max(1.);
            let top = highest(picked);
            let bottom = lowest(picked);
            g.fill(plot + 7., 3., 0.8, h - 10., p.border);
            for (at, heading, value, color) in [
                (0.16, caption, text, ink),
                (0.477, t!("chart.ohlc.high"), d.price(top), p.foreground),
                (0.794, t!("chart.ohlc.low"), d.price(bottom), p.foreground),
            ] {
                let size = if col < 174. { 12. } else { 13. };
                let advance = g.fit((w, at * h), value, (size, col * 0.645), color, Align::End, cx);
                g.fit(
                    (start, at * h),
                    heading,
                    (11., col - advance - 6.),
                    p.muted,
                    Align::Start,
                    cx,
                );
            }
        });
        div()
            .id("sheet-scale")
            .test_support()
            .h(px(h))
            .flex_shrink_0()
            .mx_4()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    let b = this.bounds.get();
                    let x = f32::from(e.position.x - b.left());
                    if x >= 0. && x < plot_width(b.size.width.into()) {
                        this.tracking = true;
                        this.seek(x, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.tracking && e.pressed_button == Some(MouseButton::Left) {
                    this.seek(f32::from(e.position.x - this.bounds.get().left()), cx);
                } else {
                    this.tracking = false;
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.tracking = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.tracking = false))
            .child(art.size_full())
    }

    fn seek(&self, x: f32, cx: &mut Context<Self>) {
        let width = plot_width(self.bounds.get().size.width.into()).max(1.);
        let n = self.data.rows.len();
        let row = ((n as f32 * x / width) as usize).min(n - 1);
        let state = self.table.read(cx);
        let selected = state.selected_cell().filter(|_| {
            state.selected_cells().is_some_and(|(rows, cols)| rows.len() == 1 && cols.len() == 1)
        });
        let col = selected
            .map(|(_, col)| col)
            .unwrap_or_else(|| self.data.fields.iter().position(|&c| c == Field::Close).unwrap());
        self.table.update(cx, |state, cx| {
            if selected != Some((row, col)) {
                state.set_selected_cell(row, col, cx);
            }
            state.scroll_to_row(row.saturating_sub(3), cx);
            state.scroll_to_col(col, cx);
        });
    }
    fn status(
        &self,
        sel: Option<(Range<usize>, Range<usize>)>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let capture = t!("chart.sheet.captured", clock = format::clock(self.data.captured as f64));
        let provisional = sel.as_ref().is_some_and(|(rows, _)| self.data.rows[rows.end - 1].live);
        let enabled = sel.is_some();
        let label = sel.map_or_else(
            || t!("chart.sheet.rows", n = self.data.rows.len()),
            |(rows, cols)| t!("chart.sheet.subset", n = rows.len(), m = cols.len()),
        );
        let (field, value) = self
            .table
            .read(cx)
            .selected_cell()
            .map(|(i, j)| {
                let field = self.data.fields[j];
                (self.data.title(field, true), self.data.text(i, field, true))
            })
            .unwrap_or_else(|| (t!("chart.sheet.cells").to_string(), String::new()));
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .h(px(44.))
            .flex_shrink_0()
            .text_color(p.muted)
            .text_size(px(11.))
            .child(
                div()
                    .flex_col()
                    .flex()
                    .flex_shrink_0()
                    .child(div().text_color(p.brass).whitespace_nowrap().child(label))
                    .child(div().whitespace_nowrap().child(capture)),
            )
            .child(div().w(px(1.)).h(px(26.)).bg(p.border))
            .child(ui::grid::readout(field, value, p))
            .when(provisional, |s| {
                s.child(
                    div().text_color(p.brass).whitespace_nowrap().child(t!("chart.sheet.includes")),
                )
            })
            .child(
                self.receipt
                    .button(enabled, p)
                    .on_click(cx.listener(|this, _, w, cx| this.copy(Export::Values, w, cx))),
            )
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let sel = self.table.read(cx).selected_cells();
        let ideal = (f32::from(w.viewport_size().height) * 0.117).clamp(68., 120.);
        let (h, line) = ui::grid::fit_rows(w, ideal, 44. + 5. + 44.);
        ui::tabular(
            div()
                .id("data-sheet")
                .test_support()
                .relative()
                .flex()
                .flex_col()
                .size_full()
                .text_color(p.foreground)
                .child(optics::ground(p, (0.61, 0.23)).absolute().inset_0())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, w, cx| {
                        // Keep the keyboard and the clipboard with the grid when
                        // scrubbing its trace, including drags on the background.
                        if !w.default_prevented() {
                            w.focus(&this.table.focus_handle(cx), cx);
                            w.prevent_default();
                        }
                    }),
                )
                .capture_action(cx.listener(|_, _: &gpui_kit::base::actions::Cancel, _, cx| {
                    cx.stop_propagation();
                    cx.emit(StudyEvent::Back);
                }))
                .on_action(cx.listener(Self::copy_blanks))
                .on_key_down(cx.listener(Self::key))
                .child(self.tools(p, sel.is_some(), cx))
                .child(self.preview(sel.as_ref().map(|s| s.0.clone()), p, h, cx))
                .child(
                    div().flex_1().min_h_0().mx(px(12.)).mt(px(5.)).child(
                        DataTable::new(&self.table)
                            .accessibility_id("visible-prices")
                            .accessibility_label(t!("chart.sheet.title"))
                            .with_size(px(line))
                            .focus_ring(false)
                            .stripe(true)
                            .fixed_cols_border(true)
                            .header_row_height(px(30.)),
                    ),
                )
                .child(self.status(sel, p, cx)),
        )
    }
}
