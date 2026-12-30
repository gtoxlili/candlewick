//! Recent delivered books for the current stream. One real sample per
//! half-second bucket, newest first. Missing updates leave no sample.

use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::market::Book;

const HORIZON: Duration = Duration::from_secs(12);
const STEP: Duration = Duration::from_millis(500);

#[derive(Clone)]
pub(crate) struct Snapshot {
    pub at: Instant,
    pub books: Arc<[Book]>,
    /// The last reported trade price at this observation, not a midpoint.
    pub last: Option<f64>,
}

#[derive(Clone, Default)]
pub(crate) struct Depth {
    pub frames: VecDeque<Snapshot>,
    bucket: Option<Instant>,
}

impl Depth {
    pub fn record(&mut self, at: Instant, books: Arc<[Book]>, last: Option<f64>) {
        while self.frames.back().is_some_and(|f| at.saturating_duration_since(f.at) > HORIZON) {
            self.frames.pop_back();
        }
        let origin = self.bucket.unwrap_or(at);
        let dt = at.saturating_duration_since(origin);
        if dt < STEP {
            self.frames.pop_front();
        }
        self.bucket = Some(at - Duration::from_nanos((dt.as_nanos() % STEP.as_nanos()) as u64));
        self.frames.push_front(Snapshot { at, books, last });
    }

    pub fn age(&self, index: usize) -> f32 {
        self.frames
            .front()
            .zip(self.frames.get(index))
            .map_or(0., |(top, f)| top.at.saturating_duration_since(f.at).as_secs_f32())
    }

    pub fn span(&self) -> f32 {
        self.age(self.frames.len().saturating_sub(1))
    }

    pub fn closest(&self, seconds: f32) -> usize {
        (0..self.frames.len())
            .min_by(|a, b| {
                (self.age(*a) - seconds).abs().total_cmp(&(self.age(*b) - seconds).abs())
            })
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_burst_retains_the_last_real_book_in_each_bucket_and_no_interpolation() {
        let now = Instant::now();
        let mut d = Depth::default();
        for i in 0..15000 {
            d.record(now + Duration::from_millis(i), vec![Book::default()].into(), Some(i as f64));
        }
        assert_eq!(d.frames.len(), 25);
        assert_eq!(d.frames[0].last, Some(14999.));
        assert_eq!(d.frames[1].last, Some(14499.));
        assert_eq!(d.frames[24].last, Some(2999.));
        let held = d.clone();
        d.record(now + Duration::from_secs(21), vec![].into(), None);
        assert_eq!(held.frames.len(), 25);
        assert!(Arc::ptr_eq(&held.frames[0].books, &d.frames[1].books));
        assert_eq!(d.closest(3.), 0);
        assert_eq!(d.closest(5.), 1);
        d.record(now + Duration::from_secs(34), vec![].into(), None);
        assert_eq!(d.frames.len(), 1);
        assert_eq!(d.span(), 0.);
    }
}
