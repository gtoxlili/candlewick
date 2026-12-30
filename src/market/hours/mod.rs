//! Exchange schedules in UTC seconds. A planned session is independent of
//! whether a provider is online, a symbol is halted or a print is current.
//! There is no pricing, credential or network dependency in this module.
mod axis;
pub use axis::{Axis, Zone};
mod dates;
mod daylight;
mod exception;
pub use daylight::Sun;
pub use exception::Exception;

use super::{AssetClass, ProviderId, clock::Market};
use crate::{
    calendar::{Civil, civil, days_from_civil},
    model::Instrument,
};

pub const DAY: i64 = 86_400;
pub const MINUTE: i64 = 60;

/// Closing-price trading common to mainland A shares and ETFs.
pub(crate) fn fixed_price_since(day: i64) -> bool {
    day >= days_from_civil(2026, 7, 6)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Venue {
    Mainland,
    HongKong,
    Gold,
    NewYork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Normal,
    Short,
    NoNight,
    NightUnknown,
    Weekend,
    Holiday,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Opening,
    Morning,
    Afternoon,
    Closing,
    Fixed,
    Core,
    GoldDay,
    GoldNight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Band {
    pub phase: Phase,
    pub start: i64,
    /// The latest scheduled end. Hong Kong's closing match can be earlier.
    pub end: i64,
    pub random_end: bool,
}

impl Band {
    pub fn contains(self, utc: i64) -> bool {
        (self.start..self.end).contains(&utc)
    }
    pub fn uncertain(self, utc: i64) -> bool {
        self.random_end && self.contains(utc) && utc >= self.end - 120
    }
}

pub struct Schedule {
    pub day: Day,
    pub bands: Vec<Band>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Session(Band),
    Break,
    Outside,
    Holiday,
    Weekend,
    Unknown,
}

pub struct Reading {
    pub day: Day,
    pub state: State,
    pub next: Option<Band>,
}

impl Reading {
    pub fn label(&self, v: Venue, utc: i64) -> &'static str {
        if self.state != State::Outside {
            return self.state.name(utc);
        }
        let same_day = self.next.filter(|b| v.date(b.start) == v.date(utc));
        match same_day.map(|b| b.phase) {
            Some(Phase::GoldNight) => t!("hours.untilNight"),
            Some(Phase::Morning | Phase::Fixed) => t!("hours.outside"),
            Some(_) => t!("hours.before"),
            None => t!("hours.after"),
        }
    }
    pub fn change(&self) -> Option<i64> {
        match self.state {
            State::Session(b) => Some(b.end),
            _ => self.next.map(|b| b.start),
        }
    }
}

impl Venue {
    pub const ALL: [Self; 4] = [Self::Mainland, Self::HongKong, Self::Gold, Self::NewYork];

    pub fn for_item(item: &Instrument) -> Option<Self> {
        match item.provider {
            ProviderId::Longbridge => match super::longbridge::market_of(&item.symbol)? {
                Market::Us => Some(Self::NewYork),
                Market::Hk => Some(Self::HongKong),
                Market::Cn => Some(Self::Mainland),
            },
            ProviderId::Ths => Some(Self::Mainland),
            ProviderId::Eastmoney if item.metadata().asset_class == AssetClass::Gold => {
                Some(Self::Gold)
            }
            // A fund reports its own NAV. An exchange clock would imply
            // that a new NAV should arrive at the end of a stock session.
            _ => None,
        }
    }

    pub fn zone(self) -> Market {
        match self {
            Self::Mainland | Self::Gold => Market::Cn,
            Self::HongKong => Market::Hk,
            Self::NewYork => Market::Us,
        }
    }

    pub fn local(self, utc: i64) -> Civil {
        self.zone().local(utc)
    }

    pub fn date(self, utc: i64) -> i64 {
        (utc + self.zone().utc_offset(utc)).div_euclid(DAY)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Mainland => t!("hours.mainland"),
            Self::HongKong => t!("hours.hk"),
            Self::NewYork => t!("hours.ny"),
            Self::Gold => t!("hours.gold"),
        }
    }

    pub fn schedule(self, date: i64) -> Schedule {
        let day = dates::schedule(self, date);
        if matches!(day, Day::Unknown | Day::Weekend | Day::Holiday) {
            return Schedule { day, bands: Vec::new() };
        }
        // US core trading only takes place on weekdays. The offset at
        // noon is therefore also the offset of both core boundaries.
        let base = date * DAY - self.zone().utc_offset(date * DAY + 12 * 3600);
        let mut bands = Vec::with_capacity(5);
        let mut add = |phase: Phase, start: i64, end: i64| {
            let time = |hhmm: i64| base + (hhmm / 100) * 3600 + (hhmm % 100) * MINUTE;
            bands.push(Band {
                phase,
                start: time(start),
                end: time(end),
                random_end: self == Self::HongKong && phase == Phase::Closing,
            });
        };
        use Phase::*;
        match self {
            Self::Mainland => {
                add(Opening, 915, 925);
                add(Morning, 930, 1130);
                add(Afternoon, 1300, 1457);
                add(Closing, 1457, 1500);
                // Common window for A shares and ETFs. Prior board-specific
                // extensions are deliberately outside this shared schedule.
                if fixed_price_since(date) {
                    add(Fixed, 1505, 1530);
                }
            }
            Self::HongKong => {
                add(Opening, 900, 930);
                add(Morning, 930, 1200);
                if day == Day::Short {
                    add(Closing, 1200, 1210);
                } else {
                    add(Afternoon, 1300, 1600);
                    add(Closing, 1600, 1610);
                }
            }
            Self::NewYork => add(Core, 930, if day == Day::Short { 1300 } else { 1600 }),
            Self::Gold => {
                add(GoldDay, 900, 1530);
                if day == Day::Normal {
                    // Starts in this civil day, ends at 02:30 the next
                    // morning, including the Friday into Saturday session.
                    add(GoldNight, 2000, 2630);
                }
            }
        }
        Schedule { day, bands }
    }

    /// All bands intersecting a continuous span. Keep their actual
    /// endpoints, including the previous evening in Shanghai.
    pub fn between(self, from: i64, to: i64) -> Vec<Band> {
        if to <= from {
            return Vec::new();
        }
        (self.date(from) - 1..=self.date(to - 1))
            .flat_map(|d| self.schedule(d).bands)
            .filter(|b| b.start < to && b.end > from)
            .collect()
    }

    pub fn at(self, utc: i64) -> Reading {
        let date = self.date(utc);
        let Schedule { day, bands } = self.schedule(date);
        let prior = if self == Self::Gold && self.local(utc).hour < 3 {
            self.schedule(date - 1).bands.into_iter().find(|b| b.contains(utc))
        } else {
            None
        };
        let open = prior.or_else(|| bands.iter().find(|b| b.contains(utc)).copied());
        let state = if let Some(b) = open {
            State::Session(b)
        } else {
            match day {
                Day::Holiday => State::Holiday,
                Day::Weekend => State::Weekend,
                Day::Unknown => State::Unknown,
                Day::NightUnknown if self.local(utc).hour >= 20 => State::Unknown,
                _ if bands.windows(2).any(|pair| {
                    pair[0].phase == Phase::Morning && utc >= pair[0].end && utc < pair[1].start
                }) =>
                {
                    State::Break
                }
                _ => State::Outside,
            }
        };
        let next = bands.into_iter().find(|b| b.start > utc).or_else(|| {
            if matches!(day, Day::Unknown | Day::NightUnknown) {
                return None;
            }
            for delta in 1..=16 {
                let next = self.schedule(date + delta);
                if next.day == Day::Unknown {
                    return None;
                }
                if let Some(start) = next.bands.first() {
                    return Some(*start);
                }
            }
            None
        });
        Reading { day, state, next }
    }

    /// Default to the next scheduled change when not coming from the
    /// context of a particular market.
    pub fn next(utc: i64) -> Self {
        Self::ALL.into_iter().min_by_key(|v| v.at(utc).change().unwrap_or(i64::MAX)).unwrap()
    }
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Self::Opening => t!("hours.pre"),
            Self::Morning => t!("hours.morning"),
            Self::Afternoon => t!("hours.afternoon"),
            Self::Closing => t!("hours.close"),
            Self::Fixed => t!("hours.fixed"),
            Self::Core => t!("hours.core"),
            Self::GoldDay => t!("hours.daytime"),
            Self::GoldNight => t!("hours.night"),
        }
    }
}

impl State {
    pub fn name(self, utc: i64) -> &'static str {
        match self {
            Self::Session(b) if b.uncertain(utc) => t!("hours.match"),
            Self::Session(b) => b.phase.name(),
            Self::Break => t!("hours.break"),
            Self::Outside => t!("hours.outside"),
            Self::Holiday => t!("hours.holiday"),
            Self::Weekend => t!("hours.weekend"),
            Self::Unknown => t!("hours.unknown"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Venue::*;

    fn at(date: i64, h: i64, m: i64) -> i64 {
        days_from_civil(date / 10000, ((date / 100) % 100) as u32, (date % 100) as u32) * DAY
            + h * 3600
            + m * 60
    }

    #[test]
    fn no_lunch_or_half_day_is_shared_by_assumption() {
        let noon = at(20261231, 4, 0);
        assert_eq!(Mainland.at(noon).state, State::Break);
        assert_eq!(HongKong.at(noon).day, Day::Short);
        assert_eq!(Gold.at(noon).day, Day::NoNight);
        assert!(matches!(Gold.at(noon).state,State::Session(b) if b.phase==Phase::GoldDay));
        let State::Session(cas) = HongKong.at(noon).state else { panic!("HK close") };
        assert_eq!(cas.phase, Phase::Closing);
        assert!(cas.uncertain(noon + 8 * 60));
        assert!(!cas.uncertain(noon + 7 * 60));
        assert_eq!(HongKong.at(noon + 10 * 60).state, State::Outside);
        assert_eq!(Gold.at(at(20261231, 13, 0)).next.unwrap().start, at(20270104, 1, 0));
        assert_eq!(HongKong.at(at(20270205, 5, 0)).next.unwrap().start, at(20270210, 1, 0));
        assert_eq!(Mainland.at(at(20270205, 5, 0)).next.unwrap().start, at(20270215, 1, 15));
        assert_eq!(Mainland.at(at(20270214, 5, 0)).state, State::Weekend);
    }

    #[test]
    fn new_york_core_tracks_dst_and_early_closes() {
        for (date, hour) in [(20270312, 14), (20270315, 13), (20271105, 13), (20271108, 14)] {
            let opening = at(date, hour, 30);
            assert_eq!(NewYork.at(opening - 1).state, State::Outside);
            assert_eq!(NewYork.at(opening - 1).next.unwrap().start, opening);
            let State::Session(b) = NewYork.at(opening).state else { panic!() };
            assert_eq!(b.end - b.start, 390 * 60);
            assert_eq!(NewYork.local(opening).hour, 9);
        }
        assert_eq!(NewYork.at(at(20271125, 16, 0)).state, State::Holiday);
        assert_eq!(NewYork.at(at(20271126, 16, 0)).change(), Some(at(20271126, 18, 0)));
        assert_eq!(NewYork.at(at(20271126, 18, 0)).state, State::Outside);
        assert_eq!(NewYork.at(at(20271224, 18, 0)).state, State::Holiday);
    }

    #[test]
    fn shanghai_nights_cross_the_weekend_and_stop_before_statutory_holidays() {
        let friday = at(20270108, 12, 0);
        let saturday = at(20270108, 18, 29);
        let State::Session(night) = Gold.at(saturday).state else { panic!() };
        assert_eq!(night.start, friday);
        assert_eq!(night.phase, Phase::GoldNight);
        assert_eq!(night.end, saturday + 60);
        assert_eq!(Gold.at(saturday + 60).state, State::Weekend);
        assert_eq!(Gold.at(saturday).next.unwrap().start, at(20270111, 1, 0));
        for date in [20260213, 20260403, 20261231, 20270204, 20270402, 20270430, 20270930] {
            assert_eq!(Gold.at(at(date, 13, 0)).state, State::Outside);
        }
    }

    #[test]
    fn coverage_is_explicit_and_bands_never_overlap() {
        for venue in Venue::ALL {
            for year in 2026..=venue.announced_through() {
                let mut last = 0;
                let mut count = 0;
                for day in days_from_civil(year, 1, 1)..days_from_civil(year + 1, 1, 1) {
                    let Schedule { day: kind, bands } = venue.schedule(day);
                    assert_ne!(kind, Day::Unknown);
                    count += usize::from(!bands.is_empty());
                    for b in bands {
                        assert!(b.start >= last && b.end > b.start);
                        last = b.end;
                        assert_eq!(venue.at(b.start).state, State::Session(b));
                        assert_eq!(venue.at(b.end - 1).state, State::Session(b));
                        assert!(venue.between(b.start, b.end).contains(&b));
                    }
                }
                assert!((238..=254).contains(&count));
            }
        }
        for venue in Venue::ALL {
            let outside = days_from_civil(venue.announced_through() + 1, 1, 4) * DAY;
            let reading = venue.at(outside);
            assert_eq!(reading.state, State::Unknown);
            assert!(reading.next.is_none());
        }
    }

    #[test]
    fn a_later_new_york_circular_never_extends_an_asian_calendar() {
        use Venue::*;
        for d in [20280703, 20290703] {
            assert_eq!(NewYork.at(at(d, 16, 59)).change(), Some(at(d, 17, 0)));
            assert_eq!(NewYork.at(at(d, 17, 0)).state, State::Outside);
            assert_eq!(NewYork.at(at(d + 1, 15, 0)).state, State::Holiday);
            assert!(matches!(NewYork.at(at(d + 2, 15, 0)).state, State::Session(_)));
            assert_eq!(Mainland.at(at(d, 4, 0)).state, State::Unknown);
            assert_eq!(Gold.at(at(d, 14, 0)).state, State::Unknown);
            assert_eq!(HongKong.at(at(d, 2, 0)).state, State::Unknown);
        }
        assert!(matches!(NewYork.at(at(20280103, 15, 0)).state, State::Session(_)));
        assert_eq!(NewYork.at(at(20291224, 17, 30)).change(), Some(at(20291224, 18, 0)));
    }

    #[test]
    fn the_city_light_is_local_to_the_venue() {
        for city in Venue::ALL {
            let noon = at(20270621, if city == NewYork { 17 } else { 4 }, 0);
            let day = Sun::at(city, noon);
            assert!(day.elevation.to_degrees() > 69.);
            assert!(Sun::at(city, noon + 43200).elevation < 0.);
            for hour in -12..=12 {
                let sun = Sun::at(city, noon + hour * 3600);
                assert!(
                    (sun.elevation.sin().powi(2) + sun.east.powi(2) + sun.north.powi(2) - 1.).abs()
                        < 1e-5
                );
            }
        }
    }
}
