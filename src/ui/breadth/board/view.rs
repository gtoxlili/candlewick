use super::*;

impl Overview {
    fn board_controls(&self, b: &Board, p: Palette, cx: &mut Context<Self>) -> Div {
        let table = b.table.read(cx);
        let rank = table.delegate().order;
        let compact = self.width < 690.;
        let cut = self.section.sweep.is_some();
        let row = div()
            .flex()
            .h(px(43.))
            .flex_none()
            .px(px(14.))
            .items_center()
            .gap_1()
            .child(
                Button::new("board-close")
                    .small()
                    .ghost()
                    .icon(IconName::ArrowLeft)
                    .when(!compact, |s| s.label(t!("board.title")))
                    .text_color(p.glow)
                    .tooltip(t!("map.back"))
                    .on_click(cx.listener(|this, _, w, cx| this.close_board(w, cx))),
            )
            .child(div().w(px(1.)).h(px(15.)).bg(p.border).mx_1());
        Order::ALL
            .into_iter()
            .enumerate()
            .fold(row, |row, (i, o)| {
                row.child(
                    Button::new(("board-order", i))
                        .small()
                        .ghost()
                        .label(o.title())
                        .tooltip(format!("{}    {}", o.title(), i + 1))
                        .when(rank == o, |t| t.bg(p.glow.opacity(0.103)).text_color(p.glow))
                        .on_click(cx.listener(move |this, _, w, cx| this.reorder(o, w, cx))),
                )
            })
            .child(div().flex_1())
            .when(!cut, |s| {
                s.child(
                    Button::new("board-refresh")
                        .small()
                        .ghost()
                        .icon(IconName::RefreshCw)
                        .tooltip(format!("{}   R", t!("map.refresh")))
                        .accessibility_label(t!("map.refresh"))
                        .on_click(cx.listener(|this, _, w, cx| this.open_board(w, cx))),
                )
            })
            .child(
                Button::new("board-copy")
                    .small()
                    .ghost()
                    .icon(if b.receipt.headings() { IconName::Check } else { IconName::Copy })
                    .when(!compact, |s| {
                        s.label(if b.receipt.headings() {
                            t!("chart.sheet.copied")
                        } else {
                            t!("chart.sheet.copy")
                        })
                    })
                    .tooltip(t!("chart.sheet.copy"))
                    .accessibility_label(t!("chart.sheet.copy"))
                    .disabled(table.selected_cells().is_none())
                    .on_click(cx.listener(|this, _, w, cx| this.copy(Export::Columns, w, cx))),
            )
            .child(
                Button::new("board-open")
                    .small()
                    .ghost()
                    .icon(IconName::ArrowUpRight)
                    .accessibility_label(t!("map.openChart"))
                    .tooltip(format!(
                        "{}   {}",
                        t!("map.openChart"),
                        crate::ui::keymap::cap("enter")
                    ))
                    .on_click(cx.listener(|this, e: &gpui_kit::ClickEvent, _, cx| {
                        this.enter(e.modifiers().secondary(cx), cx)
                    })),
            )
    }

    fn board_preview(
        &self,
        b: &Board,
        p: Palette,
        h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = b.table.read(cx);
        let rows = &t.delegate().rows;
        let range = t.selected_cells().map(|(r, _)| r);
        let slot = t.delegate().index(self.selected);
        let list: Vec<_> = rows
            .iter()
            .map(|r| (r.item.compact_label(rows.iter().map(|v| &v.item)), r.reading))
            .collect();
        let cap = self.section.limit;
        let (low, high) = self.section.bounds;
        let graph = optics::plate(move |g, cx| {
            let space = g.w / list.len() as f32;
            let name_y = g.h - 9.;
            let gain = (g.h - 31.) / (high - low);
            let zero = 6. + high * gain;
            let y = |v: f64| zero - (v / cap) as f32 * gain;
            g.fill(0., zero - 0.36, g.w, 0.72, p.brass.opacity(0.51));
            for (i, (label, m)) in list.into_iter().enumerate() {
                let on = slot == i;
                let selected = range.as_ref().is_some_and(|r| r.contains(&i));
                let left = i as f32 * space;
                let x = left + 0.5 * space;
                let ink = if on {
                    p.brass
                } else if selected {
                    p.glow
                } else {
                    p.muted
                };
                if selected || on {
                    g.fill(
                        left,
                        0.,
                        space,
                        g.h,
                        optics::gradient(180., ink.opacity(0.012), ink.opacity(0.102)),
                    );
                    g.fill(left, g.h - 1., space, 1., ink.opacity(0.91));
                }
                if let Some(m) = m {
                    let color = p.measured(m.change);
                    let end = y(m.change);
                    let r = (space * 0.26).clamp(3., 22.);
                    if let Some((l, h)) = m.range {
                        let u = y(h);
                        let v = y(l);
                        g.fill(x - 0.42, u, 0.84, v - u, p.muted.opacity(0.8));
                        g.fill(x - 3., u - 0.4, 6., 0.8, ink);
                        g.fill(x - 3., v - 0.4, 6., 0.8, ink);
                    }
                    let (from, to) = if end < zero { (0.41, 0.035) } else { (0.035, 0.41) };
                    g.fill(
                        x - r,
                        end.min(zero),
                        r * 2.,
                        (end - zero).abs(),
                        optics::gradient(180., color.opacity(from), color.opacity(to)),
                    );
                    g.fill(x - r, end - 0.66, r * 2., 1.32, color);
                    g.bloom((x, end), if on { 13. } else { 6. }, color.opacity(0.60));
                    g.dot((x, end), if on { 2.9 } else { 1.8 }, color);
                    if on {
                        g.dot((x, end), 1.45, p.foreground);
                    }
                } else {
                    g.label((x, g.h * 0.38), "—", 11., p.faint, Align::Center, cx);
                }
                let label = if space < 30. { format!("{:02}", i + 1) } else { label };
                if space > 19. || on {
                    let w = if on { space.max(22.) } else { space };
                    g.fit((x, name_y), label, (10.5, w - 2.), ink, Align::Center, cx);
                }
            }
        });
        let bounds = b.bounds.clone();
        let recorded = bounds.clone();
        let n = rows.len();
        let seek = move |x: Pixels| {
            let b = bounds.get();
            let t = f32::from(x - b.left()) / f32::from(b.size.width).max(1.);
            ((t * n as f32) as usize).min(n - 1)
        };
        let slide = seek.clone();
        div()
            .id("board-spectrum")
            .test_support()
            .h(px(h))
            .flex_none()
            .relative()
            .mx_4()
            .cursor(gpui_kit::CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.seek_row(seek(e.position.x), cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left)
                    && this.board.as_ref().is_some_and(|s| s.drag)
                {
                    this.seek_row(slide(e.position.x), cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_board))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_board))
            .child(graph.size_full())
            .child(optics::plate(move |g, _| recorded.set(g.bounds)).absolute().inset_0())
    }
    fn seek_row(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(b) = self.board.as_mut() {
            b.drag = true;
            b.table.update(cx, |t, cx| {
                let col = t.selected_cell().map_or(1, |(_, c)| c);
                t.set_selected_cell(i, col, cx);
                t.scroll_to_row(i.saturating_sub(3), cx);
            });
        }
    }
    fn release_board(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if let Some(b) = self.board.as_mut() {
            b.drag = false;
        }
    }

    pub(in crate::ui::breadth) fn board_view(
        &self,
        b: &Board,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tools = self.board_controls(b, p, cx);
        let t = b.table.read(cx);
        let row = &t.delegate().rows[t.delegate().index(self.selected)];
        let headline = row.item.pair_label();
        let quote = format!("{}   {}", row.text(Field::Price, false), row.unit());
        let stamp = match self.basis {
            Basis::Cut(a, b) => t!("study.time", from = clock(a), to = clock(b)),
            Basis::Since if self.watch.last_look.is_some() => {
                t!("study.time", from = clock(self.watch.last_look.unwrap()), to = clock(b.at))
            }
            _ => clock(b.at),
        };
        let status = if let Some(at) = self.probe {
            format::clock_ms(at)
        } else {
            let origin = row.text(Field::Source, false);
            if origin == "—" || row.reading.is_none() {
                row.status().to_owned()
            } else {
                format!("{}  ·  {}", row.status(), origin)
            }
        };
        let mark = t
            .selected_cells()
            .map(|(r, c)| t!("chart.sheet.subset", n = r.len(), m = c.len()))
            .unwrap_or_default();
        let enabled = t.selected_cells().is_some();
        let (field, value) = t
            .selected_cell()
            .map(|(i, j)| {
                let col = Field::ALL[j];
                let item = &t.delegate().rows[i];
                let value = item.text(col, true);
                (col.name(true).to_owned(), value)
            })
            .unwrap_or_default();
        let ideal = (f32::from(w.viewport_size().height) * 0.13).clamp(57., 112.);
        let (h, line) = ui::grid::fit_rows(w, ideal, 43. + 42. + 8. + 35.);
        let handle = t.focus_handle(cx);
        ui::tabular(
            div()
                .id("market-board")
                .test_support()
                .flex()
                .flex_col()
                .size_full()
                .capture_action(cx.listener(|this, _: &gpui_kit::base::actions::Cancel, w, cx| {
                    cx.stop_propagation();
                    this.close_board(w, cx);
                }))
                .on_action(cx.listener(|this, _: &gpui_kit::component::input::Copy, w, cx| {
                    if let Some(b) = &this.board
                        && b.table.focus_handle(cx).is_focused(w)
                        && let Some(text) = ui::grid::blank_selection(b.table.read(cx), cx)
                    {
                        this.copied(text, Export::Values, w, cx)
                    } else {
                        cx.propagate()
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |_, _, w, cx| {
                        if !w.default_prevented() {
                            w.focus(&handle, cx);
                            w.prevent_default();
                        }
                    }),
                )
                .child(tools)
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .h(px(42.))
                        .px_5()
                        .items_center()
                        .gap(px(14.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_none()
                                .gap_1()
                                .child(
                                    div()
                                        .text_color(p.brass)
                                        .text_size(px(11.))
                                        .child(t!("board.frozen")),
                                )
                                .child(div().text_size(px(12.)).child(stamp)),
                        )
                        .child(div().w(px(1.)).h(px(26.)).bg(p.border))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .truncate()
                                        .child(headline),
                                )
                                .child(
                                    div().text_size(px(11.)).text_color(p.muted).truncate().child(
                                        format!("{}  ·  {status}", row.item.provider.name()),
                                    ),
                                ),
                        )
                        .child(div().text_size(px(17.)).min_w_0().truncate().child(quote))
                        .child(
                            div()
                                .text_size(px(17.))
                                .flex_none()
                                .text_color(row.ink(Field::Return, p))
                                .child(row.text(Field::Return, false)),
                        ),
                )
                .child(self.board_preview(b, p, h, cx))
                .child(
                    div().flex_1().min_h_0().mx(px(12.)).mt(px(8.)).child(
                        DataTable::new(&b.table)
                            .accessibility_id("market-readings")
                            .accessibility_label(t!("board.title"))
                            .with_size(px(line))
                            .focus_ring(false)
                            .stripe(true)
                            .fixed_cols_border(true)
                            .header_row_height(px(30.)),
                    ),
                )
                .child(
                    div()
                        .id("board-status")
                        .flex()
                        .h(px(35.))
                        .flex_none()
                        .px_4()
                        .text_size(px(11.))
                        .gap_3()
                        .items_center()
                        .text_color(p.muted)
                        .tooltip(|w, cx| Tooltip::new(t!("board.guide")).build(w, cx))
                        .child(Icon::new(IconName::Info).size(px(13.)))
                        .child(div().text_color(p.brass).child(mark))
                        .child(ui::grid::readout(field, value, p))
                        .child(b.receipt.button(enabled, p).on_click(
                            cx.listener(|this, _, w, cx| this.copy(Export::Values, w, cx)),
                        )),
                ),
        )
    }
}
