//! Subpixel, additive line and point renderer for small translucent fields.
//! Radiance accumulates before mapping to display values. Never quantize
//! faint individual rays; their crossings and grazing angles make the image.

use std::ops::{Add, AddAssign, Mul, Sub};

#[derive(Debug, Copy, Clone, Default, PartialEq)]
pub struct V(pub f32, pub f32, pub f32);

impl Add for V {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        V(self.0 + r.0, self.1 + r.1, self.2 + r.2)
    }
}
impl AddAssign for V {
    fn add_assign(&mut self, r: Self) {
        *self = *self + r;
    }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, r: f32) -> Self {
        V(self.0 * r, self.1 * r, self.2 * r)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        V(self.0 - r.0, self.1 - r.1, self.2 - r.2)
    }
}

pub const ICE: V = V(0.64, 0.88, 1.);
pub const BLUE: V = V(0.075, 0.48, 1.);
pub const AQUA: V = V(0.11, 0.92, 1.);
pub const IRIS: V = V(0.48, 0.23, 1.);
pub const GOLD: V = V(1., 0.55, 0.20);

impl V {
    #[inline]
    pub fn blend(self, other: Self, t: f32) -> Self {
        self + (other - self) * t
    }

    #[inline]
    pub fn pitch(self, (s, c): (f32, f32)) -> Self {
        V(self.0, self.1 * c - self.2 * s, self.1 * s + self.2 * c)
    }
    #[inline]
    pub fn yaw(self, (s, c): (f32, f32)) -> Self {
        V(self.0 * c + self.2 * s, self.1, self.2 * c - self.0 * s)
    }
}

/// Stateless noise: stable particle identities even when geometry is reduced
/// for a smaller window. No random number generator running between frames.
#[inline]
pub fn hash(seed: u32) -> f32 {
    let mut x = seed.wrapping_add(0x4646_34f3);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    ((x ^ (x >> 16)) >> 8) as f32 * (1.0 / 16_777_216.0)
}

#[derive(Default)]
pub struct Film {
    pub width: usize,
    pub height: usize,
    pub(super) radiance: Vec<V>,
    pub(super) pixels: Vec<u8>,
    /// Origin of an interval view's column strip. Scatter and diffusion
    /// use full-frame positions so their weights agree across a seam.
    pub(super) left: usize,
}

impl Film {
    pub fn start(&mut self, width: usize, height: usize) {
        self.pixels.resize(width * height * 4, 0);
        self.reset_light(width, height);
    }

    pub fn reset_light(&mut self, width: usize, height: usize) {
        let n = width * height;
        self.width = width;
        self.left = 0;
        self.height = height;
        self.radiance.resize(n, V::default());
        self.radiance.fill(V::default());
    }

    pub fn column(&self, x: usize) -> usize {
        x.saturating_sub(self.left).min(self.width)
    }

    /// Bilinear footprint. A subpixel motion changes energy continuously.
    #[inline]
    pub fn scatter(&mut self, V(x, y, _): V, light: V) {
        let x = x - self.left as f32;
        if !(x >= 0. && y >= 0. && x < (self.width - 1) as f32 && y < (self.height - 1) as f32) {
            return;
        }
        let ix = x as usize;
        let iy = y as usize;
        let fx = x - ix as f32;
        let fy = y - iy as f32;
        let i = iy * self.width + ix;
        let row = &mut self.radiance[i..i + self.width + 2];
        let upper = light * (1. - fy);
        let lower = light * fy;
        row[0] += upper * (1. - fx);
        row[1] += upper * fx;
        row[self.width] += lower * (1. - fx);
        row[self.width + 1] += lower * fx;
    }

    /// Constant energy per unit of arc length. The next segment owns
    /// the shared vertex, even at a tight bend.
    #[inline]
    pub fn line(&mut self, a: V, b: V, light: V) {
        let d = b - a;
        let length = (d.0 * d.0 + d.1 * d.1).sqrt();
        let steps = (length * 1.18).ceil().clamp(1., 4096.);
        let delta = d * (1. / steps);
        let packet = light * (length / steps);
        for index in 0..steps as u32 {
            self.scatter(a + delta * (index as f32 + 0.5), packet);
        }
    }

    /// Compact optical diffusion around a highlight, in device pixels.
    pub fn mist(&mut self, V(x, y, _): V, rx: f32, ry: f32, light: V) {
        let x = x - self.left as f32;
        if rx < 0.1 || ry < 0.1 {
            return;
        }
        let left = ((x - rx) as usize).min(self.width);
        let right = ((x + rx + 1.) as usize).min(self.width);
        let top = ((y - ry) as usize).min(self.height);
        let bottom = ((y + ry + 1.) as usize).min(self.height);
        let sx = 1. / (rx * rx);
        let sy = 1. / (ry * ry);
        for iy in top..bottom {
            let dy = iy as f32 - y;
            let y2 = 1. - dy * dy * sy;
            let base = iy * self.width;
            for (index, val) in self.radiance[base + left..base + right].iter_mut().enumerate() {
                let dx = (index + left) as f32 - x;
                let ww = (y2 - dx * dx * sx).max(0.);
                *val += light * (ww * ww * ww);
            }
        }
    }

    pub fn star(&mut self, at: V, r: f32, light: V) {
        self.mist(at, r * 3.2, r * 3.2, light * 0.10);
        self.mist(at, r * 1.13, r * 1.13, light * 0.28);
        self.mist(at, r * 3.9, r * 0.12, light * 0.7);
        self.mist(at, r * 0.09, r * 2.6, light * 0.36);
        self.mist(at, r * 0.37, r * 0.37, light * 2.7);
        self.scatter(at, light * 14.);
    }

    /// The inner clear bore of the instrument. Attenuate the light from
    /// the outer cage before exposing a (much smaller) measured wick.
    pub fn bore(&mut self, center: V, radius: f32, height: f32, energy: f32) {
        let left = self.column((center.0 - radius) as usize);
        let right = self.column((center.0 + radius + 1.) as usize);
        let top = (center.1 - height) as usize;
        let bottom = ((center.1 + height + 1.) as usize).min(self.height);
        for y in top..bottom {
            let d = ((y as f32 - center.1) / height).abs();
            let gain = (1. - d.powi(12)).max(0.) * energy;
            let base = y * self.width;
            for (i, p) in self.radiance[base + left..base + right].iter_mut().enumerate() {
                let x = ((self.left + i + left) as f32 - center.0) / radius;
                let mask = 1. - (x * x * 2.3).min(1.);
                *p = *p * (1. - gain * mask * mask);
            }
        }
    }

    /// BGRA8, straight alpha. Dark glass emits light, pale glass absorbs it.
    /// The same wavelengths have saturated outlines in either appearance.
    pub fn resolve(&mut self, dark: bool) -> &[u8] {
        self.finish::<false>(dark)
    }

    pub fn resolve_metal(&mut self, dark: bool) -> &[u8] {
        self.finish::<true>(dark)
    }

    fn finish<const METAL: bool>(&mut self, dark: bool) -> &[u8] {
        Self::expose::<METAL>(&self.radiance, &mut self.pixels, dark);
        &self.pixels
    }

    /// Only the rasterized columns are new. Keep a complete resolved
    /// frame ready if an in-place GPU update cannot be accepted.
    pub(super) fn resolve_band(
        &mut self,
        dark: bool,
        stride: usize,
        x: usize,
        width: usize,
    ) -> &[u8] {
        let skip = x - self.left;
        for (row, pixels) in
            self.radiance.chunks_exact(self.width).zip(self.pixels.chunks_exact_mut(4 * stride))
        {
            Self::expose::<false>(
                &row[skip..skip + width],
                &mut pixels[4 * x..4 * (x + width)],
                dark,
            );
        }
        &self.pixels
    }

    fn expose<const METAL: bool>(radiance: &[V], pixels: &mut [u8], dark: bool) {
        for (light, dst) in radiance.iter().zip(pixels.as_chunks_mut::<4>().0) {
            let V(r, g, b) = *light;
            if r + g + b < 0.001 {
                dst.fill(0);
                continue;
            }
            let (r, g, b, a) = if dark {
                let peak = r.max(g.max(b));
                let a = peak / (peak + 0.66);
                let k = 255. / a;
                (r * k / (r + 0.66), g * k / (g + 0.66), b * k / (b + 0.66), a)
            } else if METAL {
                // Warm foil absorbs blue even at normal incidence. Keep a
                // saturated brass edge against a light desktop.
                let peak = r.max(g.max(b));
                let a = peak / (peak + 0.345);
                let lum = 1. / (1. + peak * 0.41);
                let warmth = (0.48 + 1.4 * (r - b) / peak).clamp(0., 1.);
                let V(r, g, b) = V(19. + 8. * lum, 45. + 70. * lum, 94. + 125. * lum)
                    .blend(V(114. + 111. * lum, 42. + 92. * lum, 5. + 21. * lum), warmth);
                (r, g, b, a)
            } else {
                let peak = r.max(g.max(b));
                let a = peak / (peak + 0.41);
                let k = 1. / peak;
                let lum = 1. / (1. + peak * 0.42);
                (10. + 126. * k * r * lum, 27. + 108. * k * g * lum, 56. + 149. * k * b * lum, a)
            };
            dst.copy_from_slice(&[b as u8, g as u8, r as u8, (a * 255. + 0.5) as u8]);
        }
    }
}
