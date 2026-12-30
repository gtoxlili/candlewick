//! Reverse lookup turns the guide's fan into a cutaway of one key.
//! A continuous helical spring connects the moving plate to its socket.
//! All lettering is physically on the cap, even when viewed edge-on.

use super::{Lens, View, light::*, typebar};
use std::f32::consts::TAU;

const N: usize = 128;
fn flange(angle: f32) -> V {
    let (s, c) = angle.sin_cos();
    let r = (c.powi(10) + s.powi(10)).powf(-0.1);
    V(r * c, r * s, 0.)
}

#[derive(Clone, Copy)]
struct Plane {
    x: f32,
    y: f32,
    z: f32,
}
impl Plane {
    fn position(self, V(x, y, _): V) -> V {
        V(x * self.x, y * self.y, self.z)
    }
    fn ring(self, f: &mut Film, cam: &Lens, ink: V, edge: &[V; N]) {
        let mut last = cam.project(self.position(edge[N - 1]));
        for q in edge {
            let b = cam.project(self.position(*q));
            let energy = 0.81 + (q.0 + q.1) * 0.17 + 0.68 * (q.0 * q.1).abs().powi(4);
            f.line(last, b, ink * energy);
            last = b;
        }
    }
    /// Scan-convert the convex front face, retaining the light refracted
    /// from the switch below. No adjustment to the surrounding film.
    fn glass(self, f: &mut Film, cam: &Lens, edge: &[V; N], transparency: f32) {
        let normal = cam.yaw.1 * cam.pitch.1;
        if normal <= 0.1 {
            return;
        }
        let poly = edge.map(|q| cam.project(self.position(q)));
        let top = poly.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let bottom = poly.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        for y in top as usize..(bottom as usize).min(f.height) {
            let mut x1 = f.width as f32;
            let mut x2 = 0_f32;
            let mut a = poly[N - 1];
            for &b in &poly {
                let z = y as f32;
                if (z < a.1) != (z < b.1) {
                    let cut = a.0 + (z - a.1) / (b.1 - a.1) * (b.0 - a.0);
                    x1 = x1.min(cut);
                    x2 = x2.max(cut);
                }
                a = b;
            }
            for x in x1 as usize..(x2 as usize).min(f.width) {
                let i = y * f.width + x;
                let u = (x as f32 - x1) / (x2 - x1);
                let v = (y as f32 - top) / (bottom - top);
                let stripe = (1. - (u * 1.04 - v * 0.53 - 0.39).abs() * 4.).max(0.);
                let glare = (u - 0.47).abs() + v * 0.4;
                let tint = BLUE.blend(IRIS, (u + v) * 0.35);
                f.radiance[i] = f.radiance[i] * transparency
                    + tint * (0.038 + 0.13 * glare)
                    + ICE * (stripe * stripe * 0.035);
            }
        }
    }
}

fn symbol(name: &str) -> &'static [u8] {
    use typebar::LIFT;
    match name {
        "space" => &[0x02, 0x05, 0x45, 0x42],
        "enter" => &[0x40, 0x43, 0x03, LIFT, 0x21, 0x03, 0x25],
        "left" => &[0x21, 0x03, 0x25, LIFT, 0x03, 0x43],
        "up" => &[0x02, 0x20, 0x42, LIFT, 0x20, 0x26],
        "right" => &[0x21, 0x43, 0x25, LIFT, 0x43, 0x03],
        "down" => &[0x04, 0x26, 0x44, LIFT, 0x20, 0x26],
        "[" => &[0x30, 0x10, 0x16, 0x36],
        "]" => &[0x10, 0x30, 0x36, 0x16],
        "/" => &[0x06, 0x40],
        "backspace" => &[0x21, 0x03, 0x25, 0x45, 0x41, 0x21, LIFT, 0x22, 0x34, LIFT, 0x32, 0x24],
        "alt" => &[0x01, 0x11, 0x35, 0x45, LIFT, 0x21, 0x41],
        s if s.len() == 1 => {
            typebar::path(s.as_bytes()[0].to_ascii_uppercase()).unwrap_or_default()
        }
        _ => &[],
    }
}

fn etch(f: &mut Film, cam: &Lens, name: &str, h: f32, stroke: f32) {
    if name == "escape" {
        for (i, ch) in ["E", "S", "C"].into_iter().enumerate() {
            let glyph = symbol(ch);
            carve(f, cam, glyph, (0.024, 0.029), V((i as f32 - 1.) * 0.137, 0., h), stroke);
        }
        return;
    }
    let glyph = symbol(name);
    let (sx, sy) = if name == "space" {
        (0.076, 0.036)
    } else if name.len() > 1 {
        (0.063, 0.049)
    } else {
        (0.053, 0.054)
    };
    carve(f, cam, glyph, (sx, sy), V(0., 0., h), stroke);
}

fn carve(f: &mut Film, cam: &Lens, glyph: &[u8], (sx, sy): (f32, f32), origin: V, stroke: f32) {
    let at = |mark: u8, x: f32, y: f32, z: f32| {
        cam.project(
            origin
                + V((f32::from(mark >> 4) - 2.) * sx + x, (f32::from(mark & 15) - 3.) * sy + y, z),
        )
    };
    let tone = GOLD.blend(ICE, 0.16);
    for part in glyph.split(|v| *v == typebar::LIFT) {
        for pair in part.windows(2) {
            let thickness = if sx < 0.03 { 0.008 } else { 0.015 };
            let a = pair[0];
            let b = pair[1];
            for i in 0..18 {
                let (s, c) = (i as f32 * 2.4).sin_cos();
                let r = thickness * (i as f32 / 18.).sqrt();
                let z = 0.016 * (1. - i as f32 / 18.);
                f.line(
                    at(a, c * r, s * r, z),
                    at(b, c * r, s * r, z),
                    tone * (0.41 + stroke * 0.33),
                );
            }
            f.line(at(a, 0., 0., -0.05), at(b, 0., 0., -0.05), GOLD * 0.14);
        }
        if let Some(&first) = part.first() {
            f.star(at(first, 0., 0., 0.), cam.scale * 0.019, ICE * (0.48 + stroke));
        }
    }
}

pub(super) fn draw(f: &mut Film, lens: &Lens, view: View, name: &str, stroke: f32) {
    let t = (1. - view.open).powi(3);
    let wide = name == "space";
    let cam = &Lens {
        scale: lens.scale.min(view.height as f32 * 0.827)
            * (if wide { 0.88 } else { 0.96 })
            * (1. - 0.24 * t),
        ..*lens
    };
    let curve = std::array::from_fn(|i| flange(i as f32 * TAU / N as f32));
    let dx = if wide { 0.553 } else { 0.362 };
    let dy = if wide { 0.215 } else { 0.352 };
    let stroke = stroke.clamp(-0.14, 1.);
    let bottom = -0.32;
    let shoulder = 0.122 - stroke * 0.178 + t * 0.053;
    let top = shoulder + 0.172;
    let tint = BLUE.blend(IRIS, 0.44);
    f.mist(cam.center, cam.scale * 0.68, cam.scale * 0.62, BLUE * 0.069);
    let plane = |d: f32, z: f32| Plane { x: dx + d, y: dy + d, z };
    for i in 0..3 {
        let z = bottom + i as f32 * 0.032;
        for j in 0..10 {
            let d = 0.028 * (1. - j as f32 * 0.062);
            plane(d, z + j as f32 * 0.0013).ring(
                f,
                cam,
                if j == 0 { AQUA * 0.69 } else { BLUE * 0.061 },
                &curve,
            );
        }
    }
    for i in 0..80 {
        let x = (i as f32 - 39.5) * (dx * 0.023);
        let a = cam.project(V(x, dy + 0.026, bottom));
        let b = cam.project(V(x, dy + 0.026, bottom + 0.07));
        let k = if i % 8 == 0 { 0.95 } else { 0.22 };
        f.line(a, b, ICE * k);
        if i % 8 == 0 {
            f.scatter(a, GOLD * 6.);
        }
    }
    for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
        let point = |z| cam.project(V(x * (dx - 0.068), y * (dy - 0.068), z));
        f.line(point(bottom), point(shoulder), tint * 0.66);
        f.star(point(bottom + 0.081), cam.scale * 0.019, ICE);
        for j in 0..25 {
            let t = j as f32 / 24.;
            let q = V(x * (dx - 0.068), y * (dy - 0.068), bottom + 0.081);
            let p = cam.project(q * t + V(0., 0., bottom + 0.081) * (1. - t));
            f.scatter(p, BLUE * 1.9);
        }
    }
    // Two plated terminals from the edge connector to the seat.
    let base = bottom + 0.079;
    for sign in [-1., 1.] {
        let end = V(sign * (dx - 0.087), dy - 0.055, base);
        let start = V(0.19 * sign, 0.03, base);
        let corner = V(end.0, start.1 + 0.046, base);
        for k in 0..4 {
            let s = V(k as f32 * sign * 0.008, 0., k as f32 * 0.002);
            let tint = if k == 1 || k == 2 { AQUA } else { GOLD };
            let at = |p: V| cam.project(p + s);
            f.line(at(start), at(corner), tint * 0.52);
            f.line(at(corner), at(end), tint * 0.52);
        }
        for k in 0..49 {
            let a = k as f32 / 48. * TAU;
            let (s, c) = a.sin_cos();
            let v = V(c * 0.015, s * 0.015, 0.);
            f.line(cam.project(end + v), cam.project(end + v - V(0., 0., 0.119)), GOLD * 0.23);
        }
        f.star(cam.project(end), cam.scale * 0.022, GOLD * 1.3);
    }
    for i in 0..120 {
        let (s, c) = (TAU * i as f32 / 120.).sin_cos();
        let at = |r, z| cam.project(V(r * c, r * s, z));
        for j in 0..2 {
            let d = j as f32 * 0.04;
            let ring = if i % 10 == 0 { ICE } else { BLUE * 0.38 };
            f.line(at(0.156, base + d), at(0.204, base + d), ring);
        }
        f.line(
            at(0.204, base),
            at(0.204, base + 0.042),
            if i % 5 == 0 { AQUA * 0.9 } else { IRIS * 0.27 },
        );
        f.line(at(0.058, base), at(0.058, base + 0.147), tint * 0.17);
        f.scatter(at(0.065, base + 0.142), GOLD * 0.72);
    }
    for (height, diameter, light) in
        [(base, 0.208, 0.88), (base + 0.043, 0.204, 0.74), (shoulder - 0.014, 0.17, 0.95)]
    {
        let mut last = None;
        for j in 0..=108 {
            let (s, c) = (TAU * j as f32 / 108.).sin_cos();
            let p = cam.project(V(c * diameter, s * diameter, height));
            if let Some(prev) = last {
                f.line(prev, p, ICE * light);
            }
            last = Some(p);
        }
    }
    let turns = 7.5;
    let mut last = None;
    for i in 0..=630 {
        let u = i as f32 / 630.;
        let z = bottom + 0.078 + (shoulder - bottom - 0.078) * u;
        let a = u * TAU * turns;
        let (s, c) = a.sin_cos();
        let at = cam.project(V(c * 0.124, s * 0.124, z));
        let color = GOLD.blend(ICE, 0.26 + 0.24 * c) * (1.05 + 0.6 * s + stroke);
        if let Some(prev) = last {
            f.line(prev, at, color);
        }
        f.mist(at, cam.scale * 0.017, cam.scale * 0.017, color * 0.28);
        last = Some(at);
    }
    for i in 0..4 {
        let angle = i as f32 * TAU * 0.25;
        let (s, c) = angle.sin_cos();
        for j in 0..21 {
            let r = (j as f32 - 10.) / 320.;
            let pt = |x, z| cam.project(V(c * x - r * s, s * x + r * c, z));
            let tint = if j % 20 == 0 { GOLD * 0.87 } else { BLUE * 0.056 };
            f.line(pt(0.073, shoulder), pt(0.073, shoulder - 0.163), tint);
        }
    }
    for j in 0..21 {
        let a = j as f32 / 20.;
        let w = if j == 20 || j == 0 {
            1.42
        } else if j % 5 == 0 {
            0.49
        } else {
            0.102
        };
        plane(0.013 - 0.052 * a * a, shoulder + 0.172 * a).ring(
            f,
            cam,
            tint.blend(ICE, a * 0.44) * w,
            &curve,
        );
    }
    for (i, pt) in curve.iter().enumerate() {
        let a = cam.project(plane(0.013, shoulder).position(*pt));
        let b = cam.project(plane(-0.04, top).position(*pt));
        let lit = hash(i as u32);
        f.line(a, b, AQUA * (0.059 + lit.powi(5) * 0.38));
        if i % 32 == 14 {
            f.star(b, cam.scale * 0.023, ICE * 1.3);
        }
    }
    let face = plane(-0.04, top);
    face.glass(f, cam, &curve, 0.09);
    face.ring(f, cam, ICE * 1.41, &curve);
    plane(-0.064, top + 0.005).ring(f, cam, BLUE * 1.2, &curve);
    etch(f, cam, name, top, stroke);
}
