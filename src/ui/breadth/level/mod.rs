//! A single relative line, evaluated in each column's own market and
//! currency. The desk pauses only this view. Any alarm is a new edit
//! against live data and requires its own confirmation.

mod panel;
mod plane;
mod price;

use super::*;
use crate::ui::alarms::editor::{Armed, Editor};
use gpui_kit::{AppContext as _, component::WindowExt as _};
use price::{Observation, Outcome, Rate};

pub(super) struct Level {
    rate: Rate,
    prices: Vec<Option<Observation>>,
    hand: bool,
    sample_x: Option<Pixels>,
    probe: Option<u64>,
    started: optics::Reveal,
    plane: Prism,
    ack: Option<String>,
    saved: Option<Subscription>,
}

impl Level {
    fn price_all(section: &Section, rate: Rate) -> Vec<Option<Observation>> {
        section.quotes.iter().map(|&m| rate.observe(m)).collect()
    }

    fn observation(&self, i: usize) -> Option<Observation> {
        *self.prices.get(i)?
    }

    fn outcome(&self, i: usize) -> Outcome {
        self.observation(i).map_or(Outcome::Unknown, |q| q.outcome)
    }

    pub(super) fn release(&mut self) {
        self.hand = false;
    }
}

impl Overview {
    pub(super) fn level_commands(&self) -> ui::keymap::Deck {
        use ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("scan.title"));
        d.add(Tap("y"), t!("map.back"));
        d.add(Pair("up", "down"), t!("scan.nudge"));
        d.add(Pair("left", "right"), t!("map.choose"));
        d.add(Tap("0"), t!("scan.zero"));
        d.add(Tap("1"), t!("scan.nextNow"));
        d.add(Tap("2"), t!("scan.nextPast"));
        d.add(Tap("3"), t!("scan.short"));
        d.add(Tap("4"), t!("scan.unknown"));
        if self.target().is_some() {
            d.add(Tap("a"), t!("scan.notify"));
        }
        d.add(Tap("enter"), t!("map.openChart"));
        if self.section.sweep.is_none() {
            d.add(Tap("r"), t!("scan.update"));
        }
        d
    }

    fn rate(&self, pct: f64) -> Rate {
        Rate::new(pct, self.section.limit, self.section.bounds, self.section.origin)
    }

    fn adjust(&mut self, pct: f64, cx: &mut Context<Self>) {
        let rate = self.rate(pct);
        if let Some(line) = &mut self.level
            && line.rate != rate
        {
            line.rate = rate;
            line.prices = Level::price_all(&self.section, rate);
            line.ack = None;
            cx.notify();
        }
    }

    fn step_level(&mut self, steps: i32, cx: &mut Context<Self>) {
        if let Some(line) = &self.level {
            self.adjust(line.rate.value + f64::from(steps) * line.rate.increment(), cx);
        }
    }

    fn matching(&mut self, wanted: Outcome, cx: &mut Context<Self>) {
        let Some(line) = &self.level else { return };
        let n = self.watch.rows.len();
        if let Some(next) =
            (1..=n).map(|d| (self.selected + d) % n).find(|&i| line.outcome(i) == wanted)
        {
            self.choose(next, cx);
        }
    }

    pub(super) fn inspect(&mut self, pct: Option<f64>, cx: &mut Context<Self>) {
        if self.level.is_some() || !self.section.quotes.iter().any(Option::is_some) {
            return;
        }
        self.transfer = None;
        self.arrivals.clear();
        self.dragging = None;
        self.cursor = None;
        self.over = None;
        self.pressed.clear();
        let side = self.section.origin == Origin::High
            || self.section.origin != Origin::Low
                && self.measure(self.selected).is_some_and(|m| m.change < 0.);
        let opening = (self.section.limit * 0.25).min(1.) * if side { -1. } else { 1. };
        let rate = self.rate(pct.unwrap_or(opening));
        self.level = Some(Level {
            rate,
            prices: Level::price_all(&self.section, rate),
            probe: self.probe.take().filter(|_| self.locked),
            plane: Prism::default(),
            started: optics::Reveal::start(cx),
            hand: pct.is_some(),
            sample_x: None,
            ack: None,
            saved: None,
        });
        cx.notify();
    }

    fn resume(&mut self, cx: &mut Context<Self>) {
        if let Some(level) = self.level.take() {
            self.probe = level.probe;
            self.realign(cx);
            if self.section.sweep.is_none() {
                self.sync(cx);
            }
            cx.notify();
        }
    }

    fn refresh_level(&mut self, cx: &mut Context<Self>) {
        if self.section.sweep.is_some() {
            return;
        }
        let Some(line) = &self.level else { return };
        let rate = line.rate;
        if line.hand {
            return;
        }
        self.sync(cx);
        if let Some(level) = &mut self.level {
            level.prices = Level::price_all(&self.section, rate);
            level.ack = None;
        }
        self.arrivals.clear();
        // Taking a new sample may shrink the plot. Never silently alter
        // the percentage that was chosen on the previous scale.
        if self.watch.rows.is_empty() {
            self.level = None;
        } else if rate.value != 0. {
            let section = &mut self.section;
            let need = rate.value.abs();
            section.limit = section.limit.max(need);
            let normalized = (rate.value / section.limit) as f32;
            section.bounds.0 = section.bounds.0.min(normalized);
            section.bounds.1 = section.bounds.1.max(normalized);
        }
    }

    fn target(&self) -> Option<f64> {
        self.level
            .as_ref()?
            .observation(self.selected)
            .map(|q| q.target)
            .filter(|&n| crate::alerts::valid_price(n))
    }

    fn offer(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(price) = self.target() else { return };
        let row = &self.watch.rows[self.selected];
        let title = row.instrument.pair_label();
        let id = row.id.clone();
        let app = self.app.clone();
        let editor = cx.new(|cx| {
            let mut entry = Editor::new(app.clone(), row.instrument.clone(), None, w, cx);
            entry.exact(price, w, cx);
            entry
        });
        let saved = cx.subscribe_in(&editor, w, move |this, _, _: &Armed, w, cx| {
            w.close_dialog(cx);
            if let Some(level) = &mut this.level {
                level.ack = Some(id.clone());
                cx.notify();
            }
        });
        if let Some(level) = &mut self.level {
            level.saved = Some(saved);
            level.hand = false;
        }
        let focus = editor.clone();
        w.open_dialog(cx, move |dialog, _, cx| {
            let editor = editor.clone();
            let p = Palette::current(&app, cx);
            dialog
                .w(px(394.))
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .bg(p.popover.alpha(1.))
                .title(title.clone())
                .content(move |body, _, _| {
                    body.child(editor.clone()).child(
                        div()
                            .text_color(p.muted)
                            .text_xs()
                            .whitespace_normal()
                            .child(t!("scan.confirm")),
                    )
                })
        });
        w.defer(cx, move |w, cx| focus.update(cx, |e, cx| e.edit(w, cx)));
    }

    pub(super) fn level_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = &event.keystroke.modifiers;
        if m.alt || m.control || m.platform || m.function {
            return;
        }
        let steps = if m.shift { 10 } else { 1 };
        let key = event.keystroke.key.as_str();
        match key {
            "escape" | "y" if !event.is_held => self.resume(cx),
            "up" => self.step_level(steps, cx),
            "down" => self.step_level(-steps, cx),
            "left" => self.choose(self.selected.saturating_sub(1), cx),
            "right" => self.choose(self.selected + 1, cx),
            "0" => self.adjust(0., cx),
            "1" | "2" | "3" | "4" => {
                self.matching(Outcome::ALL[usize::from(key.as_bytes()[0] - b'1')], cx)
            }
            "r" if !event.is_held => self.refresh_level(cx),
            "a" if !event.is_held => self.offer(w, cx),
            "enter" if !event.is_held => self.enter(false, cx),
            "space" if !self.held => self.hold(true, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ui) fn line_reading(&self) -> Option<(usize, f64, Option<f64>, [usize; 4])> {
        let level = self.level.as_ref()?;
        let counts = level.counts();
        Some((self.selected, level.rate.value, self.target(), counts))
    }
}
