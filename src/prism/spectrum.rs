use super::{Lens, View, light::*};
use std::f32::consts::{PI, TAU};

fn curl(t: f32, u: f32, phase: f32) -> V {
    let theta = 0.63 + 5.023 * t + u * 0.18;
    let (si, co) = theta.sin_cos();
    let (s, c) = (theta * 1.6 - u * 0.68 - phase * 0.75).sin_cos();
    let r = 0.355 + 0.142 * u * c + 0.021 * s;
    let z = 0.203 * u * s + 0.1 * (theta * 2.).cos();
    V(co * r, si * r, z)
}

/// Every point of the engraving can be followed through a change in
/// section. An interrupted fold simply starts from the current mixture.
fn loft(t: f32, u: f32, phase: f32, weights: [f32; 5]) -> V {
    let mut p = V::default();
    if weights[0] > 0. {
        p += curl(t, u, phase) * weights[0];
    }
    if weights[1] > 0. {
        // Two curved edges of a long lenticular screen.
        let (s, c) = (t * TAU).sin_cos();
        let r = 0.44 + 0.04 * (u * PI).cos();
        let y = 0.275 * u * (1. - 0.31 * c * c);
        p +=
            V(c * r, y - 0.094 * s, 0.26 * s).yaw((0.41_f32).sin_cos()).pitch((0.32_f32).sin_cos())
                * weights[1];
    }
    if weights[2] > 0. {
        // Several helices converge and part again.
        let a = TAU * t;
        let (s, c) = a.sin_cos();
        let (h, k) = (3. * a + u * 1.25).sin_cos();
        p += V(c * (0.32 + 0.118 * k), s * (0.32 + 0.118 * k), 0.118 * h + 0.11 * u)
            .pitch((-0.65_f32).sin_cos())
            * weights[2];
    }
    if weights[3] > 0. {
        // Layered, square-cut leaves.
        let a = TAU * t + u * 0.4;
        let (s, c) = a.sin_cos();
        let r = (c.powi(6) + s.powi(6)).powf(-1. / 6.) * (0.352 - 0.033 * u.abs());
        p += V(r * c, 0.222 * u, r * s).pitch((-0.64_f32).sin_cos()).yaw((0.28_f32).sin_cos())
            * weights[3];
    }
    if weights[4] > 0. {
        // A concertina of folds, like a pocket field guide.
        let a = TAU * (t - 0.5) * 0.748;
        let (s, c) = a.sin_cos();
        let pleat = ((t * 13.).fract() - 0.5).abs() * 2.;
        let r = (0.324 + u * 0.159) * (1. - 0.09 * pleat);
        p += V(s * r, 0.077 - c * r, (pleat - 0.5) * 0.12 + u * 0.12).pitch((0.12_f32).sin_cos())
            * weights[4];
    }
    p
}

fn shade(t: f32, u: f32, z: f32) -> V {
    let k = (t * 3. - 0.16 * u) * PI;
    let a = (0.5 + 0.5 * k.cos()).powi(2);
    let b = (0.5 + 0.5 * (k + 1.7).cos()).powi(3);
    let color = V(0.22, 0.09, 1.).blend(AQUA, a).blend(ICE, b * 0.88);
    color * (0.55 + (z + 0.48) * 1.0 + b * 0.94)
}

pub fn spectrum(f: &mut Film, l: &Lens, v: View, weights: [f32; 5]) {
    let phase = v.open;
    let s = l.scale * 0.84;
    let l = &Lens { scale: s, ..*l };
    let p = l.center;
    f.mist(p, s * 0.81, s * 0.61, BLUE * 0.058);
    f.mist(p, s * 0.52, s * 0.30, IRIS * 0.07);
    for j in 0..180 {
        let u = j as f32 / 179. * 2. - 1.;
        let high =
            if j % 30 == 0 || j == 179 { 0.99 } else { 0.075 + 0.62 * hash(j + 417).powi(6) };
        let mut prev = None;
        for i in 0..=320 {
            let t = i as f32 / 320.;
            let pos = l.project(loft(t, u, phase, weights));
            let col = shade(t, u, pos.2);
            if let Some(a) = prev {
                f.line(a, pos, col * high);
            }
            prev = Some(pos);
            if hash(j * 323 + i) > 0.981 {
                f.scatter(pos, col * (0.29 + 2.12 * hash(i * 14 + j)));
            }
        }
    }
    for i in 0..=130 {
        let t = i as f32 / 130.;
        let mut last = None;
        for j in 0..=31 {
            let u = j as f32 / 31. * 2. - 1.;
            let pos = l.project(loft(t, u, phase, weights));
            let col = shade(t, u, pos.2);
            let w = if i == 0 || i == 130 {
                2.5
            } else if i % 13 == 0 {
                0.52
            } else {
                0.045
            };
            if let Some(p) = last {
                f.line(p, pos, col * w);
            }
            if j == 31 && i % 13 == 0 {
                f.star(pos, s * 0.0085, col * 1.8);
            }
            last = Some(pos);
        }
    }
    for i in 0..19900 {
        let u = hash(i * 3 + 1) * 2. - 1.;
        let t = hash(i * 3 + 2);
        let pos = loft(t, u, phase, weights);
        let mut p = l.project(pos);
        let dist = hash(i * 3 + 3).powi(6) * s * 0.28;
        p.0 += dist * (hash(i * 3 + 173) - 0.5);
        p.1 += dist * (hash(i * 3 + 225) - 0.5);
        let col = shade(t, u, p.2);
        f.scatter(p, col * (0.09 + 0.83 * hash(i * 17).powi(5)));
    }
    for j in 0..3 {
        let r = 0.56 + j as f32 * 0.02;
        let mark = |t: f32, r: f32| {
            let (y, x) = t.sin_cos();
            l.project(V(r * x, r * y, 0.))
        };
        let mut prev = None;
        for i in 0..=480 {
            let t = i as f32 / 480. * TAU;
            let pos = mark(t, r);
            if let Some(b) = prev
                && j != 1
                && (j == 0 || i % 32 < 17)
            {
                f.line(b, pos, ICE * 0.125);
            }
            if j == 1 {
                let col = if i % 20 == 0 { GOLD * 1.4 } else { ICE * 0.29 };
                f.line(pos, mark(t, r + if i % 20 == 0 { 0.023 } else { 0.007 }), col);
            }
            prev = Some(pos);
        }
    }
    for i in 0..290 {
        let t = i as f32 / 290.;
        let a = t * TAU;
        let (y, x) = a.sin_cos();
        let r = if i % 3 == 0 { 0.342 } else { 0.18 };
        let ray = V(x, y, 0.);
        f.line(l.project(ray * 0.108), l.project(ray * r), ICE * 0.046);
    }
    for i in -16i32..=16 {
        let x = i as f32 * 0.00145;
        let col =
            if i.abs() == 16 { GOLD * 2.8 } else { GOLD * (0.03 + 0.14 * hash((i + 16) as u32)) };
        f.line(l.project(V(x, -0.067, 0.)), l.project(V(x, 0.14, 0.)), col);
    }
    f.line(l.project(V(0., -0.198, 0.)), l.project(V(0., 0.241, 0.)), GOLD * 2.3);
    for v in [-0.067, 0.14] {
        f.line(l.project(V(-0.024, v, 0.)), l.project(V(0.024, v, 0.)), GOLD * 3.);
    }
    let point = l.project(V(0., -0.067, 0.));
    f.mist(point, s * 0.09, s * 0.35, GOLD * 0.15);
    f.mist(point, s * 0.21, s * 0.21, GOLD * 0.2);
    f.star(point, s * 0.024, GOLD * 3.4);
}
