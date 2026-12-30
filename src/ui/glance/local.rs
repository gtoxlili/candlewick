//! The watchlist visible at pointer-down. Identity, timestamps, prices
//! and outages belong to the same edition even if the feed revises a
//! five-second bucket while the user is dragging.
use super::*;
use crate::tape::{STEP, Sample};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    pub a: u64,
    pub b: u64,
}
impl Span {
    pub fn between(x: u64, y: u64) -> Option<Self> {
        (x != y).then_some(Self { a: x.min(y), b: x.max(y) })
    }
    pub fn at(self, t: f32) -> u64 {
        self.a + (((self.b - self.a) as f64) * f64::from(t.clamp(0., 1.))).round() as u64
    }
    pub fn fraction(self, t: u64) -> f32 {
        (t.clamp(self.a, self.b) - self.a) as f32 / (self.b - self.a) as f32
    }
    pub fn within(self, points: &[Sample]) -> &[Sample] {
        let first = points.partition_point(|v| v.at < self.a);
        let end = points.partition_point(|v| v.at <= self.b);
        &points[first..end]
    }
    pub fn zoom(self, clock: Span, at: u64, factor: f64) -> Self {
        if !factor.is_finite() || factor <= 0. {
            return self;
        }
        let duration = self.b - self.a;
        let new = ((duration as f64 / factor).round() as u64)
            .clamp(duration.min(2 * STEP), clock.b - clock.a);
        let before = (((at - self.a) as f64 / duration as f64) * new as f64).round() as u64;
        let a = at.saturating_sub(before).clamp(clock.a, clock.b - new);
        Self { a, b: a + new }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Read {
    pub a: Option<Sample>,
    pub t: Option<Sample>,
    pub gap: bool,
}

impl Read {
    pub fn pct(&self) -> Option<f64> {
        let (a, t) = (self.a?, self.t?);
        if t.at <= a.at {
            return None;
        }
        format::change_pct(t.price, a.price)
    }
    pub fn bookmark(&self) -> Option<ui::chart::Bookmark> {
        ui::chart::Bookmark::receipts(self.a?, self.t?)
    }
}

pub(super) fn read_pair(points: &[Sample], a: Option<Sample>, mut t: Option<Sample>) -> Read {
    let mut gap = false;
    if let Some((first, latest)) = a.zip(t) {
        if latest.at < first.at {
            // An isolated receipt can follow the last retained bucket
            // close. A later request must not move behind its own start.
            t = None;
        } else if first.at < latest.at {
            let mut previous = first.at;
            let start = points.partition_point(|v| v.at <= first.at);
            let end = points.partition_point(|v| v.at < latest.at);
            gap = points[start..end].iter().chain([&latest]).any(|v| {
                let delta = v.at - previous;
                previous = v.at;
                v.gap || delta > 2 * STEP
            });
        }
    }
    Read { a, t, gap }
}

pub(super) struct Track {
    pub row: Row,
    pub points: Arc<[Sample]>,
    /// The original frozen selection can include a particular exchange
    /// update among several delivered within a single millisecond.
    pin: Option<(u64, Option<Sample>)>,
}

impl Track {
    pub fn new(row: Row, since: bool) -> Self {
        let mut points = row.samples.to_vec();
        if since
            && let Some(mark) = row.since
            && let Some(first) = points.first().copied()
        {
            // The diamond in Glance can be a single receipt between two
            // bucket closes. It remains a measured point, on its own.
            for s in [mark.low, mark.high] {
                if s.price != mark.start.price
                    && s.at >= first.at
                    && let Err(pos) = points.binary_search_by_key(&s.at, |p| p.at)
                {
                    if let Some(next) = points.get_mut(pos) {
                        next.gap = true;
                    }
                    points.insert(pos, Sample { gap: true, ..s });
                }
            }
        }
        Self { row, points: points.into(), pin: None }
    }
    pub fn preserve(&mut self, pin: &trace::Capture) {
        let fixed = pin.prices.get(&self.row.id).copied();
        let existing = self.at_bucket(pin.at);
        self.pin = Some((pin.at, fixed));
        if fixed == existing {
            return;
        }
        // Do not put a later correction into an earlier frozen reading.
        let mut points = self.points.to_vec();
        if let Ok(i) = points.binary_search_by_key(&pin.at, |p| p.at) {
            points.remove(i);
            if let Some(next) = points.get_mut(i) {
                next.gap = true;
            }
        }
        if let Some(q) = fixed {
            match points.binary_search_by_key(&q.at, |p| p.at) {
                Err(i) => {
                    if let Some(next) = points.get_mut(i) {
                        next.gap = true;
                    }
                    points.insert(i, Sample { gap: true, ..q });
                }
                Ok(i) if points[i].price != q.price => {
                    points[i] = Sample { gap: true, ..q };
                    if let Some(next) = points.get_mut(i + 1) {
                        next.gap = true;
                    }
                }
                _ => {}
            }
        }
        self.points = points.into();
    }
    pub fn at(&self, at: u64) -> Option<Sample> {
        if let Some((t, q)) = self.pin
            && t == at
        {
            return q;
        }
        self.at_bucket(at)
    }
    fn at_bucket(&self, at: u64) -> Option<Sample> {
        // Do not extend a one-off extremum for a whole bucket. It
        // belongs to its own millisecond alone.
        if let Ok(i) = self.points.binary_search_by_key(&at, |v| v.at) {
            let pt = self.points[i];
            if let Some((_, Some(fixed))) = self.pin
                && fixed.at == at
            {
                return Some(fixed);
            }
            if let Some(s) = self.row.since.and_then(|v| {
                [v.low, v.high].into_iter().find(|q| q.at == at && q.price == pt.price)
            }) {
                return Some(s);
            }
        }
        watch::sample_at(&self.row.samples, at)
    }
    pub fn read(&self, a: u64, t: u64) -> Read {
        read_pair(&self.row.samples, self.at(a), self.at(t))
    }
    pub fn price(&self, q: Option<Sample>) -> String {
        q.map_or_else(
            || "—".into(),
            |pt| {
                format::measured_value(
                    pt.price,
                    format::decimals(pt.price, self.row.instrument.decimals),
                )
            },
        )
    }
    pub fn name(&self) -> String {
        if self.row.instrument.provider.is_exchange() {
            self.row.instrument.pair_label()
        } else {
            self.row.name.clone()
        }
    }
}
