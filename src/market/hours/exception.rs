//! Find the next scheduled exception. Weekend closures don't count as a
//! holiday, and a multi-day holiday is a single destination.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exception {
    Holiday,
    Short,
    NoNight,
    Summer,
    Winter,
}

impl Exception {
    pub fn name(self) -> &'static str {
        match self {
            Self::Holiday => t!("hours.holiday"),
            Self::Short => t!("hours.short"),
            Self::NoNight => t!("hours.noNight"),
            Self::Summer => t!("hours.summer"),
            Self::Winter => t!("hours.winter"),
        }
    }
}

impl Venue {
    pub fn exception(self, date: i64) -> Option<(Exception, i64)> {
        use Exception::*;
        let mark = |minutes: i64| {
            let noon = date * DAY + 43200;
            date * DAY + minutes * MINUTE - self.zone().utc_offset(noon)
        };
        match dates::schedule(self, date) {
            Day::Holiday => {
                let mut prev = date - 1;
                while dates::schedule(self, prev) == Day::Weekend {
                    prev -= 1;
                }
                (dates::schedule(self, prev) != Day::Holiday).then_some((Holiday, mark(720)))
            }
            Day::Short => {
                Some((Short, mark(if self == Self::NewYork { 12 * 60 + 45 } else { 11 * 60 + 45 })))
            }
            Day::NoNight => Some((NoNight, mark(20 * 60))),
            Day::Weekend if self == Self::NewYork => {
                let start = date * DAY;
                let before = self.zone().utc_offset(start);
                let after = self.zone().utc_offset(start + 43200);
                if before == after {
                    return None;
                }
                // The hour that would have begun at 02:00 on the old clock.
                let time = start + 7200 - before;
                Some((if after > before { Summer } else { Winter }, time))
            }
            _ => None,
        }
    }
    pub fn special(self, utc: i64, back: bool) -> Option<(Exception, i64)> {
        // Find the next different exchange date, even when the ruler is in
        // another zone. Allow a way back in from outside our calendar.
        let first = days_from_civil(2026, 1, 1);
        let limit = days_from_civil(self.announced_through() + 1, 1, 1);
        let day = self.date(utc).clamp(first - 1, limit);
        let dir = if back { -1 } else { 1 };
        for n in 1..=366 {
            let d = day + dir * n;
            if dates::schedule(self, d) == Day::Unknown {
                return None;
            }
            if let Some(event) = self.exception(d) {
                return Some(event);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_changes_skip_the_rest_of_one_closure_and_use_the_real_dst_boundary() {
        let new_york = Venue::NewYork;
        let t = days_from_civil(2027, 3, 14) * DAY;
        let (kind, dst) = new_york.special(t - DAY, false).unwrap();
        assert_eq!((kind, dst), (Exception::Summer, t + 7 * 3600));
        assert_eq!(new_york.local(dst - 1).hour, 1);
        assert_eq!(new_york.local(dst).hour, 3);
        let sunday_evening = t + DAY;
        assert_eq!(new_york.local(sunday_evening).day, 14);
        let (prev, date) = new_york.special(sunday_evening, true).unwrap();
        assert_eq!((prev, new_york.local(date).day), (Exception::Holiday, 15));
        assert_eq!(new_york.special(sunday_evening + 4 * 3600, true), Some((kind, dst)));
        let outside = days_from_civil(2031, 1, 2) * DAY;
        assert_eq!(new_york.special(outside, false), None);
        let (prior, last) = new_york.special(outside, true).unwrap();
        assert_eq!((prior, new_york.local(last).year), (Exception::Holiday, 2029));
        let n = days_from_civil(2027, 11, 7) * DAY;
        assert_eq!(new_york.special(n - DAY, false), Some((Exception::Winter, n + 6 * 3600)));
        let day = days_from_civil(2027, 2, 5) * DAY;
        let (_, after) = Venue::Mainland.special(day, false).unwrap();
        assert_eq!(Venue::Mainland.local(after).month, 4);
        let hk = Venue::HongKong.special(day - DAY, false).unwrap();
        assert_eq!(hk.0, Exception::Short);
        assert!(matches!(Venue::HongKong.at(hk.1).state, State::Session(_)));
        assert_eq!(Venue::Gold.special(day - 2 * DAY, false).unwrap().0, Exception::NoNight);
    }
}
