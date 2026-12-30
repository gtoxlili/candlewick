//! A rotating aperture shared by the cuts. Each translucent leaf slides
//! beneath the next one. Its opening leaves the measuring spindle clear.
use super::*;

pub(super) fn aperture(j: &mut Lathe<'_>, close: f32, phase: f32) {
    let pose = (-0.827_f32).sin_cos();
    let wheel = |a: f32, r: f32, h: f32| round(a - phase * 0.48, r, h).pitch(pose);
    let mut edge = wheel(0., 0.478, 0.);
    let mut inner = wheel(0., 0.409, 0.);
    let mut floor = wheel(0., 0.456, 0.028);
    let fire = V(1., 0.38, 0.063);
    for tick in 1..=720 {
        let t = TAU * tick as f32 / 720.;
        let outer = wheel(t, 0.478, 0.);
        let root = wheel(t, 0.409, 0.);
        let bottom = wheel(t, 0.456, 0.028);
        let sun = (1. - (t * 3.7).sin().abs()).powi(6);
        let col = ICE.blend(GOLD, sun);
        j.wire(edge, outer, col * 0.77);
        j.wire(inner, root, AQUA * 0.59);
        j.wire(floor, bottom, BLUE * 0.76);
        if tick % 2 == 0 {
            j.wire(outer, wheel(t, 0.456, 0.), col * 0.196);
            j.wire(bottom, wheel(t, 0.478, 0.), col * 0.077);
        }
        if tick % 6 == 0 {
            let long = tick % 30 == 0;
            j.wire(
                outer,
                wheel(t, if long { 0.51 } else { 0.49 }, 0.),
                if long { GOLD * 1.9 } else { col },
            );
            j.wire(root, wheel(t, if long { 0.439 } else { 0.43 }, 0.), col * 0.83);
        }
        edge = outer;
        inner = root;
        floor = bottom;
    }
    for blade in 0..12 {
        let a = TAU * blade as f32 / 12. + phase * 1.48;
        let at = |t: f32, v: f32| {
            let arc = 0.77 * t + 0.11 * t * t;
            let angle = a + arc + v * (0.024 + 0.38 * (1. - t)) + (1. - close) * 0.39 * t;
            let r = 0.40 - t * (0.254 - 0.061 * v) * close + 0.047 * (t * PI).sin() * close;
            wheel(angle, r, -0.019 + 0.047 * v - 0.073 * (t * PI).sin())
        };
        let tint = if blade % 2 == 0 { AQUA.blend(ICE, 0.28) } else { IRIS.blend(BLUE, 0.24) };
        for i in 0..=14 {
            let v = i as f32 / 14.;
            let mut point = at(0., v);
            for k in 1..=56 {
                let t = k as f32 / 56.;
                let next = at(t, v);
                let m = tint.blend(ICE, t);
                let lum = if i == 0 {
                    0.87
                } else if i == 14 {
                    1.04
                } else {
                    0.044
                };
                j.wire(point, next, m * lum);
                if k % 8 == 0 && i < 14 {
                    j.wire(next, at(t, v + 0.0714), m * 0.25);
                }
                if i == 0 && k % 7 == 0 {
                    j.fleck(next, ICE * 3.);
                }
                point = next;
            }
        }
        j.dot(at(1., 0.), 0.013, ICE * 1.3);
        let wheel_hub = at(0., 0.);
        let near = wheel(a, 0.4, 0.04);
        j.wire(wheel_hub, near, ICE);
        j.dot(wheel_hub, 0.016, fire * 1.5);
        j.dot(near, 0.01, AQUA);
        for k in 1..=24 {
            let t = k as f32 * TAU / 24.;
            let p = |t: f32| wheel(a + 0.032 * t.cos(), 0.40 + 0.012 * t.sin(), -0.02);
            j.wire(p(t - TAU / 24.), p(t), GOLD * 1.3);
        }
        for k in 0..300 {
            let seed = 4401 + 907 * blade + 3 * k;
            let q = at(hash(seed), hash(seed + 1));
            j.fleck(q, tint * (0.05 + 0.36 * hash(seed + 2)));
        }
    }
}
