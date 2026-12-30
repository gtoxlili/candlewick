//! Dense surfaces split into independent vertical strips. Every pixel
//! receives contributions in the same order as a single raster pass.

use super::*;
use rayon_core::{ThreadPool, ThreadPoolBuilder};
use std::sync::OnceLock;

fn workers() -> Option<&'static ThreadPool> {
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        if std::thread::available_parallelism().ok()?.get() < 4 {
            return None;
        }
        ThreadPoolBuilder::new()
            .thread_name(|i| format!("candlewick-lens-{i}"))
            .num_threads(2)
            .build()
            .ok()
    })
    .as_ref()
}

#[derive(Default)]
pub(crate) struct Bands {
    left: Film,
    right: Film,
    pixels: Vec<u8>,
}

pub(crate) fn render<'a>(
    film: &'a mut Film,
    extra: &'a mut Option<Box<Bands>>,
    view: View,
    data: &Field,
    pose: Pose,
) -> &'a [u8] {
    if data.size >= 144
        && view.width >= 460
        && view.height >= 138
        && let Some(pool) = workers()
    {
        return extra.get_or_insert_with(Default::default).parallel(film, pool, view, data, pose);
    }
    *extra = None;
    film.start(view.width.max(2), view.height.max(2));
    draw(film, view, data, pose);
    film.resolve(view.dark)
}

impl Bands {
    fn parallel(
        &mut self,
        middle: &mut Film,
        pool: &ThreadPool,
        v: View,
        data: &Field,
        pose: Pose,
    ) -> &[u8] {
        let (w, h) = (v.width, v.height);
        // A triangular grid is denser near its centre. Dividing its
        // projected *area* into thirds gives width fractions .39/.22/.39
        // in the frontal pose. Fixed widths let buffers survive a turn.
        let first = w * 39 / 100;
        let last = w - first;
        let paint = |film: &mut Film, left: usize, right: usize| {
            // One overlap column per inner edge for bilinear footprints.
            let pad = usize::from(left > 0);
            film.start(right - left + pad + usize::from(right < w), h);
            film.left = left - pad;
            draw(film, v, data, pose);
            film.resolve(v.dark);
        };
        let Bands { left, right, pixels } = self;
        pool.in_place_scope(|scope| {
            scope.spawn(|_| paint(left, 0, first));
            scope.spawn(|_| paint(right, last, w));
            pixels.resize(w * h * 4, 0);
            paint(middle, first, last);
        });
        for (film, x0, x1) in [(left, 0, first), (middle, first, last), (right, last, w)] {
            let skip = (x0 - film.left) * 4;
            for (target, row) in
                pixels.chunks_exact_mut(4 * w).zip(film.pixels.chunks_exact(film.width * 4))
            {
                target[x0 * 4..x1 * 4].copy_from_slice(&row[skip..skip + 4 * (x1 - x0)]);
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_match_one_pass_including_antialiasing_glints_gaps_and_panel_edges() {
        let pool = ThreadPoolBuilder::new().num_threads(2).build().unwrap();
        let mut bands = Bands::default();
        let mut reference = Film::default();
        let mut middle = Film::default();
        for (width, height, n, tilt, turn, dark) in [
            (521, 278, 158, 0., 0., true),
            (785, 369, 147, 0.54, -1., false),
            (941, 471, 192, 1., 1., true),
            (1367, 782, 325, 1., -0.55, false),
            (633, 378, 512, 0.13, 0.8, true),
        ] {
            let v = View { width, height, dark, yaw: turn, pitch: tilt, open: 1. };
            let pose = Pose { tilt, turn, up: [0.11, 0.67, 0.48], down: [0.9, 0.3, 0.33] };
            let field = Field::new(n, |p| {
                if n == 147 && p.from < n / 3 && p.to >= n / 3 {
                    return None;
                }
                Some(((p.from as f32 * 0.41).cos() - (p.to as f32 * 0.31).cos()) * 0.5)
            });
            reference.start(width, height);
            draw(&mut reference, v, &field, pose);
            let original = reference.resolve(dark);
            let result = bands.parallel(&mut middle, &pool, v, &field, pose);
            assert_eq!(result.len(), original.len());
            assert_eq!(
                original.iter().zip(result).position(|(a, b)| a != b),
                None,
                "{width}×{height}, {n} observations"
            );
        }
    }
}
