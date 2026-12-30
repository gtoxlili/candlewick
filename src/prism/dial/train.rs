//! A fixed 72-tooth internal ring. Three 24-tooth planets couple the
//! selected time to a central arbor. This is the movement of the dial,
//! independent of the prices on the drum.
use super::*;

const N: usize = 24;
const R: f32 = 0.251;
const MODULE: f32 = 2. * R / N as f32;
const BRASS: V = V(1., 0.435, 0.124);

#[derive(Clone, Copy)]
struct Train {
    carrier: f32,
}
impl Train {
    fn sun(self) -> f32 {
        4. * self.carrier
    }
    fn planet(self) -> f32 {
        -2. * self.carrier + PI / N as f32
    }
    fn pin(self, i: usize) -> f32 {
        self.carrier + TAU * i as f32 / 3.
    }
}

struct Wheel {
    offset: V,
    rotation: f32,
    depth: f32,
    ink: V,
    base: f32,
    power: f32,
}

/// Flanks sampled on the involute of the base circle. Tooth angles
/// are measured at the pitch circle, not at the crest.
fn tooth(inner: bool) -> [(f32, f32); 8] {
    let sign = if inner { -1. } else { 1. };
    let n = if inner { 3 * N } else { N } as f32;
    let pitch = MODULE * n / 2.;
    let half = PI / (2. * n);
    let base = pitch * 20_f32.to_radians().cos();
    let inv = |r: f32| {
        let t = ((r / base).powi(2) - 1.).max(0.).sqrt();
        t - t.atan()
    };
    let root = pitch - sign * MODULE * 1.21;
    let tip = pitch + sign * MODULE;
    let angle = |r| half + sign * (inv(pitch) - inv(r));
    let level = (pitch + tip) * 0.5;
    [
        (-angle(root), root),
        (-half, pitch),
        (-angle(level), level),
        (-angle(tip), tip),
        (angle(tip), tip),
        (angle(level), level),
        (half, pitch),
        (angle(root), root),
    ]
}
impl Wheel {
    fn draw(&self, f: &mut Film, m: Frame, inner: bool) {
        let factor = if inner { -1. } else { 1. };
        let teeth = if inner { 3 * N } else { N };
        let arc = TAU / teeth as f32;
        let at = |a, r, dy| m.point(a + self.rotation, r, self.base + dy) + self.offset;
        let foot = |q| q - V(0., self.depth * m.gain, 0.);
        let variables = tooth(inner);
        let mut prev = at(variables[7].0 - arc, variables[7].1, 0.);
        let power = self.power;
        for k in 0..teeth {
            let rotation = k as f32 * arc;
            let hue = (rotation + self.rotation).cos();
            let sheen = (rotation * 2. + self.rotation * 2. + 0.24).sin().powi(8);
            let metal = self.ink.blend(ICE, 0.035 + 0.46 * sheen);
            let k = power * (0.67 + 0.20 * hue + 0.76 * sheen);
            for (j, &(da, r)) in variables.iter().enumerate() {
                let pt = at(rotation + da, r, 0.);
                let flat = if j == 4 { 1.21 } else { 0.57 };
                f.line(prev, pt, metal * (k * flat));
                f.line(foot(prev), foot(pt), self.ink * (k * 0.24));
                if j == 3 || j == 4 {
                    f.line(pt, foot(pt), metal * (k * 0.23));
                    if j == 3 && sheen > 0.75 {
                        f.scatter(pt, ICE * ((sheen - 0.75) * 27. * k));
                    }
                }
                prev = pt;
            }
            let inner_radius = MODULE * teeth as f32 * 0.5 - 2.4 * MODULE * factor;
            let curve = |t: f32| at(rotation + t * arc, inner_radius, 0.);
            f.line(curve(0.), curve(0.5), metal * (k * 0.92));
            f.line(curve(0.5), curve(1.), metal * (k * 0.92));
            f.line(
                curve(0.),
                at(rotation, inner_radius + MODULE * 3.2 * factor, 0.),
                metal * (0.53 * k),
            );
        }
        if inner {
            return;
        }
        // A swept spoke joins the bearing at one of six points.
        for i in 0..6 {
            let a = TAU * i as f32 / 6.;
            let start = at(a, 0.07, 0.);
            let end = at(a + 0.52, 0.204, 0.);
            f.line(start, end, self.ink * (0.84 * power));
            f.line(foot(start), foot(end), self.ink * (0.38 * power));
            f.line(at(a + 0.34, 0.07, 0.), end, ICE * (0.5 * power));
            f.scatter(end, ICE * (5.3 * power));
        }
        for k in 0..60 {
            let a = k as f32 * TAU / 60.;
            let b = (k + 1) as f32 * TAU / 60.;
            f.line(at(a, 0.068, 0.), at(b, 0.068, 0.), GOLD * power);
            f.line(at(a, 0.035, 0.068), at(b, 0.035, 0.068), ICE * (power * 0.63));
            if k % 3 == 0 {
                f.line(at(a, 0.053, 0.03), at(a, 0.035, 0.068), self.ink * (0.53 * power));
                f.line(at(a, 0.063, 0.), at(a, 0.063, self.depth), self.ink * (0.33 * power));
            }
        }
        let jewel = at(0., 0., 0.073);
        f.star(jewel, m.radius * 0.040, self.ink * (1.82 * power));
        f.mist(jewel, m.radius * 0.133, m.radius * 0.095, ICE * (0.16 * power));
    }
}

impl Drum {
    pub(super) fn train(&self, f: &mut Film) {
        let m = self.m;
        let power = self.power * (0.09 + 0.91 * m.open);
        let rise = 1. - m.open;
        let gear = Train { carrier: self.turn(0.) };
        let base = 0.115 + 0.22 * rise;
        let bottom = base - 0.094;
        f.mist(m.center, m.radius * 0.95, m.radius * 0.74, BLUE * (0.072 * power));
        let ring = Wheel {
            offset: V::default(),
            rotation: 0.,
            depth: -0.123,
            ink: BRASS,
            base,
            power: 0.82 * power,
        };
        ring.draw(f, m, true);
        // Cut-out carrier, below the train. The axles all sit exactly on
        // twice the central pitch radius throughout deployment.
        for i in 0..3 {
            let a = gear.pin(i);
            let center = m.point(a, 2. * R, bottom);
            for edge in [-1., 1.] {
                let hinge = m.point(a + 0.84 * edge, 0.163, bottom);
                let tangent = m.point(a + 0.12 * edge, 2. * R, bottom);
                f.line(hinge, tangent, AQUA * (power * 0.57));
                f.line(tangent, center, ICE * (power * 0.62));
            }
            let wheel = Wheel {
                offset: center - m.point(0., 0., bottom),
                rotation: gear.planet(),
                depth: -0.085,
                ink: ICE.blend(BLUE, 0.57),
                base,
                power: power * 0.89,
            };
            wheel.draw(f, m, false);
        }
        Wheel { rotation: gear.sun(), ink: BRASS, power, ..ring }.draw(f, m, false);
        let cover = base + 0.15 + rise * 0.32;
        for i in 0..96 {
            let a = gear.sun() + TAU * i as f32 / 96.;
            let b = gear.sun() + TAU * (i + 1) as f32 / 96.;
            f.line(m.point(a, 0.088, cover), m.point(b, 0.088, cover), ICE * (0.58 * power));
            if i % 4 == 0 {
                f.line(m.point(a, 0.059, base), m.point(a, 0.067, cover), BLUE * (power * 0.32));
            }
        }
        let end = m.point(0., 0., cover);
        f.star(end, m.radius * 0.055, GOLD * (2.33 * power));
        f.mist(end, m.radius * 0.39, m.radius * 0.14, BRASS * (0.13 * power));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_planets_remain_in_mesh_with_both_wheels() {
        for i in 0..=120 {
            let train = Train { carrier: i as f32 / 120. * ARC };
            for j in 0..3 {
                let a = train.pin(j);
                let phase = |x: f32| (N as f32 * x).cos();
                let inner = phase(a + PI - train.planet());
                let outer = phase(a - train.planet());
                assert!((inner + phase(a - train.sun())).abs() < 0.00015);
                assert!((outer + phase(3. * a)).abs() < 0.00015);
            }
        }
    }
}
