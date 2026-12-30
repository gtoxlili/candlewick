//! Orthographic projection, a translucent depth pass and analytic line
//! coverage. Wirework uses subpixel exposure, even at desktop-panel size.
use super::{Camera, Film, Light, V, mesh::*, shade, smooth};
use crate::light::{AQUA, BLUE, GOLD, ICE, IRIS, hash};

#[derive(Default)]
pub(crate) struct Layer {
    // Camera-space z, in model units. Only the projected object needs
    // depth buffering, so values behind it never affect other instruments.
    depth: Vec<f32>,
    reflection: Vec<f32>,
    halo: Vec<V>,
    scratch: Vec<V>,
}

#[inline]
fn cross(a: V, b: V) -> V {
    V(a.1 * b.2 - a.2 * b.1, a.2 * b.0 - a.0 * b.2, a.0 * b.1 - a.1 * b.0)
}
#[inline]
fn dot(a: V, b: V) -> f32 {
    a.0 * b.0 + a.1 * b.1 + a.2 * b.2
}

#[derive(Clone, Copy)]
struct Shade {
    base: V,
    shine: V,
    shadow: f32,
    tilt: f32,
}

fn lighting(cam: Camera, panel: &Panel, light: Light, reveal: f32) -> Shade {
    let vertices = panel.points;
    let normal = cross(vertices[1] - vertices[0], vertices[2] - vertices[0]);
    let mut normal = normal * (1. / dot(normal, normal).max(1e-10).sqrt());
    let eye = cam.turn(normal);
    if eye.2 < 0. {
        normal = normal * (-1.);
    }
    let lambert = dot(normal, light.sun).max(0.) * light.day;
    let fresnel = (1. - eye.2.abs()).clamp(0., 1.).powi(4);
    let top = normal.1.max(0.);
    let (pigment, exposure, shadow) = match panel.finish {
        Material::Glass => (BLUE.blend(AQUA, 0.39), 0.071 + 0.13 * fresnel, 0.39),
        Material::Steel => (ICE.blend(BLUE, 0.24), 0.103 + 0.065 * top, 0.68),
        Material::Stone => (V(0.81, 0.91, 1.), 0.189 + 0.13 * top, 0.57),
        Material::Shade => (IRIS.blend(BLUE, 0.71), 0.037, 0.62),
        Material::Bullion => (V(1., 0.53, 0.10), 0.31 + 0.16 * top, 0.61),
    };
    let color = pigment.blend(light.warm, lambert * 0.46);
    let available = reveal * cam.energy;
    let base = color * (available * exposure * (0.52 + 0.13 * light.day + 1.11 * lambert));
    let shine =
        color.blend(light.warm, 0.28) * (available * (0.131 + 0.35 * lambert + 0.22 * fresnel));
    let tilt = eye.0 * 0.055 * eye.2.signum() + light.sun.0 * 0.042;
    Shade { base, shine, shadow: shadow * reveal, tilt }
}

impl Layer {
    fn triangle(&mut self, f: &mut Film, [a, b, c]: [V; 3], tone: Shade) {
        let e = b - a;
        let l = c - a;
        let det = e.0 * l.1 - l.0 * e.1;
        if det.abs() < 0.006 {
            return;
        }
        let x0 = (a.0.min(b.0).min(c.0) as usize).min(f.width);
        let x1 = (a.0.max(b.0).max(c.0).ceil() as usize).min(f.width);
        let y0 = (a.1.min(b.1).min(c.1) as usize).min(f.height);
        let y1 = (a.1.max(b.1).max(c.1).ceil() as usize).min(f.height);
        let dx = V(l.1, -e.1, e.2 * l.1 - l.2 * e.1) * (1. / det);
        let dy = V(-l.0, e.0, l.2 * e.0 - e.2 * l.0) * (1. / det);
        let offset = V(0., 0., a.2) + dx * (x0 as f32 - a.0);
        let reference = f.width as f32;
        for y in y0..y1 {
            let mut current = offset + dy * (y as f32 - a.1);
            for x in x0..x1 {
                let index = y * f.width + x;
                let V(u, v, z) = current;
                if u >= -0.0001 && v >= -0.0001 && u + v <= 1.0001 && z > self.depth[index] {
                    self.depth[index] = z;
                    let along = (x as f32 + y as f32 * 0.49) / reference + tone.tilt;
                    let glint = (1. - (along * 4.3 - 2.76).abs()).max(0.).powi(4);
                    let strength = glint
                        + 0.50 * (1. - (along * 21. - 16.12).abs()).max(0.).powi(3)
                        + 0.25 * (1. - (along * 72. - 52.32).abs()).max(0.).powi(2);
                    // A secondary reflection in the same shell is dimmed
                    // rather than added as though it were another light.
                    f.radiance[index] =
                        f.radiance[index] * (1. - tone.shadow) + tone.base + tone.shine * strength;
                    self.reflection[index] = tone.shadow;
                }
                current += dx;
            }
        }
    }

    #[inline]
    fn transmission(&self, f: &Film, p: V) -> f32 {
        if p.0 < 0. || p.1 < 0. || p.0 >= f.width as f32 || p.1 >= f.height as f32 {
            return 0.;
        }
        let offset = p.0 as usize + p.1 as usize * f.width;
        let dz = self.depth[offset] - p.2;
        if dz < 0.009 {
            1.
        } else {
            let pane = self.reflection[offset];
            let base = 1. - (pane * 2.3).min(0.966);
            base + (1. - base) * (1. - (dz - 0.009) * 34.).clamp(0., 1.)
        }
    }

    fn engrave(&self, f: &mut Film, a: V, b: V, ink: V, strong: bool) {
        let d = b - a;
        let len = (d.0 * d.0 + d.1 * d.1).sqrt();
        if len <= 0.01 {
            return;
        }
        let n = (len * 1.13).ceil().clamp(1., 4096.);
        let step = d * (1. / n);
        let packet = ink * (len / n);
        let bias = V(-d.1, d.0, 0.) * (0.88 / len);
        for i in 0..n as usize {
            let at = a + step * (i as f32 + 0.5);
            let tint = packet * self.transmission(f, at);
            f.scatter(at, tint);
            if strong {
                f.scatter(at + bias, tint * 0.32);
                f.scatter(at - bias, tint * 0.32);
            }
        }
    }

    pub(super) fn render(
        &mut self,
        f: &mut Film,
        model: &Mesh,
        cam: Camera,
        light: Light,
        phase: f32,
    ) {
        if phase <= 0. {
            return;
        }
        let size = f.width * f.height;
        self.depth.resize(size, -9.);
        self.depth.fill(-9.);
        self.reflection.resize(size, 0.);
        let frontier = phase * 1.54 - 0.14;
        let activation = |y: f32| smooth((frontier - y + 0.15) * 5.7);
        let height = |v: V| V(v.0, v.1.min(frontier.max(0.)), v.2);
        for panel in &model.panels {
            let top = panel.points.into_iter().map(|p| p.1).fold(0., f32::max);
            let alpha = activation(top);
            if alpha < 0.015 {
                continue;
            }
            let tone = lighting(cam, panel, light, alpha);
            let [a, b, c, d] = panel.points.map(|v| cam.project(height(v)));
            self.triangle(f, [a, b, c], tone);
            self.triangle(f, [a, c, d], tone);
        }
        let density = (cam.scale / 283.).clamp(0.37, 1.6);
        for (i, beam) in model.wires.iter().enumerate() {
            let Beam { a, b, tone, energy } = *beam;
            let alpha = activation(a.1.max(b.1));
            let line = shade(tone, light);
            if alpha > 0. {
                let flicker = 0.83 + hash(i as u32 + 98) * hash(i as u32 + 19) * 0.71;
                let highlight = if tone == Ink::Window {
                    1.31
                } else if energy > 1.25 {
                    1.32
                } else {
                    0.97
                };
                let ink = line * (cam.energy * alpha * energy * density * flicker * highlight);
                self.engrave(
                    f,
                    cam.project(height(a)),
                    cam.project(height(b)),
                    ink,
                    energy * density > 1.13,
                );
            }
            // During the scan every unassembled beam contributes a short
            // packet. Deterministic by beam index, even on interrupted turns.
            if alpha < 1. {
                let j = i as u32;
                let t = hash(j + 617);
                let target = a * (1. - t) + b * t;
                let gap = (target.1 - frontier + 0.15).clamp(0., 1.);
                let shift =
                    V(hash(j + 778) * 2. - 1., hash(j + 976) * 0.61, hash(j + 608) * 2. - 1.);
                let at = V(target.0, target.1.min(frontier.max(0.)), target.2) + shift * gap;
                let color = line.blend(ICE, 0.33)
                    * ((1. - alpha)
                        * (1. - gap)
                        * phase
                        * cam.energy
                        * (0.61 + 3. * hash(j + 714).powi(8)));
                f.scatter(cam.project(at), color);
            }
        }
        for &(at, tone, power) in &model.sparks {
            let p = cam.project(at);
            let k = activation(at.1) * self.transmission(f, p);
            if k > 0.011 {
                f.star(
                    p,
                    (cam.scale * 0.021).clamp(2.4, 8.6) * power.sqrt(),
                    shade(tone, light) * (cam.energy * k * power),
                );
            }
        }
        if phase < 1. && frontier > 0. && frontier < 1.28 {
            let center = cam.project(V(0., frontier, 0.));
            let energy = cam.energy * (phase * std::f32::consts::PI).sin();
            f.mist(
                center,
                cam.scale * 1.16,
                cam.scale * 0.094,
                light.warm.blend(GOLD, 0.07) * (energy * 0.13),
            );
        }
    }
}

/// Two low resolution, separable diffusion passes. Only bright edges
/// scatter appreciably. No extra surface is allocated between frames.
impl Layer {
    pub(super) fn diffuse(&mut self, f: &mut Film, cam: Camera) {
        let w = f.width.div_ceil(4);
        let h = f.height.div_ceil(4);
        self.halo.resize(w * h, V::default());
        self.halo.fill(V::default());
        self.scratch.resize(w * h, V::default());
        for (y, row) in f.radiance.chunks_exact(f.width).enumerate() {
            let offset = y / 4 * w;
            for (x, &c) in row.iter().enumerate() {
                let peak = c.0.max(c.1).max(c.2);
                if peak > 0.36 {
                    self.halo[offset + x / 4] += c * ((peak - 0.36).min(0.94) / 16.);
                }
            }
        }
        let pass = |input: &[V],
                    out: &mut [V],
                    span: usize,
                    count: usize,
                    stride: usize,
                    step: usize,
                    k: f32| {
            for r in 0..count {
                let start = r * step;
                let mut a = V::default();
                for i in 0..span {
                    let j = start + i * stride;
                    a = a + (input[j] - a) * k;
                    out[j] = a;
                }
                for i in (0..span).rev() {
                    let j = start + i * stride;
                    a = a + (out[j] - a) * k;
                    out[j] = a;
                }
            }
        };
        let k = (124. / cam.scale.max(75.)).clamp(0.29, 0.67);
        pass(&self.halo, &mut self.scratch, w, h, 1, w, k);
        pass(&self.scratch, &mut self.halo, h, w, w, 1, k);
        for (y, row) in f.radiance.chunks_exact_mut(f.width).enumerate() {
            let top = y / 4 * w;
            let bottom = (top + w).min((h - 1) * w);
            let v = (y % 4) as f32 * 0.25;
            for (i, c) in row.iter_mut().enumerate() {
                let x = i / 4;
                let a = self.halo[top + x].blend(self.halo[bottom + x], v);
                let next = (x + 1).min(w - 1);
                let b = self.halo[top + next].blend(self.halo[bottom + next], v);
                *c += a.blend(b, (i % 4) as f32 * 0.25) * 0.38;
            }
        }
    }
}
