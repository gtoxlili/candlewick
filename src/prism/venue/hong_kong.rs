//! Central. Two scalloped towers and a lower trading plaza. The harbour
//! is represented by a shallow rippled glass plate at their foot.
use super::{
    V,
    mesh::{Ink::*, Material::*, Mesh},
};
use crate::light::hash;
use std::f32::consts::{PI, TAU};

fn tower(m: &mut Mesh, mid: V, r: f32, stories: u32, arm: f32) {
    let h = stories as f32 * 0.026;
    let top = mid + V(0., h, 0.);
    let shell = |y: f32, i: i32| {
        let a = TAU * i as f32 / 32.;
        let (s, c) = a.sin_cos();
        mid + V(c * r, y, s * r * 0.97)
    };
    m.cylinder(mid, h, (r, r * 0.97), Glass);
    for j in 0..32 {
        let a = shell(0., j);
        m.line(
            a,
            shell(h, j),
            if j % 4 == 0 { Pale } else { Azure },
            if j % 4 == 0 { 0.57 } else { 0.19 },
        );
        m.line(shell(h, j), top + V(0., 0.019, 0.), Aqua, 0.34);
    }
    for i in 0..=stories {
        let p = mid + V(0., i as f32 * 0.026, 0.);
        m.ring(p, r + 0.002, r * 0.98, Pale, if i % 5 == 0 { 0.89 } else { 0.47 });
        if i == stories {
            continue;
        }
        for j in 0..32 {
            if hash(i * 32 + j as u32 + u32::from(arm > 0.) * 377) > 0.818 {
                let y = 0.026 * i as f32 + 0.012;
                let a = shell(y, j);
                let b = shell(y, j + 1);
                m.line(a, b, Window, 0.74);
            }
        }
    }
    // Flanking stone cores and the projecting horizontal floor plates.
    for s in [-1., 1.] {
        let at = mid + V(s * arm * r * 0.52, 0., s * r * 0.52);
        let (rx, rz) = (r * 0.425, r * 0.496);
        m.block(at - V(rx, 0., rz), at + V(rx, h + 0.047, rz), Steel, Pale, 0.82);
        for i in 0..=stories {
            let p = at + V(0., i as f32 * 0.026, 0.);
            m.frame(p - V(rx, 0., rz), p + V(rx, 0., rz), White, 0.953);
            m.frame(p - V(rx, -0.006, rz), p + V(rx, 0.006, rz), Aqua, 0.33);
        }
        m.slab(at + V(0., h + 0.048, 0.), (rx + 0.003, rz + 0.003), 0.012, White, 1.04);
        for dx in [-1., 1.] {
            let delta = V(dx * rx, 0., rz);
            m.line(at + delta, at + delta + V(0., h + 0.055, 0.), White, 0.83);
        }
        m.spark(at + V(arm * rx, h + 0.055, rz), Aqua, 1.26);
    }
    m.ring(top + V(0., 0.011, 0.), r + 0.003, r + 0.003, White, 1.);
    m.ring(top + V(0., 0.021, 0.), r * 0.72, r * 0.72, Aqua, 0.68);
    for i in 0..4 {
        m.slab(top + V(0., 0.012 * i as f32, 0.), (r * 0.48, r * 0.39), 0.008, Pale, 0.42);
    }
}

pub(super) fn exchange() -> Mesh {
    let mut m = Mesh::default();
    // Ground level, the stepped podium, and a footbridge to the west.
    m.slab(V(0., 0.008, -0.085), (0.774, 0.416), 0.031, Azure, 0.72);
    for i in 0..6 {
        let d = i as f32 * 0.017;
        m.slab(
            V(0., 0.045 + d, -0.087),
            (0.726 - d * 0.42, 0.35),
            0.01,
            if i % 3 == 0 { White } else { Pale },
            0.59,
        );
    }
    tower(&mut m, V(-0.19, 0.131, -0.049), 0.199, 38, -1.);
    tower(&mut m, V(0.26, 0.131, -0.101), 0.2, 38, 1.);
    // A separate, lower wing steps away from the pair.
    m.block(V(-0.68, 0.141, -0.328), V(-0.411, 0.66, -0.007), Glass, Pale, 0.93);
    for i in 0..=24 {
        let y = 0.137 + i as f32 * 0.022;
        m.frame(
            V(-0.681, y, -0.329),
            V(-0.408, y, 0.001),
            if i % 2 == 0 { Pale } else { Azure },
            0.48,
        );
    }
    for i in 0..=6 {
        let x = -0.68 + i as f32 * 0.045;
        m.line(V(x, 0.142, 0.), V(x, 0.66, 0.), Pale, 0.45);
    }
    m.slab(V(-0.546, 0.666, -0.16), (0.138, 0.17), 0.026, White, 0.71);
    m.slab(V(-0.546, 0.692, -0.16), (0.105, 0.128), 0.021, Pale, 0.72);
    for i in 0..9 {
        let x = 0.451 + i as f32 * 0.033;
        let h = 0.214 + 0.093 * (i as f32 * PI / 8.).sin();
        m.block(V(x, 0.135, -0.29), V(x + 0.023, h, 0.08), Glass, Azure, 0.64);
        m.line(V(x, h, 0.08), V(x, -0.002, 0.26), Aqua, 0.63);
        m.line(V(x, h, -0.26), V(x, 0.131, -0.439), Pale, 0.47);
    }
    m.block(V(-0.555, 0.055, 0.284), V(0.566, 0.166, 0.433), Glass, Aqua, 0.92);
    m.slab(V(0., 0.17, 0.356), (0.602, 0.096), 0.016, Pale, 0.86);
    for j in 0..=62 {
        let x = -0.54 + 0.0175 * j as f32;
        let at = V(x, 0.056, 0.435);
        m.line(at, at + V(0., 0.109, 0.), if j % 8 == 0 { White } else { Azure }, 0.55);
        if j % 3 != 2 {
            m.line(at + V(0., 0.04, 0.), at + V(0., 0.064, 0.), Window, 0.91);
        }
        if j % 9 == 0 {
            m.spark(at + V(0., 0.008, 0.012), Window, 0.53);
        }
    }
    for i in 0..=8 {
        let p = V(-0.546 + i as f32 * 0.1365, 0.004, 0.475);
        m.line(p, p + V(0., 0.177, 0.), Pale, 0.9);
        m.line(p + V(0., 0.177, 0.), p + V(0.119, 0.013, 0.), Aqua, 0.63);
    }
    for i in 0..=38 {
        let z = 0.498 + i as f32 * 0.009;
        let half = (0.935 * 0.935 - z * z).sqrt();
        for j in 0..16 {
            let seed = i * 16 + j;
            let a = (hash(seed + 1462) * 2. - 1.) * half;
            let b = (a + hash(seed + 1121) * 0.073).min(half);
            let y = (z * 94. + a * 14.).cos() * 0.005;
            let tone = if hash(seed + 112) > 0.97 {
                Window
            } else if j % 2 == 0 {
                Azure
            } else {
                Violet
            };
            m.line(V(a, y, z), V(b, y + 0.004, z), tone, 0.114 + hash(seed + 311) * 0.79);
        }
    }
    // Open tier along the back, with four radial ties.
    for k in 0..4 {
        let x = -0.471 + k as f32 * 0.25;
        m.line(V(x, 0.137, -0.376), V(x + 0.093, 0.32, -0.256), White, 1.1);
    }
    m
}
