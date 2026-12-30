//! A day is bounded by local midnights. Widths and hit tests, including
//! those inside a repeated hour, use elapsed time on the UTC clock.
use super::{Civil, DAY, MINUTE, Venue, civil, days_from_civil};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Zone {
    #[default]
    Local,
    Market(Venue),
    Utc,
}

impl Zone {
    pub fn local(self, utc: i64) -> Civil {
        match self {
            Self::Local => crate::calendar::local(utc),
            Self::Market(venue) => venue.local(utc),
            Self::Utc => civil(utc),
        }
    }

    pub fn offset(self, utc: i64) -> i64 {
        match self {
            Self::Local => {
                let t = self.local(utc);
                days_from_civil(t.year, t.month, t.day) * DAY
                    + i64::from(t.hour * 3600 + t.minute * 60 + t.second)
                    - utc
            }
            Self::Market(v) => v.zone().utc_offset(utc),
            Self::Utc => 0,
        }
    }

    fn date(self, utc: i64) -> i64 {
        (utc + self.offset(utc)).div_euclid(DAY)
    }

    /// First UTC minute whose civil date is at least the target date.
    fn start(self, date: i64) -> i64 {
        let center = date * DAY;
        let candidate = center - self.offset(center);
        if self.date(candidate) == date && self.date(candidate - MINUTE) < date {
            return candidate;
        }
        let (mut low, mut high) = ((center - DAY) / MINUTE, (center + DAY) / MINUTE);
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            if self.date(mid * MINUTE) < date {
                low = mid;
            } else {
                high = mid;
            }
        }
        high * MINUTE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    pub zone: Zone,
    pub from: i64,
    pub to: i64,
}

impl Axis {
    pub fn containing(zone: Zone, utc: i64) -> Self {
        let day = zone.date(utc);
        Self { zone, from: zone.start(day), to: zone.start(day + 1) }
    }

    pub fn fraction(self, utc: i64) -> f32 {
        ((utc - self.from) as f64 / ((self.to - self.from).max(1)) as f64).clamp(0., 1.) as f32
    }

    pub fn at(self, t: f32) -> i64 {
        let mins = ((self.to - self.from) / MINUTE).max(1);
        self.from + MINUTE * (t.clamp(0., 1.) * mins as f32).round().min((mins - 1) as f32) as i64
    }

    /// Retain the local time when paging. A skipped time moves to the
    /// first minute after the gap. Prefer the first of repeated minutes.
    pub fn step(self, utc: i64, days: i64) -> i64 {
        let src = self.zone.local(utc);
        let target = days_from_civil(src.year, src.month, src.day) + days;
        let start = self.zone.start(target);
        let end = self.zone.start(target + 1);
        let mins = |t: Civil| t.hour * 60 + t.minute;
        let default = start + i64::from(mins(src)) * MINUTE;
        if end - start == DAY || mins(self.zone.local(default)) == mins(src) {
            return default;
        }
        for t in (start..end).step_by(MINUTE as usize) {
            if mins(self.zone.local(t)) >= mins(src) {
                return t;
            }
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EASTERN: Zone = Zone::Market(Venue::NewYork);
    #[test]
    fn repeated_minutes_are_separately_addressable_and_skipped_ones_are_never_drawn() {
        for (m, d, len) in [(3, 14, 23), (11, 7, 25), (11, 8, 24)] {
            let day = days_from_civil(2027, m, d) * DAY;
            let axis = Axis::containing(EASTERN, day + DAY / 2);
            assert_eq!(axis.to - axis.from, len * 3600);
            for t in (axis.from..axis.to).step_by(60) {
                assert_eq!(axis.at(axis.fraction(t)), t);
            }
            assert_eq!(EASTERN.local(axis.from).hour, 0);
            assert_eq!(EASTERN.local(axis.to).hour, 0);
            assert_eq!(axis.at(1.), axis.to - 60);
            if len == 25 {
                let a = axis.from + 5400;
                assert_eq!(EASTERN.local(a), EASTERN.local(a + 3600));
                assert_ne!(EASTERN.offset(a), EASTERN.offset(a + 3600));
            }
        }
        let previous = days_from_civil(2027, 3, 13) * DAY + 7 * 3600 + 17 * 60;
        let axis = Axis::containing(EASTERN, previous);
        assert_eq!(EASTERN.local(previous).hour, 2);
        let next = EASTERN.local(axis.step(previous, 1));
        assert_eq!((next.month, next.day, next.hour, next.minute), (3, 14, 3, 0));
    }
}
