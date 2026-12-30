//! An independent interval for each quote deliberately kept on screen.
//! It uses the existing feed, has no timer and survives other visits to
//! quick view. Dropping the view relinquishes its recording immediately.

use super::{Recorder, Sample, Tape, Trace};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ticket(u64);

pub(super) struct Strip {
    ticket: Ticket,
    recorder: Recorder,
    last: u64,
    last_price: f64,
    revision: u64,
}

impl Strip {
    pub(super) fn waiting(&self) -> bool {
        self.revision == 0
    }

    pub(super) fn receive(&mut self, at: u64, price: f64, interrupted: bool) {
        if at < self.last {
            // A callback queued before the desktop reference was taken.
            return;
        }
        if self.waiting()
            || interrupted
            || price != self.last_price
            || self.last / super::STEP != at / super::STEP
        {
            self.revision = self.revision.wrapping_add(1);
        }
        self.last_price = price;
        self.last = at;
        self.recorder.push(at, price, interrupted);
    }
}

impl Tape {
    pub(crate) fn keep(&mut self, id: &str, anchor: Sample) -> Option<Ticket> {
        let track = self.tracks.get_mut(id)?;
        // A NAV is a single dated publication. The view compares the two
        // dates directly and must not build a curve of identical polls.
        if track.nav || anchor.at == 0 || !crate::alerts::valid_price(anchor.price) {
            return None;
        }
        self.next_ticket = self.next_ticket.wrapping_add(1);
        let ticket = Ticket(self.next_ticket);
        let mut strip = Strip {
            ticket,
            recorder: Recorder::new(anchor.at, anchor.price, anchor.at),
            last: anchor.at,
            last_price: anchor.price,
            revision: 0,
        };
        for &point in &track.samples {
            if point.at > anchor.at || (point.at == anchor.at && point.price != anchor.price) {
                strip.receive(point.at, point.price, point.gap);
            }
        }
        track.strip = Some(Box::new(strip));
        Some(ticket)
    }

    pub(crate) fn strip_revision(&self, id: &str, ticket: Ticket) -> Option<u64> {
        self.tracks.get(id)?.strip.as_ref().filter(|s| s.ticket == ticket).map(|s| s.revision)
    }

    pub(crate) fn retained(&self, id: &str, ticket: Ticket) -> Option<Trace> {
        let track = self.tracks.get(id)?;
        let strip = track.strip.as_ref().filter(|s| s.ticket == ticket)?;
        strip.recorder.trace(strip.last, track.interrupted)
    }

    /// A compressed curve can have discarded the exact five-second
    /// observation still available in the watchlist. Look up the newest
    /// *retained* receipt on either clock, bounded by this visible strip.
    /// No history is copied or enlarged when the pointer moves.
    pub(crate) fn linked(
        &self,
        id: &str,
        ticket: Ticket,
        trace: &Trace,
        at: u64,
    ) -> Option<Sample> {
        self.strip_revision(id, ticket)?;
        let track = self.tracks.get(id)?;
        let right = trace.points.partition_point(|s| s.at <= at);
        let coarse = *trace.points.get(right.checked_sub(1)?)?;
        let end = trace.points.last()?.at;
        let fine_index = track.samples.partition_point(|s| s.at <= at.min(end));
        let point = fine_index
            .checked_sub(1)
            .and_then(|i| track.samples.get(i))
            .filter(|s| s.at > coarse.at)
            .copied()
            .unwrap_or(coarse);
        if at == point.at {
            return Some(point);
        }
        let broken = trace.points.get(right).is_some_and(|s| s.gap)
            || track.samples.get(fine_index).is_some_and(|s| s.gap)
            || at > end && track.interrupted;
        (!broken && at - point.at <= 2 * super::STEP).then_some(point)
    }

    pub(crate) fn release(&mut self, id: &str, ticket: Ticket) {
        if let Some(track) = self.tracks.get_mut(id)
            && track.strip.as_ref().is_some_and(|s| s.ticket == ticket)
        {
            track.strip = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Quote, Settings};
    fn price(t: &mut Tape, id: &str, at: u64, price: f64) {
        let mut quote = Quote { last: price, ..Default::default() };
        quote.time.received = at as f64;
        t.record(id, quote);
    }

    #[test]
    fn keep_the_selected_sample_then_record_each_new_receipt_independently_of_quick_view() {
        let settings = Settings::default();
        let mut tape = Tape::new(&settings);
        let id = settings.watchlist[0].id();
        let id = id.as_str();
        price(&mut tape, id, 1001, 45.);
        price(&mut tape, id, 5500, 48.);
        let anchor = tape.samples(id, 0)[1];
        price(&mut tape, id, 5600, 40.);
        price(&mut tape, id, 5700, 44.);
        let ticket = tape.keep(id, anchor).unwrap();
        // 40 was lost to 5s coalescing before the desktop recording began.
        let start = tape.retained(id, ticket).unwrap();
        assert_eq!(start.points[0].price, 48.);
        assert_eq!(start.points[start.low].price, 44.);
        price(&mut tape, id, 5850, 41.);
        price(&mut tape, id, 5880, 52.);
        price(&mut tape, id, 5880, 46.);
        tape.advance(6000);
        tape.interrupt_one(id);
        price(&mut tape, id, 6030, 47.);
        tape.advance(6800);
        for i in 1..=10000 {
            price(&mut tape, id, 6900 + i * 2125, 46.);
        }
        let trace = tape.retained(id, ticket).unwrap();
        assert_eq!(trace.points[trace.high].price, 52.);
        assert_eq!(trace.points[trace.low].price, 41.);
        assert_eq!(trace.origin, anchor.at);
        assert!(trace.interrupted);
        assert!(trace.points.iter().any(|pt| pt.gap));
        assert!(trace.points.len() <= 513);
        let last = *tape.samples(id, 0).last().unwrap();
        let next = tape.keep(id, last).unwrap();
        tape.release(id, ticket);
        assert!(tape.retained(id, next).is_none());
        let v = tape.sample_revision;
        price(&mut tape, id, last.at + 1, last.price);
        assert_ne!(v, tape.sample_revision);
        assert!(tape.retained(id, next).is_some());
        tape.release(id, next);
        assert!(tape.tracks[id].strip.is_none());
    }

    #[test]
    fn an_hour_of_linked_reads_recovers_every_interior_point_after_compression() {
        let settings = Settings::default();
        let id = settings.watchlist[0].id();
        let mut t = Tape::new(&settings);
        let start = 5_007;
        let at = |i: u64| start + i * 10_000;
        for i in 0..=360 {
            if i == 121 {
                t.interrupt_one(&id);
            }
            price(&mut t, &id, at(i), 100. + i as f64);
        }
        let first = t.samples(&id, 0)[25];
        let ticket = t.keep(&id, first).unwrap();
        let trace = t.retained(&id, ticket).unwrap();
        assert!(trace.points.len() < 335);
        assert!(t.linked(&id, ticket, &trace, first.at - 1).is_none());
        for i in 25..=360 {
            let point = t.linked(&id, ticket, &trace, at(i)).unwrap();
            assert_eq!((point.at, point.price), (at(i), 100. + i as f64));
        }
        assert!(t.linked(&id, ticket, &trace, at(120) + 1).is_none());
        assert!(t.linked(&id, ticket, &trace, at(360) + 10_001).is_none());
        t.interrupt_one(&id);
        assert!(t.linked(&id, ticket, &trace, at(360) + 1).is_none());
        t.release(&id, ticket);
        assert!(t.linked(&id, ticket, &trace, first.at).is_none());
    }

    #[test]
    fn restarting_the_clock_loses_the_old_basis_and_removing_a_symbol_releases_the_recording() {
        let mut settings = Settings::default();
        let mut tape = Tape::new(&settings);
        let id = settings.watchlist[0].id();
        price(&mut tape, &id, 11_000, 5.);
        let start = tape.samples(&id, 0)[0];
        let active = tape.keep(&id, start).unwrap();
        price(&mut tape, &id, 9_000, 6.);
        assert!(tape.strip_revision(&id, active).is_none());
        let start = tape.samples(&id, 0)[0];
        let current = tape.keep(&id, start).unwrap();
        settings.watchlist.swap(0, 1);
        tape.follow(&settings);
        assert!(tape.strip_revision(&id, current).is_some());
        settings.watchlist.remove(1);
        tape.follow(&settings);
        assert!(tape.strip_revision(&id, current).is_none());
    }
}
