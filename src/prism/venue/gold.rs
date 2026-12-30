//! A study in warm and cool metal. An invented Shanghai vault with a
//! turned locking wheel. Its decorative ingots never represent holdings.
use super::{
    V,
    mesh::{Ink, Ink::*, Material, Material::*, Mesh},
};
use std::f32::consts::TAU;

const C: V = V(-0.147, 0.627, -0.133);

fn pt(r: f32, t: f32, z: f32) -> V {
    let (s, c) = t.sin_cos();
    C + V(c * r, s * r, z)
}

fn ring(m: &mut Mesh, r: f32, z: f32, ink: Ink, weight: f32) {
    m.path((0..=116).map(|j| pt(r, TAU * j as f32 / 116., z)), ink, weight);
}

fn lathe(m: &mut Mesh, r0: f32, z0: f32, r1: f32, z1: f32, kind: Material) {
    for j in 0..72 {
        let a = TAU * j as f32 / 72.;
        let b = TAU * (j + 1) as f32 / 72.;
        m.face([pt(r0, a, z0), pt(r1, a, z1), pt(r1, b, z1), pt(r0, b, z0)], kind);
    }
}

fn casting(m: &mut Mesh, c: V) {
    let base = |p: V, x: f32, z: f32| {
        [p + V(-x, 0., -z), p + V(x, 0., -z), p + V(x, 0., z), p + V(-x, 0., z)]
    };
    let top = c + V(0., 0.086, 0.);
    let lo = base(c, 0.089, 0.167);
    let hi = base(top, 0.07, 0.14);
    m.face(hi, Bullion);
    for i in 0..4 {
        let j = (i + 1) % 4;
        m.face([lo[i], lo[j], hi[j], hi[i]], Bullion);
        m.line(lo[i], lo[j], Gold, 1.45);
        m.line(hi[i], hi[j], Gold, 1.86);
        m.line(lo[i], hi[i], Gold, 1.03);
    }
    m.ring(top, 0.026, 0.028, White, 0.58);
    for j in 0..4 {
        let x = top + V(-0.035, 0.001, 0.058 + 0.012 * j as f32);
        m.line(x, x + V(0.07, 0., 0.), Gold, 0.97);
    }
}

pub(super) fn exchange() -> Mesh {
    let mut m = Mesh::default();
    for i in 0..5 {
        let t = i as f32 * 0.017;
        m.slab(V(0., t, 0.), (0.792 - t, 0.505 - t), 0.013, if i == 2 { Gold } else { Pale }, 0.63);
    }
    m.block(V(-0.578, 0.082, -0.453), V(0.267, 0.19, 0.165), Steel, White, 1.1);
    for s in [-1., 1.] {
        let x = C.0 + 0.364 * s;
        m.block(V(x - 0.045, 0.085, -0.411), V(x + 0.045, 0.365, 0.101), Steel, Gold, 0.91);
    }
    for (r0, z0, r1, z1, finish) in [
        (0., -0.297, 0.478, -0.297, Steel),
        (0.478, -0.297, 0.527, -0.248, Steel),
        (0.527, -0.248, 0.527, 0.141, Glass),
        (0.527, 0.141, 0.558, 0.193, Steel),
        (0.558, 0.193, 0.558, 0.237, Steel),
        (0.558, 0.237, 0.523, 0.258, Steel),
        (0.523, 0.258, 0.477, 0.258, Stone),
        (0.477, 0.258, 0.458, 0.211, Shade),
        (0.458, 0.211, 0.41, 0.244, Bullion),
        (0.41, 0.244, 0.386, 0.264, Steel),
        (0.386, 0.264, 0.373, 0.271, Steel),
        (0.373, 0.271, 0.339, 0.271, Shade),
        (0.339, 0.271, 0.326, 0.282, Steel),
        (0.326, 0.282, 0., 0.282, Glass),
        (0.131, 0.283, 0.102, 0.35, Steel),
        (0.102, 0.35, 0.071, 0.38, Bullion),
        (0.071, 0.38, 0., 0.38, Shade),
        (0.035, 0.38, 0.035, 0.457, Bullion),
    ] {
        lathe(&mut m, r0, z0, r1, z1, finish);
    }
    for (r, z, tone, k) in [
        (0.478, -0.298, Pale, 1.),
        (0.527, -0.248, White, 1.1),
        (0.527, 0.137, Gold, 1.3),
        (0.556, 0.235, White, 1.7),
        (0.524, 0.259, White, 1.05),
        (0.475, 0.259, Gold, 1.61),
        (0.411, 0.247, White, 0.89),
        (0.381, 0.271, Pale, 1.2),
        (0.344, 0.271, White, 1.03),
        (0.326, 0.283, Gold, 1.56),
        (0.309, 0.286, Aqua, 0.79),
        (0.159, 0.287, Pale, 1.1),
        (0.129, 0.288, White, 1.3),
        (0.104, 0.352, Gold, 1.8),
        (0.071, 0.38, Gold, 1.23),
    ] {
        ring(&mut m, r, z, tone, k);
    }
    for i in 0..8 {
        ring(&mut m, 0.528, -0.238 + 0.052 * i as f32, if i % 4 == 0 { White } else { Aqua }, 0.5);
    }
    for i in 0..84 {
        let t = TAU * i as f32 / 84.;
        m.line(
            pt(0.528, t, -0.238),
            pt(0.528, t, 0.144),
            Pale,
            if i % 7 == 0 { 1.37 } else { 0.36 },
        );
        m.line(pt(0.451, t, 0.227), pt(0.417, t, 0.249), Gold, 0.62);
        m.line(pt(0.379, t, 0.272), pt(0.348, t, 0.272), Pale, 0.66);
        if i % 7 == 0 {
            let radius = |n: i32, r: f32| {
                let (s, c) = (TAU * n as f32 / 6.).sin_cos();
                pt(0.50, t, 0.268) + V(r * c, r * s, 0.)
            };
            for r in [0.008, 0.017] {
                m.path((0..=6).map(|i| radius(i, r)), Gold, 1.02);
            }
            m.spark(radius(1, 0.009), Gold, 0.47);
            for j in 0..7 {
                let a = t + (j as f32 - 3.) * 0.032;
                m.line(
                    pt(0.141, a + 0.06, 0.296),
                    pt(0.31, a - 0.034, 0.295),
                    if j == 0 || j == 6 { White } else { Azure },
                    0.69,
                );
            }
        }
    }
    for k in 0..6 {
        let t = TAU * k as f32 / 6. + 0.24;
        let hand = pt(0.256, t, 0.478);
        for j in 0..8 {
            let a = t + (j as f32 - 3.5) * 0.013;
            m.line(
                pt(0.043, a, 0.441),
                pt(0.215, a, 0.467),
                if j == 0 || j == 7 { White } else { Gold },
                0.69,
            );
        }
        m.line(pt(0.199, t, 0.467), hand, Gold, 2.76);
        m.spark(hand, Gold, 1.21);
    }
    ring(&mut m, 0.057, 0.445, Gold, 2.18);
    ring(&mut m, 0.039, 0.445, White, 1.62);
    ring(&mut m, 0.208, 0.467, White, 1.31);
    ring(&mut m, 0.199, 0.467, Gold, 1.34);
    m.spark(pt(0., 0., 0.448), Gold, 1.61);
    for i in 0..4 {
        for j in 0..(4 - i) {
            let x = 0.138 + (i as f32) * 0.094 + j as f32 * 0.188;
            let p = V(x, 0.085 + 0.088 * i as f32, 0.38);
            casting(&mut m, p);
            if (i + j) % 4 == 2 {
                m.spark(p + V(-0.069, 0.086, 0.139), Gold, 1.13);
            }
        }
    }
    m
}
