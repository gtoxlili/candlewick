//! Local observations unfold along a common time axis. Every ridge is at
//! a sample, and the rulings terminate on the selected price origin. Neither
//! the highlight nor its reflection is allowed to run through a data gap.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knot {
    /// Fraction of the same wall-clock interval in every column.
    pub time: f32,
    /// Position inside this column's measured low-high range.
    pub height: f32,
    pub gap: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tracks(pub Vec<Vec<Knot>>);

impl Projection {
    pub fn offset(self, time: f32, open: f32) -> f32 {
        (time - 0.5) * self.stride * 0.83 * open
    }

    pub fn fraction(self, i: usize, x: f32) -> f32 {
        (0.5 + (x - self.x(i)) / (self.stride * 0.83).max(f32::EPSILON)).clamp(0., 1.)
    }
}

impl Vessel {
    pub(super) fn trace(
        self,
        film: &mut Film,
        knots: &[Knot],
        proj: Projection,
        (low, high): (f32, f32),
        open: f32,
    ) {
        let Some(&first) = knots.first() else { return };
        let unit = self.unit;
        let width = proj.stride * unit * 0.83;
        let density = (width / knots.len() as f32).min(1.);
        let gain = if self.hot { 1.20 } else { 0.96 };
        let projected = |k: Knot| {
            V(
                self.a.0 + proj.offset(k.time, open) * unit,
                proj.y(low + (high - low) * k.height) * unit,
                0.,
            )
        };
        // The colour of the terminal glint carries the exact signed change.
        // The body is a cool neutral spectrum on either side of the baseline.
        let caustic = |u: f32| {
            let a = (u * 10.3 + self.fold).cos();
            let b = (u * 19.2 - self.fold + 1.87).sin();
            BLUE.blend(IRIS, a.max(0.)).blend(AQUA, (0.52 + b * 0.46).max(0.))
        };
        let first = projected(first);
        let mut a = first;
        if open < 1. {
            if open <= f32::EPSILON {
                self.axis(film, 0., true);
                return;
            }
            let r = self.width(0.) * (1. - open);
            let n = (r * 2.).ceil().max(1.) as usize;
            for j in 0..=n {
                let u = 2. * j as f32 / n as f32 - 1.;
                let dx = V(r * u, 0., 0.);
                film.line(
                    self.a + dx,
                    self.end + dx,
                    self.light * (gain * (0.36 + u.powi(6)) * (1. - open)),
                );
            }
        }
        // Attenuate dense folds instead of dropping samples. A single
        // short-lived excursion must remain legible even at 30 columns.
        let weight = (density.sqrt() * 1.3).clamp(0.19, 1.);
        for (i, &k) in knots.iter().enumerate() {
            let b = projected(k);
            let ink = caustic(k.time);
            let strength = gain * open * weight;
            if i > 0 && !k.gap {
                let dx = (b.0 - a.0).max(0.);
                // Integrate the decorative fill once per raster column
                // instead of overpainting it for every subpixel interval.
                // The outline below still includes *all* source knots.
                let first_x = (a.0 - 0.5).ceil() as usize;
                let end_x = (b.0 - 0.5).ceil() as usize;
                for x in first_x..end_x {
                    let u = (x as f32 + 0.5 - a.0) / dx;
                    let point = a.blend(b, u);
                    let base = V(point.0, self.a.1, 0.);
                    let color = caustic(knots[i - 1].time + (k.time - knots[i - 1].time) * u);
                    let flare = ((point.0 / unit + self.fold) * 0.052).sin().abs();
                    let k = gain * open * (0.067 + 0.19 * flare.powi(8));
                    film.line(point, base, color * k);
                    film.line(point, point.blend(base, 0.21), color * (k * 1.56));
                    film.line(point, point.blend(base, 0.051), color * (k * 2.63));
                }
                let ray = V(0., unit * 0.48, 0.);
                film.line(a, b, ink.blend(ICE, 0.50) * (strength * 1.89));
                if density > 0.18 {
                    film.line(a + ray, b + ray, ink * (strength * 0.66));
                    film.line(a - ray, b - ray, ink * (strength * 0.66));
                }
            }
            if i == 0 || k.gap || knots.get(i + 1).is_some_and(|k| k.gap) {
                film.mist(b, 2.2 * unit, 2.2 * unit, ICE * (gain * open * 1.62));
            }
            if density > 0.4 {
                let base = V(b.0, self.a.1, 0.);
                let power = strength * (0.086 + 0.86 * k.height.powi(8));
                film.line(b, base, ink * power);
                film.scatter(base, ink * (2.46 * strength));
                if knots.len() as f32 * unit * 4. < width {
                    for j in 1..12 {
                        let bead = b.blend(base, j as f32 / 12.);
                        film.scatter(bead, ICE * (0.29 * strength));
                    }
                    film.mist(b, 4. * unit, 4. * unit, ink * (0.49 * strength));
                }
            }
            film.scatter(b, ICE * (1.14 * strength));
            a = b;
        }
        film.star(first, unit * 3.3, GOLD * (gain * open));
        let radius = (self.radius * 0.14).clamp(unit * 1.8, unit * 5.6);
        film.star(a, radius, self.light * (1.85 * gain * open));
        if open < 1. {
            let cap = V((self.width(0.) + unit * 2.) * (1. - open), 0., 0.);
            film.line(self.end - cap, self.end + cap, ICE * (1.62 * (1. - open)));
            film.star(
                self.end,
                (5. + f32::from(self.hot) * 2.2) * unit,
                self.light * (2.1 * gain * (1. - open)),
            );
            film.star(self.a, unit * 3., GOLD * (0.8 * gain * (1. - open)));
        }
    }
}
