//! The trussed gateway at Pudong, a glass trading drum beneath it.
use super::{
    V,
    mesh::{Ink::*, Material::*, Mesh},
};
use crate::light::hash;
use std::f32::consts::TAU;

pub(super) fn exchange() -> Mesh {
    let mut m = Mesh::default();
    for j in 0..3 {
        let x = j as f32 * 0.026;
        m.slab(V(0., j as f32 * 0.024, 0.), (0.783 - x, 0.486 - x), 0.019, Pale, 0.71);
    }
    for s in [-1., 1.] {
        let center = s * 0.524;
        let (x0, x1) = (center - 0.175, center + 0.175);
        m.block(V(x0, 0.071, -0.326), V(x1, 1.016, 0.139), Glass, White, 1.08);
        m.slab(V(center, 1.017, -0.094), (0.185, 0.239), 0.022, Pale, 1.1);
        m.block(V(x0 + 0.025, 1.042, -0.289), V(x1 - 0.025, 1.103, 0.099), Steel, Pale, 0.64);
        m.frame(V(x0 + 0.048, 1.109, -0.249), V(x1 - 0.048, 1.109, 0.056), Aqua, 0.37);
        for i in 1..=36 {
            let y = 0.077 + i as f32 * 0.02585;
            let major = i % 6 == 0;
            let (ink, k) = if major { (White, 1.09) } else { (Pale, 0.44) };
            m.frame(V(x0, y, -0.326), V(x1, y, 0.139), ink, k);
            for j in 0..13 {
                if hash(i * 67 + j + 19 * u32::from(s > 0.)) > 0.876 {
                    let x = x0 + 0.027 * j as f32;
                    m.line(V(x, y - 0.009, 0.14), V(x + 0.021, y - 0.009, 0.14), Window, 1.04);
                }
            }
        }
        for i in 1..18 {
            let t = i as f32 / 18.;
            for x in [x0, x1] {
                let z = -0.326 + 0.465 * t;
                m.line(V(x, 0.073, z), V(x, 1.016, z), Aqua, 0.21);
            }
            for z in [-0.326, 0.139] {
                let x = x0 + 0.35 * t;
                m.line(V(x, 0.073, z), V(x, 1.016, z), Aqua, 0.19);
            }
        }
        for x in [x0, x1] {
            m.block(V(x - 0.009, 0.071, 0.131), V(x + 0.009, 1.051, 0.165), Steel, White, 0.76);
            m.block(V(x - 0.010, 0.071, -0.338), V(x + 0.010, 1.055, -0.314), Steel, Pale, 0.53);
        }
        for z in [0.152, -0.34] {
            for j in 0..6 {
                let y = 0.082 + j as f32 * 0.155;
                for (a, b) in [(x0, x1), (x1, x0)] {
                    m.line(V(a, y, z), V(b, y + 0.155, z), White, 1.71);
                    m.line(V(a, y + 0.007, z), V(b, y + 0.162, z), Pale, 0.54);
                }
                m.spark(V(center, y + 0.078, z), Aqua, 0.42);
            }
        }
        for z in [-0.299, -0.222, -0.145, -0.067, 0.01, 0.087] {
            m.line(V(s * 0.704, 0.078, z), V(s * 0.704, 1.02, z), White, 0.83);
        }
        for i in 0..9 {
            let h = 1.048 + i as f32 * 0.006;
            m.frame(V(x0 + 0.026, h, -0.292), V(x1 - 0.026, h, 0.101), Pale, 0.31);
        }
        for j in 0..4 {
            let x = center - 0.093 + j as f32 * 0.062;
            m.block(V(x - 0.021, 1.104, -0.18), V(x + 0.021, 1.121, -0.054), Shade, White, 0.31);
        }
        m.spark(V(center, 1.121, 0.), Aqua, 0.78);
        m.spark(V(x0, 1.013, 0.153), White, 0.86);
        m.spark(V(x1, 0.691, 0.16), Aqua, 0.65);
    }
    m.block(V(-0.35, 0.69, -0.306), V(0.35, 1., 0.141), Glass, White, 0.91);
    for i in 0..=12 {
        let y = 0.69 + i as f32 * 0.0258;
        m.frame(V(-0.35, y, -0.306), V(0.35, y, 0.141), Pale, 0.39);
    }
    for j in 0..=36 {
        let x = -0.35 + j as f32 * (0.70 / 36.);
        for z in [-0.31, 0.145] {
            m.line(V(x, 0.69, z), V(x, 1.0, z), Pale, 0.24);
        }
        if j % 3 == 0 {
            m.line(V(x, 0.689, -0.307), V(x, 0.689, 0.141), Aqua, 0.29);
        }
    }
    for i in 0..=3 {
        let x = -0.35 + i as f32 * (0.7 / 3.);
        let step = 0.7 / 3.;
        m.line(V(x, 0.688, 0.15), V(x, 1.01, 0.15), White, 1.36);
        if i == 3 {
            break;
        }
        for step in 0..12 {
            let y = 0.694 + 0.025 * step as f32;
            for bay in 0..11 {
                if hash(4430 + i * 317 + step * 14 + bay) > 0.836 {
                    let p = V(x + 0.006 + bay as f32 * 0.021, y, 0.146);
                    m.line(p, p + V(0.015, 0., 0.), Window, 0.82);
                }
            }
        }
        for y in [0.69, 0.845] {
            m.line(V(x, y, 0.15), V(x + step, y + 0.155, 0.15), White, 1.55);
            m.line(V(x, y + 0.155, 0.15), V(x + step, y, 0.15), White, 1.55);
            m.line(V(x, y, 0.15), V(x + step, y, 0.15), White, 1.32);
        }
    }
    for i in 0..=12 {
        let z = -0.305 + i as f32 * 0.037;
        m.line(V(-0.35, 1.001, z), V(0.35, 1.001, z), Azure, 0.43);
    }
    m.slab(V(0., 0.662, -0.08), (0.341, 0.218), 0.025, White, 0.94);
    m.slab(V(0., 0.627, -0.08), (0.317, 0.204), 0.03, Gold, 0.52);
    m.spark(V(0., 0.618, 0.04), Window, 1.24);
    // The circular hall carries a glass console and a roof light.
    let drum = V(0., 0.077, 0.25);
    m.cylinder(drum, 0.19, (0.542, 0.387), Glass);
    for i in 0..=8 {
        let h = i as f32 * 0.024;
        m.ring(
            drum + V(0., h, 0.),
            0.548,
            0.391,
            if i % 3 == 0 { White } else { Aqua },
            if i % 3 == 0 { 1.32 } else { 0.46 },
        );
    }
    for i in 0..108 {
        let (s, c) = (TAU * i as f32 / 108.).sin_cos();
        let a = drum + V(c * 0.544, 0., s * 0.39);
        m.line(a, a + V(0., 0.19, 0.), Pale, if i % 9 == 0 { 1.23 } else { 0.27 });
        if i % 3 == 0 {
            m.line(a + V(0., 0.194, 0.), drum + V(c * 0.2, 0.194, s * 0.136), White, 0.33);
        }
    }
    for i in 0..6 {
        let r = i as f32 / 6.;
        m.ring(
            drum + V(0., 0.194 + 0.063 * r, 0.),
            0.245 - r * 0.05,
            0.185 - r * 0.042,
            Gold,
            0.67,
        );
    }
    for i in 0..9 {
        let h = 0.011 * i as f32;
        let z = 0.769 - i as f32 * 0.017;
        m.slab(V(0., h, z), (0.134 + h * 0.15, 0.009), 0.007, Pale, 0.44);
    }
    for i in 0..21 {
        let x = -0.128 + i as f32 * 0.0128;
        let z = 0.635 + 0.008 * (x * 25.).cos();
        m.line(V(x, 0.097, z), V(x, 0.144, z), Window, 1.08);
    }
    for s in [-1., 1.] {
        m.spark(V(s * 0.156, 0.14, 0.633), Window, 1.64);
        m.line(V(s * 0.154, 0.14, 0.639), V(s * 0.155, 0.04, 0.784), Gold, 0.86);
    }
    m
}
