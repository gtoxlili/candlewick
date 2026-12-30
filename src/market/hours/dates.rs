//! Scheduled exceptions to the regular week, by venue-local civil date.
//! The annual circulars and checks are recorded together in docs/hours.md.
//! A missing year is unknown. Never infer a weekday opening from it.

use super::{Day, Venue};
use crate::calendar::civil;

impl Venue {
    pub fn announced_through(self) -> i64 {
        match self {
            Self::NewYork => 2029,
            Self::Gold | Self::Mainland | Self::HongKong => 2027,
        }
    }
}

pub(super) fn schedule(venue: Venue, day: i64) -> Day {
    let time = civil(day * 86400);
    let date = time.month * 100 + time.day;
    if !(2026..=venue.announced_through()).contains(&time.year) {
        return Day::Unknown;
    }
    if (day + 3).rem_euclid(7) >= 5 {
        return Day::Weekend;
    }
    use Venue::*;
    // Announced statutory closures, not national working-day adjustments.
    let closed = match (venue, time.year) {
        (Mainland | Gold, 2026) => {
            matches!(date,101..=103 | 215..=223 | 404..=406 | 501..=505 | 619..=621 | 925..=927 | 1001..=1007)
        }
        (Mainland | Gold, 2027) => {
            matches!(date,101..=103 | 205..=213 | 403..=405 | 501..=505 | 609 | 915 | 1001..=1007)
        }
        (HongKong, 2026) => matches!(
            date,
            101 | 217..=219 | 403 | 406 | 407 | 501 | 525 | 619 | 701 | 1001 | 1019 | 1225
        ),
        (HongKong, 2027) => matches!(
            date,
            101 | 208 | 209 | 326 | 329 | 405 | 513 | 609 | 701 | 916 | 1001 | 1008 | 1227
        ),
        (NewYork, 2026) => {
            matches!(date, 101 | 119 | 216 | 403 | 525 | 619 | 703 | 907 | 1126 | 1225)
        }
        (NewYork, 2027) => {
            matches!(date, 101 | 118 | 215 | 326 | 531 | 618 | 705 | 906 | 1125 | 1224)
        }
        // NYSE Group's dated circulars agree on July 4. In 2028
        // New Year's Day falls on Saturday with no substitute weekday.
        (NewYork, 2028) => {
            matches!(date, 117 | 221 | 414 | 529 | 619 | 704 | 904 | 1123 | 1225)
        }
        (NewYork, 2029) => {
            matches!(date, 101 | 115 | 219 | 330 | 528 | 619 | 704 | 903 | 1122 | 1225)
        }
        _ => return Day::Unknown,
    };
    if closed {
        return Day::Holiday;
    }
    match (venue, time.year, date) {
        (HongKong, 2026, 216 | 1224 | 1231)
        | (HongKong, 2027, 205 | 1224 | 1231)
        | (NewYork, 2026, 1127 | 1224)
        | (NewYork, 2027, 1126)
        | (NewYork, 2028, 703 | 1124)
        | (NewYork, 2029, 703 | 1123 | 1224) => Day::Short,
        (Gold, 2026, 213 | 403 | 430 | 618 | 924 | 930 | 1231)
        | (Gold, 2027, 204 | 402 | 430 | 608 | 914 | 930) => Day::NoNight,
        // The subsequent year's New Year circular determines that night.
        (Gold, 2027, 1231) => Day::NightUnknown,
        _ => Day::Normal,
    }
}
