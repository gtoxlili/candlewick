//! A quote and its history have independent lifetimes. Record problems
//! per interval so a slow 15-minute page cannot mark the 1-minute view
//! offline or schedule its retries.

use crate::{api::CommandError, http, market::Error};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Interrupted,
    Refused,
    Format,
    Throttled(Option<u64>),
}
impl Reason {
    pub fn from_failure(error: Option<&CommandError>) -> Self {
        match error {
            Some(CommandError::Market(Error::Http(http::Error::Throttled(wait)))) => {
                Self::Throttled(*wait)
            }
            Some(CommandError::Market(Error::Http(http::Error::Status(401 | 403)))) => {
                Self::Refused
            }
            Some(CommandError::Market(Error::Http(http::Error::Format))) => Self::Format,
            _ => Self::Interrupted,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Throttled(_) => t!("chart.history.throttled"),
            Self::Refused => t!("chart.history.refused"),
            Self::Format => t!("chart.history.format"),
            Self::Interrupted => t!("chart.history.interrupted"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fault {
    pub reason: Reason,
    pub delay: Duration,
    pub at: Instant,
}

impl Fault {
    pub fn next(previous: Option<Self>, reason: Reason, now: Instant) -> Self {
        let base = match reason {
            Reason::Throttled(delay) => delay.unwrap_or(60).max(5),
            Reason::Refused | Reason::Format => 60,
            Reason::Interrupted => 5,
        };
        let regular = previous.map_or(5, |p| p.delay.as_secs().saturating_mul(2).min(120));
        let delay = Duration::from_secs(base.max(regular));
        Self { reason, at: now, delay }
    }
    pub fn remaining(self, now: Instant) -> Duration {
        self.delay.saturating_sub(now.saturating_duration_since(self.at))
    }
    pub fn limited(self) -> bool {
        matches!(self.reason, Reason::Throttled(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interruptions_back_off_and_the_server_controls_the_minimum_wait() {
        let start = Instant::now();
        let mut prior = None;
        for expected in [5, 10, 20, 40, 80, 120, 120] {
            let error = Fault::next(prior, Reason::Interrupted, start);
            assert_eq!(error.delay, Duration::from_secs(expected));
            prior = Some(error);
        }
        let limit = Fault::next(prior, Reason::Throttled(Some(365)), start);
        assert_eq!(limit.remaining(start + Duration::from_secs(160)), Duration::from_secs(205));
        assert!(limit.limited());
        assert_eq!(limit.remaining(start + Duration::from_secs(365)), Duration::ZERO);
    }
}
