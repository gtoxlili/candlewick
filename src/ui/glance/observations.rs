//! Direct hits on brief excursions pick the recorded quote, even when
//! the closing sample of that slot has already returned to its baseline.
use super::*;
use crate::tape::{Sample, Since};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Cursor {
    pub at: u64,
    pub exact: Option<Sample>,
}

impl Cursor {
    pub fn time(at: u64) -> Self {
        Self { at, exact: None }
    }
    pub fn receipt(s: Sample) -> Self {
        Self { at: s.at, exact: Some(s) }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Scale {
    pub start: u64,
    pub end: u64,
    lo: f64,
    hi: f64,
    brief: [Option<Sample>; 2],
}

impl Scale {
    pub fn new(data: &[Sample], now: u64, since: Option<Since>, anchor: Option<Sample>) -> Self {
        let start = data[0].at;
        let end = now.max(start + 1);
        let brief = since.map_or([None; 2], |m| {
            [m.low, m.high].map(|s| {
                if s.price == m.start.price || !(start..=end).contains(&s.at) {
                    return None;
                }
                let i = data.partition_point(|v| v.at < s.at);
                if data.get(i).is_some_and(|v| s.at == v.at && s.price == v.price) {
                    return None;
                }
                Some(s)
            })
        });
        let (lo, hi) = data
            .iter()
            .chain(brief.iter().flatten())
            .chain(anchor.iter())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), s| {
                (lo.min(s.price), hi.max(s.price))
            });
        Self { start, end, lo, hi, brief }
    }

    pub fn x(self, at: u64, w: f32) -> f32 {
        3. + (w - 8.) * (at.saturating_sub(self.start) as f32 / (self.end - self.start) as f32)
    }

    pub fn y(self, price: f64, h: f32) -> f32 {
        if self.hi > self.lo {
            4. + (h - 12.) * ((self.hi - price) / (self.hi - self.lo)) as f32
        } else {
            h * 0.45
        }
    }

    pub fn marks(self) -> impl Iterator<Item = Sample> {
        self.brief.into_iter().flatten()
    }

    pub fn pick(self, pos: Point<Pixels>, area: Bounds<Pixels>, data: &[Sample]) -> Cursor {
        let (w, h) = (f32::from(area.size.width), f32::from(area.size.height));
        let x = f32::from(pos.x - area.left());
        let y = f32::from(pos.y - area.top());
        let distance = |s: &Sample| (self.x(s.at, w) - x).hypot(self.y(s.price, h) - y);
        if let Some(mark) = self.marks().min_by(|a, b| distance(a).total_cmp(&distance(b)))
            && distance(&mark) < 7.
        {
            return Cursor::receipt(mark);
        }
        let u = ((x - 3.) / (w - 8.).max(1.)).clamp(0., 1.);
        let at = self.start + (u * (self.end - self.start) as f32).round() as u64;
        Cursor::time(watch::sample_at(data, at).map_or(at, |s| s.at))
    }

    pub fn draw(self, g: &mut optics::Plate, p: Palette) {
        for s in self.marks() {
            let (x, y) = (self.x(s.at, g.w), self.y(s.price, g.h));
            let ink = p.brass;
            // Isolated observations. Never draw an interpolated plunge
            // from adjacent five-second samples or across a break.
            for d in 0..(g.h / 4.) as i32 {
                let dy = 2. + d as f32 * 4.;
                if (dy - y).abs() > 4. {
                    g.fill(x - 0.46, dy, 0.92, 1.8, ink.opacity(0.62));
                }
            }
            g.bloom((x, y), 8., ink.opacity(0.78));
            g.shape([(x - 3.9, y), (x, y - 4.), (x + 3.9, y), (x, y + 4.)], ink);
            g.dot((x, y), 1.45, p.background);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{point, size};

    #[test]
    fn exact_y_disambiguates_receipts_in_the_same_millisecond() {
        let s = |at, price| Sample { at, price, gap: false };
        let data = [s(1000, 100.), s(6000, 100.), s(8100, 100.), s(13100, 101.)];
        let since = Some(Since {
            start: s(1000, 100.),
            nav_date: None,
            low: s(6000, 90.),
            high: s(6000, 115.),
            observed: true,
        });
        let scale = Scale::new(&data, 13100, since, None);
        let bounds = Bounds::new(point(px(10.), px(20.)), size(px(404.), px(48.)));
        for price in [115., 90., 100.] {
            let pos = bounds.origin + point(px(scale.x(6000, 404.)), px(scale.y(price, 48.)));
            let hit = scale.pick(pos, bounds, &data);
            assert_eq!(hit.at, 6000);
            assert_eq!(hit.exact.or_else(|| watch::sample_at(&data, hit.at)).unwrap().price, price);
        }
        assert_eq!(Scale::new(&data[2..], 13100, since, None).marks().count(), 0);
    }
}
