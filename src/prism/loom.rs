//! A set of thin, twisted optical surfaces around a fixed measuring axis.
//! The eye can orbit the surfaces without moving any price on its scale.

mod assembly;
mod calibration;
use super::typebar;
use super::{Form, Lens, Reading, View, light::*};
pub(super) use calibration::Calibration;
use std::f32::consts::{PI, TAU};

/// A stable optical cut, derived from the same asset identifier used
/// by the portfolio. It never encodes price, size, return or venue quality.
/// Different venues for the same underlying share the same silhouette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    form: Form,
    signature: u32,
    code: [u8; 12],
    profile: Profile,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Profile {
    Hourglass,
    Doublet,
    Fins,
    Mantle,
    Flute,
    Iris,
}

impl Cut {
    const fn iris() -> Self {
        Self { form: Form::Exchange, profile: Profile::Iris, signature: 0x3c7991aa, code: [0; 12] }
    }

    pub fn for_asset(form: Form, id: &str) -> Self {
        let signature =
            id.bytes().fold(0x811c9dc5u32, |key, b| (key ^ u32::from(b)).wrapping_mul(0x01000193));
        let profile = match id {
            "crypto:BTC" => Profile::Hourglass,
            "crypto:ETH" => Profile::Doublet,
            "crypto:SOL" => Profile::Fins,
            _ => [
                Profile::Hourglass,
                Profile::Doublet,
                Profile::Fins,
                Profile::Mantle,
                Profile::Flute,
            ][(signature % 5) as usize],
        };
        let mut code = [0; 12];
        if let Some(symbol) =
            id.strip_prefix("stock:").and_then(|name| name.rsplit_once('.').map(|(base, _)| base))
            && symbol.len() <= code.len()
            && symbol.bytes().all(|c| typebar::path(c).is_some())
        {
            code[..symbol.len()].copy_from_slice(symbol.as_bytes());
        }
        Self { form, signature, profile, code }
    }

    pub fn form(self) -> Form {
        self.form
    }
    pub fn profile(self) -> Profile {
        self.profile
    }
    fn exposure(self) -> f32 {
        match (self.form, self.profile) {
            (Form::Exchange, Profile::Doublet) => 0.43,
            (Form::Exchange, Profile::Fins) => 0.59,
            (Form::Exchange, Profile::Iris) => 1.07,
            _ => 1.,
        }
    }
    /// Attenuate the inner shell according to the finer parts surrounding it.
    fn energy(self) -> f32 {
        match self.form {
            Form::Exchange if self.profile == Profile::Iris => 0.07,
            Form::Exchange => self.exposure(),
            Form::Metal => 0.16,
            Form::Equity => 0.17,
            Form::Fund => 0.136,
            Form::Basket => 0.258,
            Form::Index => 0.31,
            Form::Pool => 0.37,
        }
    }
    pub(super) fn sample(self, n: u32) -> f32 {
        hash(self.signature.wrapping_add(n))
    }
}

#[derive(Clone, Copy)]
struct Latitude {
    y: f32,
    arc: f32,
    radius: f32,
    twist: (f32, f32),
}

impl Latitude {
    fn at(cut: Cut, t: f32, open: f32) -> Self {
        let form = cut.form;
        let v = t * 2. - 1.;
        let mut y = v * 0.337;
        let arc = (PI * t).sin().max(0.);
        let twist = cut.sample(4) - 0.5;
        let phase = cut.sample(5) - 0.5;
        let (mut rad, mut turn) = match form {
            Form::Exchange => match cut.profile {
                Profile::Iris => {
                    let e = (t * TAU).sin();
                    y = v * 0.171 + e * 0.12;
                    (0.178 + 0.195 * arc + v * 0.04, v * 1.91)
                }
                Profile::Hourglass => {
                    (0.058 + 0.334 * v.abs().powf(1.22 + phase * 0.84), v * (1.96 + twist * 0.9))
                }
                Profile::Doublet => {
                    let edge = 0.20;
                    let t = v.abs();
                    let fold = if t < edge { t / edge } else { (1. - t) / (1. - edge) };
                    y = v * 0.437;
                    (0.034 + 0.404 * fold, v * 0.042 + v.signum() * 0.094)
                }
                Profile::Fins => {
                    let slice = (t * 3.).min(2.9999);
                    let position = slice.floor() - 1.;
                    let f = 2. * slice.fract() - 1.;
                    y = position * 0.235 + 0.041 * f + 0.076 * f.powi(9);
                    (0.067 + 0.365 * (1. - f * f), v * 0.218)
                }
                Profile::Mantle => {
                    let phi = TAU * t;
                    y = 0.273 * phi.sin();
                    (0.281 + 0.129 * phi.cos(), 1.35 * v)
                }
                Profile::Flute => (0.204 + 0.169 * (v * 3.91 + phase).cos(), v * 2.14),
            },
            Form::Fund => (0.056 + 0.268 * arc.powf(0.57), t * 1.91),
            Form::Equity => {
                let bevel = 1. - (v.abs() - 0.72).abs();
                y = 0.33 * v;
                (0.205 + 0.185 * bevel * bevel, 0.5 * v + 0.40)
            }
            Form::Index => {
                let a = TAU * t;
                y = -0.215 * a.cos();
                (0.294 + 0.108 * a.sin(), 0.46 * v)
            }
            Form::Basket => {
                let layer = (t * 5.).fract();
                let edge = 1. - (layer * 2. - 1.).abs();
                y = v * 0.31;
                (0.111 + 0.120 * arc + 0.172 * edge.powf(0.43), 0.49 * v)
            }
            Form::Pool => (0.104 + 0.207 * (v * 3.8).sin().abs(), v * 3.92),
            Form::Metal => (0.085 + 0.323 * (1. - (v - 0.15).abs()), 0.18 * v),
        };
        rad *= 1. + (TAU * t * 1.16 + phase * PI).sin() * twist * 0.094;
        turn += phase * 0.93 + twist * v * arc * 0.68;
        Self {
            y,
            arc,
            radius: rad * (0.16 + 0.84 * open),
            twist: (turn + v * (1. - open) * 1.25).sin_cos(),
        }
    }
}

#[derive(Clone, Copy)]
struct Rib {
    angle: (f32, f32),
    fold: f32,
    edge: f32,
    rim: f32,
    weight: f32,
    shade: V,
}

impl Rib {
    fn at(cut: Cut, e: f32, seed: u32) -> Self {
        let form = cut.form;
        let angle = e * TAU;
        let (n, power) = match form {
            Form::Exchange => match cut.profile {
                Profile::Doublet => (6., 0.17),
                Profile::Fins => (4., 0.244),
                Profile::Mantle => (3., 0.047),
                _ => (4., 0.),
            },
            Form::Equity => (4., 0.30),
            Form::Index => (3., 0.024),
            Form::Basket => (8., 0.065),
            Form::Metal => (6., 0.126),
            Form::Pool => (3., 0.042),
            _ => (4., 0.),
        };
        let side = (n * e).fract();
        let facet = (1. - power * 4. * side * (1. - side)).max(0.);
        let shade = match form {
            Form::Metal => V(1., 0.34, 0.07).blend(V(1., 0.87, 0.48), side * side),
            Form::Fund => IRIS.blend(V(1., 0.32, 0.85), side * 0.57),
            Form::Basket => V(0.49, 0.26, 1.).blend(ICE, side),
            Form::Equity => V(0.056, 0.86, 0.69).blend(AQUA, side),
            Form::Index => GOLD.blend(ICE, side),
            Form::Pool => IRIS.blend(V(1., 0.29, 0.54), side),
            Form::Exchange => match cut.profile {
                Profile::Doublet => V(0.37, 0.14, 1.).blend(V(0.24, 0.69, 1.), side),
                Profile::Fins => AQUA.blend(V(0.19, 1., 0.48), side * side),
                Profile::Hourglass => AQUA.blend(ICE, side * 0.09),
                Profile::Mantle => IRIS.blend(AQUA, side * side),
                Profile::Flute => AQUA.blend(GOLD, side),
                Profile::Iris => AQUA.blend(ICE, side),
            },
        };
        let lobes = 3. + (cut.signature % 4) as f32;
        let frequency = if form == Form::Fund { lobes } else { 4. };
        Self {
            angle: angle.sin_cos(),
            fold: ((2. + (cut.signature % 3) as f32) * angle + cut.sample(13) * PI).sin(),
            edge: (frequency * angle - cut.sample(11) * 1.76).cos(),
            rim: facet,
            weight: if seed.is_multiple_of(48) {
                1.15
            } else {
                0.018 + 0.52 * hash(seed + 417).powi(4)
            },
            shade: shade
                .blend(if cut.signature & 1 == 0 { ICE } else { IRIS }, cut.sample(66) * 0.148),
        }
    }
}

fn surface(cut: Cut, rib: Rib, lat: Latitude) -> V {
    let form = cut.form;
    let (sa, ca) = rib.angle;
    let (st, ct) = lat.twist;
    let (x, z) = (ca * ct - sa * st, sa * ct + ca * st);
    let mut y = lat.y;
    let mut r = lat.radius * rib.rim;
    match form {
        Form::Exchange => match cut.profile {
            Profile::Hourglass => {
                let wing = 1. - lat.arc;
                y *= 0.81 + 0.22 * wing * rib.fold + 0.09 * x;
                r *= 1. + 0.14 * rib.edge;
            }
            Profile::Iris => y += r * rib.edge * 0.18,
            Profile::Doublet => y += r * (x * 0.086 + rib.fold * 0.016),
            Profile::Fins => {
                y += r * (x * 0.14 + 0.045 * rib.edge);
                r *= 0.96 + 0.063 * rib.fold;
            }
            Profile::Mantle => {
                y += 0.103 * rib.fold;
                r *= 1. + 0.08 * rib.edge;
            }
            Profile::Flute => {
                y += 0.111 * rib.edge * lat.arc;
                r *= 1. + 0.17 * rib.fold;
            }
        },
        Form::Fund => {
            r *= 0.924 + 0.348 * rib.edge;
            y += lat.arc * 0.083 * rib.edge;
        }
        Form::Pool => y += lat.arc * 0.071 * rib.fold,
        Form::Basket => y += 0.05 * lat.arc * rib.edge,
        Form::Equity => y *= 0.912 + 0.026 * rib.edge,
        Form::Index => y += 0.101 * rib.fold,
        Form::Metal => {}
    }
    V(x * r, y, z * r)
}

/// Find a conservative camera distance for the ornament alone. The
/// measured spindle has a fixed projection at every rotation. Check
/// the lips and shoulders first: those define the silhouette.
fn fitted(l: Lens, form: Cut, lat: &[Latitude; 81]) -> f32 {
    let mut extent = 0_f32;
    for i in 0..72 {
        let rib = Rib::at(form, i as f32 / 72., i * 4);
        for latitude in lat.iter().step_by(4) {
            let p = l.project(surface(form, rib, *latitude));
            extent = extent.max((p.1 - l.center.1).abs());
        }
    }
    l.scale * (l.center.1 * 0.916 / extent.max(0.01)).min(1.)
}

#[derive(Default)]
struct Reflection {
    grazed: f32,
    sheen: f32,
    dye: f32,
    warm: V,
}

impl Reflection {
    #[inline]
    fn of(dx: V, dy: V, scale: f32, visibility: f32, form: Form) -> Self {
        // View-space normals account for foreshortening. At a grazing
        // angle the edges emit more of the two reflected light bands.
        let nx = (dx.1 * dy.2 - dx.2 * dy.1) * scale;
        let ny = (dx.2 * dy.0 - dx.0 * dy.2) * scale;
        let nz = dx.0 * dy.1 - dx.1 * dy.0;
        let inverse = 1. / (nx * nx + ny * ny + nz * nz + 1e-10).sqrt();
        let (nx, ny, nz) = (nx * inverse, ny * inverse, nz * inverse);
        let fresnel = (1. - nz.abs()).max(0.);
        let grazed = fresnel * fresnel * fresnel;
        let specular = (nx * 0.427 - ny * 0.539 + nz * 0.726).abs().min(1.).powi(28);
        let glint = (nx * 0.783 + ny * 0.35 - nz * 0.512).abs().min(1.).powi(53);
        let sheen = (0.33 * grazed + specular * 1.15 + glint * 1.56) * visibility;
        let warm = if form == Form::Metal {
            V(1., 0.69, 0.16)
        } else {
            GOLD.blend(V(1., 0.27, 0.51), (nx * ny * 4.1 + nz * 0.37).abs().min(1.))
        };
        Self { grazed, sheen, dye: specular * 0.47 + glint * 0.95, warm }
    }

    #[inline]
    fn shade(&self, base: V, depth: f32) -> V {
        base.blend(self.warm, (self.dye * depth).min(1.))
            .blend(ICE, (0.36 * self.grazed + 0.32 * self.sheen).min(0.81))
    }
}

/// Keep just the optics, before lighting the current price and recording
/// the time strip. Wait for the same camera twice before taking a copy.
/// A one-off preview, drag or resize does not allocate a second film.
/// During a continuous scrub the rotating shutter has a fixed housing.
/// Cache it by its common cut, never by the symbol behind the blades.
#[derive(Default)]
pub(super) struct Engraving {
    candidate: Option<(View, Cut)>,
    saved: Option<((View, Cut), f32)>,
    field: Vec<V>,
}

impl Engraving {
    pub fn draw(
        &mut self,
        f: &mut Film,
        v: View,
        spin: Option<f32>,
        cut: Cut,
        quote: Option<Reading>,
        unwind: Option<super::sweep::Peel>,
    ) {
        let l = Lens::new(v);
        let meter = Lens { scale: l.scale * 0.90, ..l };
        let s = meter.scale;
        let live = quote.is_some();
        let entry = if spin.is_some() { 1. } else { v.open };
        let peel = unwind.map_or(0., |u| u.amount);
        let gain = if live { if v.dark { 1.78 } else { 1.08 } } else { 0.72 };
        let light =
            gain * entry.min(0.32) * 3.125 * (s / 360.).clamp(0.61, 1.19) * (1. - peel).powi(2);
        let closed = spin.is_some() && v.open == 0.;
        let still = live && peel == 0. && (closed || (spin.is_none() && v.open == 1.));
        let key = (v, if closed { Cut::iris() } else { cut });
        let opening = spin.map(|_| v.open * v.open * (3. - 2. * v.open));
        let fitted_scale = if let Some((_, scale)) = self.saved.filter(|(k, _)| still && *k == key)
        {
            f.radiance.copy_from_slice(&self.field);
            scale
        } else {
            let scale = shell(f, &meter, v, opening, cut, light, unwind);
            if still && self.candidate == Some(key) {
                self.field.clone_from(&f.radiance);
                self.saved = Some((key, scale));
            }
            scale
        };
        if let Some((angle, progress)) = spin.zip(opening) {
            let assembly = Lens { scale: fitted_scale, ..meter };
            assembly::shutter(f, &assembly, 1. - progress, angle, light);
        }
        self.candidate = still.then_some(key);
        let last = quote.map_or(0., |q| q.last);
        let now = meter.center + V(0., -s * 0.306 * last, 0.);
        f.mist(now, s * 0.44, s * 0.25, IRIS * (0.058 * light));
        if let Some(reading) = quote
            && unwind.is_none()
        {
            f.bore(meter.center, s * 0.18, s * 0.41, 0.994);
            spindle(f, &meter, reading);
        }
    }
}

/// An unmeasured instrument, before this stream's first price. The
/// same cut and orientation are used later by the system bar panel.
pub(super) fn unpriced(f: &mut Film, lens: &Lens, v: View, cut: Cut, gain: f32) {
    shell(f, lens, v, None, cut, gain, None);
}

fn shell(
    f: &mut Film,
    l: &Lens,
    v: View,
    opening: Option<f32>,
    form: Cut,
    light: f32,
    unwind: Option<super::sweep::Peel>,
) -> f32 {
    let from = opening.map(|_| Cut::iris());
    let meter = *l;
    let s = l.scale;
    let start = if from.is_some() { 1. } else { v.open };
    let target = opening.unwrap_or(1.);
    let previous = from.unwrap_or(form);
    let form = if target == 0. { previous } else { form };
    let power = light;
    let light = light * (previous.energy() + (form.energy() - previous.energy()) * target);
    let open = 1. - (1. - start).powi(3);
    let peel = unwind.map_or(0., |u| u.amount);
    f.mist(l.center, s * 0.62, s * 0.51, BLUE * (0.04 * light));
    let mut lat = [Latitude::at(form, 0., open); 81];
    for (j, item) in lat.iter_mut().enumerate().skip(1) {
        *item = Latitude::at(form, j as f32 / 80., open);
    }
    let mut shape = lat;
    if let Some(source) = from {
        for (j, item) in shape.iter_mut().enumerate() {
            *item = Latitude::at(source, j as f32 / 80., 1.);
        }
    }
    let scale = fitted(meter, form, &lat);
    let scale = if let Some(source) = from {
        let old = fitted(meter, source, &shape);
        old + (scale - old) * target
    } else {
        scale
    };
    let l = &Lens { scale, ..meter };
    // Longitudinal fibres, with a much finer, broken transverse mesh.
    let mut prev_col = [V::default(); 81];
    for i in 0..=288 {
        let theta = i as f32 / 288.;
        let rib = Rib::at(form, theta, i);
        let old = Rib::at(previous, theta, i);
        let landing = unwind.filter(|p| p.amount > 0.).map(|p| p.at(theta));
        let mut prev = None;
        let fog = (1. - open) * 0.72;
        let seed = hash(87 * i + 5);
        let main = i % 48 == 0;
        for (j, &latitude) in lat.iter().enumerate() {
            let t = j as f32 / 80.;
            let body = surface(form, rib, latitude);
            let body = if from.is_some() {
                surface(previous, old, shape[j]).blend(body, target)
            } else {
                body
            };
            let mut pos = l.project(body);
            let k = i * 81 + j as u32;
            if let Some((zero, top)) = landing {
                pos = pos.blend(zero.blend(top, t), peel);
            }
            if fog > 0. {
                let d = fog * s;
                pos.0 += d * (seed - 0.5);
                pos.1 += d * (hash(47 * i) - 0.5);
            }
            let depth = (pos.2 + 0.48).clamp(0.08, 1.);
            let core = (latitude.arc * latitude.arc).min(1.);
            let spec = (1. - (body.0 * 1.9 + body.2 - (seed - 0.5) * 0.18).abs()).max(0.).powi(6);
            let reflect = match form.form {
                Form::Metal => V(1., 0.62, 0.24),
                Form::Pool => V(0.28, 0.09, 1.),
                Form::Equity => V(0.12, 0.50, 0.90),
                Form::Index => AQUA,
                Form::Basket => V(0.27, 0.36, 1.),
                Form::Fund => V(0.33, 0.79, 1.),
                _ => V(0.38, 0.22, 1.),
            };
            let band = (1. - (t - v.open * 1.55 + 0.27).abs() * 7.).max(0.);
            let pigment = old.shade.blend(rib.shade, target);
            let reflection = match prev {
                Some(prior) if i > 0 && fog < 0.06 => Reflection::of(
                    pos - prev_col[j],
                    pos - prior,
                    scale * 1.025,
                    1. - fog / 0.06,
                    form.form,
                ),
                _ => Reflection::default(),
            };
            let Reflection { sheen, grazed, .. } = reflection;
            let base = pigment.blend(reflect, t * t * 0.89).blend(ICE, 0.46 * spec);
            let ink = reflection.shade(base, depth);
            let energy = (0.22 + depth) * (0.76 + spec * 1.16 + 1.68 * band) * light;
            let ray = ink * (energy * (0.49 + 0.38 * core + sheen * 0.93));
            if let Some(old) = prev
                && i < 288
            {
                f.line(old, pos, ray * (rib.weight * (0.68 + 1.34 * sheen) + 0.12 * sheen));
                if sheen > 0.23 && k.is_multiple_of(9) {
                    f.mist(pos, s * 0.037, s * 0.037, ray * (0.056 * sheen));
                }
                if grazed > 0.36 && k.is_multiple_of(5) {
                    let delta = (pos - l.center) * (0.052 + 0.036 * depth);
                    f.line(old - delta, pos - delta, ray * (0.66 * grazed));
                }
            }
            if i > 0 && fog < 0.06 {
                let col = match j {
                    0 | 80 => ICE * (1.59 * depth),
                    _ if j % 10 == 0 => ICE * (0.27 * depth),
                    _ if form.form == Form::Metal && j == 46 => GOLD,
                    _ => ray * (0.023 + 0.047 * sheen),
                };
                let visibility = light * (1. - fog / 0.06);
                f.line(prev_col[j], pos, col * visibility);
                // A narrow prismatic rim follows the two *physical* cut
                // edges. The three wavelengths diverge in the depth axis.
                if j == 0 || j == 80 {
                    let before = prev_col[j];
                    let offset = (pos - l.center) * (0.005 + 0.011 * depth);
                    let shine = depth * depth * (0.27 + spec + 1.14 * sheen) * visibility;
                    let lower = pos - offset * 4.7;
                    f.line(before - offset * 4.7, lower, ink * (0.42 * visibility * depth));
                    f.line(lower, pos, ink * (shine * 0.33 + 0.065 * visibility * depth));
                    f.line(
                        before + offset,
                        pos + offset,
                        if form.form == Form::Metal { GOLD * shine } else { AQUA * shine },
                    );
                    f.line(before - offset, pos - offset, IRIS * (shine * 1.17));
                    if i % 5 == 0 {
                        f.mist(pos, s * 0.046, s * 0.046, ink * (shine * 0.096));
                    }
                }
            }
            if main && matches!(j, 0 | 80 | 40) && depth > 0.41 {
                f.star(pos, s * 0.010, ICE * (1.25 * light * depth));
            }
            if hash(k * 78 + 31) > 0.90 {
                f.scatter(pos, ray * (0.76 + 3. * hash(k).powi(7)));
            }
            if i < 288 {
                let d = (hash(k + 89).powi(4) * 0.183 + 0.018 + fog) * s;
                let pos = pos + V((hash(k + 6871) - 0.5) * d, (hash(k * 37) - 0.5) * d, 0.);
                f.scatter(pos, ray * (0.09 + 0.56 * hash(k * 9).powi(9)));
            }
            prev = Some(pos);
            prev_col[j] = pos;
        }
    }
    assembly::etch(f, l, form, target * open, power);
    let dial = |form: Cut| match form.form {
        Form::Exchange | Form::Index => (0., 0.441),
        Form::Equity => (0.342, 0.24),
        Form::Basket => (0.345, 0.198),
        _ => (0.367, 0.172),
    };
    let (y0, r0) = dial(previous);
    let (y1, r1) = dial(form);
    let plane = y0 + target * (y1 - y0);
    for side in [1., -1.] {
        let base = r0 + target * (r1 - r0);
        let y = plane * side;
        let mark = |t: f32, r: f32| {
            let (z, x) = t.sin_cos();
            l.project(V(r * x, y, r * z))
        };
        let r = base * open;
        let mut prev = None;
        for i in 0..=264 {
            let frac = i as f32 / 264.;
            let t = (frac - 0.5) * PI * side + 0.5 * PI;
            let t = if side < 0. { t + PI } else { t };
            let pos = mark(t, r);
            let fore = 0.72 + pos.2;
            if let Some(b) = prev {
                f.line(b, pos, ICE * (0.45 * light * fore));
            }
            if i % 2 == 0 {
                let col = if i % 22 == 0 { GOLD * 1.16 } else { ICE * 0.28 };
                f.line(
                    mark(t, r + 0.007),
                    mark(t, r + if i % 22 == 0 { 0.028 } else { 0.014 }),
                    col * (light * fore),
                );
            }
            if i % 66 == 33 {
                f.star(pos, 0.0085 * s, ICE * (fore * light));
            }
            prev = Some(pos);
        }
    }
    scale
}

pub(super) fn spindle(f: &mut Film, l: &Lens, q: Reading) {
    let s = l.scale;
    let at = |h: f32| l.center + V(0., -s * 0.306 * h, 0.);
    let [r, g, b] = q.color;
    let color = V(r, g, b);
    let edge = V(s * 0.031, 0., 0.);
    let a = at(0.);
    let b = at(q.last);
    f.line(at(-1.16), at(1.16), ICE * 0.45);
    if let Some((low, high)) = q.range {
        f.line(at(low), at(high), color * 3.);
        for y in [low, high] {
            f.line(at(y) - edge * 0.47, at(y) + edge * 0.47, color * 2.);
        }
    }
    let span = (s * 0.031).ceil().max(2.) as i32;
    for i in -span..=span {
        let ratio = i as f32 / span as f32;
        let x = edge * ratio;
        let intensity = if i.abs() == span {
            2.35
        } else {
            0.35 + 0.37 * ratio.powi(4) + 0.91 * (1. - (ratio + 0.48).abs() * 3.).max(0.)
        };
        f.line(a + x, b + x, color * intensity);
    }
    f.line(a - edge * 1.5, a + edge * 1.5, ICE * 2.);
    f.line(b - edge, b + edge, color * 3.);
    f.mist(b, s * 0.18, s * 0.17, color * 0.26);
    f.star(b, s * 0.031, color * 3.);
    f.star(b, s * 0.015, ICE * 2.);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_symbol_or_no_engraving() {
        let code = |s| crate::Cut::for_asset(crate::Form::Equity, s).code;
        for symbol in ["stock:BRK.B.US", "stock:A.US", "stock:600519.SH", "stock:00700.HK"] {
            let text = symbol[6..].rsplit_once('.').unwrap().0;
            assert_eq!(&code(symbol)[..text.len()], text.as_bytes());
        }
        for s in ["stock:EXCESSIVELYLONG.US", "stock:BF=B.US", "stock:123", "something:ABC.US"] {
            assert_eq!(code(s), [0; 12]);
        }
    }
    #[test]
    fn only_a_still_pose_can_be_reused_and_never_its_reading() {
        use crate::{Glass, Renderer, sweep};
        let a = Cut::for_asset(Form::Exchange, "crypto:BTC");
        let b = Cut::for_asset(Form::Basket, "stock:510300.SH");
        let base = View {
            width: 286,
            height: 210,
            dark: true,
            yaw: sweep::REST.0,
            pitch: sweep::REST.1,
            open: 1.,
        };
        let mut hot = Renderer::default();
        let reading = |last| Reading { last, range: Some((-0.87, 0.80)), color: [0.7, 0.2, 0.8] };
        let same = |hot: &mut Renderer, v, cut, last| {
            let gauge = Glass::Quote(cut, Some(reading(last)));
            assert_eq!(hot.render(v, gauge), Renderer::default().render(v, gauge));
        };
        for i in 0..7 {
            same(&mut hot, View { yaw: 0.24 * i as f32, ..base }, a, 0.4);
        }
        assert!(hot.engraving.field.is_empty());
        for (pose, cut) in [
            (base, a),
            (base, b),
            (View { dark: false, ..base }, a),
            (View { width: 336, ..base }, a),
            (base, a),
        ] {
            for mark in [0.5, 0., -0.87, 0.14] {
                same(&mut hot, pose, cut, mark);
            }
            assert_eq!(hot.engraving.saved.map(|s| s.0), Some((pose, cut)));
            let empty = Glass::Quote(cut, None);
            assert_eq!(hot.render(pose, empty), Renderer::default().render(pose, empty));
            same(&mut hot, pose, cut, -0.75);
            let data = sweep::Sweep {
                cut,
                spin: None,
                spread: 0.,
                anchored: true,
                reading: reading(-0.22),
                path: vec![
                    crate::relief::Sample { x: 0., y: 0., gap: false },
                    crate::relief::Sample { x: 0.23, y: 0.65, gap: false },
                    crate::relief::Sample { x: 1., y: -0.22, gap: true },
                ],
            };
            assert_eq!(hot.sweep(pose, &data), Renderer::default().sweep(pose, &data));
        }
    }

    #[test]
    fn a_closed_shutter_is_independent_of_the_next_instrument() {
        use crate::{Glass, Renderer, sweep};
        let mut renderer = Renderer::default();
        let a = Cut::for_asset(Form::Exchange, "crypto:BTC");
        let b = Cut::for_asset(Form::Metal, "metal:AU");
        let q = Reading { last: -0.87, range: Some((-1., 0.2)), color: [1., 0.5, 0.21] };
        for dark in [true, false] {
            let view = View {
                width: 284,
                height: 210,
                dark,
                yaw: sweep::REST.0,
                pitch: sweep::REST.1,
                open: 0.,
            };
            let reference = renderer.render(view, Glass::Focus(a, 0.75, Some(q))).to_vec();
            assert_eq!(reference, renderer.render(view, Glass::Focus(b, 0.75, Some(q))));
            assert_ne!(reference, renderer.render(view, Glass::Focus(b, 0.81, Some(q))));
            assert_eq!(renderer.engraving.saved.map(|s| s.0), Some((view, Cut::iris())));
            for instrument in [a, b] {
                for angle in [0.9, 1.32] {
                    let next = Reading { last: angle - 1., ..q };
                    let focus = Glass::Focus(instrument, angle, Some(next));
                    assert_eq!(
                        renderer.render(view, focus),
                        Renderer::default().render(view, focus)
                    );
                }
            }
        }
    }

    #[test]
    fn cut_edges_remain_inside_the_view_for_every_instrument() {
        let forms = [
            Form::Exchange,
            Form::Equity,
            Form::Index,
            Form::Basket,
            Form::Fund,
            Form::Metal,
            Form::Pool,
        ];
        let mut film = Film::default();
        for kind in forms {
            for spin in 0..24 {
                let form = Cut::for_asset(kind, &format!("instrument-{spin}"));
                let angle = spin as f32 / 24. * TAU;
                let view = View {
                    width: 572,
                    height: 420,
                    dark: true,
                    yaw: angle,
                    pitch: (angle * 3.).sin() * 0.76,
                    open: 1.,
                };
                let mut l = Lens::new(view);
                l.scale *= 0.9;
                let lat = std::array::from_fn(|j| Latitude::at(form, j as f32 / 80., 1.));
                l.scale = fitted(l, form, &lat);
                // The secondary geometry adds raised rims, orbiters
                // and curled ribbons beyond the fitted shell.
                film.start(view.width, view.height);
                assembly::etch(&mut film, &l, form, 1., 1.);
                let edge = film
                    .radiance
                    .chunks_exact(view.width)
                    .enumerate()
                    .map(|(j, line)| {
                        let max = |v: V| v.0.max(v.1).max(v.2);
                        if j == 0 || j == view.height - 1 {
                            line.iter().copied().map(max).fold(0., f32::max)
                        } else {
                            max(line[0]).max(max(line[view.width - 1]))
                        }
                    })
                    .fold(0., f32::max);
                assert!(edge < 0.06, "ornament clips: {form:?}, {spin}, {edge}");
                for i in 0..288 {
                    let rib = Rib::at(form, i as f32 / 288., i);
                    for cut in lat.iter().step_by(2) {
                        let V(x, y, _) = l.project(surface(form, rib, *cut));
                        assert!(
                            x > 0. && x < 572. && y > 0. && y < 420.,
                            "{form:?}, {angle}, {x}, {y}"
                        );
                    }
                }
            }
        }
    }
}
