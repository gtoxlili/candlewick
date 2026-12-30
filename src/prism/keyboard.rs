//! A shallow perspective keyboard for the controls overlay. The visible
//! face, GPUI lettering and pointer hit-test share one projection. Layout
//! is illustrative. The application always dispatches logical key names.

use super::{Film, V, View, light::*};

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub name: &'static str,
    center: (f32, f32),
    size: (f32, f32),
}
impl Key {
    const fn new(name: &'static str, x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            name,
            center: (x + width * 0.5 - 7.5, y + height * 0.5 - 2.5),
            size: (width, height),
        }
    }
}
const fn layout() -> [Key; 64] {
    let mut keys = [Key::new("", 0., 0., 0., 0.); 64];
    let rows: [&[(&str, u8)]; 5] = [
        &[
            ("escape", 4),
            ("1", 4),
            ("2", 4),
            ("3", 4),
            ("4", 4),
            ("5", 4),
            ("6", 4),
            ("7", 4),
            ("8", 4),
            ("9", 4),
            ("0", 4),
            ("-", 4),
            ("=", 4),
            ("backspace", 8),
        ],
        &[
            ("tab", 6),
            ("q", 4),
            ("w", 4),
            ("e", 4),
            ("r", 4),
            ("t", 4),
            ("y", 4),
            ("u", 4),
            ("i", 4),
            ("o", 4),
            ("p", 4),
            ("[", 4),
            ("]", 4),
            ("\\", 6),
        ],
        &[
            ("caps", 7),
            ("a", 4),
            ("s", 4),
            ("d", 4),
            ("f", 4),
            ("g", 4),
            ("h", 4),
            ("j", 4),
            ("k", 4),
            ("l", 4),
            (";", 4),
            ("'", 4),
            ("enter", 9),
        ],
        &[
            ("shift", 9),
            ("z", 4),
            ("x", 4),
            ("c", 4),
            ("v", 4),
            ("b", 4),
            ("n", 4),
            ("m", 4),
            (",", 4),
            (".", 4),
            ("/", 4),
            ("shift", 11),
        ],
        &[("ctrl", 5), ("fn", 4), ("alt", 5), ("cmd", 5), ("space", 20), ("cmd", 5), ("alt", 4)],
    ];
    let mut index = 0;
    let mut row = 0;
    while row < 5 {
        let mut x = 0.;
        let mut j = 0;
        while j < rows[row].len() {
            let (name, width) = rows[row][j];
            let width = width as f32 * 0.25;
            keys[index] = Key::new(name, x, row as f32, width, 1.);
            x += width;
            index += 1;
            j += 1;
        }
        assert!(x == if row == 4 { 12. } else { 15. });
        row += 1;
    }
    assert!(index + 4 == keys.len());
    keys[index] = Key::new("left", 12., 4., 1., 1.);
    keys[index + 1] = Key::new("up", 13., 4., 1., 0.5);
    keys[index + 2] = Key::new("down", 13., 4.5, 1., 0.5);
    keys[index + 3] = Key::new("right", 14., 4., 1., 1.);
    keys
}
pub const KEYS: [Key; 64] = layout();

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keys(u64);
impl Keys {
    pub fn add(&mut self, chord: &str) {
        // Show one possible fingering. Use the other hand for a
        // modifier where the layout offers a left and a right key.
        let Some(main) = chord.rsplit('-').next() else {
            return;
        };
        let right = KEYS.iter().find(|key| key.name == main).is_none_or(|key| key.center.0 >= 0.);
        for name in chord.split('-') {
            let mut choices = KEYS.iter().enumerate().filter(|(_, key)| key.name == name);
            if let Some((index, _)) = if right { choices.next() } else { choices.next_back() } {
                self.0 |= 1 << index;
            }
        }
    }
    pub fn has(self, i: usize) -> bool {
        self.0 & (1 << i) != 0
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keyboard {
    pub ready: Keys,
    pub hold: Keys,
    pub focus: Keys,
}

#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub opacity: f32,
}
#[cfg(test)]
impl Face {
    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x - x).abs() <= 0.5 * self.width && (self.y - y).abs() <= 0.5 * self.height
    }
}

#[derive(Clone, Copy)]
pub struct Camera {
    center: V,
    step: f32,
    slope: (f32, f32),
    open: f32,
}
impl Camera {
    pub fn new(w: f32, h: f32, open: f32) -> Self {
        let step = (w / 16.85).min(h / 4.81);
        Self { center: V(w * 0.5, h * 0.49, 0.), step, slope: 0.715_f32.sin_cos(), open }
    }
    fn project(self, x: f32, y: f32, z: f32) -> V {
        let (s, c) = self.slope;
        let depth = s * y + c * z;
        let u = self.step / (1. - depth * 0.025);
        self.center + V(x * u, (y * c - z * s) * u, depth)
    }
    fn travel(self, key: Key) -> (f32, f32, f32) {
        let (x, y) = key.center;
        let d = (x - 4.25).hypot(y - 1.);
        let t = ((self.open - 0.033 * d) * 1.87).clamp(0., 1.);
        let warp = (1. - t).powi(3);
        let rise = (std::f32::consts::PI * t).sin().powi(3);
        (0.125 - 0.43 * warp + 0.32 * rise, 1. - warp, rise)
    }
    pub fn face(self, key: Key) -> Face {
        let (x, y) = key.center;
        let (z, opacity, _) = self.travel(key);
        let p = self.project(x, y, z);
        let width = self.project(x + key.size.0 * 0.5, y, z).0 - p.0;
        let height = self.project(x, y + key.size.1 * 0.5, z).1 - p.1;
        Face { x: p.0, y: p.1, width: width * 2., height: height * 2., opacity }
    }
    #[cfg(test)]
    fn index(self, x: f32, y: f32) -> Option<usize> {
        KEYS.iter().rposition(|key| self.face(*key).contains(x, y))
    }
}

#[derive(Clone, Copy)]
struct Outline {
    center: V,
    half: (f32, f32),
    radius: f32,
}
impl Outline {
    /// Intersect a film scanline with the key's top plane. A little of
    /// the light in the previous row survives through the coloured core,
    /// and the bevel catches the light source above and to the left.
    fn refract(self, f: &mut Film, cam: Camera, dye: V, energy: f32, transmission: f32) {
        let V(x, y, z) = self.center;
        let (rx, ry) = self.half;
        let top = cam.project(x, y - ry, z).1;
        let bottom = cam.project(x, y + ry, z).1;
        let (s, c) = cam.slope;
        for py in (top as usize)..((bottom + 1.) as usize).min(f.height) {
            let t = (py as f32 - cam.center.1) / cam.step;
            let row = (t * (1. - z * c * 0.025) + z * s) / (c + 0.025 * t * s);
            let scale = cam.step / (1. - 0.025 * (row * s + z * c));
            let yc = row - y;
            let corner = (yc.abs() + self.radius - ry).max(0.);
            let edge =
                rx - self.radius + (self.radius * self.radius - corner * corner).max(0.).sqrt();
            let left = cam.center.0 + scale * (x - edge);
            let right = cam.center.0 + scale * (x + edge);
            let j = py * f.width;
            let sy = (ry - yc.abs()) * scale * c;
            let k = (0.5 - yc / (ry * 2.)).clamp(0., 1.);
            for px in left as usize..((right + 1.) as usize).min(f.width) {
                let dx = px as f32 - left;
                let side = dx.min(right - px as f32);
                let width = side.min(sy);
                let coverage = width.clamp(0., 1.);
                let rim = (1. - width / (scale * 0.19)).max(0.);
                let fx = (px as f32 - cam.center.0) / cam.step;
                let sky = (1. - (fx * 1.31 + t * 0.68 + 0.35).abs()).max(0.);
                let highlight = 0.042 + 0.071 * k * k + 0.077 * sky * sky;
                let fresnel = rim * rim * (0.17 + 0.09 * k);
                let col = &mut f.radiance[j + px];
                *col = *col * (1. - (1. - transmission) * coverage)
                    + dye * (energy * (highlight + fresnel) * coverage);
            }
        }
    }
    fn inset(self, d: f32, z: f32) -> Self {
        Self {
            center: self.center + V(0., 0., z),
            half: (self.half.0 - d, self.half.1 - d),
            radius: (self.radius - d * 0.55).max(0.024),
        }
    }
    fn point(self, i: usize) -> V {
        let corner = (i / 6) % 4;
        const SIN: [f32; 6] = [0., 0.309_017, 0.587_785, 0.809_017, 0.951_057, 1.];
        let (s, c) = (SIN[i % 6], SIN[5 - i % 6]);
        let (s, c) = match corner {
            0 => (s, c),
            1 => (c, -s),
            2 => (-s, -c),
            _ => (-c, s),
        };
        let x = if corner == 0 || corner == 3 { 1. } else { -1. };
        let y = if corner <= 1 { 1. } else { -1. };
        let r = self.radius;
        self.center + V((self.half.0 - r) * x + r * c, (self.half.1 - r) * y + r * s, 0.)
    }
    fn ring(self, f: &mut Film, cam: Camera, light: V) {
        let point = |i| {
            let V(x, y, z) = self.point(i);
            cam.project(x, y, z)
        };
        let mut a = point(0);
        for i in 0..24 {
            let b = point(i + 1);
            let strength = match i {
                5 => 0.84,
                11 => 0.54,
                17 => 1.14,
                23 => 0.49,
                3 | 10 | 13 | 20 => 2.3,
                _ => 1.,
            };
            f.line(a, b, light * strength);
            a = b;
        }
    }
}

pub(super) fn draw(f: &mut Film, view: View, lights: Keyboard) {
    let cam = Camera::new(f.width as f32, f.height as f32, view.open);
    let unit = cam.step;
    let gain = (unit / 46.).clamp(0.7, 2.1).sqrt() * if view.dark { 1. } else { 0.79 };
    let mount = Outline { center: V(0., 0., -0.29), half: (7.64, 2.68), radius: 0.23 };
    let base = (view.open * 3.).min(1.) * gain;
    for (d, z, a) in [
        (0., 0., 0.15),
        (0.06, 0.015, 0.052),
        (0.12, 0.015, 0.09),
        (0., -0.10, 0.116),
        (0.03, -0.12, 0.044),
    ] {
        mount.inset(d, z).ring(f, cam, BLUE.blend(ICE, d * 5.) * (a * base));
    }
    for i in 0..=374 {
        let x = i as f32 * 0.040 - 7.48;
        let color = ICE.blend(IRIS, x.abs() * 0.08);
        let light = base * (0.04 + 0.08 * hash(i));
        let pt = |d: f32, z| cam.project(x, 2.665 + d, z);
        f.line(pt(0., -0.30), pt(0., -0.395), color * light);
        if i % 10 == 4 {
            f.scatter(pt(0., -0.38), color * (light * 7.));
        }
    }
    // Fine contacts are under the keys, and can only be seen through
    // the edges of the deck. A trace reaches the front connector at
    // the same x position as the illuminated key.
    for row in 0..=5 {
        let y = row as f32 - 2.5;
        for d in [-0.018, 0.02] {
            f.line(
                cam.project(-7.54, y + d, -0.27),
                cam.project(7.54, y + d, -0.27),
                ICE * (base * 0.095),
            );
        }
    }
    for (i, key) in KEYS.into_iter().enumerate() {
        let (x, y) = key.center;
        let lead = if lights.focus.has(i) {
            GOLD * 0.92
        } else if lights.hold.has(i) {
            GOLD * 0.31
        } else if lights.ready.has(i) {
            AQUA * 0.39
        } else {
            BLUE * 0.124
        };
        let (_, opacity, _) = cam.travel(key);
        let pitch = if y < 0. { -1. } else { 1. };
        for j in -1..=1 {
            let offset = 0.046 * j as f32;
            let end = cam.project(x + offset, pitch * 2.614, -0.27);
            let bright = if j == 0 { base * opacity } else { base * opacity * 0.31 };
            let p = |u: f32, v: f32| cam.project(x + offset + u, pitch * v, -0.27);
            let a = p(0.22, y.abs() + 0.18);
            let b = p(0., y.abs() + 0.4);
            f.line(p(0.22, y.abs()), a, lead * bright);
            f.line(a, b, lead * bright);
            f.line(b, end, lead * bright);
            if j == 0 {
                f.mist(end, unit * 0.081, unit * 0.037, lead * (3.7 * bright));
                if lights.focus.has(i) {
                    f.star(end, unit * 0.1, lead * (1.5 * bright));
                }
            }
        }
    }
    for (i, key) in KEYS.into_iter().enumerate() {
        let ready = lights.ready.has(i);
        let focus = lights.focus.has(i);
        let hold = lights.hold.has(i);
        let (x, y) = key.center;
        let (z, signal, crest) = cam.travel(key);
        if signal <= 0. {
            continue;
        }
        let blue = BLUE.blend(IRIS, ((x + y) * 0.41).sin() * 0.32 + 0.33);
        let dye = if focus {
            GOLD.blend(V(1., 0.29, 0.07), 0.55)
        } else if hold {
            GOLD
        } else if ready {
            AQUA.blend(BLUE, 0.39)
        } else {
            blue.blend(ICE, 0.21)
        };
        let drive = if focus {
            2.4
        } else if ready || hold {
            1.1
        } else {
            0.218
        };
        let dim = if !focus && lights.focus.0 != 0 { 0.64 } else { 1. };
        let energy = signal * gain * (drive * dim + crest * 0.75);
        let size = key.size;
        let extents = (size.0 * 0.5 - 0.043, size.1 * 0.5 - 0.043);
        let base = Outline { center: V(x, y, -0.17), half: extents, radius: 0.145 };
        let top = Outline { center: V(x, y, z), ..base.inset(0.059, 0.) };
        let accent = dye.blend(ICE, 0.37);
        let spot = cam.project(x, y, z);
        f.mist(spot, unit * size.0 * 0.78, unit * 0.57, dye * (energy * 0.11));
        for (d, h, g) in [(0.02, 0.004, 0.17), (0.086, 0.031, 0.21), (0.155, 0., 0.1)] {
            if base.half.1 > d + 0.06 {
                base.inset(d, h).ring(f, cam, dye * (g * energy));
            }
        }
        // Cut sides. Short glints tie the crystal face back to its seat.
        for corner in [0, 4, 6, 10, 12, 17, 21, 23] {
            let V(x1, y1, z1) = base.point(corner);
            let V(x2, y2, z2) = top.point(corner);
            let a = cam.project(x1, y1, z1);
            let b = cam.project(x2, y2, z2);
            f.line(a, b, dye * (energy * if corner <= 10 { 0.33 } else { 0.08 }));
        }
        for i in 0..6 {
            let t = i as f32 / 5.;
            let mix = t * t;
            let border = base.inset(0.052 * mix, (z + 0.15) * t);
            border.ring(f, cam, dye * (energy * 0.067));
        }
        top.refract(f, cam, dye, energy, 1. - 0.865 * signal);
        top.ring(f, cam, accent * (energy * 0.79));
        top.inset(0.033, 0.012).ring(f, cam, ICE * (energy * 0.23));
        top.inset(-0.021, -0.036).ring(f, cam, dye * (energy * 0.56));
        if (ready || hold || focus) && size.1 > 0.55 {
            let mark = cam.project(x, y + top.half.1 - 0.055, z);
            let span = (size.0 * 0.118).min(0.34) * unit;
            f.line(mark - V(span, 0., 0.), mark + V(span, 0., 0.), dye * (energy * 2.6));
            f.mist(mark, span * 2., unit * 0.13, dye * (energy * 0.65));
        }
        if focus || crest > 0.2 {
            let V(x1, y1, z1) = top.point(4);
            f.star(cam.project(x1, y1, z1), unit * 0.083, accent * (energy * 0.42));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_widths_and_half_arrows_have_disjoint_seats() {
        for (i, a) in KEYS.iter().enumerate() {
            assert!(!a.name.is_empty());
            for b in &KEYS[..i] {
                assert!(
                    (a.center.0 - b.center.0).abs() >= (a.size.0 + b.size.0) * 0.5
                        || (a.center.1 - b.center.1).abs() >= (a.size.1 + b.size.1) * 0.5,
                    "{} overlaps {}",
                    a.name,
                    b.name
                );
            }
        }
        for (w, h) in [(640., 136.), (756., 142.), (880., 211.), (1840., 538.)] {
            for step in 0..=50 {
                let cam = Camera::new(w, h, step as f32 / 50.);
                for (i, key) in KEYS.iter().enumerate() {
                    let face = cam.face(*key);
                    if face.opacity > 0.9 {
                        assert_eq!(
                            cam.index(face.x, face.y),
                            Some(i),
                            "{step}/{}: {face:?}",
                            key.name
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn one_fingering_per_command() {
        for chord in [
            "alt-v",
            "cmd-shift-a",
            "ctrl-cmd-s",
            "shift-enter",
            "ctrl-shift-c",
            "cmd-/",
            "shift-right",
        ] {
            let mut keys = Keys::default();
            keys.add(chord);
            assert_eq!(keys.0.count_ones() as usize, chord.split('-').count());
            assert!(
                KEYS.iter()
                    .enumerate()
                    .any(|(i, k)| keys.has(i) && k.name == chord.rsplit('-').next().unwrap())
            );
        }
    }
}
