//! The two halves of a price trial. Each actual observation is a section
//! in the x/y plane. Interior filaments stay inside their corresponding
//! signed interval throughout the fold. They are material, not other paths.
use super::{View, light::*};
use std::f32::consts::{PI, TAU};

/// Available move on each side as a fraction of the requested range.
/// The outer tips can be cut off by the nearest reported liquidation.
#[derive(Clone, Debug, PartialEq)]
pub struct Wings {
    pub spans: [f32; 2],
    /// Equally spaced samples from zero to the corresponding stop.
    /// [positive contribution, negative contribution, net] / y scale.
    pub sections: [Vec<[f32; 3]>; 2],
    pub inks: [[f32; 3]; 2],
}

pub fn x(u: f32, w: f32) -> f32 {
    w * (0.5 + 0.433 * u)
}
pub fn y(v: f32, h: f32) -> f32 {
    h * (0.464 - 0.368 * v)
}

#[derive(Clone, Copy)]
struct Wing {
    root: V,
    span: f32,
    tint: V,
    open: f32,
    half: f32,
    energy: f32,
}

impl Wing {
    fn draw(self, film: &mut Film, entries: &[[f32; 3]], index: usize) {
        if entries.len() < 2 {
            return;
        }
        let peak = entries.last().unwrap()[index];
        let height = peak.abs() * self.half;
        if height < 0.05 || self.span.abs() < 0.12 {
            return;
        }
        let n = entries.len() - 1;

        let bright = self.tint.blend(ICE, 0.5);
        let base = if peak > 0. { BLUE } else { IRIS };
        let width = self.span.abs();
        let energy = (height / 143.).clamp(0.05, 1.17) * self.energy;
        let open = self.open;
        let at = |u: f32, strength: f32, phase: f32| {
            let a = PI * u;
            let turn = phase * 3.71 + (0.17 + (1. - open) * 1.03) * TAU + u * 4.1;
            let twist = 0.5 + 0.47 * turn.cos();
            let rib = strength * (0.71 + 0.29 * (2.8 * a).cos()) * a.sin();
            let level = (twist * strength) * 0.91 + rib * 0.31;
            let z = turn.sin() * strength;
            let u = (u + z * 0.064 * a.sin()).clamp(0., 1.);
            let f = u * n as f32;
            let i = f as usize;
            let e = entries[i][index];
            let v = e + (entries[(i + 1).min(n)][index] - e) * (f - i as f32);
            self.root + V(self.span * u, -self.half * v * level.clamp(0., 1.), z)
        };
        if open <= 0.001 {
            let mut last = self.root;
            for (i, row) in entries.iter().enumerate().skip(1) {
                let end =
                    self.root + V(self.span * i as f32 / n as f32, -self.half * row[index], 0.);
                film.line(last, end, self.tint * self.energy * 1.65);
                last = end;
            }
            return;
        }
        let fibers = (height * 1.26).clamp(26., 174.) as u32;
        for j in 0..fibers {
            let phase = j as f32 / fibers as f32;
            let mut prev = self.root;
            let layer = 1. - 0.145 * (phase * 11.).sin().powi(2);
            for i in 1..=n {
                let u = i as f32 / n as f32;
                let b = at(u, layer, phase);
                let light = (phase * 9.6 + u * 2.4 + 0.4).cos() * 0.5 + 0.5;
                let refraction = light.powi(22);
                let tint = base.blend(self.tint, 0.46 + 0.44 * phase).blend(ICE, refraction * 0.6);
                let scale = if j % 17 == 0 { 2. } else { 1. };
                let e = 0.065 + 0.049 * b.2 + refraction * 0.21;
                film.line(
                    prev,
                    b,
                    tint * (scale * open * e * energy * 180. / fibers as f32 * u.powf(0.79)),
                );
                prev = b;
            }
        }
        for i in (0..=n).rev().step_by(4) {
            let u = i as f32 / n as f32;
            let mut a = at(u, 1., 0.);
            for j in 1..=96 {
                let phase = j as f32 / 96.;
                let layer = 1. - 0.145 * (phase * 11.).sin().powi(2);
                let b = at(u, layer, phase);
                let boost = if i == n {
                    1.9
                } else if i % 16 == 0 {
                    1.1
                } else {
                    0.32
                };
                film.line(a, b, bright * ((0.14 + 0.071 * b.2) * boost * u * energy * open));
                a = b;
            }
        }
        let mut last = self.root;
        for (i, row) in entries.iter().enumerate().skip(1) {
            let u = i as f32 / n as f32;
            let end = self.root + V(self.span * u, -self.half * row[index], 0.);
            film.line(last, end, self.tint * self.energy * 1.65);
            let start = self.root + V(self.span * u, 0., 0.);
            let c = if i == n {
                1.8
            } else if i % 16 == 0 {
                0.52
            } else {
                0.068
            };
            film.line(start, end, self.tint * (c * self.energy * open));
            last = end;
        }
        for j in 0..(height * width * 0.041).min(6300.) as u32 {
            let u = hash(j + 34456).sqrt();
            let p = at(u, hash(j + 9887).sqrt(), hash(j + 1154));
            let alpha = energy * open * (0.22 + 2.9 * hash(j + 7214).powi(18));
            film.scatter(p, bright * alpha);
        }
        film.star(last, 4.6 * energy, bright * self.energy);
        film.mist(last, width * 0.36, height * 0.81, self.tint * (0.116 * open * energy));
    }
}

pub(crate) fn draw(f: &mut Film, v: View, wings: &Wings) {
    let (w, h) = (v.width as f32, v.height as f32);
    let root = V(x(0., w), y(0., h), 0.);
    let energy = (w / 1250.).clamp(0.75, 1.43) * if v.dark { 1. } else { 0.77 };
    let open = v.open.clamp(0., 1.);
    for (s, &width) in wings.spans.iter().enumerate() {
        let span = width * (if s == 0 { -1. } else { 1. });
        let entries = &wings.sections[s];
        if entries.len() < 2 || width <= 0. {
            continue;
        }
        let dx = x(span, w) - root.0;
        for (j, [r, g, b]) in wings.inks.into_iter().enumerate() {
            Wing { root, span: dx, tint: V(r, g, b), open, half: root.1 - y(1., h), energy }
                .draw(f, entries, j);
        }
        let mut prev = root;
        for (i, row) in entries.iter().enumerate().skip(1) {
            let u = i as f32 / (entries.len() - 1) as f32;
            let end = V(root.0 + dx * u, y(row[2], h), 0.);
            let hue = V(1., 0.94, 0.71).blend(ICE, 0.3);
            f.line(prev, end, hue * (energy * 4.7));
            if i % 4 == 0 {
                let blur = (dx.abs() * 0.135).clamp(2., w.max(2.));
                f.mist(end, blur, 10., hue * (energy * 0.097));
            }
            prev = end;
        }
        f.star(prev, 5. * energy, V(1., 0.85, 0.48) * energy * 1.33);
    }
    let radius = h * 0.153 * open;
    for r in [0.74, 0.98, 1.] {
        let at = |a: f32| root + V(a.cos() * radius * 0.245 * r, a.sin() * radius * r, 0.);
        let mut prev = at(0.);
        for j in 1..=120 {
            let a = j as f32 * TAU / 120.;
            let end = at(a);
            f.line(prev, end, ICE * ((0.145 + a.cos() * 0.075) * energy * open));
            prev = end;
        }
    }
    f.star(root, 7.9 * energy, ICE * 2.4);
}
