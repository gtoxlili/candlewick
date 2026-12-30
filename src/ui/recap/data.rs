use super::*;
use crate::{
    market::AssetClass,
    model::Instrument,
    tape::{Interval, Trace},
};
use candlewick_prism::relief;

/// A fixed reading. Moving the pointer over the past should never let
/// a live quote slide in underneath it.
#[derive(Default)]
pub(super) struct Visits {
    pub intervals: Vec<Interval>,
    pub watchlist: Vec<Instrument>,
    pub checkpoint: Option<u64>,
    pub intraday: usize,
    pub ready: bool,
}

impl Visits {
    pub fn read(app: &App) -> Self {
        let model = app.shared().model();
        let now = crate::portfolio::now_ms() as u64;
        let watchlist = model.settings.watchlist.clone();
        let intraday =
            watchlist.iter().filter(|it| it.metadata().asset_class != AssetClass::Fund).count();
        let ready = watchlist.iter().any(|it| {
            it.metadata().asset_class != AssetClass::Fund
                && model.current_quote(it, &it.id()).is_some()
        }) && app.shared().control.borrow().paused == 0;
        let checkpoint = model.tape.last_look().filter(|_| {
            watchlist.iter().any(|it| {
                it.metadata().asset_class != AssetClass::Fund
                    && model.tape.since(&it.id()).is_some()
            })
        });
        Self { intervals: model.tape.intervals(now), watchlist, checkpoint, intraday, ready }
    }

    pub fn find(&self, from: Option<u64>) -> usize {
        self.intervals
            .iter()
            .position(|span| Some(span.from) == from)
            .unwrap_or_else(|| self.intervals.len().saturating_sub(1))
    }

    pub fn lines(&self, index: usize) -> Vec<Line> {
        let Some(span) = self.intervals.get(index) else { return Vec::new() };
        let mut lines: Vec<_> = span
            .traces
            .iter()
            .filter_map(|(id, trace)| {
                let item = self.watchlist.iter().find(|it| it.id() == *id)?.clone();
                Line::new(item, trace.clone())
            })
            .collect();
        lines.sort_by(|a, b| b.excursion().total_cmp(&a.excursion()));
        lines
    }
}

pub(super) struct Line {
    pub item: Instrument,
    pub trace: Trace,
    pub from: u64,
    pub changes: Vec<f64>,
    pub scale: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Pointer {
    pub time: u64,
    pub index: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cursor {
    Free,
    Hover(Pointer),
    Pinned(Pointer),
}

impl Cursor {
    pub fn reading(self) -> Option<Pointer> {
        match self {
            Self::Hover(pt) | Self::Pinned(pt) => Some(pt),
            Self::Free => None,
        }
    }
    pub fn pinned(self) -> bool {
        matches!(self, Self::Pinned(_))
    }
}

impl Line {
    fn new(item: Instrument, trace: Trace) -> Option<Self> {
        let start = trace.points.first()?;
        let from = start.at;
        let changes: Vec<f64> = trace
            .points
            .iter()
            .map(|s| format::change_pct(s.price, start.price))
            .collect::<Option<_>>()?;
        let magnitude = changes[trace.high].max(-changes[trace.low]);
        let scale = if magnitude == 0. {
            0.1
        } else {
            // Keep a one-tick excursion readable even on a quiet symbol.
            let power = 10_f64.powi(magnitude.log10().floor().clamp(-18., 306.) as i32);
            let factor = (magnitude / power * 2.).ceil() * 0.5;
            let rounded = power * factor;
            if rounded.is_finite() { rounded.max(magnitude) } else { magnitude }
        };
        Some(Self { item, trace, from, changes, scale })
    }

    pub fn excursion(&self) -> f64 {
        self.changes[self.trace.high].max(-self.changes[self.trace.low])
    }

    pub fn project(&self, to: u64, p: Palette) -> Arc<Orbit> {
        let span = (to - self.from) as f32;
        let path = self
            .trace
            .points
            .iter()
            .zip(&self.changes)
            .map(|(s, pct)| relief::Sample {
                x: (s.at - self.from) as f32 / span,
                y: (*pct / self.scale) as f32,
                gap: s.gap,
            })
            .collect();
        Arc::new(Orbit {
            path,
            high: self.trace.high,
            low: self.trace.low,
            up: prism::rgb(p.up),
            down: prism::rgb(p.down),
        })
    }

    pub fn at(&self, index: usize) -> Pointer {
        Pointer { time: self.trace.points[index].at, index: Some(index) }
    }

    pub fn last(&self) -> usize {
        self.changes.len() - 1
    }

    pub fn price(&self, i: usize) -> String {
        let n = self.trace.points[i].price;
        format::quote(n, self.item.decimals)
    }

    /// The most recent retained observation at or before the pointer,
    /// only while the corresponding run is present. Never reach forward
    /// to a later quote on another instrument.
    pub fn as_of(&self, time: u64) -> Pointer {
        let points = &self.trace.points;
        let index = points.partition_point(|s| s.at <= time).checked_sub(1).filter(|&i| {
            time == points[i].at
                || (!points.get(i + 1).is_some_and(|s| s.gap)
                    && time - points[i].at <= 60_000.min(2 * self.trace.bucket_ms))
        });
        Pointer { time, index }
    }

    pub fn step(&self, cursor: Cursor, right: bool) -> Pointer {
        let points = &self.trace.points;
        let index = match cursor.reading() {
            None if right => 0,
            None => self.last(),
            Some(Pointer { index: Some(i), .. }) => {
                if right {
                    i + 1
                } else {
                    i.saturating_sub(1)
                }
            }
            Some(at) if right => points.partition_point(|s| s.at <= at.time),
            Some(at) => points.partition_point(|s| s.at < at.time).saturating_sub(1),
        };
        self.at(index.min(self.last()))
    }

    pub fn pick(&self, time: u64, snap: u64) -> Pointer {
        let before = self.as_of(time);
        let points = &self.trace.points;
        let i = points.partition_point(|s| s.at <= time);
        let nearest = [i.checked_sub(1), Some(i)]
            .into_iter()
            .flatten()
            .filter_map(|i| Some((i, points.get(i)?.at.abs_diff(time))))
            .min_by_key(|&(_, dt)| dt);
        if let Some((i, _)) = nearest.filter(|&(_, dt)| dt <= snap) {
            self.at(i)
        } else {
            before.index.map_or(before, |i| self.at(i))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crosshair_does_not_compare_future_or_missing_points() {
        use crate::tape::Sample;
        let item = crate::model::Settings::default().watchlist[0].clone();
        let t = Trace {
            points: Arc::from([
                Sample { at: 1000, price: 100., gap: false },
                Sample { at: 1500, price: 120., gap: false },
                Sample { at: 1500, price: 99., gap: false },
                Sample { at: 3500, price: 115., gap: true },
            ]),
            high: 1,
            low: 2,
            bucket_ms: 5000,
            receipts: 3,
            origin: 940,
            interrupted: true,
        };
        let line = Line::new(item, t).unwrap();
        assert_eq!(line.as_of(1489).index, Some(0));
        assert_eq!(line.as_of(1500).index, Some(2));
        assert_eq!(line.as_of(1520).index, None);
        assert_eq!(line.pick(2800, 20).index, None);
        assert_eq!(line.step(Cursor::Pinned(line.at(2)), false).index, Some(1));
        assert_eq!(line.excursion(), 20.);
        assert_eq!(line.as_of(3500).index, Some(3));
        assert_eq!(line.as_of(25000).index, None);
        assert!(!pct(0.001).contains("0.00%"));
    }
}
