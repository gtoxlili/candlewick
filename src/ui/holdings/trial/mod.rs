//! What would move if the selected prices changed by the same percentage?
//! Price moves are local to this view. They never enter quotes or equity.
mod graph;
mod table;

use super::*;
use crate::{
    market::ProviderId,
    portfolio::trial::{Leg, Missing, Reading, Response, Start, Unit},
    ui::optics::Tween,
};
use gpui_kit::{Bounds, MouseButton, MouseDownEvent, MouseMoveEvent, component::Disableable as _};
use std::{cell::Cell, rc::Rc};

const RANGES: [u32; 5] = [1, 5, 10, 25, 50];

struct Owners {
    accounts: [u64; 3],
    manual: Vec<(String, f64)>,
    shield: bool,
}

impl Owners {
    fn accounts(app: &App) -> [u64; 3] {
        let control = app.shared().control.borrow();
        ProviderId::EXCHANGES.map(|id| control.account_epoch(id).identity)
    }
    fn read(app: &App, m: &crate::model::Model) -> Self {
        Self {
            accounts: Self::accounts(app),
            manual: m.manual.entries.iter().map(|h| (h.id.clone(), h.updated)).collect(),
            shield: m.settings.cover_balances,
        }
    }
}

pub(super) struct Session {
    owners: Owners,
    reading: Reading,
    response: Option<Response>,
    unit: Currency,
    start: Start,
    /// The chosen price change is integral in basis points so the displayed
    /// percentage always reproduces the number in the table.
    chosen: i32,
    hover: Option<i32>,
    range: usize,
    focus: Option<usize>,
    flat: bool,
    held: bool,
    lens: Prism,
    fold: Tween,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    scroll: UniformListScrollHandle,
}

impl Session {
    pub(super) fn new(
        app: &App,
        unit: Currency,
        start: &Start,
        cx: &mut Context<HoldingsView>,
    ) -> Self {
        let (reading, owners) = {
            let m = app.shared().model();
            (Reading::new(&m, unit, start), Owners::read(app, &m))
        };
        let response = Response::of(&reading.rows);
        let mut s = Self {
            owners,
            reading,
            response,
            unit,
            start: start.clone(),
            chosen: -300,
            hover: None,
            range: 2,
            focus: None,
            flat: false,
            held: false,
            lens: Prism::default(),
            fold: Tween::new(0., 1., 560., cx),
            bounds: Rc::default(),
            scroll: UniformListScrollHandle::new(),
        };
        if let Some((_, limit)) = response.and_then(|v| v.stops[0])
            && limit >= -0.03
        {
            s.range = if limit > -0.01 { 0 } else { 1 };
            s.chosen = (limit * 5000.).ceil() as i32;
        }
        s.order_selected();
        s
    }

    fn bring_into_view(&mut self) {
        self.focus = self
            .reading
            .rows
            .iter()
            .position(|r| r.selected)
            .or_else(|| self.reading.rows.iter().position(|r| r.matches(&self.start)));
        if let Some(i) = self.focus {
            self.scroll.scroll_to_item(i, ScrollStrategy::Top);
        }
    }

    pub(super) fn invalidated(&self, app: &App) -> bool {
        let m = app.shared().model();
        self.owners.accounts != Owners::accounts(app)
            || m.settings.cover_balances != self.owners.shield
            || self.owners.manual.len() != m.manual.entries.len()
            || self
                .owners
                .manual
                .iter()
                .zip(&m.manual.entries)
                .any(|((id, stamp), row)| *id != row.id || *stamp != row.updated)
    }

    pub(super) fn reload(&mut self, app: &App, keep: bool, cx: &mut Context<HoldingsView>) {
        let (mut reading, owners) = {
            let m = app.shared().model();
            (Reading::new(&m, self.unit, &self.start), Owners::read(app, &m))
        };
        let keep = keep
            && owners.accounts == self.owners.accounts
            && owners.shield == self.owners.shield
            && owners.manual == self.owners.manual;
        for row in &mut reading.rows {
            // Never carry a selection into a replacement account.
            row.selected = keep
                && row.law.is_ok()
                && self.reading.rows.iter().any(|old| old.selected && old.key == row.key);
        }
        self.owners = owners;
        self.reading = reading;
        self.hover = None;
        self.order_selected();
        self.recalculate(cx);
    }

    pub(super) fn deactivate(&mut self, cx: &mut Context<HoldingsView>) {
        self.hover = None;
        self.hold(false, cx);
    }

    fn recalculate(&mut self, cx: &mut Context<HoldingsView>) {
        self.response = Response::of(&self.reading.rows);
        self.hover = None;
        if !self.held && !self.flat {
            self.fold = Tween::new(0.39, 1., 345., cx);
        }
        cx.notify();
    }

    pub(super) fn hold(&mut self, pressed: bool, cx: &mut Context<HoldingsView>) {
        self.held = pressed;
        self.fold.to(if self.flat || pressed { 0. } else { 1. }, 330., cx);
        cx.notify();
    }

    fn extent(&self) -> f64 {
        RANGES[self.range] as f64 * 0.01
    }
    fn bound(&self) -> i32 {
        RANGES[self.range] as i32 * 100
    }
    fn change(&self) -> f64 {
        self.hover.unwrap_or(self.chosen) as f64 / 10000.
    }
    fn set(&mut self, bp: i32, cx: &mut Context<HoldingsView>) {
        let bound = self.bound();
        let bp = bp.clamp(-bound, bound);
        if self.hover.take().is_some() || self.chosen != bp {
            self.chosen = bp;
            cx.notify();
        }
    }
    fn set_scale(&mut self, index: usize, cx: &mut Context<HoldingsView>) {
        self.range = index;
        self.set(self.chosen, cx);
        cx.notify();
    }
    fn toggle(&mut self, i: usize, solo: bool, cx: &mut Context<HoldingsView>) {
        if self.reading.rows.get(i).is_none_or(|r| r.law.is_err()) {
            return;
        }
        self.focus = Some(i);
        if solo {
            for (j, row) in self.reading.rows.iter_mut().enumerate() {
                row.selected = i == j;
            }
        } else {
            let row = &mut self.reading.rows[i];
            row.selected = !row.selected;
        }
        self.recalculate(cx);
    }
    fn group(&mut self, kind: Group, cx: &mut Context<HoldingsView>) {
        let group = self.focus.and_then(|i| self.reading.rows[i].group.clone());
        for r in &mut self.reading.rows {
            r.selected = r.law.is_ok()
                && match kind {
                    Group::Match => group.is_some() && r.group == group,
                    Group::Book => !r.stable,
                    Group::Clear => false,
                };
        }
        self.order_selected();
        self.recalculate(cx);
    }

    /// A group command should reveal the selected instruments together.
    /// Toggling one row keeps the table still under the pointer.
    fn order_selected(&mut self) {
        self.reading.rows.sort_by_key(|r| !r.selected);
        self.scroll = UniformListScrollHandle::new();
        self.bring_into_view();
    }
}

#[derive(Clone, Copy)]
enum Group {
    Match,
    Book,
    Clear,
}

impl HoldingsView {
    fn with_trial(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Session, &mut Context<Self>),
    ) {
        if let Some(session) = &mut self.trial {
            w.focus(&self.focus, cx);
            change(session, cx);
        }
    }
    pub(super) fn begin_trial(&self, cx: &mut Context<Self>) {
        let target = self.inspected.as_ref().map_or(Start::Largest, |id| Start::Asset(id.clone()));
        cx.emit(Explore::Trial(target));
    }

    pub(super) fn trial_controls(&self) -> crate::ui::keymap::Deck {
        use crate::ui::keymap::{Deck, Input::*};
        let mut d = Deck::new(t!("trial.title"));

        d.add(Pair("left", "right"), t!("trial.input"));
        d.add(Pair("shift-left", "shift-right"), t!("map.smallMove"));
        d.add(Pair("[", "]"), t!("map.extent"));
        d.add(Tap("m"), t!("map.mirror"));
        d.add(Tap("0"), t!("map.reset"));
        d.add(Hold("space"), t!("map.flat"));
        if let Some(s) = &self.trial
            && !s.reading.rows.is_empty()
        {
            d.add(Pair("up", "down"), t!("map.inspect"));
            if s.focus.is_some() {
                d.add(Tap("enter"), t!("map.include"));
                d.add(Tap("shift-enter"), t!("map.solo"));
            }
        }
        d.add(Tap("r"), t!("trial.refresh"));
        d.add(Tap("s"), t!("map.close"));
        d
    }

    pub(super) fn trial_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(s) = &mut self.trial else {
            return;
        };
        let ks = &event.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            return;
        }
        let step = if ks.modifiers.shift { 1 } else { (s.bound() / 100).max(1) };
        match ks.key.as_str() {
            "escape" | "s" if !event.is_held => cx.emit(Explore::CloseTrial),
            "r" if !event.is_held => s.reload(&self.app, true, cx),
            "left" => s.set(s.chosen - step, cx),
            "right" => s.set(s.chosen + step, cx),
            "0" => s.set(0, cx),
            "m" if !event.is_held => s.set(-s.chosen, cx),
            "space" if !event.is_held => s.hold(true, cx),
            "[" => s.set_scale(s.range.saturating_sub(1), cx),
            "]" => s.set_scale((s.range + 1).min(RANGES.len() - 1), cx),
            "up" | "down" if !s.reading.rows.is_empty() => {
                let next = match s.focus {
                    None => 0,
                    Some(i) if ks.key == "up" => i.saturating_sub(1),
                    Some(i) => (i + 1).min(s.reading.rows.len() - 1),
                };
                s.focus = Some(next);
                s.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                cx.notify();
            }
            "enter"
                if !event.is_held
                    && let Some(i) = s.focus =>
            {
                s.toggle(i, ks.modifiers.shift, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn trial_title(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .child(
                Button::new("trial-refresh")
                    .ghost()
                    .small()
                    .icon(IconName::RefreshCw)
                    .label(t!("trial.refresh"))
                    .tooltip(format!("{}   R", t!("trial.refresh")))
                    .on_click(cx.listener(|this, _, w, cx| {
                        let app = this.app.clone();
                        this.with_trial(w, cx, |s, cx| s.reload(&app, true, cx))
                    })),
            )
            .child(
                Button::new("trial-back")
                    .ghost()
                    .small()
                    .icon(IconName::Undo2)
                    .label(t!("trial.back"))
                    .tooltip(format!("{}   Esc", t!("trial.back")))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Explore::CloseTrial))),
            )
    }
}

impl Session {
    fn controls(&self, p: Palette, compact: bool, cx: &mut Context<HoldingsView>) -> Div {
        let stamp = ui::chart::labels::candle_label(self.reading.at as f64 / 1000., 1, 0);
        let mut levels =
            div().flex().gap(px(2.)).items_center().rounded(px(7.)).bg(p.fill).p(px(2.));
        for (i, limit) in RANGES.into_iter().enumerate() {
            let current = i == self.range;
            levels = levels.child(
                div()
                    .id(("trial-range", i))
                    .test_support()
                    .px(px(if compact { 5. } else { 8. }))
                    .py(px(3.))
                    .rounded(px(5.))
                    .text_size(px(11.))
                    .cursor_pointer()
                    .text_color(if current { p.glow } else { p.muted })
                    .when(current, |b| b.bg(p.glow.alpha(0.135)))
                    .hover(move |b| b.bg(p.fill_strong))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.with_trial(w, cx, |s, cx| s.set_scale(i, cx))
                    }))
                    .child(format!("±{limit}%")),
            );
        }
        let mut tip = vec![
            t!("trial.assumption").to_owned(),
            t!("trial.limitHint").to_owned(),
            t!("trial.keys").to_owned(),
        ];
        if let Some(date) = &self.reading.valuation.date {
            tip.push(format!("USD × {}   ·   {date}", format::number(self.reading.valuation.rate)));
        }
        if let Some(response) = self.response {
            for (i, stop) in response.stops.iter().flatten() {
                let row = &self.reading.rows[*i];
                let price = row
                    .contract
                    .as_ref()
                    .and_then(|p| p.liquidation)
                    .map(format::number)
                    .unwrap_or_default();
                tip.push(format!(
                    "{}   {}  {}",
                    row.label,
                    t!("holdings.liquidation", price = price),
                    format::change_signed(*stop * 100.)
                ));
            }
            if response.missing_limits != 0 {
                tip.push(t!("trial.noLimit").to_owned());
            }
        }
        let flat = self.flat;
        div()
            .flex()
            .mx(px(18.))
            .h(px(41.))
            .items_center()
            .gap(px(8.))
            .flex_shrink_0()
            .child(ui::tabular(
                div()
                    .text_color(p.muted)
                    .text_size(px(11.5))
                    .truncate()
                    .child(t!("trial.snapshot", time = stamp)),
            ))
            .child(
                Button::new("trial-info")
                    .xsmall()
                    .ghost()
                    .icon(IconName::Info)
                    .accessibility_label(t!("trial.assumption"))
                    .tooltip(tip.join("\n")),
            )
            .child(div().flex_1())
            .child(levels)
            .child(
                Button::new("trial-mirror")
                    .ghost()
                    .xsmall()
                    .icon(IconName::UnfoldHorizontal)
                    .when(!compact, |s| s.label(t!("trial.reflect")))
                    .accessibility_label(t!("trial.reflect"))
                    .tooltip(format!("{}   M", t!("trial.reflect")))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.with_trial(w, cx, |s, cx| s.set(-s.chosen, cx))
                    })),
            )
            .child(
                Button::new("trial-flat")
                    .ghost()
                    .xsmall()
                    .icon(if flat { IconName::Layers } else { IconName::ChartLine })
                    .accessibility_label(t!("trial.fold"))
                    .tooltip(t!("trial.fold"))
                    .when(flat, |s| s.text_color(p.glow))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.with_trial(w, cx, |s, cx| {
                            s.flat = !s.flat;
                            s.hold(false, cx);
                        })
                    })),
            )
    }

    fn numbers(&self, compact: bool, short: bool, p: Palette) -> impl IntoElement + Styled + use<> {
        let r = self.change();
        let v = self.response.and_then(|response| response.read(r));
        let mirror = self.response.and_then(|response| response.read(-r));
        let stop = self.response.is_some_and(|response| !response.within(r));
        let unit = self.reading.valuation.currency;
        let amount = |value: Option<f64>| {
            let Some(n) = value else { return "—".into() };
            format::measured_delta(n, unit.decimals())
        };
        let values = [
            (t!("trial.input").to_owned(), format::change_signed(r * 100.), p.glow),
            (
                format!("{}  ·  {}", t!("trial.net"), unit.code()),
                if stop { t!("trial.stopped").to_owned() } else { amount(v.map(|a| a[2])) },
                if stop { p.amber } else { p.foreground },
            ),
            (t!("trial.gains").to_owned(), amount(v.map(|a| a[0])), p.amount(v.map(|a| a[0]))),
            (t!("trial.losses").to_owned(), amount(v.map(|a| a[1])), p.amount(v.map(|a| a[1]))),
            (
                format!("{}   {}", t!("trial.opposite"), format::change_signed(-r * 100.)),
                amount(mirror.map(|a| a[2])),
                p.muted,
            ),
        ];
        optics::plate(move |g, cx| {
            use optics::Align;
            let (w, h) = (g.w, g.h);
            let f = if compact {
                [0., 0.16, 0.415, 0.60, 0.785, 1.]
            } else {
                [0., 0.154, 0.415, 0.597, 0.779, 1.]
            };
            for (i, (label, text, ink)) in values.into_iter().enumerate() {
                let left = f[i] * w;
                let limit = (f[i + 1] - f[i]) * w - 10.;
                let top = if short { 10. } else { 16. };
                g.fit(
                    (left, top),
                    label,
                    (11.5, limit),
                    if i == 1 { p.brass } else { p.muted },
                    Align::Start,
                    cx,
                );
                let size = match (compact, i) {
                    (true, 0 | 1) => 21.,
                    (false, 0 | 1) => 28.,
                    (true, _) => 15.,
                    (false, _) => 18.,
                };
                if i == 1 && stop {
                    g.fit((left, h * 0.656), text, (size, limit), ink, Align::Start, cx);
                } else {
                    g.numeral((left, h * 0.656), text, (size, limit), ink, Align::Start, cx);
                }
            }
        })
    }

    fn choose(&self, p: Palette, compact: bool, cx: &mut Context<HoldingsView>) -> Div {
        let count = self.response.map_or(0, |r| r.selected);
        let total = self.reading.rows.len();
        let mut bar =
            div().mx(px(18.)).flex_shrink_0().h(px(38.)).flex().gap(px(4.)).items_center().child(
                div().text_color(p.glow).text_size(px(11.5)).truncate().child(t!(
                    "trial.count",
                    count = count,
                    total = total
                )),
            );
        if self.reading.incomplete {
            bar = bar.child(
                div()
                    .ml(px(6.))
                    .text_color(p.amber)
                    .text_size(px(11.))
                    .truncate()
                    .child(t!("trial.partial")),
            );
        }
        bar = bar.child(div().flex_1());
        if !compact {
            bar = bar.child(
                div()
                    .mr(px(8.))
                    .text_color(p.faint)
                    .text_size(px(11.))
                    .truncate()
                    .child(t!("trial.solo")),
            );
        }
        for (id, label, kind) in [
            ("trial-similar", t!("trial.match"), Group::Match),
            ("trial-book", t!("trial.nonStable"), Group::Book),
            ("trial-clear", t!("trial.clear"), Group::Clear),
        ] {
            let enabled = match kind {
                Group::Match => self
                    .focus
                    .and_then(|i| self.reading.rows.get(i))
                    .is_some_and(|r| r.group.is_some()),
                Group::Book => total > 0,
                Group::Clear => count > 0,
            };
            bar = bar.child(
                Button::new(id).ghost().xsmall().disabled(!enabled).label(label).on_click(
                    cx.listener(move |this, _, w, cx| {
                        this.with_trial(w, cx, |s, cx| s.group(kind, cx))
                    }),
                ),
            );
        }
        bar
    }

    fn footer(&self, p: Palette) -> Div {
        let mut note = t!("trial.short").to_owned();
        let rate =
            self.reading.valuation.error.is_some() || self.reading.valuation.currency != self.unit;
        let mut warm = rate;
        if rate {
            note.push_str(&format!("   ·   {}", t!("trial.checkFx")));
        }
        if let Some(res) = self.response {
            if !res.within(self.change()) {
                let stop = res.stops[usize::from(self.change() >= 0.)];
                note = stop.map_or_else(
                    || t!("trial.beyond").to_owned(),
                    |(i, _)| {
                        let row = &self.reading.rows[i];
                        format!("{}   ·   {}", row.label, t!("trial.beyond"))
                    },
                );
                warm = true;
            } else if res.missing_limits > 0 {
                note.push_str(&format!("   ·   {}", t!("trial.noLimit")));
                warm = true;
            } else if let Some((i, limit)) =
                res.stops.into_iter().flatten().min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            {
                note.push_str(&format!(
                    "   ·   {}  {}",
                    self.reading.rows[i].label,
                    t!("trial.firstStop", pct = format::change_signed(limit * 100.))
                ));
            }
        }
        div()
            .h(px(29.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(18.))
            .gap(px(8.))
            .border_t_1()
            .border_color(p.border)
            .text_color(if warm { p.amber } else { p.muted })
            .child(Icon::new(IconName::Info).size(px(12.)))
            .child(
                div()
                    .id("trial-note")
                    .test_support()
                    .text_size(px(11.))
                    .min_w_0()
                    .truncate()
                    .child(note.clone())
                    .tooltip(move |w, cx| Tooltip::new(note.clone()).build(w, cx)),
            )
    }

    pub(super) fn panel(
        &self,
        width: f32,
        p: Palette,
        w: &Window,
        cx: &mut Context<HoldingsView>,
    ) -> Div {
        let height = f32::from(w.viewport_size().height);
        let short = height < 640.;
        let compact = width < 775. || short;
        let h = (height * 0.362).min(height - 360.).clamp(130., 440.);
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .child(self.controls(p, compact, cx))
            .child(
                div()
                    .mx(px(20.))
                    .flex_shrink_0()
                    .h(px(if short { 50. } else { 71. }))
                    .child(self.numbers(compact, short, p).size_full()),
            )
            .child(self.graph(h, p, w, cx))
            .child(self.choose(p, compact, cx))
            .child(self.table(width, p, cx))
            .child(self.footer(p))
    }
}

#[cfg(feature = "test-support")]
impl HoldingsView {
    pub(in crate::ui) fn trial_state(&self) -> (usize, i32, Option<f64>) {
        let s = self.trial.as_ref().expect("trial");
        let response = s.response.unwrap();
        (response.selected, s.chosen, response.read(s.change()).map(|x| x[2]))
    }
}
