//! The watchlist visible at pointer-down. Identity, timestamps, prices
//! and outages belong to the same edition even if the feed revises a
//! five-second bucket while the user is dragging.
use super::*;
use crate::tape::{STEP, Sample};
use candlewick_prism::{
    dial::{Band, Hand},
    relief::Sample as PointOnDial,
};
use std::sync::Arc;

#[cfg(test)]
use super::super::local::read_pair;
use super::super::local::{Read, Span, Track};

pub(super) struct Record {
    pub tracks: Vec<Track>,
    pub active: usize,
    pub clock: Span,
    pub span: Span,
    pub t: u64,
    pub band: Arc<Band>,
    pub limit: Option<f64>,
}

impl Record {
    pub fn freeze(rows: Vec<Row>, active: usize, now: u64, since: bool) -> Option<Self> {
        let r = rows.get(active)?;
        if !r.has_trail() {
            return None;
        }
        let first = r.samples.first()?.at;
        let last = r.samples.last()?.at;
        let clock = Span::between(first, now.max(last))?;
        let span = Span::between(first, last)?;
        let tracks = rows.into_iter().map(|r| Track::new(r, since)).collect();
        let mut rec = Self {
            tracks,
            active,
            clock,
            span,
            t: last,
            limit: None,
            band: Arc::new(Band { path: vec![] }),
        };
        rec.rebuild();
        Some(rec)
    }
    pub fn track(&self) -> &Track {
        &self.tracks[self.active]
    }
    pub fn preserve(&mut self, pin: &trace::Capture) {
        if (self.clock.a..=self.clock.b).contains(&pin.at) {
            for track in &mut self.tracks {
                track.preserve(pin);
            }
            self.rebuild();
        }
    }
    pub fn read(&self) -> Read {
        self.track().read(self.span.a, self.t)
    }
    pub fn visible(&self) -> &[Sample] {
        self.span.within(&self.track().points)
    }
    pub fn switch(&mut self, i: usize) {
        if i != self.active && i < self.tracks.len() {
            self.active = i;
            self.rebuild();
        }
    }
    pub fn select(&mut self, a: u64, b: u64) {
        let clamp = |t: u64| t.clamp(self.clock.a, self.clock.b);
        if let Some(span) = Span::between(clamp(a), clamp(b)) {
            self.t = span.b;
            if span != self.span {
                self.span = span;
                self.rebuild();
            }
        }
    }
    pub fn zoom(&mut self, factor: f64) {
        let span = self.span.zoom(self.clock, self.t, factor);
        if span != self.span {
            self.span = span;
            self.rebuild();
        }
    }
    fn rebuild(&mut self) {
        let base = self.read().a;
        let data = self.visible();
        let (path, limit) = project(data, self.span, base);
        self.band = Arc::new(Band { path });
        self.limit = limit;
    }
    pub fn hand(&self) -> Hand {
        let time = self.span.fraction(self.t);
        let read = self.read();
        let sample = self.limit.and_then(|limit| {
            let q = read.t?;
            let value = format::change_pct(q.price, read.a?.price)?;
            Some(PointOnDial { x: self.span.fraction(q.at), y: (value / limit) as f32, gap: q.gap })
        });
        Hand { time, sample }
    }
    pub fn step(&mut self, forward: bool) {
        let points = self.visible();
        let next = if forward {
            points.get(points.partition_point(|s| s.at <= self.t)).map_or(self.span.b, |v| v.at)
        } else {
            let i = points.partition_point(|s| s.at < self.t);
            i.checked_sub(1).map_or(self.span.a, |k| points[k].at)
        };
        self.t = next;
    }
    pub fn extreme(&mut self, high: bool) {
        let mut it = self.visible().iter().copied();
        if let Some(first) = it.next() {
            let peak = it.fold(first, |best, p| {
                if (high && p.price > best.price) || (!high && p.price < best.price) {
                    p
                } else {
                    best
                }
            });
            self.t = peak.at;
        }
    }
    pub fn seek(&mut self, fraction: f32) {
        self.t = self.span.at(fraction);
    }
}

/// Only received observations get vertices. Elapsed time is common
/// across every track. A missing starting price never becomes zero.
fn project(data: &[Sample], span: Span, base: Option<Sample>) -> (Vec<PointOnDial>, Option<f64>) {
    let Some(a) = base else { return (vec![], None) };
    let mut max = 0_f64;
    let mut points = Vec::with_capacity(data.len());
    let mut prev = a.at;
    for s in data {
        let Some(pct) = format::change_pct(s.price, a.price) else { return (vec![], None) };
        max = max.max(pct.abs());
        points.push((s, pct, s.gap || s.at.saturating_sub(prev) > STEP * 2));
        prev = s.at;
    }
    let limit = ui::prism::scale_for(max);
    let path = points
        .into_iter()
        .map(|(s, pct, gap)| PointOnDial { x: span.fraction(s.at), y: (pct / limit) as f32, gap })
        .collect();
    (path, Some(limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reading(points: &[Sample], a: u64, t: u64) -> Read {
        read_pair(points, watch::sample_at(points, a), watch::sample_at(points, t))
    }
    fn q(at: u64, price: f64) -> Sample {
        Sample { at, price, gap: false }
    }
    #[test]
    fn no_later_quote_fills_an_earlier_reading_or_a_known_outage() {
        let points =
            [q(5_000, 12.), q(8_000, 15.), Sample { gap: true, ..q(9_000, 21.) }, q(33_000, 20.)];
        assert_eq!(reading(&points, 4999, 7000).a, None);
        assert_eq!(reading(&points, 5000, 7999).pct(), None);
        assert_eq!(reading(&points, 5000, 8000).pct(), Some(25.));
        assert_eq!(reading(&points, 5000, 8001).t, None);
        assert!(reading(&points, 5000, 9000).gap);
        assert_eq!(reading(&points, 5000, 21000).t, None);
        let span = Span::between(33_000, 5000).unwrap();
        let (curve, limit) = project(&points, span, Some(points[0]));
        assert_eq!(limit, Some(75.));
        assert!(curve[2].gap && curve[3].gap);
        assert_eq!((curve[0].x, curve[2].y, curve[3].x), (0., 1., 1.));
        assert!(project(&points, span, None).0.is_empty());
    }
    #[test]
    fn epoch_milliseconds_round_trip_through_the_full_dial() {
        let a = 1_798_618_011_917;
        let span = Span::between(a, a + 3_600_000).unwrap();
        for t in (a..=span.b).step_by(317) {
            assert_eq!(span.at(span.fraction(t)), t);
        }
        assert_eq!(span.at(-1.), a);
        assert_eq!(span.at(2.), span.b);
    }
    #[test]
    fn winding_the_range_keeps_the_read_head_and_clamps_at_both_ends() {
        let clock = Span { a: 6000, b: 86_000 };
        let span = Span { a: 16_000, b: 56_000 };
        assert_eq!(span.zoom(clock, 46_000, 2.), Span { a: 31_000, b: 51_000 });
        assert_eq!(span.zoom(clock, 56_000, 4.), Span { a: 46_000, b: 56_000 });
        assert_eq!(span.zoom(clock, 16_000, 0.25), clock);
        for t in [span.a, span.b, span.a + 13_341] {
            for f in 1..200 {
                let next = span.zoom(clock, t, 0.045 * f as f64);
                assert!((next.a..=next.b).contains(&t));
                assert!(clock.a <= next.a && next.b <= clock.b);
            }
        }
    }
}
