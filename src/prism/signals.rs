//! A set of thresholds sharing a single zero. A ring intersects the optical
//! axis at its exact distance. The standing fibres are the instrument,
//! independent of prices. There is deliberately no time series here.

use super::{Lens, View, light::*};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub x: f32,
    pub rgb: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub gates: Vec<Gate>,
    pub focus: Option<usize>,
}

pub fn x_at(width: f32, x: f32) -> f32 {
    width * (0.5 + x * 0.442)
}

pub(crate) fn draw(f: &mut Film, v: View, field: &Field) {
    let (w, h) = (v.width as f32, v.height as f32);
    let s = h.min(w * 0.306);
    let center = V(w * 0.5, h * 0.48, 0.);
    let radius = s * 0.319;
    let light = (s / 373.).clamp(0.64, 1.22) * if v.dark { 1. } else { 0.76 };
    let phase = v.open;
    let rise = 1. - (1. - phase).powi(3);
    let amplitude = rise * light;
    let sweep = (phase * 1.51 - 0.18).clamp(-0.18, 1.4);

    f.mist(center, s * 0.92, s * 0.56, ICE * (0.053 * amplitude));
    f.mist(center, s * 0.49, s * 0.54, GOLD * (0.081 * amplitude));
    for sign in [-1., 1.] {
        let dx = w * 0.442 * sign;
        let mut count = 0;
        let mut wavelength = V::default();
        let mut distance = 0_f32;
        let mut first = 1_f32;
        for q in &field.gates {
            if q.x * sign <= 0. {
                continue;
            }
            count += 1;
            wavelength += V(q.rgb[0], q.rgb[1], q.rgb[2]);
            distance = distance.max(q.x.abs());
            first = first.min(q.x.abs());
        }
        let ink = if count == 0 { ICE } else { wavelength * (1. / count as f32) };
        let pigment = ink.blend(ICE, 0.18);
        let energy = if count == 0 { 0.17 } else { 1. };
        let gain = amplitude * energy;
        let mult = if count == 0 { 0.4 } else { 1. };
        let focus = if count == 0 { 0. } else { 1. };
        f.mist(center + V(0.49 * dx, 0., 0.), dx.abs() * 0.68, s * 0.45, ink * (0.105 * gain));

        // A collimated bundle of fibres. A ray curls out of the common
        // hub and passes through the apertures; only the vertical rings,
        // never a wavelength or a turn of the fibre, are data marks.
        let slices = 208;
        let mut last = [V::default(); 120];
        let directions: [(f32, f32); 120] =
            std::array::from_fn(|j| (TAU * j as f32 / 120.).sin_cos());
        for i in 0..=slices {
            let t = i as f32 / slices as f32;
            let k = (t * PI).sin().max(0.);
            let falloff = (1. - ((t - distance) / 0.28).max(0.)).max(0.);
            let near = (1. - (t - first).abs() * 2.).max(0.);
            let glow = (1. - (sweep - t).abs() * 5.).max(0.) * phase;
            let focal = 1. - (-6.9 * t).exp();
            let aperture = (0.094 + 0.61 * focal + 0.235 * near * focus + 0.087 * k) * radius;
            let turns = (sign * (t * 1.43 + focal * 0.85 + phase * 0.12) * PI).sin_cos();
            let ends = ((1. - t) * 13.).min(1.);
            for (j, item) in last.iter_mut().enumerate() {
                let key = (i * 331 + j) as u32;
                let rand = hash(j as u32);
                let (y, z) = directions[j];
                let (sin, cos) = turns;
                let yy = cos * y + sin * z;
                let zz = cos * z - sin * y;
                let shape = 0.07 + y.abs().powi(4) * 0.99 + 0.04 * rand;
                let r = aperture * (0.08 + 0.92 * rise) * shape * mult;
                let p = center + V(dx * t, r * yy, r * zz);
                let intensity = 0.027 + 0.024 * rand + 0.61 * rand.powi(14);
                let weight = (0.76 + 0.47 * zz) * intensity * (0.65 + 0.75 * glow);
                let light = pigment.blend(ICE, rand * rand * 0.79)
                    * (weight * gain * (0.126 + falloff * 1.43) * ends);
                if i > 0 {
                    f.line(*item, p, light);
                }
                if hash(key + 103) < 0.108 {
                    let offset = V(hash(key + 51) - 0.5, hash(key + 21) - 0.5, 0.) * (s * 0.081);
                    f.scatter(p + offset, light * (hash(key + 10).powi(6) * 22.));
                }
                *item = p;
            }
        }
    }

    let crowd = field.gates.len().max(1) as f32;
    let sparse = (8. / crowd).min(1.);
    for (i, gate) in field.gates.iter().enumerate() {
        let focused = field.focus == Some(i);
        let [r, g, b] = gate.rgb;
        let ink = V(r, g, b);
        let at = V(x_at(w, gate.x), center.1, 0.);
        let r = radius;
        let pace = (1. - (sweep - gate.x.abs()).abs() * 5.).max(0.);
        let weight = if focused { 1.27 } else { 0.49 * sparse.sqrt() };
        let gain = amplitude * weight * (0.85 + pace * 0.71);
        let dispersion = (0.136 + 0.18 * gate.x.abs()) * if gate.x < 0. { -1. } else { 1. };
        if focused || crowd < 10. {
            f.mist(at, s * 0.33, s * 0.53, ink * (0.163 * gain));
        }
        let bands = if focused {
            44
        } else if crowd < 9. {
            17
        } else {
            4
        };
        let edges = if focused { 248 } else { 164 };
        for j in 0..bands {
            let key = (i * 127 + j) as u32;
            let a = j as f32 / bands as f32;
            let size = r * (0.77 + 0.23 * (a * 0.5 * PI).sin()) * rise;
            let d = (1. - a) * size * 0.066 * gate.x.signum();
            let luminance = if j == 0 || j == bands - 1 {
                2.13
            } else if j == bands / 2 {
                0.68
            } else {
                0.053 + 0.168 * hash(key)
            };
            let color = ink.blend(ICE, 0.43 * a);
            let mut prev = None;
            for k in 0..=edges {
                let theta = k as f32 / edges as f32 * TAU;
                let (sn, cs) = theta.sin_cos();
                let pos = at + V(size * dispersion * cs + d, sn * size, size * cs);
                let bright = 0.6 + 0.46 * cs;
                if let Some(old) = prev {
                    f.line(old, pos, color * (luminance * bright * gain));
                }
                if j == bands - 1 && k % 4 == 0 && focused {
                    let tilt = if k % 20 == 0 { 1.11 } else { 1.045 };
                    f.line(pos, at + (pos - at) * tilt, ICE * (1.04 * bright * gain));
                }
                prev = Some(pos);
            }
        }
        f.line(at + V(0., -r * rise, 0.), at + V(0., r * rise, 0.), ink * gain);
        for sign in [-1., 1.] {
            let cap = at + V(0., sign * r * rise, 0.);
            if focused || crowd < 10. {
                f.star(cap, s * 0.019, ink * gain);
            }
        }
        f.star(at, s * if focused { 0.052 } else { 0.021 }, ink * gain);
    }

    for i in 0..4 {
        let tilt = 0.028 + i as f32 * 0.053;
        let r = radius * rise * (0.46 + 0.19 * i as f32);
        let ink = GOLD.blend(ICE, i as f32 / 3.);
        let mut prev = None;
        for k in 0..=312 {
            let angle = k as f32 / 312. * TAU;
            let (y, z) = angle.sin_cos();
            let pos = center + V(tilt * r * z, r * y, 0.);
            if let Some(old) = prev {
                f.line(old, pos, ink * (amplitude * (0.29 + 0.55 * z.max(0.))));
            }
            if k % 3 == 0 && i == 3 {
                f.line(
                    pos,
                    center + (pos - center) * (if k % 39 == 0 { 1.094 } else { 1.042 }),
                    ICE * (amplitude * 0.52),
                );
            }
            prev = Some(pos);
        }
    }
    f.star(center, s * 0.054, GOLD * (amplitude * 2.5));
    f.star(center, s * 0.034, ICE * (amplitude * 2.3));
}

/// Resting bell, before any targets are set. A shape with no price axes.
pub(crate) fn bell(f: &mut Film, l: &Lens, v: View) {
    let t = 1. - (1. - v.open).powi(3);
    let s = l.scale;
    let energy = if v.dark { 1.6 } else { 1. };
    let (sy, cy) = ((1. - t) * 1.74).sin_cos();
    let place = |p: V| l.project(p.yaw((sy, cy))) - V(0., s * 0.048, 0.);
    let mut columns = [V::default(); 111];
    for i in 0..=312 {
        let a = i as f32 / 312. * TAU;
        let (x, z) = a.sin_cos();
        let main = i % 26 == 0;
        let reflect = (1. - (x * 0.82 + z * 0.31).abs()).powi(5);
        let seed = hash(i + 8);
        let ink = if main { ICE } else { BLUE.blend(AQUA, seed) };
        let mut previous = None;
        for (j, prior) in columns.iter_mut().enumerate() {
            let fz = j as f32 / 110.;
            let y = 0.213 - fz * 0.56;
            let r = 0.244 * (1. - fz.powi(4)).sqrt() + 0.116 * (1. - fz).powi(10);
            let pt = place(V(r * x * (t * 0.72 + 0.28), y, r * z * (t * 0.72 + 0.28)));
            let glow = (0.7 + pt.2) * t * energy;
            let tilt = (1. - fz).powi(8);
            let light =
                ink.blend(GOLD, tilt * 0.63).blend(ICE, reflect) * (glow * (0.23 + 0.45 * reflect));
            if let Some(prev) = previous {
                f.line(prev, pt, light * if main { 1.75 } else { 0.086 + seed.powi(3) * 0.37 });
            }
            if i > 0 {
                let shine = match j {
                    0 | 4 => 1.61,
                    6 | 30 | 84 => 0.75,
                    _ if j % 10 == 0 => 0.34,
                    _ => 0.032,
                };
                f.line(*prior, pt, ICE * (glow * shine));
            }
            let k = (j as u32 * 997) + i;
            let spray = s * (0.042 + hash(k + 109).powi(6) * 0.12);
            let offset = V(hash(k + 52) - 0.5, hash(k + 721) - 0.5, 0.) * spray;
            f.scatter(pt + offset, light * hash(k + 6).powi(5) * 5.);
            *prior = pt;
            previous = Some(pt);
        }
    }
    let core = place(V(0., 0.212, 0.));
    f.line(place(V(0., -0.18, 0.)), core, GOLD * energy);
    f.star(core, s * 0.047, GOLD * (t * energy * 2.2));
    for n in 0..6 {
        let radius = (0.344 + n as f32 * 0.054) * (0.62 + 0.38 * t);
        let mut prev = None;
        for i in 0..=330 {
            let (x, z) = (i as f32 / 330. * TAU).sin_cos();
            let pt = place(V(x * radius, 0.264, z * radius));
            if let Some(old) = prev {
                f.line(old, pt, ICE * ((0.86 + pt.2) * t * (0.43 - n as f32 * 0.07)));
            }
            prev = Some(pt);
        }
    }
}
