//! One optical column per instrument. The illuminated centre runs from
//! zero to the exact signed change, whichever way the outer film folds.
//! In a time selection it opens out into an observed price trace.

mod patch;
mod plane;
mod planes;
mod trace;
pub use trace::{Knot, Tracks};

use super::{Cut, Reading, View, light::*};
use std::{
    f32::consts::{PI, TAU},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub cut: Cut,
    pub reading: Option<Reading>,
    /// 0 holds the asset's uncalibrated cut, 1 the measured membrane.
    /// Identity changes shape, without inventing a return before it arrives.
    pub calibration: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    pub count: usize,
    /// Position of zero and pixels per unit of the relative axis.
    pub zero: f32,
    pub scale: f32,
    pub left: f32,
    pub stride: f32,
}

impl Projection {
    pub fn new(w: f32, h: f32, count: usize, limits: (f32, f32)) -> Self {
        let left = (w * 0.042).clamp(21., 47.);
        let stride = ((w - left * 2.).max(0.) / count.max(1) as f32).min(h * 1.12);
        let (down, up) = limits;
        let scale = h * 0.72 / (up - down).max(0.001);
        let zero = h * 0.14 + scale * up;
        Self { count, zero, scale, left: (w - stride * count as f32) * 0.5, stride }
    }

    pub fn x(self, i: usize) -> f32 {
        self.left + (i as f32 + 0.5) * self.stride
    }
    pub fn y(self, value: f32) -> f32 {
        self.zero - self.scale * value
    }
    pub fn pick(self, x: f32) -> Option<usize> {
        let index = ((x - self.left) / self.stride).floor();
        (index >= 0. && index < self.count as f32).then_some(index as usize)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub columns: Vec<Column>,
    pub projection: Projection,
    pub width: f32,
    pub height: f32,
    pub focus: Option<usize>,
    pub tracks: Option<Arc<Tracks>>,
}

impl Field {
    fn radius(&self, view: View) -> f32 {
        let s = view.width as f32 / self.width;
        self.radius_at(s, view.height as f32)
    }

    fn radius_at(&self, unit: f32, height: f32) -> f32 {
        (self.projection.stride * unit * 0.48).min(height * 0.39).max(0.5)
    }
}

#[derive(Clone, Copy)]
struct Vessel {
    a: V,
    end: V,
    radius: f32,
    light: V,
    fold: f32,
    hot: bool,
    unit: f32,
}

fn contact_radius(radius: f32, span: f32) -> f32 {
    (radius * 0.96).min((span * radius * 1.28).sqrt())
}

impl Vessel {
    fn lens(self, film: &mut Film, range: (f32, f32), col: Column, lens: super::Lens, v: View) {
        let (high, low) = range;
        let size = low - high;
        let center = self.end;
        let w = self.unit;
        let radius = contact_radius(self.radius, size);
        super::loom::Calibration {
            target: center,
            radius,
            high,
            low,
            phase: col.calibration,
            unit: w,
            hot: self.hot,
        }
        .draw(film, lens, v, col.cut);
        let gain = v.open * if self.hot { 1.18 } else { 0.94 };
        for stop in [high, low] {
            let pin = V(center.0, stop, 0.);
            let d = V(4. * w, 0., 0.);
            film.line(pin - d, pin + d, GOLD * gain);
            film.star(pin, w * 2.9, GOLD * (0.9 * gain));
            film.line(center, pin, ICE * (0.97 * gain));
        }
        self.beam(film, radius * v.open, gain);
    }

    /// A single horizontal lamina carries a NAV or a feed that gives
    /// only two prices. Its vertical thickness carries no range.
    fn disc(self, film: &mut Film, spread: f32) {
        let w = self.unit;
        let r = self.radius * 0.76 * spread;
        let d = (r * 0.074).min(7. * w);
        let n = (r * 1.84).clamp(24., 228.) as usize;
        let k = if self.hot { 1.25 } else { 0.86 } * spread;
        let hue = ICE.blend(self.light, 0.58);
        for layer in 0..22 {
            let v = layer as f32 / 21.;
            let (amp, z) = (v * PI * 0.5).sin_cos();
            let mut p = self.end;
            for i in 0..=n {
                let theta = TAU * i as f32 / n as f32;
                let (s, c) = theta.sin_cos();
                let (f, b) = (theta * 2.7 + self.fold + v).sin_cos();
                let at = self.end + V(c * r * amp, d * amp * (s - 0.46 * z * f), s * r * amp);
                if i > 0 {
                    let power = if layer == 21 || layer == 13 { 1.26 } else { 0.074 };
                    let ink = BLUE.blend(hue, (0.38 + 0.31 * b + 0.29 * s).clamp(0., 1.));
                    film.line(p, at, ink * (k * power * (0.6 + c.powi(6))));
                }
                if i % 4 == 2 && layer == 19 {
                    film.scatter(at + V(c * w * 3.3, d * s * 0.12, 0.), ICE * (k * 0.76));
                }
                p = at;
            }
        }
        self.beam(film, r, k);
    }

    fn beam(self, film: &mut Film, radius: f32, gain: f32) {
        let center = self.end;
        let ray = V(radius, 0., 0.);
        let key = ICE.blend(self.light, 0.44);
        film.line(center - ray, center + ray, key * (gain * 1.92));
        film.mist(center, radius * 1.31, self.unit * 6.5, self.light * (0.42 * gain));
        for end in [center + ray, center - ray] {
            film.star(end, 3.9 * self.unit, self.light * (0.94 * gain));
        }
    }

    fn width(self, spread: f32) -> f32 {
        (2.2 * self.unit + (self.radius * 0.39).min(15. * self.unit) * (1. - spread))
            .min(self.radius * 0.42)
    }

    fn axis(self, film: &mut Film, spread: f32, valid: bool) {
        let w = self.unit;
        let color = self.light;
        let focus = if self.hot { 1. } else { 0.72 };
        let size = self.radius;
        if spread > 0.001 {
            let layers = if size > 44. * w { 4 } else { 2 };
            for i in 0..layers {
                let radius =
                    (size * spread + self.width(0.) * (1. - spread)) * [0.83, 0.30, 0.245, 0.8][i];
                let depth = radius * 0.153;
                let steps = (radius * 2.3).clamp(48., 250.) as usize;
                let mut start = self.a + V(radius, 0., 0.);
                let ink = if i == 0 {
                    BLUE
                } else if i == 2 {
                    GOLD
                } else {
                    AQUA.blend(self.light, 0.45)
                };
                for j in 1..=steps {
                    let (s, c) = (TAU * j as f32 / steps as f32).sin_cos();
                    let at = self.a + V(c * radius, s * depth, s * radius);
                    let strength = if i == 0 || i == 1 { 0.56 } else { 0.17 };
                    film.line(
                        start,
                        at,
                        ink * ((0.63 + s * 0.24 + c.powi(10) * 0.7) * spread * strength * focus),
                    );
                    if i == 0 && j % 3 == 0 {
                        let tick = at + V(c * 4. * w, s * 1.2 * w, 0.);
                        film.line(at, tick, ICE * (0.18 * spread));
                    }
                    start = at;
                }
            }
        }
        if !valid {
            return;
        }
        let h = (self.end.1 - self.a.1).abs();
        let b = (self.end + self.a) * 0.5;
        let width = self.width(spread);
        film.bore(b, (width * 2.4).max(5. * w), h * 0.58 + 5. * w, 0.82);
        let n = (width * 2.).ceil().max(1.) as usize;
        for i in 0..=n {
            let r = 2. * i as f32 / n as f32 - 1.;
            let dx = V(r * width, 0., 0.);
            let energy = 0.36 + 1. * r.powi(6);
            film.line(self.a + dx, self.end + dx, color * (focus * energy));
        }
        let cap = V(width + 2. * w, 0., 0.);
        film.line(self.end - cap, self.end + cap, ICE * 1.62);
        film.star(self.end, (5. + f32::from(self.hot) * 2.2) * w, color * (2.1 * focus));
        film.star(self.a, w * 3., GOLD * (0.8 * focus));
    }
}

pub(crate) fn draw(film: &mut Film, v: View, field: &Field) {
    let p = field.projection;
    let w = v.width as f32;
    let s = w / field.width;
    let radius = field.radius(v);
    let reach = patch::reach(radius, s);
    let cropped = film.width < v.width;
    let y = p.zero * s;
    let spread = v.open;
    for (i, col) in field.columns.iter().enumerate() {
        let x = p.x(i) * s;
        if cropped && (x + reach < film.left as f32 || x - reach > (film.left + film.width) as f32)
        {
            continue;
        }
        let hot = field.focus == Some(i);
        let last = col.reading.map_or(0., |r| r.last);
        let end = p.y(last) * s;
        let ink = col.reading.map_or(BLUE, |reading| {
            let [r, g, b] = reading.color;
            V(r, g, b)
        });

        let vessel = Vessel {
            a: V(x, y, 0.),
            end: V(x, end, 0.),
            radius,
            light: ink,
            fold: col.cut.sample(77) * 2.96 + v.yaw,
            hot,
            unit: s,
        };
        if let Some(data) = &field.tracks {
            if let Some(range) = col.reading.and_then(|r| r.range)
                && let Some(knots) = data.0.get(i)
            {
                vessel.trace(film, knots, p, range, spread);
            }
            continue;
        }
        let axis = field.height * s * 0.46;
        let length = (radius * 1.55).min(field.height * s * 0.588);
        let lens = super::Lens {
            center: V(x, axis, 0.),
            yaw: (-0.52 + 0.38 * col.cut.sample(7) + 0.87 * (1. - spread)).sin_cos(),
            pitch: (-0.208_f32).sin_cos(),
            scale: length,
        };
        let mut col = *col;
        if p.stride < 96. || field.height <= 175. {
            col.calibration = 1.;
        }
        let t = col.calibration;
        if spread > 0.001 {
            let bounds =
                col.reading.and_then(|r| r.range).map(|(low, high)| (p.y(high) * s, p.y(low) * s));
            if let Some(span) = bounds.filter(|(hi, lo)| lo - hi > 0.8 * s) {
                vessel.lens(film, span, col, lens, v);
            } else {
                if t < 1. {
                    let scale = length * (1. - t * 0.92);
                    let landing =
                        super::Lens { scale, center: lens.center.blend(vessel.end, t), ..lens };
                    let gain = (1. - t).powi(2)
                        * if hot { 1.42 } else { 1.17 }
                        * spread
                        * (length / 238.).clamp(0.52, 1.12);
                    super::loom::unpriced(film, &landing, v, col.cut, gain);
                    if col.reading.is_none() {
                        let base = V(x, axis + 0.582 * length, 0.);
                        let suspended = Vessel { a: base, radius: radius * 0.73, ..vessel };
                        suspended.axis(film, spread, false);
                        continue;
                    }
                }
                if col.reading.is_some() {
                    if bounds.is_none()
                        && matches!(col.cut.form(), crate::Form::Metal | crate::Form::Fund)
                    {
                        vessel.planes(film, spread * t, col.cut);
                    } else {
                        vessel.disc(film, spread * t);
                    }
                }
            }
        }
        vessel.axis(film, spread, col.reading.is_some());
    }
}

/// A watchlist of receipt times and signed changes, normalised to the
/// largest individual observation on the strip. Missing observations have
/// no entry. A zero is a measured mark, never a gap filler.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub columns: u16,
    /// Occupied time cells, with signed changes normalized across all rows.
    pub rows: Vec<Vec<(u16, f32)>>,
}

impl Strip {
    pub fn spacing(&self, h: f32) -> (f32, f32) {
        let spacing = (h / self.rows.len().max(1) as f32).min(23.);
        (spacing, (h - spacing * self.rows.len() as f32) * 0.5)
    }
}

pub(crate) fn strip(film: &mut Film, v: View, strip: &Strip, colors: [[f32; 3]; 2], unit: f32) {
    let w = v.width as f32;
    let h = v.height as f32;
    let (spacing, lead) = strip.spacing(h / unit);
    let [up, down] = colors.map(|[r, g, b]| V(r, g, b));
    let pitch = w / f32::from(strip.columns.max(1));
    let aperture = (pitch * 0.415).min(112. * unit);
    let spread = ((pitch / unit - 3.) / 12.).clamp(0., 1.);
    for (i, row) in strip.rows.iter().enumerate() {
        let center = (lead + (i as f32 + 0.5) * spacing) * unit;
        let half = spacing * unit * 0.46;
        for &(column, change) in row {
            let x = (f32::from(column) + 0.5) * pitch - 0.5;
            let energy = change.abs().sqrt();
            let ink = if change > 0. {
                up
            } else if change < 0. {
                down
            } else {
                ICE
            };
            let dark = if v.dark { 1. } else { 0.73 };
            let color = ink * ((0.17 + spread * 0.28 + energy.powf(1.5) * 2.9) * dark);
            let power = 0.115 + energy * 0.89;
            let len = (half * power).max(0.95);
            let extent = if change < 0. { len } else { -len };
            let end = V(x, center + extent, 0.);
            let start = V(x, center - extent * 0.38, 0.);
            // A short exposure reads as a sliver of light. At an hour's
            // density only its central stroke remains. No light bridges
            // an empty time cell or implies an interpolated price.
            if spread > 0. {
                let core = V(x, center, 0.);
                let wing = V(aperture, 0., 0.);
                let light = color * (spread * (0.31 + 0.21 * energy));
                film.line(core - wing, core + wing, light);
                film.mist(core, aperture, (half * (0.34 + energy)).max(1.), light * 0.68);
                film.mist(core, aperture * 0.36, 1.35 * unit, light * 1.08);
            }
            film.line(start - V(0.29, 0., 0.), end - V(0.29, 0., 0.), color);
            film.line(start + V(0.49, 0., 0.), end + V(0.49, 0., 0.), color * 0.59);
            if energy > 0.53 {
                film.mist(V(x, center, 0.), unit * 3.4, half * 1.38, color * (0.17 * energy));
                film.scatter(end, ink * (1.8 * energy));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_slot_is_selectable_even_in_a_full_watchlist_and_both_signs_share_the_scale() {
        for n in [1, 2, 3, 7, 30] {
            let field = Projection::new(564., 340., n, (-0.5, 1.));
            for i in 0..n {
                assert_eq!(field.pick(field.x(i)), Some(i));
                for t in [0., 0.125, 0.5, 0.91, 1.] {
                    let x = field.x(i) + field.offset(t, 1.);
                    assert_eq!(field.pick(x), Some(i));
                    assert!((field.fraction(i, x) - t).abs() < 0.00001);
                }
                assert_eq!(field.pick(field.x(i) + field.stride * 0.49), Some(i));
                assert_eq!(field.pick(field.x(i) - field.stride * 0.49), Some(i));
            }
            assert_eq!(field.pick(-1.), None);
            let positive = field.zero - field.y(0.5);
            let negative = field.y(-0.5) - field.zero;
            assert!((positive - negative).abs() < 0.0001);
        }
    }
}
