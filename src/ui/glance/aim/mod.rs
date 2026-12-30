//! The price ruler is also the handle of a one-shot alert. Pressing or
//! releasing the handle never writes an alert. Only the shared editor can
//! confirm a target, using the then-current quote.

mod face;
mod scale;
mod trace;

use super::*;
use crate::{
    api,
    ui::alarms::editor::{Armed, Editor},
};
use gpui_kit::{Entity, component::tooltip::Tooltip};
use scale::Scale;

pub(super) struct Dial {
    editor: Entity<Editor>,
    pub(super) id: String,
    reference: Scale,
    hand: Option<(Scale, Bounds<Pixels>)>,
    opening: Reveal,
    _saved: Subscription,
    _changed: Subscription,
}

impl Dial {
    fn scale(&self, cx: &gpui_kit::App) -> Scale {
        let entry = self.editor.read(cx);
        self.hand
            .map(|(s, _)| s)
            .unwrap_or_else(|| self.reference.include(entry.target(cx)).include(entry.last))
    }

    pub(super) fn busy(&self, w: &Window, cx: &gpui_kit::App) -> bool {
        self.hand.is_some() || self.editor.read(cx).typing(w, cx)
    }

    fn offer(&self, n: f64, w: &mut Window, cx: &mut Context<Glance>) {
        self.editor.update(cx, |editor, cx| editor.suggest_price(n, w, cx));
    }

    fn drag(&self, at: Point<Pixels>, w: &mut Window, cx: &mut Context<Glance>) {
        let Some((scale, bounds)) = self.hand else { return };
        if let Some(n) = scale.at(level(bounds, at.y)) {
            if n == scale.base {
                self.editor.update(cx, |e, cx| e.exact(n, w, cx));
            } else {
                self.offer(n, w, cx);
            }
        }
    }

    fn zoom(&mut self, step: i32, cx: &gpui_kit::App) {
        let entry = self.editor.read(cx);
        let before = self.scale(cx);
        let Some(base) = entry.last else { return };
        let limit = match step {
            0 => 1.,
            1 => (before.limit * 2.).min(100.),
            _ => (before.limit * 0.5).max(0.001),
        };
        // Changing magnification never edits a price. Keep the chosen
        // target and the last quote in view even beyond the preset range.
        let base = if step == 0 { base } else { before.base };
        self.reference = Scale { base, limit }.include(entry.target(cx));
    }
}

fn axis(space: layout::Space) -> f32 {
    candlewick_prism::Reading::axis(space.object, space.lens)
}

fn level(bounds: Bounds<Pixels>, y: Pixels) -> f32 {
    // Read back the actual GPUI projection. Independent subpixel rounding
    // of the title bar, border and stencil is visible at 125% and 150%.
    let span = candlewick_prism::Reading::axis(bounds.size.width.into(), bounds.size.height.into());
    let dy = f32::from(bounds.center().y - y);
    if dy.abs() <= 0.5 { 0. } else { dy / span }
}

impl Glance {
    /// Paint targets on the very scale used by the figure. Capture this
    /// frame's base and limit, not a recomputation from the next quote.
    pub(super) fn edge(
        &self,
        limit: f64,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = &self.watch.rows[self.active()];
        let scale = self.baseline(row).0.and_then(|v| Scale::new(v, limit));
        let readings = if let Some(scale) = scale.filter(|_| row.alerted) {
            self.pending(&row.id)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|v| scale.level(v))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let distance = axis(self.space);
        let id = row.id.clone();
        let inset = (self.space.lens * 0.5 - distance - 6.).floor();
        div()
            .id("aim-scale")
            .test_support()
            .absolute()
            .right(px(4.))
            .w(px(34.))
            .top(px(inset))
            .bottom(px(inset))
            .cursor(CursorStyle::ResizeUpDown)
            .rounded(px(6.))
            .hover(move |s| s.bg(p.brass.alpha(0.07)))
            .tooltip(|w, cx| Tooltip::new(format!("{}   A", t!("aim.open"))).build(w, cx))
            .child(
                optics::plate(move |g, _| {
                    for n in readings {
                        let y = g.h * 0.5 - n * distance;
                        let x = g.w * 0.5 + 9.5;
                        g.stroke(
                            [(x - 3., y), (x, y - 3.), (x + 3., y), (x, y + 3.), (x - 3., y)],
                            1.,
                            p.brass,
                        );
                    }
                })
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    if let Some(scale) = scale
                        && this.watch.rows.get(this.active()).is_some_and(|r| r.id == id)
                    {
                        this.start_aim(Some((scale, e.position)), w, cx);
                    }
                }),
            )
    }

    fn pending(&self, id: &str) -> Result<Vec<f64>, crate::alerts::Error> {
        let rows = api::get_instrument_alerts(&self.app, id)?;
        Ok(rows.into_iter().filter(|a| a.triggered.is_none()).map(|a| a.target).collect())
    }

    pub(super) fn start_aim(
        &mut self,
        hand: Option<(Scale, Point<Pixels>)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.watch.rows.get(self.active()) else { return };
        let item = row.instrument.clone();
        let id = row.id.clone();
        let Some(base) = api::alert_baseline(&self.app, &item, None) else { return };
        let reference = hand.map_or(Scale { base, limit: 1. }, |(scale, _)| scale);
        let editor = cx.new(|cx| Editor::new(self.app.clone(), item, None, w, cx).on_scale());
        let saved = cx.subscribe_in(&editor, w, |this, _, event: &Armed, w, cx| {
            this.end_aim(w, cx);
            let receipt = api::get_alerts(&this.app)
                .ok()
                .and_then(|list| list.into_iter().find(|a| a.id == event.0));
            if let Some(alert) = receipt {
                let value = format::threshold(alert.target, alert.instrument.decimals);
                let arrow =
                    if alert.direction == crate::alerts::Direction::Above { "≥" } else { "≤" };
                let receipt = format!("{}   {arrow} {value}", alert.instrument.short_label());
                let timer = cx.background_executor().timer(std::time::Duration::from_millis(2200));
                this.acknowledged = Some((
                    receipt,
                    cx.spawn(async move |view, cx| {
                        timer.await;
                        let _ = view.update(cx, |this, cx| {
                            this.acknowledged = None;
                            cx.notify();
                        });
                    }),
                ));
            }
        });
        let changed = cx.observe(&editor, |_, _, cx| cx.notify());
        self.pulling = None;
        self.dragging = None;
        self.turning = false;
        self.cursor = None;
        self.acknowledged = None;
        self.changed = None;
        self.ticker.reset();
        self.probing = optics::Tween::fixed(f32::from(self.pinned.is_some()), cx);
        let aim = Dial {
            editor,
            id,
            reference,
            hand: hand.map(|(s, _)| (s, self.gauge_bounds.get())),
            opening: Reveal::start(cx),
            _saved: saved,
            _changed: changed,
        };
        if let Some((_, point)) = hand {
            aim.drag(point, w, cx);
        }
        self.aim = Some(aim);
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn end_aim(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.aim = None;
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn aim_moved(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(aim) = &mut self.aim {
            if e.pressed_button == Some(MouseButton::Left) {
                aim.drag(e.position, w, cx);
            } else if aim.hand.take().is_some() {
                cx.notify();
            }
        }
    }

    pub(super) fn aim_up(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(aim) = &mut self.aim
            && aim.hand.is_some()
        {
            aim.drag(e.position, w, cx);
            aim.hand = None;
            cx.notify();
        }
    }

    fn exact_target(&mut self, q: f64, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(aim) = &self.aim {
            w.focus(&self.focus, cx);
            aim.editor.update(cx, |e, cx| e.exact(q, w, cx));
        }
    }

    fn zoom_aim(&mut self, step: i32, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(aim) = &mut self.aim {
            aim.zoom(step, cx);
            w.focus(&self.focus, cx);
            cx.notify();
        }
    }

    pub(super) fn aim_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = &e.keystroke;
        let Some(aim) = &self.aim else { return };
        let editor = aim.editor.read(cx);
        if key.key == "escape" && !e.is_held {
            if editor.typing(w, cx) {
                w.focus(&self.focus, cx);
            } else {
                self.end_aim(w, cx);
            }
            cx.stop_propagation();
            return;
        }
        if aim.busy(w, cx) || key.modifiers.alt || key.modifiers.control || key.modifiers.platform {
            return;
        }
        match key.key.as_str() {
            "a" if !e.is_held => self.end_aim(w, cx),
            "e" if !e.is_held => aim.editor.update(cx, |v, cx| v.edit(w, cx)),
            "enter" if !e.is_held => aim.editor.update(cx, |v, cx| v.add(w, cx)),
            "[" | "]" | "r" => self.zoom_aim(
                match key.key.as_str() {
                    "[" => -1,
                    "]" => 1,
                    _ => 0,
                },
                w,
                cx,
            ),
            "h" | "l" => {
                if let Some(range) = self.watch.rows[self.active()].live_range() {
                    self.exact_target(if key.key == "h" { range.high } else { range.low }, w, cx);
                }
            }
            "up" | "down" => {
                let sign = if key.key == "up" { 1 } else { -1 };
                if let Some(at) = editor.target(cx).or(editor.last)
                    && let Some(n) = aim.scale(cx).step(
                        at,
                        editor.instrument.decimals,
                        sign,
                        key.modifiers.shift,
                    )
                {
                    aim.offer(n, w, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn aimed(&self, cx: &gpui_kit::App) -> Option<f64> {
        self.aim.as_ref()?.editor.read(cx).target(cx)
    }
}
