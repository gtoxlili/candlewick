//! Repaint only the part of a settled instrument field which can have
//! changed. An extra pixel on each internal edge preserves bilinear
//! footprints from the adjacent column. No accumulated image deltas.
use super::*;

pub(super) fn reach(radius: f32, unit: f32) -> f32 {
    // Lens diffusion, glint at either tip, brightest on-axis star.
    (1.4 * radius).max(radius + 3.9 * 3.9 * unit).max(7.2 * 3.9 * unit) + 2.
}

impl Field {
    fn damage(&self, view: View, old: &Field) -> Option<(usize, usize)> {
        if self.projection != old.projection
            || self.width != old.width
            || self.height != old.height
            || self.columns.len() != old.columns.len()
            || self.tracks.is_some()
            || old.tracks.is_some()
            || view.width < 64
            || view.height < 2
            || view.open != 1. && view.open != 0.
        {
            return None;
        }
        let s = view.width as f32 / self.width;
        let r = reach(self.radius(view), s);
        let mut left = view.width;
        let mut right = 0;
        for (i, (a, b)) in self.columns.iter().zip(&old.columns).enumerate() {
            if a.calibration != 1. || b.calibration != 1. {
                return None;
            }
            if a == b && (self.focus == Some(i)) == (old.focus == Some(i)) {
                continue;
            }
            let x = self.projection.x(i) * s;
            left = left.min((x - r) as usize);
            right = right.max((x + r).ceil() as usize);
        }
        right = right.min(view.width);
        let width = right.checked_sub(left)?;
        (width > 0 && width * 5 < view.width * 4).then_some((left, right))
    }
}

impl crate::Renderer {
    /// Update a field at an unchanged view. Return the affected columns.
    /// Always retain a complete resolved image for the upload fallback.
    pub fn breadth_update(
        &mut self,
        view: View,
        old: Option<&Field>,
        next: &Field,
    ) -> (std::ops::Range<usize>, &[u8]) {
        if let Some((x, end)) = old.and_then(|prev| next.damage(view, prev))
            && self.film.pixels.len() == 4 * view.width * view.height
        {
            let margin = usize::from(x > 0);
            let padded = end - x + margin + usize::from(end < view.width);
            let film = &mut self.film;
            film.reset_light(padded, view.height);
            film.left = x - margin;
            draw(film, view, next);
            return (x..end, film.resolve_band(view.dark, view.width, x, end - x));
        }
        (0..view.width, self.breadth(view, next))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Form, Renderer};

    fn field(width: f32, height: f32, n: usize) -> Field {
        let columns = (0..n)
            .map(|i| {
                let (form, asset) = [
                    (Form::Exchange, "crypto:BTC"),
                    (Form::Exchange, "crypto:ETH"),
                    (Form::Exchange, "crypto:SOL"),
                    (Form::Fund, "f"),
                    (Form::Metal, "m"),
                    (Form::Basket, "b"),
                    (Form::Equity, "stock:AAPL.US"),
                    (Form::Index, "i"),
                    (Form::Pool, "p"),
                ][i % 9];
                Column {
                    cut: Cut::for_asset(form, asset),
                    calibration: 1.,
                    reading: (i % 8 != 6).then_some(Reading {
                        last: if i.is_multiple_of(3) { 0.25 } else { -0.11 },
                        range: (i % 4 != 3).then_some((-0.36, 0.6)),
                        color: [0.23, 0.9, 0.89],
                    }),
                }
            })
            .collect();
        Field {
            projection: Projection::new(width, height, n, (-0.5, 1.)),
            columns,
            width,
            height,
            focus: Some(0),
            tracks: None,
        }
    }

    #[test]
    fn a_partial_write_reproduces_every_pixel_of_a_fresh_exposure() {
        for (width, height, n, scale, open, dark) in [
            (842, 457, 3, 1.3, 1., true),
            (601, 244, 7, 1.5, 1., false),
            (1020, 438, 30, 1., 1., false),
            (900, 242, 30, 1.6, 1., true),
            (507, 313, 30, 1.8, 0., false),
            (896, 286, 11, 0.91, 0., true),
        ] {
            let mut r = Renderer::default();
            let old = field(width as f32, height as f32, n);
            let view = View {
                width: (old.width * scale) as usize,
                height: (old.height * scale) as usize,
                open,
                dark,
                yaw: 0.,
                pitch: 0.,
            };
            let stride = view.width * 4;
            let base = r.breadth(view, &old).to_vec();
            for i in [0, n / 2, n - 1] {
                let mut next = old.clone();
                next.columns[i].reading = Some(Reading {
                    last: -0.29,
                    range: Some((-0.5, 0.744)),
                    color: [0.97, 0.56, 0.3],
                });
                r.breadth(view, &old);
                let (range, pixels) = r.breadth_update(view, Some(&old), &next);
                assert!(range.len() < view.width);
                let patch = range.start * 4..range.end * 4;
                let mut merged = base.clone();
                for (j, row) in merged.chunks_exact_mut(stride).enumerate() {
                    let start = j * stride;
                    row[patch.clone()]
                        .copy_from_slice(&pixels[start + patch.start..start + patch.end]);
                }
                assert!(merged.as_slice() == pixels);
                let full = r.breadth(view, &next);
                if let Some(k) = merged.iter().zip(full).position(|(m, f)| m != f) {
                    panic!(
                        "at {},{} of {n} columns, slot {i}, {} vs {}",
                        k % stride / 4,
                        k / stride,
                        merged[k],
                        full[k]
                    );
                }
            }
            let mut next = old.clone();
            next.projection.zero += 1.;
            assert!(next.damage(view, &old).is_none());
            next = old.clone();
            next.columns[0].calibration = 0.5;
            assert!(next.damage(view, &old).is_none());
        }
    }
}
