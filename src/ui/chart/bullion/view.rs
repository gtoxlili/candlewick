use super::*;

impl Panel {
    fn actions(&self, p: Palette, narrow: bool, cx: &mut Context<Self>) -> Div {
        let split = self.flat || self.held || self.matched();
        let title = if split { t!("gold.prices") } else { t!("gold.amounts") };
        let open = self.front.target > 0.;
        let focus = if open { t!("gold.all") } else { t!("gold.isolate") };
        let help = format!(
            "{}\n{}\n{}\n{}",
            t!("gold.precision"),
            t!("gold.height"),
            t!("gold.cut"),
            t!("gold.keys")
        );
        div()
            .h(px(44.))
            .px(px(14.))
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("gold-back")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .tooltip(t!("gold.back"))
                    .accessibility_label(t!("gold.back"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Back))),
            )
            .child(
                div()
                    .text_size(px(if narrow { 13. } else { 14. }))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .child(t!("gold.title")),
            )
            .child(
                Button::new("gold-help")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Info)
                    .tooltip(help)
                    .accessibility_label(t!("gold.precision")),
            )
            .child(div().flex_1())
            .child(
                Button::new("gold-same")
                    .ghost()
                    .small()
                    .icon(IconName::Crosshair)
                    .label(t!("gold.match"))
                    .tooltip(t!("gold.compare"))
                    .toggled(self.matched())
                    .when(self.matched(), |b| b.text_color(p.glow).bg(p.glow.alpha(0.12)))
                    .disabled(self.table.is_none())
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.synced = !this.synced;
                        this.angle(cx);
                    })),
            )
            .child(
                Button::new("gold-focus")
                    .small()
                    .ghost()
                    .icon(if open { IconName::Layers } else { IconName::UnfoldHorizontal })
                    .when(!narrow, |b| b.label(focus))
                    .toggled(open)
                    .tooltip(format!("{focus}   {}", crate::ui::keymap::cap("enter")))
                    .accessibility_label(focus)
                    .disabled(self.table.is_none())
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.isolate(cx);
                    })),
            )
            .child(
                Button::new("gold-angle")
                    .small()
                    .ghost()
                    .icon(if split { IconName::Layers } else { IconName::ChartNoAxesGantt })
                    .label(title)
                    .tooltip(t!("gold.cut"))
                    .toggled(split)
                    .text_color(if split { p.brass } else { p.muted })
                    .disabled(self.table.is_none())
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.flat = !this.flat && !this.matched();
                        this.synced = false;
                        this.angle(cx);
                    })),
            )
            .child(
                Button::new("gold-refresh")
                    .small()
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .accessibility_label(t!("gold.refresh"))
                    .tooltip(t!("gold.refresh"))
                    .disabled(self.request.is_some())
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.fetch(cx);
                    })),
            )
    }

    fn header(&self, t: &Table, p: Palette) -> Div {
        let cursor = self.cursor(t);
        let pair = &t.rows[cursor.row];
        let when = pair.instant(cursor);
        let reading = pair.at(cursor);
        let forming = reading.is_some() && when.is_some_and(|at| at > t.updated);
        let price = reading.map_or_else(|| "—".into(), |m| format::price(m.price, 2));
        let same = self.matched();
        let amount = if same {
            t.cumulative(cursor)
                .map(|v| format!("{}  CNY", format::price(v, 2)))
                .unwrap_or_else(|| "—".to_owned())
        } else if let Some(m) = reading {
            format!("{}  CNY", format::price(m.turnover, 2))
        } else if pair.0[cursor.day as usize].as_ref().is_some_and(|s| s.through >= cursor.minute) {
            t!("gold.blank").into()
        } else {
            t!("gold.noRecord").into()
        };
        let when = if forming {
            format!("{}  {}:{:02}", date(t.updated), clock(t.updated), civil(t.updated).second)
        } else {
            when.map_or_else(|| "—".to_owned(), |at| format!("{}   {}", date(at), clock(at)))
        };
        let kind = if cursor.day { t!("gold.day") } else { t!("gold.night") };
        let bright = if cursor.day { p.brass } else { p.glow };
        let total = pair.entries().map(|(_, m)| m.turnover).sum::<f64>();
        let share = reading.map(|m| {
            let q = m.turnover / total * 100.;
            if q < 0.01 { "<0.01".into() } else { format::price(q, 2) }
        });
        let selected = pair.entries().count();
        let primary = if self.flat || self.held { p.muted } else { p.foreground };
        let stamp = if forming { t!("gold.forming") } else { t!("gold.minute") };
        let measure = if same { t!("gold.running") } else { t!("gold.amount") };
        let (active, chosen) = if same {
            let mut others: Vec<_> = (0..t.rows.len())
                .filter(|&i| i != cursor.row)
                .filter_map(|row| t.cumulative(Cursor { row, ..cursor }))
                .collect();
            others.sort_by(f64::total_cmp);
            let n = others.len();
            let delta = t.cumulative(cursor).and_then(|now| {
                if n < 2 {
                    return None;
                }
                let median = 0.5 * (others[(n - 1) / 2] + others[n / 2]);
                format::change_pct(now, median)
            });
            (t!("gold.median", count = n), delta.map_or_else(|| "—".into(), format::measured_pct))
        } else {
            (
                t!("gold.active", n = selected),
                share.map_or_else(|| "—".into(), |v| t!("gold.part", value = v)),
            )
        };
        div().flex_none().h(px(66.)).px(px(20.)).child(
            optics::plate(move |g, cx| {
                let tiny = g.w < 630.;
                let label = 11.;
                let a = if tiny { g.w * 0.26 } else { g.w * 0.216 };
                let b = if tiny { g.w * 0.616 } else { g.w * 0.514 };
                g.fit(
                    (0., 14.),
                    format!("{kind}   {stamp}"),
                    (label, a - 9.),
                    bright,
                    Align::Start,
                    cx,
                );
                g.fit(
                    (0., 40.),
                    when,
                    (if tiny { 15. } else { 18. }, a - 9.),
                    p.foreground,
                    Align::Start,
                    cx,
                );
                g.fit(
                    (a, 14.),
                    "Au99.99   ·   CNY / g",
                    (label, b - a - 8.),
                    p.muted,
                    Align::Start,
                    cx,
                );
                g.fit(
                    (a, 38.),
                    price,
                    (if tiny { 24. } else { 29. }, b - a - 8.),
                    primary,
                    Align::Start,
                    cx,
                );
                let max = if tiny { g.w - b } else { g.w * 0.279 };
                g.fit((b, 14.), measure, (label, max), p.muted, Align::Start, cx);
                g.fit(
                    (b, 40.),
                    amount,
                    (if tiny { 15. } else { 17. }, max),
                    bright,
                    Align::Start,
                    cx,
                );
                if !tiny {
                    g.fit((g.w, 14.), active, (label, g.w * 0.19), p.muted, Align::End, cx);
                    g.fit((g.w, 40.), chosen, (13., g.w * 0.19), p.foreground, Align::End, cx);
                }
            })
            .size_full(),
        )
    }

    fn sessions(&self, t: &Table, p: Palette) -> impl IntoElement + use<> {
        let row = &t.rows[self.selected.row];
        let mut labels = div().flex().h(px(26.)).px(px(15.)).flex_none().items_center().gap_1();
        for (i, session) in row.0.iter().enumerate() {
            let night = i == 0;
            let name = if night { t!("hours.night") } else { t!("hours.daytime") };
            let ink = if night { p.glow } else { p.brass };
            let range = session.as_ref().map_or_else(
                || "—".to_owned(),
                |s| {
                    format!(
                        "{}  {} – {}{}",
                        date(s.start),
                        clock(s.start),
                        clock(s.start + 390 * 60),
                        if night { " +1" } else { "" }
                    )
                },
            );
            labels = labels.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .text_size(px(11.5))
                    .whitespace_nowrap()
                    .child(
                        Icon::new(if night { IconName::SunMoon } else { IconName::Clock })
                            .size(px(12.))
                            .text_color(ink),
                    )
                    .child(div().text_color(ink).child(name))
                    .child(div().text_color(p.muted).child(range)),
            );
        }
        labels
    }
    fn index(&self, table: &Table, p: Palette, cx: &mut Context<Self>) -> Div {
        let n = table.rows.len();
        div().flex().h(px(53.)).flex_none().px(px(15.)).gap(px(2.)).children(
            table.rows.iter().enumerate().map(|(i, pair)| {
                let chosen = i == self.selected.row;
                let ink = if chosen { p.brass } else { p.muted };
                let name = pair
                    .0
                    .iter()
                    .map(|s| s.as_ref().map_or_else(|| "—".to_owned(), |s| date(s.start)))
                    .collect::<Vec<_>>()
                    .join(" → ");
                let at = Cursor { row: i, ..self.cursor(table) };
                let (name, amount, foot) = if self.matched() {
                    let label = pair
                        .instant(at)
                        .map(|t| format!("{}   {}", date(t), clock(t)))
                        .unwrap_or_else(|| "—".to_owned());
                    (label, table.cumulative(at), t!("gold.running"))
                } else {
                    let sum = pair.entries().map(|(_, m)| m.turnover).sum::<f64>();
                    (name, (sum > 0.).then_some(sum), t!("gold.total"))
                };
                let total =
                    amount.map_or_else(|| "—".into(), |v| format!("{} CNY", format::compact(v)));
                let foot = amount.map_or_else(
                    || foot.to_owned(),
                    |v| format!("{foot}   {} CNY", format::price(v, 2)),
                );
                div()
                    .id(("gold-row", i))
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .cursor_pointer()
                    .bg(if chosen { ink.alpha(0.097) } else { p.fill })
                    .hover(|s| s.bg(p.fill_strong))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.choose(i, cx)
                    }))
                    .tooltip(move |w, cx| Tooltip::new(foot.clone()).build(w, cx))
                    .child(
                        optics::plate(move |g, cx| {
                            let x = g.w * 0.5;
                            let font = if n >= 5 { 11.5 } else { 12. };
                            g.fit(
                                (x, 16.),
                                name,
                                (font, g.w - 6.),
                                if chosen { p.foreground } else { p.muted },
                                Align::Center,
                                cx,
                            );
                            g.fit((x, 35.), total, (font, g.w - 5.), ink, Align::Center, cx);
                            if chosen {
                                g.fill(0., 0., g.w, 1.4, ink)
                            }
                        })
                        .size_full(),
                    )
            }),
        )
    }

    fn bottom(&self, t: &Table, p: Palette, narrow: bool) -> Div {
        let time = full(t.updated);
        let status = if let Some(problem) = &self.error {
            problem.clone()
        } else if self.request.is_some() {
            t!("gold.loading").into()
        } else if self.matched() {
            t!("gold.through", time = self.cursor(t).hhmm())
        } else if narrow {
            t!("gold.short").into()
        } else {
            t!("gold.height").into()
        };
        let help = format!("{}\n{}", t!("gold.precision"), t!("gold.keys"));
        div()
            .flex()
            .items_center()
            .h(px(34.))
            .px(px(16.))
            .flex_none()
            .gap_2()
            .text_size(px(10.5))
            .text_color(p.muted)
            .child(
                div()
                    .id("gold-note")
                    .min_w_0()
                    .truncate()
                    .when(self.error.is_some(), |s| s.text_color(p.amber))
                    .child(status)
                    .tooltip(move |w, cx| Tooltip::new(help.clone()).build(w, cx)),
            )
            .child(div().flex_1())
            .child(div().whitespace_nowrap().child(format!("{}  ·  {time}", t!("gold.zone"))))
    }
}
impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        let narrow = f32::from(w.viewport_size().width) < 1035.;
        let mut root = div()
            .id("gold-panel")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .text_color(p.foreground)
            .text_size(px(13.))
            .overflow_hidden()
            .on_modifiers_changed(cx.listener(
                |this, e: &gpui_kit::ModifiersChangedEvent, _, cx| {
                    let shift = e.modifiers.shift
                        && !e.modifiers.alt
                        && !e.modifiers.control
                        && !e.modifiers.platform;
                    if shift != this.shift {
                        this.shift = shift;
                        this.angle(cx);
                    }
                },
            ))
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::lift))
            .child(optics::ground(p, (0.67, 0.45)).absolute().inset_0())
            .child(self.actions(p, narrow, cx));
        if let Some(table) = &self.table {
            root = root
                .child(self.header(table, p))
                .child(self.sessions(table, p))
                .child(self.field(table.clone(), p, w, cx))
                .child(self.index(table, p, cx))
                .child(self.bottom(table, p, narrow));
        } else {
            let status = self.error.clone().unwrap_or_else(|| t!("gold.loading").to_owned());
            root = root.child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .items_center()
                    .text_color(p.muted)
                    .child(status),
            );
        }
        ui::tabular(root)
    }
}
