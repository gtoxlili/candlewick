//! One bounded fan-out per distinct live chart. A snapshot's receipt
//! time belongs to its publisher, even for a second window opened later.
//! Readers keep their own candle history, indicators and interaction state.
pub(crate) mod completed;

use super::{FeedState, LiveEvent};
use crate::{app::App, model::Instrument};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, Weak},
    time::Instant,
};
use tokio::{
    sync::{broadcast, oneshot},
    task::JoinHandle,
};

const CAPACITY: usize = 128;
const BATCH: usize = 48;

#[derive(Clone)]
pub(crate) struct Delivery {
    pub event: LiveEvent,
    pub at: Instant,
    pub received: f64,
}

impl From<LiveEvent> for Delivery {
    fn from(event: LiveEvent) -> Self {
        Self { event, at: Instant::now(), received: crate::portfolio::now_ms() }
    }
}

#[derive(Default)]
struct Latest {
    state: Option<Delivery>,
    price: Option<Delivery>,
    book: Option<Delivery>,
    tick: Option<Delivery>,
}

impl Latest {
    fn remember(&mut self, item: &Delivery) {
        match &item.event {
            LiveEvent::State { state } => {
                if *state != FeedState::Live {
                    *self = Self::default();
                }
                self.state = Some(item.clone());
            }
            LiveEvent::Stats { stats } => {
                let old = self.price.as_ref().and_then(|last| match &last.event {
                    LiveEvent::Stats { stats } => stats.source_time,
                    _ => None,
                });
                if !stats.source_time.zip(old).is_some_and(|(new, old)| new < old) {
                    self.price = Some(item.clone());
                }
            }
            LiveEvent::Sessions(_) => self.price = Some(item.clone()),
            LiveEvent::Book { .. } => self.book = Some(item.clone()),
            LiveEvent::Tick { .. } => self.tick = Some(item.clone()),
            // A chart asks for actual recent prints separately. Never
            // replay an old trade as a new tick at subscription time.
            LiveEvent::Trades { .. } => {}
        }
    }
    fn snapshot(&self) -> VecDeque<Delivery> {
        let mut readings: VecDeque<_> =
            [&self.price, &self.tick, &self.book].into_iter().flatten().cloned().collect();
        readings.make_contiguous().sort_by_key(|reading| reading.at);
        if let Some(state) = &self.state {
            readings.push_front(state.clone());
        }
        readings
    }
}

struct Publication {
    latest: Mutex<Latest>,
    tx: broadcast::Sender<Delivery>,
}

impl Publication {
    fn join(self: &Arc<Self>) -> Inbox {
        // Serialize the boundary between initial state and the first
        // subsequent message. A simultaneous send belongs to exactly one.
        let latest = self.latest.lock().unwrap();
        Inbox { initial: latest.snapshot(), rx: self.tx.subscribe(), source: Arc::downgrade(self) }
    }
}

#[derive(Clone)]
pub struct Sender(Arc<Publication>);

impl Sender {
    pub fn send(&self, event: LiveEvent) -> Result<(), ()> {
        let item = Delivery::from(event);
        let mut latest = self.0.latest.lock().unwrap();
        latest.remember(&item);
        self.0.tx.send(item).map(|_| ()).map_err(|_| ())
    }
    pub async fn closed(&self) {
        self.0.tx.closed().await;
    }
}

pub(crate) fn channel() -> (Sender, Inbox) {
    let source =
        Arc::new(Publication { latest: Mutex::default(), tx: broadcast::Sender::new(CAPACITY) });
    let inbox = source.join();
    (Sender(source), inbox)
}

pub(crate) struct Inbox {
    initial: VecDeque<Delivery>,
    rx: broadcast::Receiver<Delivery>,
    source: Weak<Publication>,
}

impl Inbox {
    fn gap(&mut self) -> Option<Delivery> {
        // Rejoin at the head. Never play the tail of a broken stream as
        // continuous prices. Offline -> live requests authoritative history.
        let source = self.source.upgrade()?;
        *self = source.join();
        Some(LiveEvent::State { state: FeedState::Offline }.into())
    }

    pub async fn recv(&mut self) -> Option<Delivery> {
        if let Some(event) = self.initial.pop_front() {
            return Some(event);
        }
        match self.rx.recv().await {
            Ok(event) => Some(event),
            Err(broadcast::error::RecvError::Lagged(_)) => self.gap(),
            Err(broadcast::error::RecvError::Closed) => None,
        }
    }

    async fn batch(&mut self, items: &mut Vec<Delivery>) -> bool {
        items.clear();
        let Some(first) = self.recv().await else { return false };
        items.push(first);
        while items.len() < BATCH {
            if let Some(item) = self.initial.pop_front() {
                items.push(item);
                continue;
            }
            match self.rx.try_recv() {
                Ok(event) => items.push(event),
                Err(broadcast::error::TryRecvError::Lagged(_)) => {
                    if let Some(gap) = self.gap() {
                        items.clear();
                        items.push(gap);
                    }
                    break;
                }
                Err(_) => break,
            }
        }
        true
    }
}

struct Source {
    item: Instrument,
    epoch: crate::model::AccountEpoch,
    publisher: Weak<Publication>,
    completed: Arc<completed::Completed>,
    _stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Source {
    fn matches(&self, other: &Instrument, epoch: crate::model::AccountEpoch) -> bool {
        let item = &self.item;
        // Names and pins are private to the presentation. Tick precision
        // and pair orientation affect the actual book built upstream.
        self.epoch == epoch
            && item.provider == other.provider
            && item.symbol == other.symbol
            && item.base == other.base
            && item.quote == other.quote
            && item.decimals == other.decimals
            && item.venue == other.venue
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        // Also stop an in-flight network request (not just its select loop).
        self.task.abort();
    }
}

pub(crate) struct Stream {
    source: Arc<Source>,
    inbox: Inbox,
}

impl Stream {
    pub fn completed(&self) -> Arc<completed::Completed> {
        self.source.completed.clone()
    }
    pub async fn batch(&mut self, items: &mut Vec<Delivery>) -> bool {
        self.inbox.batch(items).await
    }
}

/// Owned by this application only. The last listener releases the source.
#[derive(Default)]
pub(crate) struct Pool(Mutex<Vec<Weak<Source>>>);

impl Pool {
    #[cfg(feature = "test-support")]
    pub(crate) fn readers(&self, item: &Instrument) -> Vec<usize> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|source| source.item.id() == item.id())
            .filter_map(|source| source.publisher.upgrade())
            .map(|publisher| publisher.tx.receiver_count())
            .collect()
    }

    pub fn subscribe(&self, app: &App, item: Instrument) -> Stream {
        let epoch = app.shared().control.borrow().chart_epoch(item.provider);
        self.open(item, epoch, |item, stop, events| {
            app.spawn(item.provider.provider().stream(item, stop, events))
        })
    }

    fn open(
        &self,
        item: Instrument,
        epoch: crate::model::AccountEpoch,
        start: impl FnOnce(Instrument, oneshot::Receiver<()>, Sender) -> JoinHandle<()>,
    ) -> Stream {
        let mut sources = self.0.lock().unwrap();
        sources.retain(|s| s.strong_count() != 0);
        for source in sources.iter().filter_map(Weak::upgrade) {
            if source.matches(&item, epoch)
                && let Some(publisher) = source.publisher.upgrade()
            {
                return Stream { source, inbox: publisher.join() };
            }
        }
        let (events, inbox) = channel();
        let (stop, stopped) = oneshot::channel();
        let publisher = inbox.source.clone();
        let task = start(item.clone(), stopped, events);
        let source = Arc::new(Source {
            item,
            epoch,
            publisher,
            completed: Arc::default(),
            _stop: stop,
            task,
        });
        sources.push(Arc::downgrade(&source));
        Stream { source, inbox }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{Book, ProviderId, Stats};
    use std::time::Duration;

    fn stats(ms: f64) -> LiveEvent {
        LiveEvent::Stats {
            stats: Stats {
                last: ms,
                high: None,
                low: None,
                volume: None,
                turnover: None,
                source_time: Some(ms),
                change: None,
                change_pct: None,
                intraday: false,
                onchain: None,
            },
        }
    }
    const LIVE: LiveEvent = LiveEvent::State { state: FeedState::Live };
    const LOST: LiveEvent = LiveEvent::State { state: FeedState::Offline };

    #[tokio::test]
    async fn same_clock_and_same_storage_for_all_readers_without_replaying_prints() {
        let (tx, mut first) = channel();
        tx.send(LIVE).unwrap();
        tx.send(stats(501.)).unwrap();
        tx.send(stats(500.)).unwrap();
        let levels: Arc<[Book]> = vec![Book::default()].into();
        tx.send(LiveEvent::Book { books: levels.clone() }).unwrap();
        tx.send(LiveEvent::Trades { trades: Arc::default() }).unwrap();
        let mut batch = Vec::new();
        assert!(first.batch(&mut batch).await);
        assert_eq!(batch.len(), 5);
        let stamp = (batch[1].at, batch[1].received);
        let mut later = tx.0.join();
        assert!(later.batch(&mut batch).await);
        assert_eq!(batch.len(), 3);
        assert_eq!((batch[1].at, batch[1].received), stamp);
        let LiveEvent::Book { books } = &batch[2].event else { panic!() };
        assert!(Arc::ptr_eq(&levels, books));
        tx.send(LOST).unwrap();
        assert!(tx.0.join().batch(&mut batch).await);
        assert_eq!(batch.len(), 1, "no old levels survive a disconnection");
        assert!(matches!(batch[0].event, LiveEvent::State { state: FeedState::Offline }));
    }

    #[tokio::test]
    async fn only_the_stalled_reader_has_a_gap_and_resumes_at_the_live_head() {
        let (tx, mut slow) = channel();
        let mut fast = tx.0.join();
        tx.send(LIVE).unwrap();
        fast.recv().await.unwrap();
        for i in 0..(CAPACITY * 24) {
            tx.send(stats(i as f64)).unwrap();
            let LiveEvent::Stats { stats } = fast.recv().await.unwrap().event else { panic!() };
            assert_eq!(stats.last, i as f64);
        }
        let mut batch = Vec::new();
        assert!(slow.batch(&mut batch).await);
        assert_eq!(batch.len(), 3);
        assert!(matches!(batch[0].event, LiveEvent::State { state: FeedState::Offline }));
        assert!(matches!(batch[1].event, LiveEvent::State { state: FeedState::Live }));
        let LiveEvent::Stats { stats } = batch[2].event else { panic!() };
        assert_eq!(stats.last, (CAPACITY * 24 - 1) as f64);
        drop(tx);
        assert!(slow.recv().await.is_none());
        assert!(fast.recv().await.is_none());
    }

    #[tokio::test]
    async fn a_second_window_reuses_the_publisher_until_the_last_reader_leaves() {
        let pool = Pool::default();
        let mut i = Instrument::bare(ProviderId::Binance, "BTCUSDT");
        let epoch = crate::model::FeedControl::default().account_epoch(i.provider);
        let (ended, wait) = oneshot::channel::<()>();
        let mut first = pool.open(i.clone(), epoch, |_, stop, events| {
            tokio::spawn(async move {
                events.send(LIVE).unwrap();
                let _ = stop.await;
                drop(events);
                drop(ended);
            })
        });
        let mut batch = Vec::new();
        assert!(first.batch(&mut batch).await);
        i.pinned = true;
        i.name = Some("other title".into());
        let mut second = pool.open(i.clone(), epoch, |_, _, _| panic!("duplicate stream"));
        assert!(Arc::ptr_eq(&first.source, &second.source));
        i.decimals = Some(8);
        let separate = pool.open(i.clone(), epoch, |_, _, _| tokio::spawn(async {}));
        assert!(!Arc::ptr_eq(&second.source, &separate.source));
        drop(first);
        tokio::task::yield_now().await;
        assert!(second.batch(&mut batch).await);
        assert!(second.inbox.source.upgrade().is_some());
        drop(second);
        assert!(tokio::time::timeout(Duration::from_secs(1), wait).await.unwrap().is_err());
    }
}
