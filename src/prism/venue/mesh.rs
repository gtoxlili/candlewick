//! Architectural primitives. Y is up. The unturned model faces +Z.
//! Glazing and metal plates write depth. Their wirework can still be
//! seen through the nearest enclosing pane at reduced transmission.

use super::{House, TAU, V};
use std::sync::LazyLock;

#[derive(Clone, Copy)]
pub(super) enum Material {
    Glass,
    Steel,
    Stone,
    Shade,
    Bullion,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ink {
    White,
    Pale,
    Aqua,
    Azure,
    Gold,
    Window,
    Violet,
}

#[derive(Clone, Copy)]
pub(super) struct Beam {
    pub a: V,
    pub b: V,
    pub tone: Ink,
    pub energy: f32,
}

pub(super) struct Panel {
    pub points: [V; 4],
    pub finish: Material,
}

#[derive(Default)]
pub(super) struct Mesh {
    pub panels: Vec<Panel>,
    pub wires: Vec<Beam>,
    pub sparks: Vec<(V, Ink, f32)>,
}

pub(super) fn model(house: House) -> &'static Mesh {
    static SH: LazyLock<Mesh> = LazyLock::new(super::shanghai::exchange);
    static HK: LazyLock<Mesh> = LazyLock::new(super::hong_kong::exchange);
    static NY: LazyLock<Mesh> = LazyLock::new(super::new_york::exchange);
    static AU: LazyLock<Mesh> = LazyLock::new(super::gold::exchange);
    match house {
        House::Shanghai => &SH,
        House::HongKong => &HK,
        House::NewYork => &NY,
        House::Gold => &AU,
    }
}

impl Mesh {
    pub fn face(&mut self, points: [V; 4], finish: Material) {
        self.panels.push(Panel { points, finish });
    }
    pub fn line(&mut self, a: V, b: V, tone: Ink, energy: f32) {
        self.wires.push(Beam { a, b, tone, energy });
    }
    pub fn spark(&mut self, at: V, tone: Ink, power: f32) {
        self.sparks.push((at, tone, power));
    }
    pub fn path(&mut self, points: impl IntoIterator<Item = V>, tone: Ink, energy: f32) {
        let mut points = points.into_iter();
        let Some(mut prev) = points.next() else { return };
        for p in points {
            self.line(prev, p, tone, energy);
            prev = p;
        }
    }
    pub fn ring(&mut self, c: V, rx: f32, rz: f32, tone: Ink, energy: f32) {
        self.path(
            (0..=48).map(|i| {
                let (s, z) = (i as f32 * TAU / 48.).sin_cos();
                V(c.0 + rx * z, c.1, c.2 + s * rz)
            }),
            tone,
            energy,
        );
    }
    pub fn frame(&mut self, a: V, b: V, tone: Ink, energy: f32) {
        let u = V(a.0, b.1, b.2);
        let v = V(b.0, a.1, a.2);
        self.path([a, u, b, v, a], tone, energy);
    }
    pub fn block(&mut self, a: V, b: V, finish: Material, tone: Ink, energy: f32) {
        let ring = |y| [V(a.0, y, a.2), V(a.0, y, b.2), V(b.0, y, b.2), V(b.0, y, a.2)];
        let l = ring(a.1);
        let u = ring(b.1);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.face([l[i], l[j], u[j], u[i]], finish);
            self.line(l[i], l[j], tone, energy * 0.58);
            self.line(u[i], u[j], tone, energy);
            self.line(l[i], u[i], tone, energy * 0.82);
        }
        self.face(u, finish);
        self.face(l, finish);
    }

    /// A thin slab specified about the centre of the plan.
    pub fn slab(&mut self, center: V, radii: (f32, f32), height: f32, tone: Ink, energy: f32) {
        let (x, z) = radii;
        self.block(center - V(x, 0., z), center + V(x, height, z), Material::Steel, tone, energy);
    }

    pub fn cylinder(&mut self, a: V, height: f32, radii: (f32, f32), finish: Material) {
        let (rx, rz) = radii;
        let top = V(0., height, 0.);
        let pt = |i: i32| {
            let (s, c) = (TAU * i as f32 / 32.).sin_cos();
            a + V(rx * c, 0., rz * s)
        };
        for i in 0..32 {
            let l = pt(i);
            let r = pt(i + 1);
            self.face([l, r, r + top, l + top], finish);
            self.face([a + top, l + top, r + top, a + top], finish);
        }
    }
}
