//! Tiny visit candles shared by AppKit, Direct2D and the live GPUI preview.
//! Each horizontal slot keeps its identity through feed outages. Quantize
//! once in logical pixels so sub-pixel moves do not invalidate the image.

use std::sync::Arc;

use crate::{
    format::{self, Direction},
    model::{Model, WatchScale},
    tape::Since,
};

pub const HEIGHT: f32 = 17.;
const AXIS: f32 = 8.;
const LIMIT: i8 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Candle {
    Unavailable,
    Waiting,
    Observed { low: i8, high: i8, close: i8 },
}

fn quantize(pct: f64, limit: f64) -> i8 {
    if pct == 0. {
        return 0;
    }
    // Prices such as 10.01 with a 10.00 reference are exactly at the
    // 0.1% tick. Allow for the subtraction of two binary floats.
    let level = if pct.abs() > limit + 200. * f64::EPSILON {
        LIMIT + 1
    } else {
        ((pct.abs() / limit * f64::from(LIMIT)).round() as i8).max(1)
    };
    if pct < 0. { -level } else { level }
}

impl Candle {
    fn compare(mark: Since, price: f64, limit: f64) -> Option<(Self, f64)> {
        let change = |v| format::change_pct(v, mark.start.price);
        let close = change(price)?;
        // A fund has publication endpoints only. Its track never accumulates
        // intraday highs or lows, so these reduce to the two endpoints.
        let low = change(mark.low.price)?.min(close);
        let high = change(mark.high.price)?.max(close);
        Some((
            Self::Observed {
                low: quantize(low, limit),
                close: quantize(close, limit),
                high: quantize(high, limit),
            },
            if -low > high { low } else { high },
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wicks {
    slots: Arc<[(String, Candle)]>,
    pub spoken: Arc<str>,
}

pub struct Stroke {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub direction: Direction,
    pub opacity: f32,
}

impl Wicks {
    pub fn read(model: &Model) -> Option<Self> {
        let scale = model.settings.watch_scale?;
        let list = &model.settings.watchlist;
        if list.is_empty() {
            return None;
        }
        let mut slots = Vec::with_capacity(list.len());
        let mut peak: Option<(usize, f64)> = None;
        let mut seen = 0;
        for (i, item) in list.iter().enumerate() {
            let id = item.id();
            let candle = match model.current_quote(item, &id) {
                None => Candle::Unavailable,
                Some(q) => match model.tape.since(&id).filter(|m| m.observed) {
                    None => Candle::Waiting,
                    Some(mark) => Candle::compare(mark, q.last, scale.limit()).map_or(
                        Candle::Unavailable,
                        |(shape, excursion)| {
                            seen += 1;
                            if excursion.abs() > peak.map_or(0., |(_, pct)| pct.abs()) {
                                peak = Some((i, excursion));
                            }
                            shape
                        },
                    ),
                },
            };
            slots.push((id, candle));
        }
        let spoken = Self::describe(model, scale, seen, peak);
        Some(Self { slots: slots.into(), spoken: spoken.into() })
    }

    fn describe(
        model: &Model,
        scale: WatchScale,
        seen: usize,
        peak: Option<(usize, f64)>,
    ) -> String {
        let Some(at) = model.tape.last_look() else {
            return t!("tray.wickStart").to_owned();
        };
        let start = at as f64 / 1_000.;
        let list = &model.settings.watchlist;
        let mut text = t!(
            "tray.wickView",
            time = format::range(start, start),
            seen = seen,
            total = list.len(),
            scale = scale.label()
        );
        if let Some((i, pct)) = peak {
            text.push_str(" · ");
            text.push_str(&t!(
                "tray.wickPeak",
                name = list[i].compact_label(list),
                pct = format::measured_pct(pct)
            ));
        }
        text
    }

    fn step(&self) -> f32 {
        match self.slots.len() {
            1..=9 => 9.,
            10..=13 => 7.,
            14..=18 => 5.,
            19..=22 => 4.,
            _ => 3.,
        }
    }

    pub fn width(&self) -> f32 {
        self.step() * self.slots.len() as f32
    }

    /// Coordinates are local to the strip, independent of taskbar DPI.
    pub fn hit(&self, x: f32) -> Option<String> {
        if !(0. ..self.width()).contains(&x) {
            return None;
        }
        self.slots.get((x / self.step()) as usize).map(|(id, _)| id.clone())
    }

    /// Integer-edged rectangles in a top-left coordinate system. The caps
    /// outside ±7 distinguish clipped excursions from on-scale moves.
    pub fn paint(&self, mut draw: impl FnMut(Stroke)) {
        let step = self.step();
        let body = match step as u8 {
            3..=4 => 2.,
            5..=7 => 3.,
            _ => 5.,
        };
        for (i, (_, candle)) in self.slots.iter().enumerate() {
            let x = step * i as f32;
            let mut mark = |w: f32, y: f32, h: f32, direction, opacity| {
                draw(Stroke { x: x + ((step - w) / 2.).floor(), y, w, h, direction, opacity });
            };
            use Direction::*;
            match *candle {
                Candle::Waiting => mark(1., AXIS, 1., Flat, 0.48),
                Candle::Unavailable => {
                    mark(1., AXIS - 2., 1., Flat, 0.44);
                    mark(1., AXIS + 2., 1., Flat, 0.44);
                }
                Candle::Observed { low, high, close } => {
                    for (edge, sign, color) in [(high, 1., Up), (low, -1., Down)] {
                        let n = f32::from(edge.abs().min(LIMIT));
                        if n > 0. {
                            let y = if sign > 0. { AXIS - n } else { AXIS + 1. };
                            mark(1., y, n, color, 0.85);
                        }
                        if edge.abs() > LIMIT {
                            mark(body, AXIS - sign * AXIS, 1., Flat, 1.);
                        }
                    }
                    if close == 0 {
                        mark(body, AXIS, 1., Flat, 1.);
                    } else {
                        let n = f32::from(close.abs().min(LIMIT));
                        let (y, direction) =
                            if close > 0 { (AXIS - n, Up) } else { (AXIS + 1., Down) };
                        mark(body, AXIS, 1., Flat, 0.42);
                        mark(body, y, n, direction, 1.);
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bar::preview,
        market::{self, ProviderId},
        model::{MAX_INSTRUMENTS, Quote, Settings, Shared, Status},
        portfolio,
    };

    #[test]
    fn exactly_on_the_last_tick_is_not_overflow() {
        for scale in WatchScale::CHOICES.into_iter().flatten() {
            let limit = scale.limit();
            for price in [0.000123, 10., 123.45, 77_234.56] {
                for sign in [-1., 1.] {
                    let end = price * (1. + sign * limit / 100.);
                    let pct = format::change_pct(end, price).unwrap();
                    assert_eq!(quantize(pct, limit), sign as i8 * 7);
                    assert_eq!(quantize(pct + sign * 1e-9, limit), sign as i8 * 8);
                }
            }
        }
    }

    #[test]
    fn old_profiles_do_not_gain_the_strip() {
        let settings: Settings = serde_json::from_str(r#"{"showSymbol":false}"#).unwrap();
        assert_eq!(settings.watch_scale, None);
        assert!(!settings.show_symbol);
        assert!(serde_json::to_value(&settings).unwrap().get("watchScale").is_none());
        for option in WatchScale::CHOICES {
            let s = Settings { watch_scale: option, ..settings.clone() };
            assert_eq!(
                serde_json::from_value::<Settings>(serde_json::to_value(&s).unwrap()).unwrap(),
                s
            );
        }
    }

    #[test]
    fn waiting_repeat_excursion_reconnect_and_reorder() {
        let mut settings = Settings { watch_scale: Some(WatchScale::Half), ..Default::default() };
        settings.watchlist[0].pinned = false;
        let (shared, _) =
            Shared::new(settings, Default::default(), Default::default(), Default::default());
        let mut m = shared.model();
        let feed = ProviderId::Binance;
        let instrument = m.settings.watchlist[0].id();
        m.feeds.entry(feed).or_default().status = Status::Live;
        let quote = |m: &mut Model, last| {
            market::record_quote(
                m,
                instrument.clone(),
                Quote { last, open: 88., ..Default::default() },
                None,
            )
        };
        let shape = |m: &Model| Wicks::read(m).unwrap().slots[0].1;
        assert_eq!(shape(&m), Candle::Unavailable);
        assert!(quote(&mut m, 100.));
        assert_eq!(shape(&m), Candle::Waiting);
        m.mark_look(portfolio::now_ms() as u64);
        assert_eq!(shape(&m), Candle::Waiting);
        assert!(quote(&mut m, 100.), "first repeat changes one dot to a line");
        assert!(!quote(&mut m, 100.), "no continuing wake ups");
        assert_eq!(shape(&m), Candle::Observed { low: 0, high: 0, close: 0 });
        for last in [101., 99.75, 100.000_000_01] {
            assert!(quote(&mut m, last));
        }
        let candle = Candle::Observed { low: -4, high: 8, close: 1 };
        assert_eq!(shape(&m), candle);
        let ticker = preview(&m).unwrap();
        assert!(ticker.price.is_empty() && ticker.glyph().is_none());
        let label = ticker.spoken();
        assert!(
            label.contains("BTC") && label.contains("1/3") && label.contains("+1.00%"),
            "{label}"
        );
        m.feeds.get_mut(&feed).unwrap().stale = true;
        assert_eq!(shape(&m), Candle::Unavailable);
        assert!(!preview(&m).unwrap().spoken().contains("BTC"));
        m.feeds.get_mut(&feed).unwrap().stale = false;
        m.settings.watchlist.swap(0, 2);
        shared.publish_instruments(&mut m);
        let strip = Wicks::read(&m).unwrap();
        assert_eq!(strip.slots[2].1, candle);
        assert_eq!(strip.hit(strip.width() - 0.5), Some(instrument));
        m.settings.watch_scale = None;
        assert!(preview(&m).is_none());
    }

    #[test]
    fn identical_fund_polls_wait_and_a_new_nav_has_only_its_endpoints() {
        let source = ProviderId::Eastmoney;
        let settings = Settings {
            watch_scale: Some(WatchScale::One),
            watchlist: vec![source.provider().bare("150.110022").unwrap()],
            ..Default::default()
        };
        let (shared, _) =
            Shared::new(settings, Default::default(), Default::default(), Default::default());
        let mut m = shared.model();
        m.feeds.entry(source).or_default().status = Status::Live;
        let id = m.settings.watchlist[0].id();
        let quote = |m: &mut Model, day, last| {
            market::record_quote(m, id.clone(), Quote { last, ..Default::default() }, Some(day))
        };
        assert!(quote(&mut m, 1., 100.));
        m.mark_look(portfolio::now_ms() as u64);
        assert!(!quote(&mut m, 1., 100.));
        assert_eq!(Wicks::read(&m).unwrap().slots[0].1, Candle::Waiting);
        assert!(quote(&mut m, 2., 100.));
        assert_eq!(
            Wicks::read(&m).unwrap().slots[0].1,
            Candle::Observed { low: 0, high: 0, close: 0 }
        );
        assert!(quote(&mut m, 2., 98.));
        assert!(quote(&mut m, 3., 101.));
        assert_eq!(
            Wicks::read(&m).unwrap().slots[0].1,
            Candle::Observed { low: 0, high: 7, close: 7 }
        );
    }

    #[test]
    fn every_size_keeps_extremes_visible_and_taps_aligned_at_fractional_dpi() {
        for n in 1..=MAX_INSTRUMENTS {
            let strip = Wicks {
                spoken: "".into(),
                slots: (0..n)
                    .map(|i| {
                        (
                            i.to_string(),
                            Candle::Observed { low: -8, high: 8, close: (i % 17) as i8 - 8 },
                        )
                    })
                    .collect(),
            };
            assert!(strip.width() <= 91.);
            assert!(strip.hit(-0.001).is_none() && strip.hit(strip.width()).is_none());
            let mut caps = 0;
            strip.paint(|s| {
                assert!(s.h >= 1. && s.w >= 1.);
                assert!(s.y >= 0. && s.y + s.h <= HEIGHT);
                assert!(s.x >= 0. && s.x + s.w <= strip.width());
                if s.y == 0. || s.y == HEIGHT - 1. {
                    caps += 1;
                }
                let expected = strip.hit(s.x);
                for dpi in [1., 1.25, 1.5, 1.75, 2., 3.] {
                    let left = (s.x * dpi).round() as usize;
                    let right = ((s.x + s.w) * dpi).round() as usize;
                    for x in left..right {
                        assert_eq!(strip.hit((x as f32 + 0.5) / dpi), expected, "n={n} dpi={dpi}");
                    }
                }
            });
            assert_eq!(caps, 2 * n);
        }
    }
}
