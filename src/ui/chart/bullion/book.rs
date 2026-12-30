use super::*;
use crate::market::gold::{Minute, Session};
use candlewick_prism::bullion::{Book, Layer, Point};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cursor {
    pub row: usize,
    pub day: bool,
    pub minute: u16,
}

#[derive(Default)]
pub(super) struct Pair(pub [Option<Session>; 2]);

impl Pair {
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = (bool, Minute)> + '_ {
        self.0.iter().flatten().flat_map(|s| s.minutes.iter().map(|&m| (!s.night, m)))
    }
    pub fn at(&self, c: Cursor) -> Option<Minute> {
        let s = self.0[c.day as usize].as_ref()?;
        s.minutes.binary_search_by_key(&c.minute, |m| m.offset).ok().map(|i| s.minutes[i])
    }
    pub fn instant(&self, c: Cursor) -> Option<i64> {
        Some(self.0[c.day as usize].as_ref()?.start + i64::from(c.minute) * 60)
    }
    pub fn largest(&self, row: usize, what: &str) -> Option<Cursor> {
        let key = |m: Minute| match what {
            "h" => m.price,
            "l" => -m.price,
            _ => m.turnover,
        };
        let (day, minute) = self.entries().max_by(|(_, a), (_, b)| key(*a).total_cmp(&key(*b)))?;
        Some(Cursor { row, day, minute: minute.offset })
    }
    pub fn last(&self, row: usize) -> Cursor {
        self.entries().next_back().map_or_else(
            || {
                let day = self.0[1].is_some();
                let m = self.0[day as usize].as_ref().map_or(0, |s| s.through);
                Cursor { row, day, minute: m }
            },
            |(day, m)| Cursor { row, day, minute: m.offset },
        )
    }
}

pub(super) struct Table {
    pub rows: Vec<Pair>,
    pub view: Arc<Book>,
    pub updated: i64,
    pub range: (f64, f64),
    pub maximum: f64,
    pub detail: Vec<(f64, f64)>,
}

/// Four exact steps, never tinier than the 0.01 tick. Keep enough
/// space beyond the highest and lowest marks for both ends to read.
fn limits(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let (lo, hi) =
        values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if !lo.is_finite() {
        return (0., 1.);
    }
    let step = ((hi - lo) / 4.).max(0.01);
    let decade = 10_f64.powf(step.log10().floor());
    for factor in [1., 1.25, 1.5, 2., 2.5, 3., 4., 5., 6., 8., 10., 12.5, 15., 20.] {
        let tick = (decade * factor * 100.).ceil() / 100.;
        let mid = (((lo + hi) * 0.5) / tick).round() * tick;
        let low = (mid - 2. * tick).max(0.);
        let high = low + 4. * tick;
        if lo - low > tick * 0.19 && high - hi > tick * 0.18 {
            return (low, high);
        }
    }
    ((lo * 0.99).max(0.), hi * 1.01)
}

impl Table {
    pub fn new(record: Record) -> Self {
        let mut rows = Vec::<Pair>::new();
        for session in record.sessions {
            let side = usize::from(!session.night);
            if session.night || rows.last().is_none_or(|p| p.0[1].is_some()) {
                rows.push(Pair::default());
            }
            rows.last_mut().unwrap().0[side] = Some(session);
        }
        let all = || rows.iter().flat_map(Pair::entries).map(|(_, m)| m);
        let maximum = all().map(|m| m.turnover).fold(0_f64, f64::max);
        let (low, high) = limits(all().map(|m| m.price));
        let detail: Vec<_> =
            rows.iter().map(|pair| limits(pair.entries().map(|(_, m)| m.price))).collect();
        let layers = rows
            .iter()
            .zip(detail.iter().copied())
            .map(|(pair, (a, b))| Layer {
                points: pair
                    .entries()
                    .map(|(day, m)| Point {
                        day,
                        minute: m.offset,
                        level: ((m.price - low) / (high - low)) as f32,
                        detail: ((m.price - a) / (b - a)) as f32,
                        mass: (m.turnover / maximum).sqrt() as f32,
                    })
                    .collect(),
                ends: std::array::from_fn(|j| pair.0[j].as_ref().map(|s| s.through)),
            })
            .collect();
        Self {
            rows,
            updated: record.updated,
            view: Arc::new(Book { layers }),
            range: (low, high),
            detail,
            maximum,
        }
    }

    pub fn tip(&self, plane: Plane, c: Cursor) -> Option<(f32, f32)> {
        let m = self.rows[c.row].at(c)?;
        let (low, high) = self.range;
        let (a, b) = self.detail[c.row];
        Some(plane.tip(Point {
            day: c.day,
            minute: c.minute,
            level: ((m.price - low) / (high - low)) as f32,
            detail: ((m.price - a) / (b - a)) as f32,
            mass: 0.,
        }))
    }
    pub fn step(&self, c: Cursor, ahead: bool) -> Option<Cursor> {
        let mut entries = self.rows[c.row].entries();
        let at = (c.day, c.minute);
        let (day, m) = if ahead {
            entries.find(|(day, m)| (*day, m.offset) > at)
        } else {
            entries.rfind(|(day, m)| (*day, m.offset) < at)
        }?;
        Some(Cursor { row: c.row, day, minute: m.offset })
    }
    /// Prefer a printed price sitting directly under the pointer. In
    /// between readings, the nearest floor selects the session. Keep
    /// the minute exact even when there was no trade.
    pub fn find(&self, size: (f32, f32), pose: Pose, x: f32, y: f32) -> Cursor {
        let mut cursor = self.rows[pose.selected].last(pose.selected);
        let mut best = f32::INFINITY;
        let n = self.rows.len();
        for (row, pair) in self.rows.iter().enumerate() {
            let plane = Plane::new(size, n, row, pose);
            if plane.alpha < 0.2 {
                continue;
            }
            let mut c = if let Some((day, minute)) = plane.pick(x) {
                Cursor { row, day, minute }
            } else {
                pair.last(row)
            };
            let base = plane.floor;
            let mut distance = (base - y - plane.rise * 0.17).abs();
            if plane.pick(x).is_some() && pose.elevation > 0.2 {
                for m in c.minute.saturating_sub(1)..=(c.minute + 1).min(390) {
                    let test = Cursor { minute: m, ..c };
                    if let Some((tx, ty)) = self.tip(plane, test) {
                        let d = (tx - x).hypot(ty - y);
                        if d <= 4. && d - 12. < distance {
                            distance = d - 12.;
                            c = test;
                        }
                    }
                }
            }
            if distance < best {
                best = distance;
                cursor = c;
            }
        }
        cursor
    }
}
impl Cursor {
    pub fn hhmm(self) -> String {
        let minutes = ((if self.day { 9 } else { 20 }) * 60 + self.minute) % 1440;
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }
}

impl Table {
    /// A common elapsed minute measured from the same session opening.
    /// Never compare the partial last minute to four finished ones.
    pub fn cutoff(&self, mut c: Cursor) -> Cursor {
        if self.rows[c.row].instant(c).is_some_and(|t| t > self.updated && t <= self.updated + 60) {
            c.minute = c.minute.saturating_sub(1);
        }
        c
    }
    pub fn cumulative(&self, c: Cursor) -> Option<f64> {
        let s = self.rows.get(c.row)?.0[c.day as usize].as_ref()?;
        if c.minute == 0
            || c.minute > s.complete
            || self.updated < s.start + i64::from(c.minute) * 60
        {
            return None;
        }
        Some(s.minutes.iter().take_while(|m| m.offset <= c.minute).map(|m| m.turnover).sum())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::gold::specimen;

    #[test]
    fn value_and_time_are_recoverable_in_every_pose_and_forming_minute_is_excluded() {
        let t = Table::new(specimen());
        assert_eq!(t.rows.len(), 5);
        let friday = &t.rows[2];
        let first = friday.0[0].as_ref().unwrap().start;
        let next = friday.0[1].as_ref().unwrap().start;
        assert_eq!(next - first, 61 * 3600);
        for i in 0..5 {
            let g = &t.view.layers[i];
            for phase in 0..=10 {
                let s = phase as f32 * 0.1;
                let pose = Pose { selected: i, elevation: 1., isolate: s, compare: None };
                let p = Plane::new((787., 352.), t.rows.len(), i, pose);
                for (&a, (day, m)) in g.points.iter().zip(t.rows[i].entries()) {
                    let c = Cursor { row: i, day, minute: m.offset };
                    let (x, y) = p.tip(a);
                    assert_eq!(p.pick(x), Some((day, m.offset)));
                    assert_eq!(t.tip(p, c), Some((x, y)));
                    assert!(y <= p.floor && y > 0.);
                    let mass = f64::from(a.mass);
                    assert!((mass * mass * t.maximum / m.turnover - 1.).abs() < 1e-6);
                    if phase == 10 || phase == 0 {
                        let v = (p.floor - y) / p.rise;
                        let (lo, hi) = if phase == 10 { t.detail[i] } else { t.range };
                        let price = lo + f64::from(v) * (hi - lo);
                        assert!((price - m.price).abs() < 0.00001);
                    }
                }
            }
        }
        let current = Cursor { row: 4, day: false, minute: 108 };
        let through = t.cutoff(current);
        assert_eq!(through.minute, 107);
        assert_eq!(through.hhmm(), "21:47");
        assert_eq!(t.cumulative(current), None);
        assert_eq!(t.cumulative(Cursor { day: true, ..through }), None);
        let sum =
            t.rows[4].entries().filter(|(_, m)| m.offset <= 107).map(|(_, m)| m.turnover).sum();
        assert_eq!(t.cumulative(through), Some(sum));
    }

    #[test]
    fn zero_turnover_differs_from_missing_history() {
        let mut data = specimen();
        let s = &mut data.sessions[0];
        s.complete = 45;
        s.minutes.clear();
        let t = Table::new(data);
        let mark = Cursor { minute: 45, ..Default::default() };
        assert_eq!(t.cumulative(mark), Some(0.));
        assert_eq!(t.cumulative(Cursor { minute: 46, ..mark }), None);
        assert_eq!(t.rows[0].at(mark), None);
    }
}
