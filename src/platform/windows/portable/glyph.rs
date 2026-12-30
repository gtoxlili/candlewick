//! Small pictures drawn at the notification area, menu and ticker's DPI.
//! All statuses use the same engraved paths as AppKit. A colored fill can
//! distinguish the central price candle without changing its footprint.

use super::color::Rgba;
use crate::bar::Glyph;

/// Premultiplied RGBA, rows top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Bitmap {
    pub size: u32,
    pixels: Vec<[f32; 4]>,
}

impl Bitmap {
    fn new(size: u32) -> Self {
        Self { size, pixels: vec![[0.0; 4]; (size * size) as usize] }
    }

    /// Paints `color` over the bitmap where `coverage(x, y)` (at the pixel
    /// center, in pixels) says the shape is.
    fn paint(&mut self, color: Rgba, coverage: impl Fn(f32, f32) -> f32) {
        let size = self.size as usize;
        for (index, pixel) in self.pixels.iter_mut().enumerate() {
            let (x, y) = ((index % size) as f32 + 0.5, (index / size) as f32 + 0.5);
            let a = coverage(x, y).clamp(0.0, 1.0) * color.a;
            if a <= 0.0 {
                continue;
            }
            let src = [color.r * a, color.g * a, color.b * a, a];
            for channel in 0..4 {
                pixel[channel] = src[channel] + pixel[channel] * (1.0 - a);
            }
        }
    }

    /// Premultiplied BGRA bytes, as layered windows and menu bitmaps take them.
    pub fn premultiplied_bgra(&self) -> Vec<u8> {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.pixels
            .iter()
            .flat_map(|[r, g, b, a]| [byte(*b), byte(*g), byte(*r), byte(*a)])
            .collect()
    }

    /// Straight-alpha BGRA bytes, as icons take them.
    pub fn straight_bgra(&self) -> Vec<u8> {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.pixels
            .iter()
            .flat_map(|[r, g, b, a]| {
                let un = |v: f32| if *a > 0.0 { v / a } else { 0.0 };
                [byte(un(*b)), byte(un(*g)), byte(un(*r)), byte(*a)]
            })
            .collect()
    }

    #[cfg(test)]
    fn alpha_at(&self, x: u32, y: u32) -> f32 {
        self.pixels[(y * self.size + x) as usize][3]
    }
}

/// AppKit and the taskbar read the same template. The notification area
/// can tint the center separately: the SVG has a stroked frame and filled
/// candle. Rasterize once with a white fill on a black frame. Because the
/// result is premultiplied, red is the coverage of the candle alone.
fn raster(size: u32, svg: &str, ink: Rgba, accent: Rgba) -> Bitmap {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())
        .expect("tray SVG");
    let scale = size as f32 / tree.size().width();
    let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("tray size");
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let pixels = pixmap
        .pixels()
        .iter()
        .map(|pixel| {
            let a = f32::from(pixel.red()) / 255. * accent.a;
            let b = f32::from(pixel.alpha() - pixel.red()) / 255. * ink.a;
            [ink.r * b + accent.r * a, ink.g * b + accent.g * a, ink.b * b + accent.b * a, a + b]
        })
        .collect();
    Bitmap { size, pixels }
}

pub fn indicator(size: u32, glyph: Glyph, ink: Rgba) -> Bitmap {
    raster(size, glyph.svg(), ink, ink)
}

pub fn tray(size: u32, ink: Rgba, wick: Rgba) -> Bitmap {
    let mask = Glyph::Quote.svg().replace("fill=\"currentColor\"", "fill=\"white\"");
    raster(size, &mask, ink, wick)
}

/// A small triangle pointing up or down, centered, for a dropdown row.
pub fn trend_mark(size: u32, up: bool, color: Rgba) -> Bitmap {
    let s = size as f32;
    let (half_width, height) = (s * 0.3, s * 0.42);
    let (top, bottom) = ((s - height) / 2.0, (s + height) / 2.0);
    let (apex, base) = if up { (top, bottom) } else { (bottom, top) };
    let triangle = [(s / 2.0, apex), (s / 2.0 + half_width, base), (s / 2.0 - half_width, base)];
    let mut bitmap = Bitmap::new(size);
    bitmap.paint(color, |x, y| 0.5 - convex_distance((x, y), &triangle));
    bitmap
}

/// Signed distance to a convex polygon: negative inside. Exact inside and
/// along the edges, which is all a one-pixel edge ramp needs.
fn convex_distance(p: (f32, f32), polygon: &[(f32, f32)]) -> f32 {
    let area: f32 = (0..polygon.len())
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let orientation = area.signum();
    (0..polygon.len())
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            let length = ex.hypot(ey);
            // Outward normal for the winding the area gave.
            orientation * ((p.0 - a.0) * ey - (p.1 - a.1) * ex) / length
        })
        .fold(f32::NEG_INFINITY, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: Rgba = Rgba::rgb(255, 255, 255);
    const GREEN: Rgba = Rgba::rgb(48, 209, 88);

    #[test]
    fn tray_states_are_distinct_at_taskbar_sizes() {
        for size in [16, 18, 20, 24, 32] {
            let mut masks = std::collections::HashSet::new();
            for glyph in Glyph::ALL {
                let image = indicator(size, glyph, INK);
                assert!(image.pixels.iter().any(|p| p[3] > 0.9), "{glyph:?}");
                assert_eq!(image.alpha_at(0, 0), 0.);
                assert!(masks.insert(image.premultiplied_bgra()), "{glyph:?}");
            }
        }
    }

    // The notification area asks for SM_CXSMICON at the taskbar's DPI: 16, 20,
    // 24 and 32 px at 100–200% scaling. Every size gets its own square bitmap.
    #[test]
    fn sizes_are_exact() {
        for size in [16, 20, 24, 32] {
            let icon = tray(size, INK, GREEN);
            assert_eq!(icon.size, size);
            assert_eq!(icon.straight_bgra().len(), (size * size * 4) as usize);
        }
    }

    #[test]
    fn the_candle_takes_the_trend_color_but_the_cuff_remains_neutral() {
        let icon = tray(36, INK, GREEN);
        let bytes = icon.straight_bgra();
        let pixel = |x: usize, y: usize| &bytes[(y * 36 + x) * 4..][..4];
        assert_eq!(pixel(19, 18), [88, 209, 48, 255]);
        assert_eq!(pixel(5, 18), [255, 255, 255, 255]);
        assert_eq!(tray(36, INK, INK), indicator(36, Glyph::Quote, INK));
        // Corners stay clear.
        assert_eq!(icon.alpha_at(0, 0), 0.0);
        assert_eq!(icon.alpha_at(35, 35), 0.0);
    }

    // A contact sheet of the real notification and menu masks. This
    // exercises resvg at each taskbar DPI without requiring an Explorer.
    #[test]
    fn tray_scale_and_palette_proofs() {
        use super::super::color::{Palette, Tone};
        let palettes = [
            (Palette::taskbar(Tone::Light), [244., 247., 250.]),
            (Palette::taskbar(Tone::Dark), [17., 27., 39.]),
            (Palette::high_contrast(Rgba::rgb(255, 255, 0), INK), [0., 0., 0.]),
        ];
        let mut sheet = resvg::tiny_skia::Pixmap::new(10 * 43, 3 * 5 * 38).unwrap();
        let stride = sheet.width() as usize;
        let buf = sheet.data_mut().as_chunks_mut::<4>().0;
        for (group, (palette, bg)) in palettes.into_iter().enumerate() {
            let top = group * 5 * 38;
            for v in &mut buf[top * stride..(top + 5 * 38) * stride] {
                *v = [bg[0] as u8, bg[1] as u8, bg[2] as u8, 255];
            }
            for (row, n) in [16, 18, 20, 24, 32].into_iter().enumerate() {
                let images = Glyph::ALL.map(|g| indicator(n, g, palette.text));
                let tinted =
                    [tray(n, palette.text, palette.green), tray(n, palette.text, palette.red)];
                for (column, picture) in images.into_iter().chain(tinted).enumerate() {
                    let width = n as usize;
                    let x0 = column * 43 + (43 - width) / 2;
                    let y0 = top + row * 38 + (38 - width) / 2;
                    for (i, [r, g, b, a]) in picture.pixels.into_iter().enumerate() {
                        let pixel = &mut buf[(y0 + i / width) * stride + x0 + i % width];
                        for (j, v) in [r, g, b].into_iter().enumerate() {
                            assert!(v <= a);
                            pixel[j] = (bg[j] * (1. - a) + 255. * v + 0.5) as u8;
                        }
                    }
                }
            }
        }
        if let Some(dir) = std::env::var_os("CANDLEWICK_RENDER_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("windows-indicators.png"),
                sheet.encode_png().unwrap(),
            )
            .unwrap();
        }
    }

    // Premultiplied bytes never exceed alpha, or AlphaBlend reads garbage.
    #[test]
    fn premultiplied_channels_stay_under_alpha() {
        let mark = trend_mark(16, true, GREEN.alpha(0.8));
        for pixel in mark.premultiplied_bgra().chunks(4) {
            assert!(pixel[0] <= pixel[3] && pixel[1] <= pixel[3] && pixel[2] <= pixel[3]);
        }
    }

    // An up mark is heavier at the bottom (its base), a down mark at the top.
    #[test]
    fn marks_point_their_way() {
        let weight = |mark: &Bitmap, rows: std::ops::Range<u32>| -> f32 {
            rows.flat_map(|y| (0..mark.size).map(move |x| (x, y)))
                .map(|(x, y)| mark.alpha_at(x, y))
                .sum()
        };
        let up = trend_mark(16, true, GREEN);
        let down = trend_mark(16, false, GREEN);
        assert!(weight(&up, 8..16) > weight(&up, 0..8));
        assert!(weight(&down, 0..8) > weight(&down, 8..16));
    }
}
