//! What reached this copy of Candlewick while it was running.
//!
//! The feed already produces the observations. There is no timer, history
//! request, account snapshot, or file. The short trails use receipt time;
//! a fund's NAV date and an exchange timestamp stay on the quote itself.

mod interval;
mod receipts;
pub(crate) use receipts::{Receipt, Receipts, Stamp};
mod strip;
use interval::Recorder;
pub(crate) use interval::{Interval, Trace};
pub(crate) use strip::Ticket;

use std::{
    collections::{HashMap, VecDeque},
    ops::Deref,
    sync::{Arc, OnceLock},
};

use crate::{
    market::{AssetClass, ProviderId},
    model::{Instrument, Model, Quote, Settings},
};

/// At most 721 samples per watched instrument. Use the last observation in
/// each five-second bucket. Missing buckets are not filled with flat prices.
pub(crate) const STEP: u64 = 5_000;
pub(crate) const HOUR: u64 = 3_600_000;
const VISITS: usize = 12;
const CAPACITY: usize = (HOUR / STEP) as usize + 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sample {
    pub at: u64,
    pub price: f64,
    /// A discontinuity before this observation, including a short outage
    /// inside one bucket. Never draw across it.
    pub gap: bool,
}

/// The reading when the quick panel closed, and extremes *actually
/// observed* since then. Even an excursion shorter than STEP survives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Since {
    /// Receipt of the reference price. It can precede the panel closing.
    pub start: Sample,
    /// Publication date on that reference, for funds only.
    pub nav_date: Option<f64>,
    pub low: Sample,
    pub high: Sample,
    /// Reopening without another observation is different from a
    /// repeated quote at the same price.
    pub observed: bool,
}

impl Since {
    fn new(price: f64, at: u64, nav_date: Option<f64>) -> Self {
        let start = Sample { at, price, gap: false };
        Self { start, nav_date, low: start, high: start, observed: false }
    }
}

/// A frozen view for every window interested in the same revision. Cold
/// tracks allocate nothing beyond the queue. A time cut only changes the
/// offset, even if an exchange was disconnected for most of the hour.
#[derive(Clone, Default)]
pub(crate) struct Samples {
    data: Arc<[Sample]>,
    start: usize,
}

impl Deref for Samples {
    type Target = [Sample];
    fn deref(&self) -> &Self::Target {
        &self.data[self.start..]
    }
}

impl Samples {
    pub fn same(&self, other: &Self) -> bool {
        self.start == other.start && Arc::ptr_eq(&self.data, &other.data)
    }
}

#[derive(Default)]
struct Track {
    recent: receipts::Ring,
    frozen: OnceLock<Arc<[Sample]>>,
    samples: VecDeque<Sample>,
    interrupted: bool,
    since: Option<Since>,
    recorder: Option<Recorder>,
    strip: Option<Box<strip::Strip>>,
    nav: bool,
}

impl Track {
    fn push(&mut self, at: u64, price: f64) {
        self.frozen.take();
        let interrupted = std::mem::take(&mut self.interrupted);
        let mut gap = interrupted;
        if let Some(last) = self.samples.back() {
            if at < last.at {
                // Don't draw a loop when the wall clock is corrected.
                self.samples.clear();
                self.since = None;
                self.recorder = None;
                self.strip = None;
            } else if at / STEP == last.at / STEP {
                gap |= last.gap;
                self.samples.pop_back();
            } else if at - last.at > 60_000 {
                gap = true;
            }
        }
        while self.samples.len() >= CAPACITY
            || self.samples.front().is_some_and(|first| at - first.at > HOUR)
        {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { at, price, gap });
        if let Some(recorder) = &mut self.recorder {
            recorder.push(at, price, interrupted);
        }
        if let Some(strip) = &mut self.strip {
            strip.receive(at, price, interrupted);
        }
        if let Some(mark) = &mut self.since {
            mark.observed = true;
            // First touch agrees with Recorder, even if a later quote
            // in the same five-second slot replaces the sparkline point.
            if price > mark.high.price {
                mark.high = Sample { at, price, gap };
            }
            if price < mark.low.price {
                mark.low = Sample { at, price, gap };
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Tape {
    tracks: HashMap<String, Track>,
    closed: Option<u64>,
    next_ticket: u64,
    order: u64,
    archive: VecDeque<Interval>,
    /// A first observation or a new five-second slot may change a
    /// visible trail even when the price itself has not changed.
    pub sample_revision: u64,
}

impl Tape {
    pub fn new(settings: &Settings) -> Self {
        let mut tape = Self::default();
        tape.follow(settings);
        tape
    }

    /// Keep observations through a reorder or rename, but discard them on
    /// removal even when an alert or holding still needs the underlying feed.
    pub fn follow(&mut self, settings: &Settings) {
        self.tracks = settings
            .watchlist
            .iter()
            .map(|item| {
                let id = item.id();
                let mut track = self.tracks.remove(&id).unwrap_or_default();
                track.nav = item.metadata().asset_class == AssetClass::Fund;
                (id, track)
            })
            .collect();
        self.archive.retain_mut(|interval| {
            interval.traces.retain(|(id, _)| self.tracks.contains_key(id));
            !interval.traces.is_empty()
        });
    }

    fn reset(&mut self) {
        self.sample_revision = self.sample_revision.wrapping_add(1);
        self.closed = None;
        self.archive.clear();
        for track in self.tracks.values_mut() {
            *track = Track { nav: track.nav, ..Track::default() };
        }
    }

    /// Return true if the visit reference was cleared or just gained its
    /// first comparable observation, even at an identical price.
    pub fn record(&mut self, id: &str, quote: Quote) -> bool {
        let at = quote.time.received as u64;
        let reset = self.closed.is_some_and(|time| at < time)
            || self
                .tracks
                .get(id)
                .and_then(|track| track.samples.back())
                .is_some_and(|last| at < last.at);
        if reset {
            self.reset();
        }
        if let Some(track) = self.tracks.get_mut(id) {
            let waiting = track.since.is_some_and(|mark| !mark.observed);
            if track.nav {
                // Polling the same dated NAV is not a new publication.
                if let Some(mark) = &mut track.since {
                    mark.observed |=
                        mark.nav_date != quote.time.source || mark.start.price != quote.last;
                }
                return reset || (waiting && track.since.is_some_and(|mark| mark.observed));
            }
            if track.samples.back().is_none_or(|last| last.at / STEP != at / STEP)
                || waiting
                || track.strip.as_ref().is_some_and(|s| s.waiting())
            {
                self.sample_revision = self.sample_revision.wrapping_add(1);
            }
            self.order = self.order.wrapping_add(1);
            track.recent.push(at, self.order, quote.last, track.interrupted);
            track.push(at, quote.last);
            return reset || waiting;
        }
        reset
    }

    pub(crate) fn interrupt_one(&mut self, id: &str) {
        if let Some(track) = self.tracks.get_mut(id) {
            track.interrupted = true;
        }
    }

    pub fn interrupt(&mut self, watchlist: &[Instrument], provider: Option<ProviderId>) {
        for item in watchlist {
            if provider.is_none_or(|id| id == item.provider)
                && let Some(track) = self.tracks.get_mut(&item.id())
            {
                track.interrupted = true;
            }
        }
    }

    pub fn samples(&self, id: &str, start: u64) -> Samples {
        let Some(track) = self.tracks.get(id) else { return Samples::default() };
        let data = track.frozen.get_or_init(|| track.samples.iter().copied().collect());
        Samples { data: data.clone(), start: data.partition_point(|s| s.at < start) }
    }

    pub fn last_look(&self) -> Option<u64> {
        self.closed.filter(|_| self.tracks.values().any(|track| track.since.is_some()))
    }

    /// A snapshot at the instant of the request. Inactive views do no work.
    fn snapshot(&self, to: u64) -> Option<Interval> {
        let from = self.closed.filter(|&from| from < to)?;
        let mut traces: Vec<_> = self
            .tracks
            .iter()
            .filter_map(|(id, track)| {
                let trace = track.recorder.as_ref()?.trace(to, track.interrupted)?;
                Some((id.clone(), trace))
            })
            .collect();
        traces.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
        (!traces.is_empty()).then_some(Interval { from, to, traces })
    }

    pub fn intervals(&self, to: u64) -> Vec<Interval> {
        self.archive.iter().cloned().chain(self.snapshot(to)).collect()
    }

    fn advance(&mut self, at: u64) {
        if self.closed.is_some_and(|from| at < from) {
            self.reset();
        }
        if let Some(interval) = self.snapshot(at) {
            if self.archive.len() == VISITS {
                self.archive.pop_front();
            }
            self.archive.push_back(interval);
        }
        self.closed = Some(at);
    }

    pub fn since(&self, id: &str) -> Option<Since> {
        self.tracks.get(id)?.since
    }
}

impl Model {
    /// A connected provider may still be showing an individual price from
    /// before a wake or reconnect. Do not turn that price into a new baseline.
    pub fn current_quote(&self, item: &Instrument, id: &str) -> Option<Quote> {
        let feed = self.feeds.get(&item.provider)?;
        if !feed.available(id)
            || self.quote_predates_feed(id, item.provider)
            || (item.provider == ProviderId::Ths && !self.settings.ths_enabled)
        {
            return None;
        }
        self.quotes.get(id).copied().filter(|q| crate::alerts::valid_price(q.last))
    }

    pub fn mark_look(&mut self, at: u64) {
        self.tape.advance(at);
        if self.settings.cover_balances {
            self.valuations.advance(at);
        } else {
            self.mark_value(at);
        }
        for item in &self.settings.watchlist {
            let id = item.id();
            let quote = self.current_quote(item, &id);
            if let Some(track) = self.tape.tracks.get_mut(&id) {
                track.since = quote.map(|q| {
                    let date = if track.nav { q.time.source } else { None };
                    Since::new(q.last, q.time.received as u64, date)
                });
                track.recorder = quote
                    .filter(|_| !track.nav)
                    .map(|q| Recorder::new(at, q.last, q.time.received as u64));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Shared, Status};

    #[test]
    fn a_window_snapshot_survives_writes_and_is_shared_until_the_next_quote() {
        let settings = Settings::default();
        let key = settings.watchlist[0].id();
        let mut tape = Tape::new(&settings);
        tape.tracks.get_mut(&key).unwrap().push(5_000, 15.);
        let first = tape.samples(&key, 0);
        assert!(first.same(&tape.samples(&key, 0)));
        assert!(tape.samples(&key, 5_001).is_empty());
        tape.tracks.get_mut(&key).unwrap().push(5_200, 16.);
        assert_eq!(first[0].price, 15.);
        let second = tape.samples(&key, 0);
        assert!(!first.same(&second));
        assert_eq!(second[0].price, 16.);
    }

    #[test]
    fn short_excursions_survive_bucketing_and_outages_break_the_trace() {
        let mut track = Track { since: Some(Since::new(22., 1000, None)), ..Track::default() };
        track.push(1_100, 24.);
        track.push(3_200, 20.);
        track.push(5_000, 21.);
        track.interrupted = true;
        track.push(6_000, 22.);
        track.push(6_001, 22.);
        track.push(70_002, 22.);
        assert_eq!(
            track.since,
            Some(Since {
                start: Sample { at: 1000, price: 22., gap: false },
                nav_date: None,
                low: Sample { at: 3200, price: 20., gap: false },
                high: Sample { at: 1100, price: 24., gap: false },
                observed: true
            })
        );
        assert_eq!(track.samples.len(), 3);
        assert!(track.samples[1].gap && track.samples[2].gap);
        track.push(100, 18.);
        assert_eq!(track.samples.len(), 1);
        assert!(track.since.is_none());
    }

    #[test]
    fn a_full_day_of_quotes_is_bounded() {
        let mut track = Track::default();
        for i in 0..86_400 {
            track.push(i * 1_000, 101.);
        }
        assert!(track.samples.len() <= CAPACITY);
        assert!(track.samples.front().unwrap().at >= 86_399_000 - HOUR);
    }

    #[test]
    fn only_completed_readings_are_archived_and_removal_is_final() {
        let (shared, _) = Shared::new(
            Settings::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let mut model = shared.model();
        let item = model.settings.watchlist[0].clone();
        let id = item.id();
        model.feeds.entry(item.provider).or_default().status = Status::Live;
        let mut quote = Quote { last: 140., ..Quote::default() };
        model.quotes.insert(id.clone(), quote);
        model.mark_look(2500);
        model.mark_look(2650);
        assert!(model.tape.intervals(3000).is_empty());
        for i in 1..=20 {
            quote.time.received = (i * 1000 + 3000) as f64;
            quote.last += 1.;
            model.tape.record(&id, quote);
            model.quotes.insert(id.clone(), quote);
            let open = model.tape.intervals(i * 1000 + 3100);
            let trace = &open.last().unwrap().traces[0].1;
            assert_eq!(trace.points[0].price, 139. + i as f64);
            assert_eq!(trace.points[1].price, 140. + i as f64);
            model.mark_look(i * 1000 + 3100);
        }
        let frozen = model.tape.intervals(24_000);
        assert_eq!(frozen.len(), VISITS);
        assert_eq!(frozen[0].from, 11_100);
        model.settings.watchlist.reverse();
        shared.publish_instruments(&mut model);
        assert_eq!(model.tape.intervals(24_000).len(), VISITS);
        model.settings.watchlist.retain(|it| it.id() != id);
        shared.publish_instruments(&mut model);
        model.settings.watchlist.push(item);
        shared.publish_instruments(&mut model);
        assert!(model.tape.intervals(24_000).is_empty());
        assert!(model.tape.last_look().is_none());
    }

    #[test]
    fn the_same_dated_nav_has_neither_a_new_return_nor_an_intraday_trail() {
        let mut settings = Settings::default();
        let fund = ProviderId::Eastmoney.provider().bare("150.110022").unwrap();
        let key = fund.id();
        settings.watchlist = vec![fund.clone()];
        let (shared, _) =
            Shared::new(settings, Default::default(), Default::default(), Default::default());
        let mut m = shared.model();
        m.feeds.entry(fund.provider).or_default().status = Status::Live;
        let mut q = Quote { last: 3.1, ..Default::default() };
        q.time.source = Some(1_793_894_400_000.);
        q.time.received = 1000.;
        m.quotes.insert(key.clone(), q);
        m.mark_look(1100);
        q.time.received = 5000.;
        m.tape.record(&key, q);
        assert!(!m.tape.since(&key).unwrap().observed);
        q.time.source = q.time.source.map(|t| t + 86_400_000.);
        q.time.received = 8_000.;
        m.tape.record(&key, q);
        assert!(m.tape.since(&key).unwrap().observed);
        assert!(m.tape.samples(&key, 0).is_empty());
        assert!(m.tape.intervals(12_000).is_empty());
    }

    #[test]
    fn clock_correction_cannot_start_a_second_path_before_the_baseline() {
        let settings = Settings::default();
        let id = settings.watchlist[0].id();
        let mut tape = Tape::new(&settings);
        tape.advance(15000);
        let track = tape.tracks.get_mut(&id).unwrap();
        track.since = Some(Since::new(14., 0, None));
        track.recorder = Some(Recorder::new(15000, 14., 14900));
        let mut q = Quote { last: 17., ..Default::default() };
        q.time.received = 14_910.;
        tape.record(&id, q);
        assert!(tape.last_look().is_none());
        assert!(tape.intervals(16000).is_empty());
    }

    #[test]
    fn a_mark_needs_a_fresh_price_and_belongs_to_the_exact_subscription() {
        let (shared, _) = Shared::new(
            Settings::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let mut model = shared.model();
        let item = model.settings.watchlist[0].clone();
        let id = item.id();
        let quote = Quote { last: 100., ..Quote::default() };
        crate::market::record_quote(&mut model, id.clone(), quote, None);
        let receipt = model.quotes[&id].time.received as u64;
        model.mark_look(5000);
        assert!(model.tape.last_look().is_none());
        model.feeds.entry(item.provider).or_default().status = Status::Live;
        model.mark_look(6000);
        model.settings.watchlist.reverse();
        shared.publish_instruments(&mut model);
        assert_eq!(model.tape.since(&id), Some(Since::new(100., receipt, None)));
        assert_eq!(model.tape.last_look(), Some(6000));
        model.feeds.get_mut(&item.provider).unwrap().live_since = Some(std::time::Instant::now());
        model.mark_look(7000);
        assert!(model.tape.last_look().is_none());
        model.settings.watchlist.clear();
        shared.publish_instruments(&mut model);
        assert!(model.tape.tracks.is_empty());
    }
}
