//! A shared time ruler for open charts. The relay carries two coordinates
//! only. No price, series index, screen location or asset crosses windows.
//! Intraday bars must share their start and period. Longer bars compare by
//! the date printed on their own exchange, never by an assumed UTC close.

mod display;
mod plot;

use super::{ChartView, geometry::Frame, model_state::ChartModel};
use crate::{
    format,
    market::{Candle, Presentation},
};
use gpui_kit::{App, Context, EntityId, Global, Window};

use crate::ui::optics::Reveal;

const DAY: u32 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
    period: u32,
    mark: i64,
}

impl Stamp {
    pub(super) fn new(time: f64, period: u32, offset: i64) -> Option<Self> {
        if period == 0 || !time.is_finite() || time.fract() != 0. || time.abs() > 1e11 {
            return None;
        }
        let mark = if period < DAY {
            time as i64
        } else {
            (time as i64 + offset).div_euclid(i64::from(DAY))
        };
        Some(Self { period, mark })
    }
    pub(super) fn at(model: &ChartModel, c: Candle) -> Option<Self> {
        Self::new(c.time, model.market()?.interval(), model.spec()?.date_offset())
    }
    pub(super) fn find(self, rows: &[Candle], offset: i64) -> Option<usize> {
        let i = rows.partition_point(|c| {
            Self::new(c.time, self.period, offset).is_some_and(|k| k.mark < self.mark)
        });
        // A duplicated civil date is ambiguous. Never pick an arbitrary
        // observation in that case or snap across a halt or a missing day.
        let matches = |i: usize| {
            rows.get(i).is_some_and(|c| Self::new(c.time, self.period, offset) == Some(self))
        };
        (matches(i) && !matches(i + 1)).then_some(i)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    owner: u64,
    a: Stamp,
    b: Stamp,
}
impl Span {
    fn new(owner: u64, a: Stamp, b: Stamp) -> Option<Self> {
        if a.period != b.period {
            return None;
        }
        let (a, b) = if a.mark <= b.mark { (a, b) } else { (b, a) };
        Some(Self { owner, a, b })
    }
    fn pair(self) -> bool {
        self.a != self.b
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct Relay {
    locked: Option<Span>,
    transient: Option<Span>,
    pinned_at: Option<Reveal>,
}
impl Global for Relay {}
impl Relay {
    fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
    fn apply(cx: &mut App, change: impl FnOnce(&mut Self)) {
        let mut next = Self::get(cx);
        let previous = next;
        change(&mut next);
        if next != previous {
            cx.set_global(next);
        }
    }
    fn forget(&mut self, id: u64, closing: bool) {
        self.transient = self.transient.filter(|p| p.owner != id);
        if closing {
            self.locked = self.locked.filter(|p| p.owner != id);
            if self.locked.is_none() {
                self.pinned_at = None;
            }
        }
    }
}

pub(super) fn preview(id: EntityId, a: Stamp, b: Stamp, cx: &mut App) {
    Relay::apply(cx, |r| r.transient = Span::new(id.as_u64(), a, b));
}
pub(super) fn pin(id: EntityId, a: Stamp, b: Stamp, cx: &mut App) {
    let start = Reveal::start(cx);
    Relay::apply(cx, |r| {
        let next = Span::new(id.as_u64(), a, b);
        r.locked = if r.locked == next { None } else { next };
        r.transient = None;
        r.pinned_at = r.locked.map(|_| start);
    });
}
/// Coming from the interval study always places the ruler. Repeating
/// the same study selection should not toggle an existing link off.
pub(super) fn link(id: EntityId, m: &ChartModel, pair: [f64; 2], cx: &mut App) {
    let (Some(market), Some(spec)) = (m.market(), m.spec()) else {
        return;
    };
    let [Some(a), Some(b)] =
        pair.map(|time| Stamp::new(time, market.interval(), spec.date_offset()))
    else {
        return;
    };
    let start = Reveal::start(cx);
    Relay::apply(cx, |r| {
        r.locked = Span::new(id.as_u64(), a, b);
        r.transient = None;
        r.pinned_at = r.locked.map(|_| start);
    });
}
pub(super) fn phase(w: &Window, cx: &App) -> f32 {
    let r = Relay::get(cx);
    if r.transient.is_none()
        && let Some(start) = r.pinned_at
    {
        start.phase(416., w, cx)
    } else {
        1.
    }
}
pub(super) fn leave(id: EntityId, cx: &mut App) {
    Relay::apply(cx, |r| r.forget(id.as_u64(), false));
}
pub(super) fn clear(cx: &mut App) -> bool {
    if Relay::get(cx) == Relay::default() {
        return false;
    }
    cx.set_global(Relay::default());
    true
}
pub(super) fn subscribe(view: &ChartView, w: &mut Window, cx: &mut Context<ChartView>) {
    // Only the time axis, overlay and readout change. The ladder,
    // analysis settings and independent live statistics are untouched.
    cx.observe_global_in::<Relay>(w, |view, w, cx| {
        if w.is_visible() && view.study.is_none() {
            App::notify(cx, view.canvas.entity_id());
            App::notify(cx, view.overlay.entity_id());
            App::notify(cx, view.readout.entity_id());
        }
    })
    .detach();
    cx.observe_window_visibility(w, |view, state, _, cx| {
        if state.is_visible() && view.study.is_none() {
            App::notify(cx, view.canvas.entity_id());
            App::notify(cx, view.overlay.entity_id());
            App::notify(cx, view.readout.entity_id());
        }
    })
    .detach();
    let owner = view.model.entity_id();
    cx.on_release(move |_, cx| Relay::apply(cx, |r| r.forget(owner.as_u64(), true))).detach();
}

#[derive(Clone, Copy)]
struct Endpoint {
    row: Candle,
    live: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Reading {
    span: Span,
    first: Option<Endpoint>,
    last: Option<Endpoint>,
    fixed: bool,
    compatible: bool,
    nav: bool,
}
impl Reading {
    pub(super) fn read(m: &ChartModel, cx: &App) -> Option<Self> {
        let relay = Relay::get(cx);
        let span = relay.transient.or(relay.locked)?;
        let fixed = relay.transient.is_none();
        let period = span.a.period;
        let market = m.market()?;
        let spec = m.spec()?;
        let compatible = market.interval() == period;
        let nav = spec.presentation == Presentation::NetAssetValue;
        let series = market.current();
        let rows = m.analysis().candles();
        let get = |stamp: Stamp| {
            if !compatible || !series.ready() {
                return None;
            }
            let i = stamp.find(rows, spec.date_offset())?;
            let row = rows[i];
            if !row.close.is_finite() || row.close <= 0. {
                return None;
            }
            let live = !nav && series.live().is_some_and(|c| c.time == row.time);
            Some(Endpoint { row, live })
        };
        let first = get(span.a);
        let last = if span.pair() { get(span.b) } else { first };
        Some(Self { span, first, last, fixed, compatible, nav })
    }

    pub(super) fn endpoints(self) -> Option<(f64, f64)> {
        let a = self.first?;
        let b = self.last?;
        (self.fixed && self.span.pair() && !a.live && !b.live).then_some((a.row.time, b.row.time))
    }
    pub(super) fn selected(self) -> Option<f64> {
        self.last.map(|p| p.row.time)
    }

    fn change(self) -> Option<f64> {
        if !self.span.pair() {
            return None;
        }
        format::change_pct(self.last?.row.close, self.first?.row.close)
    }

    fn outside(self, frame: Frame) -> bool {
        [self.first, self.last].into_iter().flatten().any(|p| {
            let t = p.row.time + frame.candle_width * 0.5;
            t < frame.left || t > frame.right
        })
    }
}

#[cfg(feature = "test-support")]
impl ChartModel {
    pub(in crate::ui) fn linked_closes(&self, cx: &App) -> Option<(Option<f64>, Option<f64>)> {
        let r = Reading::read(self, cx)?;
        Some((r.first.map(|v| v.row.close), r.last.map(|v| v.row.close)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bar(start: i64) -> Candle {
        Candle {
            time: start as f64,
            open: 101.,
            close: 102.,
            high: 105.,
            low: 98.,
            turnover: Default::default(),
            origin: Default::default(),
        }
    }
    #[test]
    fn never_bridge_a_missing_or_duplicated_start() {
        let data = [bar(0), bar(60), bar(180), bar(240)];
        for t in -1..=241 {
            let stamp = Stamp::new(t as f64, 60, 28800).unwrap();
            assert_eq!(stamp.find(&data, -14400), data.iter().position(|c| c.time == t as f64));
        }
        assert!(Stamp::new(0., 60, 0).unwrap().find(&[bar(0), bar(0)], 0).is_none());
        for t in [0.25, f64::NAN, f64::INFINITY] {
            assert_eq!(Stamp::new(t, 60, 0), None);
        }
    }
    #[test]
    fn local_labels_across_spring_forward_and_the_holiday() {
        let d = crate::calendar::days_from_civil(2026, 3, 6);
        let open = |day: i64, offset: i64| (d + day) * 86400 - offset * 3600;
        let ny = [bar(open(0, -5)), bar(open(3, -4)), bar(open(4, -4))];
        for (day, matched) in [(0, Some(0)), (1, None), (2, None), (3, Some(1)), (4, Some(2))] {
            let sh = Stamp::new(open(day, 8) as f64, DAY, 28800).unwrap();
            assert_eq!(sh.find(&ny, -14400), matched);
        }
        let date = Stamp::new(open(0, 8) as f64, DAY, 28800).unwrap();
        assert_eq!(date.find(&[bar(open(0, -5)), bar(open(0, -4))], -14400), None);
    }
    #[test]
    fn a_pin_survives_a_preview_in_another_window_until_its_owner_closes() {
        let x = 45;
        let y = 46;
        let a = Stamp::new(120., 60, 0).unwrap();
        let b = Stamp::new(300., 60, 0).unwrap();
        assert!(Span::new(x, a, Stamp::new(300., 300, 0).unwrap()).is_none());
        let locked = Span::new(x, b, a);
        assert_eq!(locked, Span::new(x, a, b));
        let mut state = Relay { locked, transient: Span::new(y, a, a), pinned_at: None };
        state.forget(x, false);
        assert!(state.transient.is_some());
        state.forget(y, true);
        assert!(state.transient.is_none());
        assert_eq!(state.locked, locked);
        state.forget(x, true);
        assert!(state == Relay::default());
    }
}
