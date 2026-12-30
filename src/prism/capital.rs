//! Portfolio lens. Every piece is an annular sector of the same radii
//! and depth. A section can unbend into a straight gauge without changing
//! the proportion it represents. Layout and picking share this geometry.

use super::{View, light::*};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sector {
    /// Cumulative fraction before this sector, and its own fraction.
    pub start: f32,
    pub share: f32,
    pub rgb: [f32; 3],
    pub lift: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lens {
    pub slices: Vec<Sector>,
    pub spread: f32,
}

#[derive(Clone, Copy)]
pub struct Geometry {
    w: f32,
    h: f32,
    r: f32,
    tilt: f32,
    yaw: f32,
    t: f32,
    spread: f32,
    rows: usize,
    fit: f32,
}

#[derive(Clone, Copy)]
struct Section {
    center: V,
    tilt: f32,
    vertical: f32,
    spine: f32,
    normal: (f32, f32),
    bend: f32,
    thickness: f32,
    width: f32,
    span: f32,
}

#[derive(Clone, Copy)]
struct Column {
    point: V,
    dr: V,
    dh: V,
}

impl Column {
    fn at(self, r: f32, level: f32) -> V {
        self.point + self.dr * (r - 0.5) + self.dh * level
    }
}

impl Section {
    fn column(self, u: f32) -> Column {
        let a = (u - 0.5) * self.span;
        let (s, c) = (a * self.bend).sin_cos();
        let (x, y) = self.normal;
        // sin(kx) / k tends to x, and (cos(kx) - 1) / k to 0.
        let (tangent, out) =
            if self.bend > 0.0001 { (s / self.bend, (c - 1.) / self.bend) } else { (a, 0.) };
        let point = self.center
            + V(
                self.spine * (x * out - y * tangent),
                self.spine * (y * out + x * tangent) * self.tilt,
                self.spine * (y * out + x * tangent) * self.vertical,
            );
        let (dx, dy) = (c * x - s * y, s * x + c * y);
        Column {
            point,
            dr: V(dx * self.width, dy * self.width * self.tilt, dy * self.width * self.vertical),
            dh: V(0., self.thickness, 0.),
        }
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Geometry {
    pub fn new(width: f32, height: f32, yaw: f32, pitch: f32, open: f32, lens: &Lens) -> Self {
        let tilt = pitch.clamp(0.36, 1.);
        let r = (width * 0.263).min(height / (2.37 * tilt + 0.525));
        let t = 1. - (1. - open).powi(3);
        let spread = lens.spread.clamp(0., 1.);
        let mut geometry = Self {
            w: width,
            h: height,
            r,
            tilt,
            yaw: yaw - (1. - t) * 0.86,
            t,
            spread,
            rows: lens.slices.len(),
            fit: 1.,
        };
        // A portfolio concentrated in one name has a long section that
        // can sweep outside the housing halfway through the turn. Dollying
        // the whole assembly keeps every face in view at equal scale.
        if spread > 0. && spread < 1. {
            let center = geometry.center();
            let mut size = 1_f32;
            for (i, &sector) in lens.slices.iter().enumerate() {
                let section = geometry.section(sector, i);
                for j in 0..=28 {
                    let col = section.column(j as f32 / 28.);
                    for radial in [0., 1.] {
                        let a = col.at(radial, 0.) - center;
                        let b = col.at(radial, 1.) - center;
                        size = size
                            .max(a.0.abs() / (width * 0.47))
                            .max((a.1.abs().max(b.1.abs())) / (height * 0.473));
                    }
                }
            }
            geometry.fit = 1. / size;
        }
        geometry
    }

    fn center(self) -> V {
        V(self.w * 0.5, self.h * 0.503, 0.)
    }
    fn depth(self) -> f32 {
        (1. - self.tilt * self.tilt).max(0.).sqrt()
    }
    /// Outermost major tick, including the engraved scale around the rim.
    pub fn outer_radius(self) -> f32 {
        self.r * (1.05 + 0.101)
    }
    pub fn bar_area(self) -> (f32, f32) {
        (self.w * 0.278, self.w * 0.556)
    }
    pub fn row(self, i: usize) -> f32 {
        self.h * (0.079 + 0.84 * (i as f32 + 0.5) / self.rows.max(1) as f32)
    }
    fn section(self, sector: Sector, index: usize) -> Section {
        let advance = self.spread;
        let tilt = mix(self.tilt, 1., advance);
        let angle = (sector.start + sector.share * 0.5) * TAU + self.yaw;
        let turn = (angle + PI).rem_euclid(TAU) - PI;
        let (sy, cx) = (angle - PI * 0.5).sin_cos();
        let r = self.r * (0.78 + 0.22 * self.t);
        let depth = self.depth();
        let thick = 0.225 * r * depth;
        let height = (1. - self.t) * r * 0.17 - sector.lift * r * 0.18 * depth;
        let ring = self.center()
            + V(
                cx * r * 0.72,
                sy * r * 0.72 * self.tilt + height - thick * 0.5,
                sy * r * 0.72 * depth,
            );
        let (zero, len) = self.bar_area();
        let bar_h = (self.h * 0.39 / self.rows.max(1) as f32).min(self.h * 0.076);
        let flat = V(zero + len * sector.share * 0.5, self.row(index) - bar_h * 0.15, 0.);
        let (sin, cos) = ((1. - advance) * turn - PI * 0.5).sin_cos();
        Section {
            center: self.center().blend(ring.blend(flat, advance), self.fit),
            tilt,
            vertical: depth * (1. - advance),
            spine: mix(r * 0.72, len / TAU, advance) * self.fit,
            normal: (cos, sin),
            bend: 1. - advance,
            thickness: mix(thick, bar_h * 0.3, advance) * self.fit,
            width: mix(r * 0.56, bar_h * 0.7, advance) * self.fit,
            span: sector.share * TAU,
        }
    }

    /// Point on a sector. u, radial position, and depth are each in [0,1].
    pub fn point(
        self,
        sector: Sector,
        index: usize,
        u: f32,
        radial: f32,
        level: f32,
    ) -> (f32, f32) {
        let p = self.section(sector, index).column(u).at(radial, level);
        (p.0, p.1)
    }

    pub fn hit(self, lens: &Lens, x: f32, y: f32) -> Option<usize> {
        if self.spread > 0.94 {
            let gap = self.h * 0.84 / self.rows.max(1) as f32;
            return (0..self.rows).find(|&i| (y - self.row(i)).abs() <= gap * 0.5);
        }
        if self.spread > 0.06 {
            return None;
        }
        let c = self.center();
        let dx = (x - c.0) / self.r;
        let depth = self.depth();
        // Pick on the top face, then on the visible front of the wall.
        // Retest at rest so lifting a narrow sector can't dislodge it.
        for (lift, wall) in [(true, false), (false, false), (false, true)] {
            for (index, slice) in lens.slices.iter().enumerate() {
                let elevation = if lift { slice.lift * 0.18 * depth } else { 0. };
                let dy = ((y - c.1) / self.r + elevation + 0.1125 * depth) / self.tilt;
                let dy = if wall {
                    if dx.abs() > 1. || dy < 0. {
                        continue;
                    }
                    let front = (1. - dx * dx).sqrt();
                    if dy < front || dy > front + 0.225 * depth / self.tilt {
                        continue;
                    }
                    front
                } else {
                    dy
                };
                let r = dx.hypot(dy);
                if !(0.429..=1.014).contains(&r) {
                    continue;
                }
                let t = (dx.atan2(-dy) - self.yaw).rem_euclid(TAU) / TAU;
                if t >= slice.start && t < slice.start + slice.share {
                    return Some(index);
                }
            }
        }
        None
    }
}

pub(crate) fn draw(f: &mut Film, v: View, lens: &Lens) {
    let space = Geometry::new(v.width as f32, v.height as f32, v.yaw, v.pitch, v.open, lens);
    let radius = space.r;
    let flat = space.spread;
    let on = space.t;
    let strength = (radius / 290.).clamp(0.66, 1.41) * if v.dark { 1.13 } else { 0.84 };
    let energy = strength * (0.13 + 0.87 * on);
    let lamp = energy * (1. - flat);
    let c = space.center();
    if lamp > 0.001 {
        f.mist(c, radius * 1.59, radius * 1.05, BLUE * (lamp * 0.178));
        f.mist(c + V(0., 0.23 * radius, 0.), radius * 1.43, radius * 0.9, IRIS * (lamp * 0.18));
        chassis(f, space, lamp);
    }

    for (i, &slice) in lens.slices.iter().enumerate() {
        if slice.share <= 0. {
            continue;
        }
        let section = space.section(slice, i);
        let [r, g, b] = slice.rgb;
        // Pigment in the fibre bundle is more saturated than the label.
        // Leave a clear distinction between the opal base and a priced sector.
        let ink = if v.dark { V(r * r, g * g, b * b) } else { V(r, g, b) };
        let shade = ink.blend(ICE, 0.19);
        let power = energy * (1. + slice.lift * 0.29) * (1. - 0.28 * flat);
        let n = (slice.share * TAU * radius * 1.05).ceil().clamp(3., 4096.) as usize;
        let mut prev = section.column(0.);
        let spec = (1. - v.open) * 1.5;
        for j in 0..=n {
            let u = j as f32 / n as f32;
            let col = section.column(u);
            let seed = (j + i * 5331) as u32;
            let rand = hash(seed + 53);
            let z = (col.point.2 / radius + 0.68).clamp(0., 1.32);
            let face = 0.58 + 0.49 * z;
            let glancing = (1. - ((col.point.0 - c.0) / radius).abs()).max(0.).powi(10);
            let flare = (1.
                - ((col.point.0 - c.0 + col.point.1 - c.1) / radius + spec * 2. - 0.44).abs()
                    * 4.5)
                .max(0.);
            let ambient = 0.085 + 0.098 * rand;
            let shine = 0.09 + 0.67 * rand.powi(13) + 0.124 * glancing;
            let near = (1. - (u - 0.6).abs() * 1.9).max(0.);
            let emitter = ink * (face * power);
            let sheet = emitter * (ambient + shine * 0.55 + 0.48 * flare * flare);
            let filament = shade * (power * face);
            let a = col.at(0., 0.);
            let b = col.at(1., 0.);
            let d = col.at(1., 1.);
            let foot = col.at(0., 1.);
            // Thickness and radial caustics. No artificial minimum angle.
            let density = (slice.share * TAU * radius / n as f32).min(1.);
            f.line(a, b, sheet * density);
            f.line(b, d, emitter * (density * (0.16 + shine * 0.69)));
            f.line(a, foot, sheet * (density * 0.54));
            if j > 0 {
                for (at, height, amount) in [
                    (0., 0., 1.76),
                    (0.032, 0., 0.41),
                    (0.30, 0., 0.108),
                    (0.84, 0., 0.28),
                    (0.966, 0., 0.94),
                    (1., 0., 2.94),
                    (1., 0.26, 0.31),
                    (1., 0.7, 0.26),
                    (1., 1., 1.22),
                    (0., 1., 0.49),
                ] {
                    let key = if at == 1. && height == 0. { filament } else { emitter };
                    f.line(prev.at(at, height), col.at(at, height), key * amount);
                }
                let edge = 1.007 + 0.008 * flare;
                f.line(prev.at(edge, 0.), col.at(edge, 0.), ICE * (power * 0.71 * face));
            }
            if j % 5 == 0 {
                f.line(col.at(0.86, 0.), col.at(0.97, 0.), filament * (density * 0.43));
                let tiny = radius * (0.073 - 0.039 * flat);
                f.mist(b, tiny, tiny, emitter * (density * 0.092));
            }
            if j % 13 == 0 {
                let n = col.at(0.69, 0.4);
                f.mist(n, radius * 0.27, radius * 0.22, ink * (0.027 * power * density));
            }
            if j == 0 || j == n {
                // Several subpixel slices can coincide. Their accumulated
                // ends must not suggest an extra sector with visible width.
                let edge = if slice.share >= 0.9995 { 0. } else { density };
                f.line(a, b, filament * (edge * 2.28));
                f.line(b, d, filament * (edge * 2.7));
                f.line(a, foot, emitter * (edge * 1.48));
                f.line(foot, d, emitter * (edge * 0.54));
                if slice.share > 0.01 {
                    f.star(b, radius * 0.028, filament * (0.9 + slice.lift));
                    f.star(a, radius * 0.019, filament * 0.76);
                }
            }
            for p in 0..6 {
                let num = seed * 12 + p * 20901;
                let pos = col.at(hash(num + 12), hash(num + 15) * 0.52);
                let amplitude = hash(num + 71).powi(7) * (0.72 + near) * energy;
                f.scatter(pos, shade * (density * amplitude * 2.32));
            }
            prev = col;
        }
    }
}

/// Polished inner collars, engravings and an index at every percent.
fn chassis(f: &mut Film, g: Geometry, light: f32) {
    let c = g.center();
    let r = g.r;
    let depth = g.depth();
    let angle = |t: f32| {
        let (x, y) = (TAU * t + g.yaw).sin_cos();
        let line = V(x * r, -r * y * g.tilt, -r * y * depth);
        move |rad: f32, level: f32| c + line * rad + V(0., level * r * depth, 0.)
    };
    for (rad, level, power) in [
        (0.16, -0.08, 0.63),
        (0.19, 0.052, 0.35),
        (0.312, -0.012, 0.37),
        (0.356, -0.09, 1.2),
        (0.37, -0.09, 0.46),
        (0.39, 0.09, 0.64),
        (1.033, 0.146, 0.86),
        (1.091, 0.146, 0.59),
        (1.126, 0.146, 0.23),
    ] {
        let mut prev = angle(0.)(rad, level);
        for i in 1..=636 {
            let now = angle(i as f32 / 636.)(rad, level);
            let illum = 0.75 + 0.57 * now.2 / r;
            f.line(prev, now, ICE * (light * power * illum));
            prev = now;
        }
    }
    for i in 0..500 {
        let ray = angle(i as f32 / 500.);
        let x = ray(1.05, 0.145);
        let brightness = light * (0.7 + 0.5 * x.2 / r);
        let (len, col) = if i % 50 == 0 {
            (0.101, GOLD * 1.87)
        } else if i % 5 == 0 {
            (0.059, ICE)
        } else {
            (0.024, ICE * 0.33)
        };
        f.line(x, ray(1.05 + len, 0.146), col * brightness);
        if i % 5 == 0 {
            f.line(ray(0.322, -0.09), ray(0.375, -0.09), ICE * brightness);
        }
        if i % 50 == 0 {
            f.star(x, r * 0.015, col * brightness);
            f.line(ray(0.19, -0.035), ray(0.319, -0.035), GOLD * (0.44 * light));
        }
        if i % 3 == 0 {
            f.line(ray(0.381, -0.07), ray(0.381, 0.11), ICE * (0.1 * light));
        }
    }
    let h = 0.247 * r;
    f.mist(c, r * 0.34, r * 0.32, GOLD * (0.22 * light));
    f.line(c - V(0., h, 0.), c + V(0., h, 0.), GOLD * (1.8 * light));
    for i in -7i32..=7 {
        let x = V(i as f32 * 0.006 * r, 0., 0.);
        let power = if i.abs() == 7 { 1.66 } else { 0.46 };
        f.line(c + x - V(0., h * 0.56, 0.), c + x + V(0., h * 0.51, 0.), GOLD * (power * light));
    }
    f.star(c - V(0., h * 0.51, 0.), r * 0.043, GOLD * light);
    f.star(c - V(0., h * 0.51, 0.), r * 0.021, ICE * (light * 1.9));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sector(start: f32, share: f32) -> Sector {
        Sector { start, share, rgb: [0.25, 0.88, 1.], lift: 0. }
    }

    #[test]
    fn a_concentrated_book_stays_in_view_throughout_the_unfold() {
        for spread in 0..=30 {
            for turn in 0..=12 {
                let slices = vec![sector(0., 0.994), sector(0.994, 0.006)];
                let lens = Lens { slices, spread: spread as f32 / 30. };
                for (w, h) in [(340., 174.), (750., 310.), (335., 429.)] {
                    let g = Geometry::new(w, h, TAU * turn as f32 / 12., 0.555, 1., &lens);
                    for (index, &slice) in lens.slices.iter().enumerate() {
                        for tick in 0..=64 {
                            for radial in [0., 1.] {
                                for level in [0., 1.] {
                                    let (x, y) =
                                        g.point(slice, index, tick as f32 / 64., radial, level);
                                    assert!(
                                        (0.0..w).contains(&x) && (0.0..h).contains(&y),
                                        "{x} {y} on {w} {h}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn sectors_pick_back_to_their_own_indices_and_bars_keep_their_proportions() {
        let mut lens = Lens {
            slices: vec![sector(0., 0.001), sector(0.001, 0.23), sector(0.231, 0.769)],
            spread: 0.,
        };
        for step in 0..=29 {
            let g = Geometry::new(740., 340., step as f32 / 4., 0.555, 1., &lens);
            for (i, &s) in lens.slices.iter().enumerate() {
                let (x, y) = g.point(s, i, 0.5, 0.51, 0.);
                assert_eq!(g.hit(&lens, x, y), Some(i));
            }
        }
        lens.spread = 1.;
        let g = Geometry::new(740., 340., 0., 0.555, 1., &lens);
        for (i, &s) in lens.slices.iter().enumerate() {
            let (left, len) = g.bar_area();
            let (a, y) = g.point(s, i, 0., 0.5, 0.5);
            let (b, _) = g.point(s, i, 1., 0.5, 0.5);
            assert!((left - a).abs() < 0.001 && (b - a - s.share * len).abs() < 0.001);
            assert_eq!(g.hit(&lens, (a + b) * 0.5, y), Some(i));
        }
    }
}
