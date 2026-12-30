//! Refocus many small scales on one large scale. Order at the entrance
//! pupils is the order of the watchlist. All the rays from one aperture
//! terminate at exactly one signed measurement on the ruled screen.
use super::*;
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq)]
pub struct Ray {
    /// A normalized location on the signed axis and the direction ink.
    pub gain: f32,
    pub rgb: [f32; 3],
}

#[derive(Clone, PartialEq)]
pub struct Focus {
    pub lanes: Vec<Option<Ray>>,
    pub selected: usize,
}

impl Focus {
    pub fn source(&self, i: usize) -> f32 {
        (i as f32 + 0.5) / self.lanes.len().max(1) as f32
    }

    pub fn output(gain: f32) -> f32 {
        0.5 + 0.485 * gain.clamp(-1., 1.)
    }

    pub const PLANE: f32 = 0.837;
    pub const PUPIL: f32 = 0.117;
}

impl Renderer {
    pub fn focus(&mut self, v: View, field: &Focus) -> &[u8] {
        let f = &mut self.film;
        f.start(v.width.max(2), v.height.max(2));
        let w = f.width as f32;
        let h = f.height as f32;
        let n = field.lanes.len().max(1) as f32;
        let gap = w / n;
        let radius = (gap * 0.39).min(h * 0.365);
        let small = h < w * 0.14;
        let y = h * Focus::PUPIL;
        let z = h * Focus::PLANE;
        let phase = 1. - (1. - v.open.clamp(0., 1.)).powi(3);
        let resolution = (w / 416.).clamp(0.73, 2.36);
        for (i, ray) in field.lanes.iter().enumerate() {
            let selected = i == field.selected;
            let origin = w * field.source(i);
            let source = V(origin, y, 0.);
            let Some(ray) = ray else {
                if !small {
                    f.line(source - V(radius, 0., 0.), source + V(radius, 0., 0.), ICE * 0.14);
                }
                continue;
            };
            let gain = if selected { 1.64 } else { 0.85 };
            let power = gain * resolution.sqrt() * phase;
            let ink = tone(ray.rgb);
            let tip = V(w * Focus::output(ray.gain), z, 0.);
            let rim = if selected { GOLD } else { ICE.blend(ink, 0.23) };

            // Inner/outer bevel and the reflection of the selected slit.
            let flat = (radius * 0.117).min(h * 0.056);
            let count = (radius * 3.7).ceil().clamp(28., 240.) as usize;
            for j in 0..count {
                let a = TAU * j as f32 / count as f32;
                let (s, c) = a.sin_cos();
                let p = source + V(radius * c, flat * s, 0.);
                f.scatter(p, rim * ((0.44 + c.powi(12) * 0.42) * power));
                if j % 3 == 0 {
                    f.scatter(p + V(0., 3. * resolution, 0.), rim * (0.28 * power));
                }
                if j % 7 == 0 {
                    f.line(
                        p,
                        source + V(radius * 0.87 * c, flat * 0.87 * s, 0.),
                        rim * (0.14 * power),
                    );
                }
            }
            f.mist(source, radius * 1.06, flat * 2.7, ink * (0.17 * power));

            // Two refracting surfaces bring a pupil to focus. Each fibre
            // has a fixed identity; no temporal noise as the slit slides.
            let rays = (radius * 0.51 + 6.).min(38.) as usize;
            let size = (origin - tip.0).abs().max(h);
            let stride = ((size / 3.).ceil() as usize).clamp(24, 104);
            for j in 0..=rays {
                let k = j as f32 / rays as f32;
                let index = ((i as u32) << 17) + ((j as u32) << 10);
                let (s, c) = (k * TAU).sin_cos();
                let light = ICE.blend(ink, 0.38 + 0.22 * s);
                let mut prev = source + V(c * radius, flat * s, 0.);
                let shift = 0.174 * s;
                let gain = power
                    * (0.027 + 0.065 * hash(index) + 0.036 * c.powi(10))
                    * if small { 0.75 } else { 1. };
                for l in 1..=stride {
                    let u = l as f32 / stride as f32;
                    let q = u * u * (3. - 2. * u);
                    let mut mid = source.blend(tip, q);
                    let lens = (1. - q) * (1. - 0.41 * (u * (PI + shift)).sin());
                    mid.0 += radius * (c + s * u * 0.75) * lens;
                    mid.0 += (tip.0 - source.0) * shift * q * (1. - q) * 0.52;
                    mid.1 = y + (z - y) * u + flat * s * (1. - q);
                    let color = light.blend(ink, u);
                    let a = gain * (0.89 + 0.91 * (6.1 * u).cos().abs());
                    if u <= phase {
                        f.line(prev, mid, color * a);
                        let grain = hash(index + l as u32);
                        if grain > 0.835 {
                            f.scatter(mid, color * (a * 13.));
                        }
                    }
                    prev = mid;
                }
            }
            if phase > 0.75 {
                let strength = ((phase - 0.75) * 4.) * power;
                f.star(tip, 3.4 * resolution, ink * strength);
                f.line(tip, tip + V(0., h * 0.134, 0.), ink * (1.6 * strength));
            }
        }
        f.resolve(v.dark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entrance_order_and_focus_are_independent() {
        let f = Focus { lanes: vec![None; 10], selected: 0 };
        assert_eq!(Focus::output(0.), 0.5);
        assert!(Focus::output(-1.) > 0. && Focus::output(1.) < 1.);
        for i in 0..10 {
            let x = f.source(i);
            assert!((i as f32 * 0.1..(i + 1) as f32 * 0.1).contains(&x));
            let v = i as f32 / 10.;
            assert!((Focus::output(v) + Focus::output(-v) - 1.).abs() < 1e-6);
        }
    }
}
