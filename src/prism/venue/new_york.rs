//! Broad Street. A recessed curtain of glass behind six fluted columns.
//! The pediment is an invented relief of short cast-bronze folds.
use super::{
    V,
    mesh::{Ink::*, Material::*, Mesh},
};
use crate::light::hash;
use std::f32::consts::{PI, TAU};

fn pier(m: &mut Mesh, x: f32) {
    let z = 0.36;
    let axis = |y| V(x, y, z);
    let centre = axis(0.278);
    m.block(centre - V(0.064, 0., 0.065), centre + V(0.064, 0.024, 0.065), Stone, White, 0.81);
    m.cylinder(axis(0.302), 0.514, (0.041, 0.043), Stone);
    for (h, r, tone, k) in [
        (0.303, 0.059, White, 0.85),
        (0.312, 0.056, Pale, 0.71),
        (0.327, 0.047, White, 1.07),
        (0.337, 0.048, Gold, 0.42),
        (0.763, 0.041, Pale, 0.91),
        (0.78, 0.049, White, 0.79),
        (0.805, 0.056, Gold, 0.69),
        (0.818, 0.062, White, 0.90),
        (0.826, 0.066, White, 0.72),
    ] {
        m.ring(axis(h), r, r, tone, k);
    }
    for i in 0..16 {
        let (sn, cs) = (TAU * i as f32 / 16.).sin_cos();
        let dir = V(cs, 0., sn);
        let orth = V(-sn, 0., cs);
        let a = axis(0.336) + dir * 0.048;
        let b = axis(0.763) + dir * 0.042;
        m.line(a, b, if i % 4 == 1 { White } else { Pale }, 0.41 + 0.21 * cs);
        if i % 2 == 0 {
            m.line(b, axis(0.806) + dir * 0.064, White, 0.72);
            m.line(axis(0.775) + dir * 0.045, axis(0.793) + dir * 0.058 + orth * 0.02, Gold, 0.52);
        }
    }
    for hand in [-1., 1.] {
        m.path(
            (0..=26).map(|i| {
                let u = i as f32 / 26.;
                let a = u * 1.33 * TAU;
                let r = 0.0215 * (1. - u * 0.88);
                V(x + hand * (0.042 + r * a.cos()), 0.802 + r * a.sin(), z + 0.058)
            }),
            White,
            0.87,
        );
    }
    m.slab(axis(0.83), (0.07, 0.071), 0.017, White, 0.89);
    m.spark(axis(0.801) + V(0., 0., 0.064), Window, 0.45);
}

pub(super) fn exchange() -> Mesh {
    let mut m = Mesh::default();
    // Stepped plinth and side walls.
    for j in 0..6 {
        let k = j as f32 * 0.014;
        m.slab(V(0., k, 0.07), (0.758 - k, 0.528 - k), 0.012, Pale, 0.61);
    }
    m.block(V(-0.68, 0.085, -0.34), V(0.68, 0.238, 0.422), Stone, White, 0.88);
    m.slab(V(0., 0.24, 0.03), (0.705, 0.411), 0.024, White, 1.02);
    m.slab(V(0., 0.267, 0.03), (0.69, 0.402), 0.011, Gold, 0.78);
    for i in 0..7 {
        let x = (i as f32 - 3.) * 0.197;
        m.block(V(x - 0.043, 0.08, 0.423), V(x + 0.043, 0.178, 0.429), Shade, Pale, 0.51);
        let curve = |i: i32, r: f32| {
            let (s, c) = (PI * i as f32 / 24.).sin_cos();
            V(x + c * r, 0.18 + s * r, 0.433)
        };
        for j in 0..24 {
            let top = V(x, 0.179, 0.433);
            m.face([top, curve(j, 0.043), curve(j + 1, 0.043), top], Shade);
        }
        for r in [0.044, 0.053] {
            m.path((0..=24).map(|j| curve(j, r)), White, 0.85);
        }
        for j in -2..=2 {
            let a = V(x + j as f32 * 0.013, 0.083, 0.431);
            m.line(a, a + V(0., 0.095, 0.), if j == 0 { Window } else { Pale }, 0.74);
        }
        m.line(V(x - 0.045, 0.178, 0.433), V(x + 0.045, 0.178, 0.433), Gold, 0.73);
        if i == 0 || i == 6 {
            m.spark(V(x, 0.177, 0.44), Window, 1.33);
        }
    }

    m.block(V(-0.657, 0.272, -0.334), V(0.657, 0.873, 0.184), Glass, Pale, 0.68);
    for i in 0..=26 {
        let y = 0.282 + i as f32 * 0.021;
        m.frame(
            V(-0.659, y, -0.336),
            V(0.659, y, 0.187),
            if i % 5 == 0 { Aqua } else { Pale },
            if i % 5 == 0 { 0.67 } else { 0.18 },
        );
        for j in 0..28 {
            if hash(i * 28 + j + 211) > 0.855 {
                let a = V(-0.552 + j as f32 * 0.04, y + 0.006, 0.191);
                m.line(a, a + V(0.028, 0., 0.), Window, 0.65);
            }
        }
    }
    for i in 0..=36 {
        let x = -0.593 + i as f32 * 0.033;
        for z in [0.186, -0.339] {
            m.line(V(x, 0.28, z), V(x, 0.84, z), Pale, if i % 6 == 0 { 0.76 } else { 0.31 });
        }
    }
    for sign in [-1., 1.] {
        let x = 0.622 * sign;
        m.block(V(x - 0.058, 0.269, -0.337), V(x + 0.058, 0.86, 0.386), Stone, White, 1.04);
        for i in 0..18 {
            let y = 0.29 + i as f32 * 0.03;
            m.line(V(x - 0.059, y, 0.387), V(x + 0.059, y, 0.387), Pale, 0.31);
        }
        for i in 0..10 {
            let z = -0.297 + i as f32 * 0.068;
            let outer = 0.681 * sign;
            m.line(V(outer, 0.28, z), V(outer, 0.842, z), Pale, 0.72);
            if i % 2 == 0 {
                m.block(
                    V(outer - 0.012, 0.31, z - 0.012),
                    V(outer + 0.012, 0.814, z + 0.012),
                    Steel,
                    White,
                    0.47,
                );
            }
        }
    }
    for i in 0..6 {
        pier(&mut m, (i as f32 - 2.5) * 0.195);
    }
    for (i, (w, h, tone)) in
        [(0.697, 0.021, White), (0.673, 0.044, Gold), (0.706, 0.016, Pale), (0.724, 0.014, White)]
            .into_iter()
            .enumerate()
    {
        let y = [0.847, 0.869, 0.914, 0.939][i];
        m.slab(V(0., y, 0.052), (w, 0.405), h, tone, 0.96);
    }
    for i in -30i32..=30 {
        let x = i as f32 * 0.022;
        m.line(V(x, 0.93, 0.444), V(x, 0.939, 0.464), White, 1.24);
        if i.abs() > 18 {
            m.line(V(x, 0.877, 0.459), V(x, 0.906, 0.459), Pale, 0.39);
        }
    }
    let apex = V(0., 1.154, 0.47);
    for s in [-1., 1.] {
        let edge = V(0.727 * s, 0.954, 0.47);
        let back = V(0., 0., -0.84);
        m.face([edge, apex, apex + back, edge + back], Steel);
        for i in 0..10 {
            let shift = back * (i as f32 / 9.);
            m.line(
                shift + edge,
                shift + apex,
                if i == 0 { White } else { Pale },
                if i == 0 { 1.72 } else { 0.27 },
            );
        }
        for i in 0..34 {
            let p = edge + (apex - edge) * (i as f32 / 34.);
            m.line(p, p + back, Pale, 0.22);
        }
        m.line(edge, edge + back, White, 1.17);
        m.line(edge + V(-s * 0.081, 0.004, 0.002), apex - V(0., 0.021, 0.), Gold, 1.);
        m.spark(edge, White, 1.42);
    }
    for z in [0.458, -0.364] {
        m.face([V(-0.705, 0.95, z), V(0., 1.149, z), V(0.705, 0.95, z), V(-0.705, 0.95, z)], Shade);
    }
    for k in 0..12 {
        let r = k as f32 / 11.;
        for hand in [-1., 1.] {
            m.path(
                (0..=50).map(|i| {
                    let u = i as f32 / 50.;
                    let taper = (1. - u).powi(2);
                    let y = 0.968 + taper * (0.044 + r * 0.053 + 0.043 * (u * 8. + r * PI).sin());
                    V(hand * (0.026 + 0.53 * u), y, 0.465 + r * 0.008)
                }),
                if k == 0 || k == 11 { White } else { Gold },
                if k == 0 || k == 11 { 1.31 } else { 0.39 },
            );
        }
    }
    for i in 0..3 {
        let r = 0.055 - i as f32 * 0.011;
        let mid = V(0., 1.035, 0.481);
        m.path(
            (0..=4).map(|j| {
                let (s, c) = (j as f32 * TAU / 4.).sin_cos();
                mid + V(r * c * 0.55, r * s, 0.)
            }),
            Gold,
            0.84,
        );
    }
    m.spark(V(0., 1.035, 0.481), White, 0.69);
    m.spark(apex, Gold, 1.1);
    m
}
