//! Optical proof of the mark. All geometry and sampling are expressed
//! relative to the tile's half-width. Every requested size is re-exposed.

use std::f32::consts::{PI, TAU};
use std::ops::{Add, AddAssign, Mul};

#[derive(Clone, Copy, PartialEq)]
pub enum Desktop {
    Mac,
    Windows,
}

#[derive(Default, Clone, Copy)]
struct Light(f32, f32, f32);

impl Add for Light {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl AddAssign for Light {
    fn add_assign(&mut self, b: Self) {
        *self = *self + b;
    }
}
impl Mul<f32> for Light {
    type Output = Self;
    fn mul(self, v: f32) -> Self {
        Self(self.0 * v, self.1 * v, self.2 * v)
    }
}

impl Light {
    fn blend(self, b: Self, t: f32) -> Self {
        self * (1. - t) + b * t
    }
    fn expose(self, noise: f32) -> [u8; 3] {
        [self.0, self.1, self.2].map(|v| {
            let s = (1. - (-v.max(0.)).exp()).sqrt();
            (255. * s + noise + 0.5).clamp(0., 255.) as u8
        })
    }
}

const AQUA: Light = Light(0.07, 1.25, 1.60);
const CYAN: Light = Light(0.15, 1.15, 2.6);
const BLUE: Light = Light(0.07, 0.36, 1.92);
const VIOLET: Light = Light(0.48, 0.21, 2.5);
const WHITE: Light = Light(0.98, 1.29, 1.49);
const GOLD: Light = Light(2.15, 0.59, 0.056);

fn gauss(t: f32) -> f32 {
    (-t * t).exp()
}
fn halo(x: f32, y: f32, w: f32, h: f32) -> f32 {
    (-(x / w).powi(2) - (y / h).powi(2)).exp()
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn noise(x: u32, y: u32) -> f32 {
    let mut k = x.wrapping_mul(0x632b_e59b) ^ y.wrapping_mul(0x29ef_40b5);
    k = (k ^ (k >> 16)).wrapping_mul(0x7feb352d);
    k = (k ^ (k >> 15)).wrapping_mul(0x846ca68b);
    (k >> 8) as f32 / 16_777_216. - 0.5
}

fn edge(x: f32, y: f32, r: f32) -> f32 {
    let a = x.abs() - 1. + r;
    let b = y.abs() - 1. + r;
    let v = a.max(b);
    if a.min(b) <= 0. { v - r } else { (a.powf(2.36) + b.powf(2.36)).powf(1. / 2.36) - r }
}

fn substrate(x: f32, y: f32, d: f32, r: f32, theta: f32) -> Light {
    let mut bg = Light(0.0011, 0.0033, 0.0110);
    bg += BLUE * (0.032 * halo(x + 0.43, y + 0.74, 0.96, 0.77));
    bg += AQUA * (0.038 * halo(x - 0.48, y + 1.02, 0.72, 0.66));
    bg += VIOLET * (0.014 * halo(x + 0.86, y - 0.48, 0.67, 0.72));
    bg += WHITE * (0.035 * halo(x + 0.54, y + 1., 1.21, 0.37));
    bg += BLUE * (0.019 * gauss((r - 0.71) * 6.) * smooth(0.1, 1.1, theta.abs()));
    let uv = theta + 0.29;
    let sky = 0.17 + 0.77 * (uv * 2.).sin().powi(4) + 0.61 * (-uv.sin()).max(0.);
    bg = bg * (1. - 0.40 * smooth(-0.111, 0.001, d));
    bg += WHITE * (0.017 * sky * gauss((d + 0.022) / 0.021));
    bg += CYAN.blend(VIOLET, smooth(-0.3, 0.5, y)) * (0.035 * gauss((d + 0.011) / 0.012));
    bg += WHITE * (0.55 * sky * gauss((d + 0.007) / 0.004));
    bg += WHITE * (0.035 * gauss((d + 0.031) / 0.0019));
    bg
}

/// A pair of bent glass leaves. The two inner faces catch each other
/// along a curve. Within the body, the exposed fibres get closer toward
/// a grazing angle.
fn ribbon(mut bg: Light, r: f32, a: f32, small: f32, detail: f32) -> Light {
    let angle = a.rem_euclid(TAU);
    let t = (angle - 0.664) / (TAU - 1.328);
    let soft = 1. - (t * 2. - 1.).powi(2);
    let center = 0.581 + 0.054 * small + 0.012 * (angle * 2.23 - 0.47).sin();
    let width = 0.136 + 0.067 * soft + 0.020 * (angle * 2.42 + 1.3).cos();
    let width = width + (0.158 - width) * small;
    let z = (r - center) / width.max(0.05);
    let fold = TAU * t * 0.86 - 1.1;
    let seam = fold.cos() * 0.69;
    let front = fold.sin();
    let l = (z - seam) * width;
    let notch = (1. - 0.75 * small)
        * (0.014 * gauss((t - 0.998) * 4.2) + 0.008 * gauss((t - 0.005) * 6.)
            - 0.016 * gauss((t - 0.5) * 4.));
    let trim = l.abs() - notch;
    let tip = if l > 0. { -0.055 } else { 0.027 };
    let cap = t.min(1. - t) * 2.94 + z * 0.043 + tip;
    let w = width * (1. - z.abs());
    let chamfer = 0.018 + 0.035 * small;
    let w = w.min(trim.max(-0.10));
    let d = if cap < chamfer && w < chamfer {
        chamfer - (chamfer - cap).hypot(chamfer - w)
    } else {
        cap.min(w)
    };
    if !(-0.15..=1.15).contains(&t) || z.abs() > 5. {
        return bg;
    }
    let iridescent = Light(0.42, 0.13, 2.28);
    let deep = Light(0.031, 0.21, 1.37);
    let mint = Light(0.018, 1.32, 1.73);
    let color = VIOLET
        .blend(iridescent, gauss((t - 0.25) / 0.156))
        .blend(deep, smooth(0.26, 0.47, t))
        .blend(mint, smooth(0.46, 0.74, t));

    let flare = gauss((t - 0.78) * 8.) + 0.71 * gauss((t - 0.21) * 13.);
    let rim = gauss((width * (1. - z.abs()) + 0.017) / 0.0017) * smooth(0.0, 0.025, cap);
    let shoulder = width * (1. - z.abs());
    let around = smooth(-0.103, 0.006, t.min(1. - t));
    bg = bg * (1. - 0.70 * gauss((shoulder + 0.029) / 0.040) * around);
    bg += color * (0.019 * (1. + flare * 2.) * gauss(shoulder.min(0.) / 0.099) * around);
    bg += color * (0.031 * gauss((shoulder + 0.057) / 0.011) * around);
    bg += color * (0.48 * detail * rim);
    if d < 0. {
        return bg;
    }
    let mut c = bg * 0.12;
    let focus = gauss((t - 0.568) * 14.) + gauss((t - 0.071) * 12.);
    let slope = 0.5 + 0.5 * (fold * 2. - 0.16).cos();
    let face = if z < seam { (seam - z) / (1. + seam) } else { (z - seam) / (1. - seam) };
    let glazing = if z < seam { front } else { -front };
    let shell = if z < seam {
        color.blend(CYAN, smooth(0.21, 0.53, t) * 0.43)
    } else {
        color.blend(WHITE, smooth(-0.3, 0.7, front) * 0.23)
    };
    let density = 0.52 + 0.36 * glazing + 0.23 * slope;
    let side = if z < seam { 1. } else { -1. };
    let a = 0.5 * (face + 1.).powi(2);
    let lightbox = smooth(0.29, 0.30, face) * gauss((face - 0.32) * 4.);
    c += shell * (0.018 + 0.36 * small + 0.61 * density.powi(4) * (0.19 + a * 0.69));
    c += shell * ((0.051 + focus * 0.48) * lightbox);
    c += WHITE * (0.29 * focus * smooth(0.8, 0.18, face));
    c += color * (0.74 * flare * gauss((face - 0.68) * 7.));
    c += WHITE * (0.15 * gauss((face - 0.924) * 25.));
    // A second sheet is visible through the first. Index of refraction
    // changes across the fold, compressing the lines reflected inside.
    let v = (z + 0.68 * seam - 0.21 * (z * 1.18 + 0.4).cos()) * PI;
    let filament = |k: f32, cycles: f32| {
        let glow = 0.5 + 0.5 * (k * cycles).cos();
        glow.powi(12)
    };
    let grooves = filament(v, 42.) * 0.24 + filament(face * PI, 16.) * 0.25;
    let caustic = (z * 1.24 + 0.42 * (fold * 1.6 - 0.29).cos() + 0.005 * (t * 24.).cos()) * PI;
    let emit = 0.4 + gauss((t - 0.74) * 10.) + 0.8 * gauss((t - 0.33) * 16.);
    c += color * (0.32 * filament(caustic, 3.3) + 0.21 * filament(caustic, 8.0)) * emit;
    c += WHITE * (0.61 * filament(caustic, 3.3).powi(6) * emit);
    c += WHITE * (0.96 * detail * gauss((face - 0.871) * 112.) * (0.25 + 0.66 * emit));
    c += color * (0.53 * detail * gauss((face - 0.672) * 145.) * (0.25 + 0.66 * emit));
    let needle = smooth(0.012, 0.019, d);
    c = c * (0.51 + 0.47 * needle + 0.24 * small);
    c += shell * ((grooves * 0.35 + filament(v, 7.) * 0.22) * detail * (0.36 + density));
    c += WHITE * (detail * filament(face * PI, 6.) * 0.23 * (1. - face));
    c += WHITE * (0.105 * gauss((v * 0.33 - side * front * 0.51) * 18.));
    let edge = (z - seam).abs() * width;
    c += color * (0.47 * gauss(edge / 0.033));
    c += WHITE * ((0.75 + 1.8 * flare) * gauss(edge / 0.0045));
    c += WHITE * (0.51 * detail * gauss((edge - 0.013) / 0.0019));
    let lobe = 0.22 + 0.57 * flare + 0.51 * focus;
    c += shell * (0.64 * lobe * gauss((d - 0.013) / 0.012));
    c += WHITE * ((0.66 + 2.5 * lobe) * gauss((d - 0.003) / 0.0032));
    c += WHITE * (0.49 * detail * gauss((d - 0.018) / 0.0017));
    let burn = gauss((t - 0.47) * 20.) + gauss((t - 0.926) * 29.) + gauss((t - 0.266) * 33.);
    c += WHITE * (burn * gauss((face - 0.42) * 8.) * 0.74);
    let mag = gauss((t - 0.21) * 7.) + gauss((t - 0.83) * 6.);
    let shadow = 1.
        - 0.33 * gauss((t - 0.55) * 7.)
        - 0.28 * gauss((t - 0.078) * 7.)
        - 0.28 * gauss((t - 0.93) * 7.);
    let stars = 0.5 + 0.5 * (t * 1087. + 22. * (face * 4.).sin()).cos();
    c += WHITE * (mag * detail * stars.powi(19) * filament(v, 16.) * 1.6);
    c * (shadow + 0.17 * small)
}

/// The vertical wick and the light it casts on the inner face are kept
/// at all sizes. An up/down color here would suggest a recommendation.
fn wick(mut c: Light, x: f32, y: f32, small: f32) -> Light {
    let x = x - 0.097 - small * 0.035;
    let y = y - 0.013;
    let w = 0.085 + 0.04 * small;
    let body = 0.192 - 0.030 * small;
    let wick = 0.014 + 0.034 * small;
    c += GOLD * (0.045 * halo(x, y, 0.23, 0.34));
    c += GOLD * (0.045 * halo(x, y, 0.12, 0.38));
    c += GOLD * (0.35 * halo(x, y + body, 0.094, 0.085));
    c += GOLD * (0.036 * halo(x, y + body, 0.21, 0.003));
    if x.abs() < wick && y.abs() < 0.312 - 0.032 * small {
        c += GOLD * (0.59 + 2.3 * gauss(x / 0.009) + 1.1 * small);
        c += WHITE * (0.53 * gauss((x + 0.009) / 0.002));
    }
    let r = 0.012 + small * 0.020;
    let a = x.abs() - w + r;
    let b = y.abs() - body + r;
    let d = (a.max(0.).hypot(b.max(0.)) + a.max(b).min(0.)) - r;
    if d < 0. {
        let shade = 0.038
            + 0.22 * smooth(w, -w, x)
            + 0.22 * smooth(body, -body, y)
            + 0.61 * gauss((x + 0.044) / 0.013)
            + 0.70 * gauss((x - 0.049) / 0.018);
        let facet = gauss((y + x * 0.27 + 0.148) * 21.) * smooth(-0.008, -0.018, d);
        c = GOLD * shade
            + WHITE * (0.17 * gauss((x + w * 0.69) / 0.024) + 0.22 * gauss((x - w * 0.4) / 0.012));
        c += GOLD * (1.39 * gauss((d + 0.014) / 0.008) + 1.74 * facet);
        c += WHITE
            * (0.23 * gauss((d + 0.024) / 0.003) + 0.17 * gauss((y + x * 0.27 + 0.159) * 97.));
        c += WHITE * (1.02 * gauss((d + 0.006) / 0.005));
    }
    c += WHITE * (4.8 * halo(x, y + body, 0.018, 0.022));
    c += GOLD * (0.71 * small * halo(x, y, 0.116, 0.174));
    c += GOLD * (1.9 * halo(x, y + body, 0.10, 0.009));
    c += WHITE * (1.8 * halo(x, y + body, 0.003, 0.088));
    c += GOLD * (0.51 * halo(x, y, 0.0048, 0.18));
    c += WHITE * (0.68 * halo(x, y + body * 0.7, 0.0014, 0.13));
    c += GOLD * (1.26 * halo(x, y + body, 0.17, 0.003));
    c
}

fn sample(x: f32, y: f32, small: f32, detail: f32, corner: f32, shadow: bool) -> (Light, f32) {
    let d = edge(x, y, corner);
    if d > 0. {
        let amount = if shadow {
            let dropped = edge(x, y - 0.055, corner).max(0.);
            0.34 * gauss(dropped / 0.071) + 0.14 * gauss(d / 0.11)
        } else {
            0.
        };
        return (Light::default(), amount);
    }
    let r = (x - 0.054).hypot(y * 1.05);
    let a = (y * 1.05).atan2(x - 0.054);
    let mut c = substrate(x, y, d, r, a);
    let angle = y.atan2(x);
    let dial = x.hypot(y);
    if dial > 0.816 && dial < 0.88 && detail > 0. {
        let k = angle * 216. / TAU;
        let tick = k.round();
        let major = tick as i32 % 18 == 0;
        if (k - tick).abs() < if major { 0.085 } else { 0.047 }
            && dial < if major { 0.859 } else { 0.83 }
        {
            c += if major { WHITE * 0.18 } else { CYAN * 0.061 } * detail;
        }
    }
    c = ribbon(c, r, a, small, detail);
    c = wick(c, x, y, small);
    (c, 1.)
}

pub fn render(n: u32, desktop: Desktop) -> Vec<u8> {
    let mac = desktop == Desktop::Mac;
    let mut pixels = vec![0; (n * n * 4) as usize];
    let small = 1. - smooth(18., 72., n as f32);
    let detail = smooth(40., 168., n as f32);
    let extent = if mac { 0.805 + small * 0.063 } else { 0.91 + small * 0.036 };
    let corner = if mac { 0.505 } else { 0.36 };
    let grid = match n {
        0..=48 => 12,
        49..=128 => 7,
        129..=512 => 4,
        _ => 3,
    };
    let scale = 2. / (n as f32 * extent);
    let slice = n.div_ceil(6) as usize * n as usize * 4;
    std::thread::scope(|scope| {
        for (block, rows) in pixels.chunks_mut(slice).enumerate() {
            scope.spawn(move || {
                for (i, rgba) in rows.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let index = i + block * slice / 4;
                    let (px, py) = ((index % n as usize) as u32, (index / n as usize) as u32);
                    let x = px as f32 - n as f32 * 0.5;
                    let y = py as f32 - n as f32 * 0.5;
                    let mut light = Light::default();
                    let mut a = 0.;
                    for iy in 0..grid {
                        for ix in 0..grid {
                            let u = (x + (ix as f32 + 0.5) / grid as f32) * scale;
                            let v = (y + (iy as f32 + 0.5) / grid as f32) * scale;
                            let (val, alpha) = sample(u, v, small, detail, corner, mac);
                            light += val * alpha;
                            a += alpha;
                        }
                    }
                    if a > 0. {
                        let rgb = (light * (1. / a)).expose(noise(px, py) * 1.22 * detail);
                        rgba[..3].copy_from_slice(&rgb);
                        rgba[3] = (255. * a / (grid * grid) as f32 + 0.5) as u8;
                    }
                }
            });
        }
    });
    pixels
}
