use super::*;
use crate::tape::STEP;
use gpui_kit::{App as GpuiApp, CursorStyle};
use ui::optics::Plate;

impl Timeline {
    fn paint(
        &self,
        g: &mut Plate,
        active: usize,
        cut: Option<(u64, u64)>,
        cursor: Option<u64>,
        p: Palette,
        cx: &mut GpuiApp,
    ) {
        let h = (g.h - 22.).max(1.);
        let (spacing, lead) = self.heat.spacing(h);
        let w = g.w;
        // Grid lines mark time boundaries. The mark in the centre of each
        // cell belongs to its closing instant, as does the click target.
        let columns = self.heat.columns;
        let pitch = w / f32::from(columns);
        let x = |at| f32::from(self.column(at)) * pitch;
        let center = cursor.map(|at| (x(at) + pitch * 0.5).clamp(26., (w - 26.).max(26.)));
        let ticks = columns.min(if w > 720. { 6 } else { 4 });
        for i in 0..=ticks {
            let column = (columns * i + ticks / 2) / ticks;
            let time = self.from + u64::from(column) * STEP;
            let pos = (f32::from(column) * pitch).min(w - 0.6);
            let align = if i == 0 {
                Align::Start
            } else if i == ticks {
                Align::End
            } else {
                Align::Center
            };
            g.fill(pos, 0., 0.6, h + 3., p.border);
            if center.is_none_or(|v| (v - pos).abs() > if i == 0 || i == ticks { 78. } else { 54. })
            {
                g.label((pos, h + 13.), clock(time), 10., p.muted, align, cx);
            }
        }
        let y = lead + active as f32 * spacing;
        g.fill(0., y, w, spacing, p.glow.opacity(0.065));
        g.fill(0., y, 2., spacing, p.glow);
        if let Some((a, b)) = cut {
            let from = x(a);
            let to = x(b) + pitch;
            g.fill(0., 0., from, h, p.background.opacity(0.47));
            g.fill(to, 0., w - to, h, p.background.opacity(0.47));
            g.fill(from, 0., to - from, h, p.brass.opacity(0.075));
            for x in [from, to] {
                let x = x.clamp(1., w - 1.);
                g.fill(x - 0.7, 0., 1.4, h + 1., p.brass);
                g.dot((x, 3.), 2.8, p.brass);
            }
        }
        if let Some((at, label)) = cursor.zip(center) {
            let left = x(at);
            if pitch > 8. {
                g.fill(left, 0., pitch, h, p.foreground.opacity(0.072));
            }
            g.fill(left + pitch * 0.5 - 0.55, 0., 1.1, h + 1., p.foreground);
            g.label((label, h + 13.), clock(at), 11., p.foreground, Align::Center, cx);
        }
    }
}

impl Overview {
    pub(super) fn sweep(&mut self, cx: &mut Context<Self>) {
        if let Some((a, b)) = self.timeline.shared_interval(&self.watch) {
            if self.basis == Basis::Cut(a, b) {
                self.locked = false;
                self.show(Basis::Source, cx);
            } else {
                self.cut(a, b, cx);
            }
        }
    }

    pub(super) fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some((a, b)) = self.section.quotes[self.selected].and_then(|m| m.observed) else {
            return;
        };
        let samples = &self.watch.rows[self.selected].samples;
        let at = match self.probe {
            Some(t) if forward => {
                samples.get(samples.partition_point(|s| s.at <= t)).map_or(b, |s| s.at.min(b))
            }
            Some(t) => samples
                .get(samples.partition_point(|s| s.at < t).saturating_sub(1))
                .map_or(a, |s| s.at.max(a)),
            None if forward => a,
            None => b,
        };
        self.probe = Some(at);
        self.locked = true;
        self.cursor = None;
        cx.notify();
    }

    pub(super) fn burst(&mut self, cx: &mut Context<Self>) {
        if let Some((end, _)) = self.timeline.busiest {
            let first = self
                .watch
                .rows
                .iter()
                .filter_map(|r| r.samples.first())
                .map(|s| s.at)
                .min()
                .unwrap_or(self.timeline.from);
            let start = end
                .saturating_sub(30_000)
                .max(first / crate::tape::STEP * crate::tape::STEP + crate::tape::STEP - 1);
            self.cut(start, end, cx);
        }
    }

    fn cut(&mut self, a: u64, b: u64, cx: &mut Context<Self>) {
        let basis = Basis::Cut(a.min(b), a.max(b));
        if basis == self.basis {
            return;
        }
        if self.section.sweep.is_none() && !self.bars && !self.held {
            self.open = Tween::new(0., 1., 412., cx);
        }
        self.probe = None;
        self.locked = false;
        self.over = None;
        self.basis = basis;
        self.transfer = None;
        self.section = Section::new(&self.watch, basis, self.section.origin);
        cx.notify();
    }

    fn time_at(&self, x: Pixels) -> u64 {
        let b = self.track.get();
        self.timeline.at(f32::from(x - b.left()) / f32::from(b.size.width).max(1.))
    }

    fn start(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        if !self.timeline.active() {
            return;
        }
        let at = self.time_at(e.position.x);
        self.cursor = Some(at);
        self.dragging = Some(at);
        self.cut(
            at.min(self.timeline.now.saturating_sub(crate::tape::STEP)),
            self.timeline.now,
            cx,
        );
    }

    fn scrub(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.timeline.active() {
            return;
        }
        let at = self.time_at(e.position.x);
        if self.dragging.is_none() && !self.locked {
            let b = self.track.get();
            let (step, lead) = self.timeline.heat.spacing((f32::from(b.size.height) - 22.).max(1.));
            let y = f32::from(e.position.y - b.top());
            let index = ((y - lead) / step).floor();
            if index >= 0. {
                self.choose(index as usize, cx);
            }
        }
        if self.cursor != Some(at) {
            self.cursor = Some(at);
            cx.notify();
        }
        if let Some(a) = self.dragging {
            if e.pressed_button == Some(MouseButton::Left) {
                self.cut(a, at, cx);
            } else {
                self.dragging = None;
            }
        }
    }

    fn finish(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(start) = self.dragging.take() {
            let end = self.time_at(e.position.x);
            if start == end {
                self.cut(
                    start.min(self.timeline.now.saturating_sub(crate::tape::STEP)),
                    self.timeline.now,
                    cx,
                );
            } else {
                self.cut(start, end, cx);
            }
            self.cursor = None;
            cx.notify();
        }
    }

    /// Both the heatmap and the ruler's local sample strip occupy these
    /// exact rows. The space above them is the scale for pointer input.
    pub(super) fn strip_row(
        &self,
        meta: impl IntoElement,
        graph: impl IntoElement,
        w: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let full = (22. + self.timeline.heat.rows.len() as f32 * 13.5).clamp(86., 143.);
        // Reserve some of each extra pixel for the main plot. A step at a
        // short window height used to make it *smaller* as the window grew.
        let room = (f32::from(w.viewport_size().height) - 610.).max(0.);
        let height = full.min(65. + room * 0.60);
        let reveal = self.strip_open.frame(w, cx);
        let gap = 4.;
        div().flex_none().w_full().pt_1().pb_3().flex().flex_col().child(meta).when(
            self.timeline.active(),
            |s| {
                s.child(
                    div()
                        .w_full()
                        .flex_none()
                        .h(px((height + gap) * reveal))
                        .overflow_hidden()
                        .child(div().mt(px(gap)).h(px(height)).child(graph)),
                )
            },
        )
    }

    pub(super) fn history(&self, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let active = self.timeline.active();
        let timeline = self.timeline.clone();
        let layout = self.track.clone();
        let cursor = self.cursor.or(self.probe);
        let probe = self.probe;
        let number = self.selected;
        let cut = if let Basis::Cut(a, b) = self.basis { Some((a, b)) } else { None };
        let plan = timeline.busiest.filter(|(_, n)| *n >= 2);
        let nav_only = self.watch.rows.iter().all(|r| r.class == crate::market::AssetClass::Fund);
        let recording = self.watch.rows.iter().any(|r| !r.samples.is_empty());
        let meta = div()
            .flex()
            .items_center()
            .gap_2()
            .h(px(27.))
            .text_size(px(11.))
            .text_color(p.muted)
            .child(
                div()
                    .id("breadth-map-help")
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(t!("breadth.map"))
                    .child(Icon::new(IconName::Info).size(px(12.)))
                    .tooltip(|w, cx| Tooltip::new(t!("breadth.heat")).build(w, cx)),
            )
            .when(active, |s| {
                s.child(t!("breadth.unit")).child(
                    Button::new("breadth-sweep")
                        .small()
                        .ghost()
                        .label(t!("breadth.shared"))
                        .tooltip(t!("breadth.sharedHint"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.sweep(cx);
                        })),
                )
            })
            .when_some(plan.filter(|_| probe.is_none() || self.width > 920.), |s, (_, count)| {
                s.child(
                    Button::new("breadth-burst")
                        .small()
                        .ghost()
                        .icon(IconName::Crosshair)
                        .label(t!("breadth.burst", n = count))
                        .tooltip(t!("breadth.burstHint"))
                        .text_color(p.glow)
                        .on_click(cx.listener(|this, _, w, cx| {
                            w.focus(&this.focus, cx);
                            this.burst(cx)
                        })),
                )
            })
            .child(div().flex_1())
            .when_some(probe, |s, at| {
                s.child(ui::tabular(
                    div()
                        .flex_none()
                        .text_color(if self.locked { p.brass } else { p.glow })
                        .child(format::clock_ms(at)),
                ))
            })
            .child(div().truncate().child(if nav_only {
                t!("breadth.dated").into()
            } else if !active && !self.watch.caption.is_empty() {
                self.watch.caption.clone()
            } else if !recording {
                t!("breadth.late").into()
            } else if !active {
                t!("breadth.local").into()
            } else if let Basis::Since = self.basis
                && let Some(since) = self.watch.last_look
            {
                t!("watch.sinceAt", time = clock(since))
            } else if probe.is_some() && self.locked {
                t!("breadth.pinned").into()
            } else if cut.is_some() {
                if self.bars || self.held { t!("breadth.reset") } else { t!("breadth.skim") }.into()
            } else {
                t!("breadth.hint").into()
            }));
        let strip = self.strip.clone();
        let heat = timeline.heat.clone();
        let graph = div()
            .id("breadth-strip")
            .test_support()
            .size_full()
            .relative()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_move(cx.listener(Self::scrub))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::start))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::finish))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::finish))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside && this.dragging.is_none() && this.cursor.take().is_some() {
                    cx.notify();
                }
            }))
            .child(
                optics::plate(move |g, _| strip.strip(g, heat, p))
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom(px(22.)),
            )
            .child(
                optics::plate(move |g, cx| {
                    layout.set(g.bounds);
                    timeline.paint(g, number, cut, cursor, p, cx);
                })
                .size_full(),
            );
        self.strip_row(meta, graph, w, cx).px(px(21.))
    }
}
