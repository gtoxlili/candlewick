//! Four architectural studies for the exchange clock.
//!
//! All geometry lives here. The architectural silhouettes are interpretive.
//! Only the hour circle and its bands carry schedule information. The
//! light direction comes from the selected city at the selected minute.
mod gold;
mod hong_kong;
mod mesh;
mod new_york;
mod optical;
mod shanghai;

use crate::{View, light::*};
use mesh::Ink;
pub(crate) use optical::Layer;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum House {
    Shanghai,
    HongKong,
    Gold,
    NewYork,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    pub hall: House,
    pub previous: Option<House>,
    /// East, north and elevation in radians at the current venue.
    pub light: [f32; 3],
    pub minute: u16,
    /// Minutes in the 24 elapsed hours centred on the pointer.
    /// The current instant is always minute 720. This remains true
    /// through skipped and repeated wall-clock hours.
    pub bands: Vec<Span>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: u16,
    pub end: u16,
    pub kind: Band,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Core,
    Auction,
    Extension,
    Night,
}

#[derive(Clone, Copy)]
struct Camera {
    origin: V,
    scale: f32,
    yaw: (f32, f32),
    pitch: (f32, f32),
    energy: f32,
}

impl Camera {
    fn new(v: View) -> Self {
        let (w, h) = (v.width as f32, v.height as f32);
        let pitch = v.pitch.clamp(0.105, 0.48);
        let (s, c) = pitch.sin_cos();
        let top = 1.19 * c + 0.49 * s + 0.146;
        let bottom = 1.22 * s + 0.167;
        let scale = (w / 2.72).min(h / (top + bottom));
        Self {
            scale,
            origin: V(0.5 * w, 0.5 * h + 0.5 * (top - bottom) * scale, 0.),
            yaw: v.yaw.sin_cos(),
            pitch: (-pitch).sin_cos(),
            energy: if v.dark { 1.05 } else { 1.24 },
        }
    }
    fn turn(self, v: V) -> V {
        V(v.0, -v.1, v.2).yaw(self.yaw).pitch(self.pitch)
    }
    fn project(self, v: V) -> V {
        let V(x, y, z) = self.turn(v);
        self.origin + V(x * self.scale, y * self.scale, z)
    }

    /// The clock scale turns around the model independently of view yaw.
    fn orbit(self, r: f32, h: f32, t: f32) -> V {
        let (x, z) = t.sin_cos();
        let a = V(x * r, -h, -z * r).pitch(self.pitch);
        self.origin + V(a.0 * self.scale, a.1 * self.scale, a.2)
    }
}

/// The outer front lip of the instrument. This is also the hit
/// surface for winding time in the native view.
#[derive(Clone, Copy)]
pub struct Dial {
    pub center: (f32, f32),
    pub radii: (f32, f32),
}
impl Dial {
    pub fn new(width: f32, height: f32, pitch: f32) -> Self {
        let cam = Camera::new(View {
            width: width.round().max(2.) as usize,
            height: height.round().max(2.) as usize,
            pitch,
            yaw: 0.,
            dark: true,
            open: 1.,
        });
        let radius = cam.scale * 1.16;
        Self { center: (cam.origin.0, cam.origin.1), radii: (radius, -cam.pitch.0 * radius) }
    }
    pub fn on_rim(self, x: f32, y: f32) -> bool {
        let (dx, dy) = ((x - self.center.0) / self.radii.0, (y - self.center.1) / self.radii.1);
        let r = dx * dx + dy * dy;
        dy > -0.12 && (0.54..=1.65).contains(&r)
    }
    pub fn minutes(self, dx: f32) -> i64 {
        (-1440. * dx / (TAU * self.radii.0)).round() as i64
    }
}

fn smooth(v: f32) -> f32 {
    let t = v.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Clone, Copy)]
struct Light {
    sun: V,
    warm: V,
    day: f32,
    dusk: f32,
}
impl Light {
    fn new([east, north, alt]: [f32; 3]) -> Self {
        let day = smooth((alt + 0.126) * 2.1);
        let dusk = (1. - alt.abs() * 1.38).max(0.).powi(3);
        Self {
            sun: V(east, alt.sin(), -north),
            day,
            dusk,
            warm: V(1., 0.84, 0.53).blend(V(1., 0.365, 0.071), dusk * 0.86),
        }
    }
}
fn shade(ink: Ink, light: Light) -> V {
    let k = light.day;
    match ink {
        Ink::White => ICE.blend(light.warm, 0.18 * k + 0.46 * light.dusk),
        Ink::Pale => V(0.36, 0.69, 1.).blend(ICE, k * 0.63),
        Ink::Aqua => AQUA.blend(ICE, k * 0.33),
        Ink::Azure => BLUE.blend(AQUA, k * 0.49),
        Ink::Gold => V(1., 0.60, 0.22),
        Ink::Window => light.warm * (1.67 - 1.45 * k),
        Ink::Violet => IRIS.blend(BLUE, 0.41),
    }
}

fn dial(f: &mut Film, cam: Camera, clock: &Clock, view: View, light: Light) {
    let q = cam.origin;
    let strength =
        cam.energy * smooth(view.open * 4. + if clock.previous.is_some() { 1. } else { 0. });
    let scale = cam.scale;
    let edge = BLUE.blend(ICE, 0.47 + light.day * 0.23);
    f.mist(q, scale * 1.3, scale * 0.415, edge * (0.14 * strength));
    let angle = |minute: u16| TAU - minute as f32 / 1440. * TAU;
    for (radius, h, energy) in [
        (1.164, 0., 0.82),
        (1.151, 0., 0.23),
        (1.162, -0.042, 0.47),
        (1.126, -0.068, 0.25),
        (1.058, 0., 0.24),
        (0.956, 0., 0.45),
        (0.935, -0.046, 0.13),
        (0.82, 0.005, 0.19),
    ] {
        let mut a = cam.orbit(radius, h, 0.);
        for i in 1..=244 {
            let b = cam.orbit(radius, h, TAU * i as f32 / 244.);
            f.line(a, b, edge * (energy * strength * (0.76 + b.2 * 0.34)));
            a = b;
        }
    }
    for i in 0..288 {
        let t = PI + (clock.minute as f32 - i as f32 * 5.) * TAU / 1440.;
        let major = i % 12 == 0;
        let notch = i % 3 == 0;
        let r = if major {
            1.182
        } else if notch {
            1.145
        } else {
            1.124
        };
        let k = if major {
            1.2
        } else if notch {
            0.46
        } else {
            0.25
        };
        f.line(cam.orbit(r, 0., t), cam.orbit(1.093, 0., t), edge * (k * strength));
        if major {
            f.line(cam.orbit(1.16, 0., t), cam.orbit(1.16, -0.04, t), edge * (0.46 * strength));
        }
        if i % 72 == 0 {
            f.star(cam.orbit(1.167, 0., t), 2.4, edge * (0.92 * strength));
        }
    }
    for slot in &clock.bands {
        let color = match slot.kind {
            Band::Core => AQUA.blend(ICE, 0.21),
            Band::Night => IRIS.blend(ICE, 0.36),
            Band::Extension => GOLD,
            Band::Auction => V(1., 0.86, 0.42),
        };
        let count = slot.end.saturating_sub(slot.start) as u32;
        if count == 0 {
            continue;
        }
        let start = angle(slot.start);
        let end = angle(slot.end);
        let steps = (count / 2).max(2);
        for j in 0..=9 {
            let r = 0.968 + 0.009 * j as f32;
            let energy = if j == 0 || j == 9 { 1.57 } else { 0.17 };
            let mut a = cam.orbit(r, 0., start);
            for i in 1..=steps {
                let b = cam.orbit(r, 0., start + (end - start) * i as f32 / steps as f32);
                f.line(a, b, color * (energy * strength));
                a = b;
            }
        }
        for i in 0..=steps {
            let t = start + (end - start) * i as f32 / steps as f32;
            let k = if i == 0 || i == steps { 2.6 } else { 0.115 };
            f.line(cam.orbit(0.968, 0., t), cam.orbit(1.049, 0., t), color * (k * strength));
        }
    }
    // Collect a plane of light along the current minute.
    let at = angle(720);
    let point = cam.orbit(1.178, 0., at);
    f.line(q, point, light.warm * (0.71 * strength));
    f.star(point, scale * 0.024, light.warm * (2.3 * strength));
    f.line(point, cam.orbit(1.264, 0., at), light.warm * (2.4 * strength));
    for j in 0..2400 {
        let t = hash(j + 19) * TAU;
        let p = cam.orbit(0.23 + hash(j + 630).sqrt() * 0.91, -hash(j + 2146) * 0.12, t);
        f.scatter(p, edge * (strength * (0.18 + 1.5 * hash(j + 542).powi(6))));
    }
}

pub(crate) fn draw(f: &mut Film, stage: &mut Layer, v: View, data: &Clock) {
    let cam = Camera::new(v);
    let light = Light::new(data.light);
    let open = v.open.clamp(0., 1.);
    let strength = if data.previous.is_some() { 1. } else { smooth(open * 3.2) };
    let horizon = cam.origin + V(0., -cam.scale * 0.6, 0.);
    let sky = BLUE.blend(AQUA, light.day * 0.67).blend(light.warm, light.dusk * 0.48);
    f.mist(horizon, cam.scale * 1.36, cam.scale * 1.05, sky * (0.124 * strength * cam.energy));
    let key = cam.turn(light.sun);
    let sun = cam.origin + V(key.0 * cam.scale * 0.88, -cam.scale * (0.54 + light.day * 0.34), 0.);
    f.mist(
        sun,
        cam.scale * 0.93,
        cam.scale * 0.76,
        light.warm * ((0.117 * light.day + 0.167 * light.dusk) * cam.energy * strength),
    );
    dial(f, cam, data, v, light);
    let mut active = open;
    if let Some(old) = data.previous {
        stage.render(f, mesh::model(old), cam, light, 1. - smooth(open * 1.72));
        active = smooth((open - 0.29) / 0.71);
        let power = (open * PI).sin().powi(2);
        if power > 0.001 {
            for j in 0..16500 {
                let a = hash(j + 676) * TAU;
                let rise = hash(j + 234);
                let swirl = open * (1. + 1.61 * rise) * 2.12;
                let radius = 0.42 + 0.35 * hash(j + 6187);
                let k = V(a.cos() * radius, rise * (1. - rise * 0.28) * 1.32, a.sin() * radius)
                    .yaw(swirl.sin_cos());
                let tint = sky.blend(ICE, hash(j + 813));
                f.scatter(
                    cam.project(k),
                    tint * (power * cam.energy * (0.135 + 0.81 * hash(j + 6208).powi(7))),
                );
            }
        }
    }
    stage.render(f, mesh::model(data.hall), cam, light, active);
    if v.dark {
        stage.diffuse(f, cam);
    }
}
