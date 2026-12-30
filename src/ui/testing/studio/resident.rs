//! Simulated receipt time runs much faster than the UI. Keep ingestion,
//! system-bar projection and a visit to the panel separate in the timings.
use super::*;
use crate::{
    bar,
    market::{Origin, record_live_quotes},
    model::{MAX_INSTRUMENTS, WatchScale},
    tape::{HOUR, STEP, Tape},
    test_support::set_clock,
    ui::glance,
};

impl Studio {
    pub(super) fn resident(&mut self) {
        self.populate(false);
        self.theme(Locale::ZhCn, true);
        let app = self.app.clone();
        let shared = app.shared();
        let ids = {
            let mut m = shared.model();
            for i in m.settings.watchlist.len()..MAX_INSTRUMENTS {
                let item = Self::synthetic(&m.settings, i);
                m.settings.watchlist.push(item);
            }
            m.settings.watch_scale = Some(WatchScale::One);
            m.tape = Tape::new(&m.settings);
            m.quotes.clear();
            shared.publish_instruments(&mut m);
            m.settings.watchlist.iter().map(|item| item.id()).collect::<Vec<_>>()
        };
        let source = ProviderId::Binance;
        let origin = Origin::begin(source, shared.control.borrow().chart_epoch(source));
        let send = |tick: u64| {
            let at = EPOCH_MS + tick * 100;
            set_clock(at);
            let quotes = ids.iter().enumerate().map(|(i, id)| {
                let open = 100. + i as f64;
                let k = (tick * (13 + i as u64) + i as u64 * 47) % 139;
                let last = open + (k as f64 - 69.) * 0.005;
                (id.clone(), Quote { open, last, ..Default::default() }, Some(at as f64))
            });
            assert!(record_live_quotes(&app, origin, quotes));
        };
        send(0);
        shared.model().mark_look(EPOCH_MS);

        let (visits, seconds) = if self.measure { (72, 300) } else { (15, 12) };
        let mut ingest = Vec::new();
        let mut menu = Vec::new();
        let mut open = Vec::new();
        for visit in 1..=visits {
            for s in (visit - 1) * seconds..visit * seconds {
                let start = Instant::now();
                for tick in 1..=10 {
                    send(s * 10 + tick);
                }
                ingest.push(start.elapsed());
                let start = Instant::now();
                let view = bar::view(&app);
                menu.push(start.elapsed());
                assert_eq!(view.rows.len(), ids.len());
                assert!(view.ticker.unwrap().wicks.is_some());
            }
            let start = Instant::now();
            let (win, view) =
                self.open(Kind::Glance, glance::WIDTH, glance::height(&app), |app, w, cx| {
                    cx.new(|cx| glance::Glance::new(app, w, cx))
                });
            let weak = view.downgrade();
            drop(view);
            self.frame(win, 16);
            open.push(start.elapsed());
            self.frame(win, 900);
            self.frame(win, 16);
            assert_eq!(self.frame(win, 24), 0, "idle panel requested another frame");
            if visit == visits {
                self.shoot(win, "resident-full");
            }
            self.close(win);
            assert!(weak.upgrade().is_none(), "retained panel after visit {visit}");
            assert!(self.cx.update(|cx| cx.windows().is_empty()));

            // The headless sample bypasses native routing. Its close action
            // is exercised separately by the journey scene.
            let elapsed = visit * seconds * 1000;
            let now = EPOCH_MS + elapsed;
            let mut m = shared.model();
            m.mark_look(now);
            let visits = m.tape.intervals(now);
            assert_eq!(visits.len(), visit.min(12) as usize);
            assert_eq!(visits[0].from, now - visit.min(12) * seconds * 1000);
            let last = visits.last().unwrap();
            assert_eq!(last.traces.len(), MAX_INSTRUMENTS);
            for (id, trace) in &last.traces {
                assert_eq!(trace.receipts, seconds * 10);
                assert!(!trace.interrupted);
                assert!(trace.points.len() <= 1 + 128 * 4);
                let samples = m.tape.samples(id, 0);
                assert!(samples.len() <= (HOUR / STEP + 1) as usize);
                assert!(samples[0].at >= now - HOUR);
                assert_eq!(samples.last().unwrap().at, now);
                let recent = m.tape.receipts(id, now);
                let count = elapsed / 100 + 1;
                assert_eq!(recent.limited, count > 512);
                assert_eq!(recent.items.len(), count.min(512) as usize);
                assert_eq!(recent.items.last().unwrap().price, m.quotes[id].last);
                assert_eq!(trace.points.last().unwrap().price, m.quotes[id].last);
            }
            if self.measure && elapsed.is_multiple_of(HOUR / 2) {
                println!(
                    "Resident {} min, {visit} visits, {} intervals",
                    elapsed / 60_000,
                    visits.len()
                );
            }
        }
        if self.measure {
            for (what, mut durations) in
                [("10 batches", ingest), ("bar model", menu), ("panel", open)]
            {
                durations.sort_unstable();
                let n = durations.len();
                println!(
                    "Resident {} symbols {what} n={n} p50={}us p95={}us (no readback)",
                    ids.len(),
                    durations[n / 2].as_micros(),
                    durations[n * 95 / 100].as_micros()
                );
            }
        }
    }
}
