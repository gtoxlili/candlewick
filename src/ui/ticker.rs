//! A price goes straight to its printed value. Only the places that changed
//! catch the light. A new identity, session, or source starts a fresh reading.

use std::ops::Range;

use gpui_kit::{App, HighlightStyle, StyledText, Window};

use super::{mix_color, optics::Reveal, theme::Palette};
use crate::model::Session;

const DURATION: f32 = 390.;
const REFRACTORY: f32 = 850.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Series {
    pub id: u64,
    pub session: Option<Session>,
    pub intraday: bool,
}

#[derive(Default)]
pub struct Ticker {
    series: Option<Series>,
    last: String,
    places: Vec<Range<usize>>,
    start: Option<Reveal>,
}

pub struct Print {
    pub text: StyledText,
    /// Shared clock for the sight line. One is the rest position.
    pub phase: f32,
}

impl Ticker {
    pub fn reset(&mut self) {
        self.series = None;
        self.start = None;
        self.places.clear();
    }

    /// Run in render, once per visible print, so a burst compares the
    /// actual two consecutive readings on screen.
    pub fn show(
        &mut self,
        text: &str,
        series: Option<Series>,
        p: Palette,
        w: &Window,
        cx: &App,
    ) -> Print {
        let label = StyledText::new(text.to_owned());
        if series.is_none() || cx.reduce_motion() {
            self.reset();
        } else if self.series != series {
            self.reset();
            self.series = series;
            text.clone_into(&mut self.last);
        } else if self.last != text {
            changed_places(&self.last, text, &mut self.places);
            text.clone_into(&mut self.last);
            // Fast markets may change the lit digits during a pulse.
            // They cannot restart its clock, or keep it lit indefinitely.
            if !self.places.is_empty() && self.start.is_none_or(|s| s.sample(REFRACTORY, cx) >= 1.)
            {
                self.start = Some(Reveal::start(cx));
            }
        }
        if !self.places.is_empty()
            && let Some(start) = self.start
            && let t = start.phase(DURATION, w, cx)
            && t < 1.
        {
            let fade = ((t - 0.17) / 0.83).max(0.);
            let color = mix_color(p.glow, p.foreground, f64::from(fade * fade * (3. - 2. * fade)));
            let marks =
                self.places.iter().cloned().map(|place| {
                    (place, HighlightStyle { color: Some(color), ..Default::default() })
                });
            return Print { text: label.with_highlights(marks), phase: t };
        }
        Print { text: label, phase: 1. }
    }
}

/// The ASCII formatter groups thousands from the decimal point outwards.
/// Compare by place value including carries and changes in precision.
fn changed_places(before: &str, after: &str, out: &mut Vec<Range<usize>>) {
    out.clear();
    // An exponent change reassigns every digit's place. In that
    // case light the whole print rather than comparing units to tens.
    if before.split_once('e').map(|v| v.1) != after.split_once('e').map(|v| v.1) {
        out.push(0..after.len());
        return;
    }
    let left = before.find('.').unwrap_or(before.len());
    let right = after.find('.').unwrap_or(after.len());
    for (i, digit) in after.bytes().enumerate() {
        if !digit.is_ascii_digit() {
            continue;
        }
        let previous = (i + left).checked_sub(right).and_then(|j| before.as_bytes().get(j));
        if previous.copied().unwrap_or(b'0') == digit {
            continue;
        }
        if let Some(last) = out.last_mut().filter(|range| range.end == i) {
            last.end += 1;
        } else {
            out.push(i..i + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_changed_price_digits_light_up() {
        let mut ranges = Vec::new();
        for (a, b, expected) in [
            ("84,049.95", "84,051.96", "51 6"),
            ("999.99", "1,000.00", "1 000 00"),
            ("10,000", "9,989", "9 989"),
            ("1,010.10", "1,010.1", ""),
            ("0.000123", "0.0001200", "0"),
            ("9.109", "10.10", "10"),
            ("42.4", "42.40", ""),
            ("4,025,129", "4,125,729", "1 7"),
            ("1.23455e-28", "1.23456e-28", "6"),
            ("9.99999e-28", "1.00000e-27", "1.00000e-27"),
        ] {
            changed_places(a, b, &mut ranges);
            assert_eq!(
                ranges.iter().map(|r| &b[r.clone()]).collect::<Vec<_>>().join(" "),
                expected,
                "{a} → {b}"
            );
        }
    }
}
