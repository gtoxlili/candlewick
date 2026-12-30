use super::*;
use ui::optics::Plate;

impl Outcome {
    fn name(self) -> &'static str {
        match self {
            Self::Now => t!("scan.at"),
            Self::Earlier => t!("scan.was"),
            Self::Short => t!("scan.short"),
            Self::Unknown => t!("scan.unknown"),
        }
    }
    pub(super) fn ink(self, p: Palette) -> Hsla {
        match self {
            Self::Now => p.glow,
            Self::Earlier => p.brass,
            Self::Short => p.muted,
            Self::Unknown => p.faint,
        }
    }
}

impl Level {
    pub(in crate::ui::breadth) fn description(&self, i: usize, row: &Row) -> String {
        let target = self.observation(i).map_or_else(
            || "—".to_owned(),
            |q| {
                format::measured_value(
                    q.target,
                    format::decimals(q.target, row.instrument.decimals),
                )
            },
        );
        format!(
            "{} {}  {target}  {}",
            t!("scan.title"),
            self.rate.caption(),
            self.outcome(i).name()
        )
    }
    pub(super) fn counts(&self) -> [usize; 4] {
        let mut counts = [0; 4];
        for i in 0..self.prices.len() {
            counts[self.outcome(i) as usize] += 1;
        }
        counts
    }
}

impl Overview {
    pub(in crate::ui::breadth) fn level_button(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new("level-show")
            .small()
            .ghost()
            .icon(IconName::Ruler)
            .accessibility_label(t!("scan.title"))
            .when(self.width > 872., |b| b.label(t!("scan.title")))
            .tooltip(format!("{}   Y", t!("scan.open")))
            .text_color(p.brass)
            .disabled(!self.section.quotes.iter().any(Option::is_some))
            .on_click(cx.listener(|this, _, w, cx| {
                w.focus(&this.focus, cx);
                this.inspect(None, cx)
            }))
    }

    pub(in crate::ui::breadth) fn level_header(
        &self,
        l: &Level,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let narrow = self.width < 729.;
        let tick = |id, icon, step| {
            Button::new(id)
                .small()
                .ghost()
                .icon(icon)
                .accessibility_label(format!(
                    "{} {}",
                    t!("scan.title"),
                    if step > 0 { "+" } else { "−" }
                ))
                .tooltip(t!("scan.nudge"))
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.focus(&this.focus, cx);
                    this.step_level(step, cx)
                }))
        };
        let (snapshot, cut) = match self.basis {
            Basis::Cut(a, b) => (t!("study.time", from = clock(a), to = clock(b)), true),
            _ => (t!("scan.snap", time = clock(self.watch.now)), false),
        };
        let title = match self.section.origin {
            Origin::High => t!("breadth.high"),
            Origin::Low => t!("breadth.low"),
            _ => match self.basis {
                Basis::Source => t!("watch.marketChange"),
                Basis::Since => t!("watch.since"),
                Basis::Cut(..) => t!("scan.interval"),
            },
        };
        let saved = l.ack.as_ref().is_some_and(|id| *id == self.watch.rows[self.selected].id);
        ui::tabular(
            div()
                .id("level-active")
                .test_support()
                .h(px(43.))
                .flex_none()
                .px(px(14.))
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("level-back")
                        .small()
                        .ghost()
                        .icon(IconName::ArrowLeft)
                        .label(t!("scan.title"))
                        .text_color(p.brass)
                        .tooltip(format!("{}    Y", t!("map.back")))
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.resume(cx)
                        })),
                )
                .child(div().h(px(14.)).w(px(1.)).mx_1().bg(p.border))
                .child(tick("level-minus", IconName::Minus, -1))
                .child(
                    Button::new("level-zero")
                        .small()
                        .ghost()
                        .label(format!(
                            "{}  {}",
                            if l.rate.upward() { "≥" } else { "≤" },
                            l.rate.caption()
                        ))
                        .text_color(p.brass)
                        .bg(p.brass.opacity(0.09))
                        .tooltip(format!("{}    0", t!("scan.zero")))
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.adjust(0., cx)
                        })),
                )
                .child(tick("level-plus", IconName::Plus, 1))
                .child(
                    div()
                        .id("level-help")
                        .text_color(p.muted)
                        .flex()
                        .items_center()
                        .child(Icon::new(IconName::Info).size(px(13.)))
                        .tooltip(|w, cx| {
                            Tooltip::new(format!("{}\n{}", t!("scan.help"), t!("scan.trackHint")))
                                .build(w, cx)
                        }),
                )
                .child(div().flex_1())
                .when(!narrow, |d| {
                    d.child(
                        div().text_size(px(11.)).text_color(p.muted).truncate().child(title).mr_2(),
                    )
                })
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .truncate()
                        .child(snapshot),
                )
                .when(!cut, |s| {
                    s.child(
                        Button::new("level-refresh")
                            .small()
                            .ghost()
                            .icon(IconName::RefreshCw)
                            .accessibility_label(t!("scan.update"))
                            .tooltip(format!("{}   R", t!("scan.update")))
                            .on_click(cx.listener(|this, _, w, cx| {
                                w.focus(&this.focus, cx);
                                this.refresh_level(cx)
                            })),
                    )
                })
                .child(
                    Button::new("level-alert")
                        .small()
                        .ghost()
                        .disabled(self.target().is_none())
                        .icon(if saved { IconName::Check } else { IconName::BellPlus })
                        .when(!narrow, |b| {
                            b.label(if saved { t!("aim.saved") } else { t!("scan.notify") })
                        })
                        .accessibility_label(t!("scan.notify"))
                        .tooltip(format!("{}   A", t!("scan.notify")))
                        .on_click(cx.listener(|this, _, w, cx| this.offer(w, cx))),
                ),
        )
    }

    fn tallies(&self, l: &Level, p: Palette, cx: &mut Context<Self>) -> Div {
        let counts = l.counts();
        let chosen = l.outcome(self.selected);
        let mut row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(if self.width < 745. { 3. } else { 12. }))
            .h(px(27.))
            .flex_none();
        for (i, state) in Outcome::ALL.into_iter().enumerate() {
            let n = counts[i];
            let ink = state.ink(p);
            row = row.child(
                Button::new(("level-tally", i))
                    .small()
                    .ghost()
                    .disabled(n == 0)
                    .accessibility_label(format!("{}   {n}", state.name()))
                    .child(
                        optics::plate(move |g, _| {
                            state.draw(g, (g.w * 0.5, g.h * 0.5), 4.5, p, 1.)
                        })
                        .size(px(13.)),
                    )
                    .child(format!("{}   {n}", state.name()))
                    .tooltip(format!("{}    {}\n{}", state.name(), i + 1, t!("scan.help")))
                    .text_color(ink)
                    .when(state == chosen, |b| b.bg(ink.opacity(0.12)))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus, cx);
                        this.matching(state, cx)
                    })),
            );
        }
        if self.width >= 800.
            && let Some(note) = self.evidence(l)
        {
            row = row
                .child(div().flex_1())
                .child(div().text_size(px(11.)).text_color(p.muted).truncate().child(note));
        }
        row
    }

    fn evidence(&self, l: &Level) -> Option<String> {
        let row = &self.watch.rows[self.selected];
        let m = self.section.quotes[self.selected]?;
        let range = m.prices?;
        let up = l.rate.upward();
        let (title, price) = if up {
            (t!("breadth.highPrice"), range.high)
        } else {
            (t!("breadth.lowPrice"), range.low)
        };
        let instant = match self.basis {
            Basis::Source => None,
            Basis::Since => row.since.map(|v| if up { v.high.at } else { v.low.at }),
            Basis::Cut(..) => {
                let (a, b) = m.observed?;
                row.samples
                    .iter()
                    .find(|s| s.at >= a && s.at <= b && s.price == price)
                    .map(|s| s.at)
            }
        };
        let mark = format::measured_value(price, format::decimals(price, row.instrument.decimals));
        let note = format!("{title}   {mark} {}", row.instrument.quote);
        Some(if let Some(at) = instant {
            format!("{note}    {}", format::clock_ms(at))
        } else {
            note
        })
    }

    pub(in crate::ui::breadth) fn read_level(
        &self,
        l: &Level,
        row: &Row,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let q = l.observation(self.selected);
        let target = q.map(|v| v.target);
        let name = row.instrument.pair_label();
        let quote = row.instrument.quote.clone();
        let decimal = row.instrument.decimals;
        let price = |value: Option<f64>| {
            value
                .map(|v| format::measured_value(v, format::decimals(v, decimal)))
                .unwrap_or_else(|| "—".into())
        };
        let base = match self.section.origin {
            Origin::High => t!("breadth.highPrice"),
            Origin::Low => t!("breadth.lowPrice"),
            _ => match self.basis {
                Basis::Source => row.basis(),
                Basis::Since => t!("breadth.look"),
                Basis::Cut(..) => t!("study.pinned"),
            },
        };
        let note = match self.basis {
            Basis::Cut(..) => self.section.quotes[self.selected]
                .and_then(|m| m.observed)
                .map_or_else(|| t!("watch.noSample").into(), |(_, b)| format::clock_ms(b)),
            _ if row.stale => t!("watch.old").into(),
            _ => row.stamp(),
        };
        let dist = q.and_then(|v| format::change_pct(v.target, v.endpoint));
        let shown = [
            (base.to_owned(), price(q.map(|q| q.base)), p.foreground),
            (t!("scan.price").to_owned(), price(q.map(|q| q.endpoint)), p.foreground),
            (
                format!("{}  {quote}", t!("scan.target")),
                target.map(|v| format::threshold(v, decimal)).unwrap_or_else(|| "—".to_owned()),
                p.brass,
            ),
            (
                t!("scan.distance").to_owned(),
                dist.map_or_else(|| "—".into(), format::measured_pct),
                p.amount(dist),
            ),
        ];
        let label = name.clone();
        let hint = format!(
            "{name}  ·  {}\n{note}\n{}",
            row.instrument.provider.name(),
            shown.iter().map(|(k, v, _)| format!("{k}   {v}")).collect::<Vec<_>>().join("\n")
        );
        let data = optics::plate(move |g, cx| {
            let x = (g.w * 0.23).min(219.);
            let cell = (g.w - x) / 4.;
            let y = g.h * 0.5;
            g.fit((0., y - 10.), label, (15., x - 8.), p.glow, Align::Start, cx);
            g.fit((0., y + 11.), note, (11., x - 8.), p.muted, Align::Start, cx);
            for (i, (name, text, ink)) in shown.into_iter().enumerate() {
                let mid = x + (i as f32 + 0.5) * cell;
                g.fill(mid - cell * 0.5, y - 18., 0.77, 36., p.border);
                g.fit((mid, y - 13.), name, (11., cell - 8.), p.muted, Align::Center, cx);
                g.numeral(
                    (mid, y + 8.),
                    text,
                    (if i == 2 { 21. } else { 16. }, cell - 7.),
                    ink,
                    Align::Center,
                    cx,
                );
            }
        })
        .size_full();
        div()
            .id("level-detail")
            .test_support()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(21.))
            .child(
                div()
                    .id("level-readout")
                    .h(px(self.detail_height()))
                    .cursor_pointer()
                    .flex_none()
                    .child(data)
                    .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                    .on_click(cx.listener(|this, _, _, cx| this.enter(false, cx))),
            )
            .child(self.strip_row(
                self.tallies(l, p, cx),
                self.local_record(row, l, target, p, cx),
                w,
                cx,
            ))
    }
}
impl Overview {
    /// Only observed dots. A segment between the dots could suggest the
    /// exact moment a price crossed the line, which local sampling lacks.
    fn local_record(
        &self,
        row: &Row,
        line: &Level,
        target: Option<f64>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let rate = line.rate;
        let read = line.sample_x;
        let decimal = row.instrument.decimals;
        let selected = self.section.quotes[self.selected].and_then(|m| m.observed);
        let start = match self.basis {
            Basis::Since => {
                self.watch.last_look.unwrap_or(self.timeline.from).max(self.timeline.from)
            }
            Basis::Cut(a, _) => a,
            _ => self.timeline.from,
        };
        let (start, end) = selected.unwrap_or((start, self.watch.now));
        let samples = row.samples.clone();
        let unknown = if row.class == crate::market::AssetClass::Fund {
            row.stamp()
        } else {
            t!("watch.noSample").to_owned()
        };
        let view = optics::plate(move |g: &mut Plate, cx| {
            let first = samples.partition_point(|s| s.at < start);
            let last = samples.partition_point(|s| s.at <= end);
            let history = samples.get(first..last).unwrap_or_default();
            let Some(t) = target.filter(|_| !history.is_empty() && end > start) else {
                g.fit(
                    (g.w * 0.5, g.h * 0.5),
                    unknown,
                    (12., g.w - 30.),
                    p.muted,
                    Align::Center,
                    cx,
                );
                return;
            };
            let (min, max) =
                history.iter().fold((t, t), |(lo, hi), s| (lo.min(s.price), hi.max(s.price)));
            let height = g.h;
            let y = |v| {
                if max > min {
                    22. + ((max - v) / (max - min)) as f32 * (height - 30.)
                } else {
                    height * 0.6
                }
            };
            let pos = y(t);
            let width = g.w;
            let offset =
                |at: u64| 2. + (width - 4.) * ((at - start) as f64 / (end - start) as f64) as f32;
            let probe = read.and_then(|px| {
                let u = (f32::from(px - g.bounds.left()) - 2.) / (width - 4.).max(1.);
                let at = start + (f64::from(u.clamp(0., 1.)) * (end - start) as f64).round() as u64;
                ui::watch::sample_at(history, at)
            });
            let caption = if let Some(s) = probe {
                format!(
                    "{}    {}",
                    format::clock_ms(s.at),
                    format::measured_value(s.price, format::decimals(s.price, decimal))
                )
            } else if read.is_some() {
                t!("watch.noSample").to_owned()
            } else {
                t!("scan.track").to_owned()
            };
            g.fill(0., pos - 0.4, g.w, 0.8, p.brass.opacity(0.44));
            g.label((0., 8.), clock(start), 10., p.muted, Align::Start, cx);
            g.label((g.w, 8.), clock(end), 10., p.muted, Align::End, cx);
            g.fit(
                (g.w * 0.5, 8.),
                caption,
                (10.5, g.w - 130.),
                if probe.is_some() { p.foreground } else { p.muted },
                Align::Center,
                cx,
            );
            let radius = (g.w / history.len() as f32 * 0.42).clamp(0.77, 2.);
            for s in history {
                let x = offset(s.at);
                let v = y(s.price);
                let pass = if rate.upward() { s.price >= t } else { s.price <= t };
                let ink = if pass { p.brass } else { p.glow.opacity(0.74) };
                g.fill(x - 0.35, v.min(pos), 0.7, (pos - v).abs(), ink.opacity(0.14));
                g.dot((x, v), radius, ink);
            }
            if let Some(s) = probe {
                let x = offset(s.at);
                let pt = (x, y(s.price));
                g.fill(x - 0.45, 17., 0.9, g.h - 19., p.muted);
                g.dot(pt, 4.3, p.plot);
                g.dot(pt, 3.2, p.brass);
                g.dot(pt, 1.5, p.plot);
            }
        })
        .size_full();
        div()
            .id("level-samples")
            .test_support()
            .size_full()
            .cursor(gpui_kit::CursorStyle::Crosshair)
            .child(view)
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if let Some(level) = &mut this.level
                    && level.sample_x != Some(e.position.x)
                {
                    level.sample_x = Some(e.position.x);
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside
                    && let Some(level) = &mut this.level
                    && level.sample_x.take().is_some()
                {
                    cx.notify();
                }
            }))
    }
}
