//! An alert is an absolute price. The two halves of a split brass ring
//! close around that height. Only the angle of the jaws is animated.
//! The light returned by the instrument is sampled before tone mapping.

use super::{Reading, View, light::*};
use std::f32::consts::TAU;

fn height(view: View, level: f32) -> f32 {
    let (w, h) = (view.width as f32, view.height as f32);
    h * 0.5 - Reading::axis(w, h) * level
}

pub(super) fn draw(f: &mut Film, v: View, level: f32, phase: f32) {
    if !(-1. ..=1.).contains(&level) || phase <= 0. {
        return;
    }
    let u = 1. - (1. - phase.min(1.)).powi(3);
    let (w, h) = (v.width as f32, v.height as f32);
    let y = height(v, level);
    let center = V(w * 0.5, y, 0.);
    let r = (h * 0.497).min(w * 0.368);
    let tilt = 0.136 + level * 0.039;
    let strength = (r / 155.).clamp(0.69, 1.45) * u;
    let amber = V(1., 0.443, 0.046);
    let pearl = V(1., 0.807, 0.425);
    // Light the actual intersection of the pictured structure and the
    // horizontal reading. Keep the area at the centre clear for the wick.
    let start = ((y - r * 0.094) as usize).min(f.height);
    let end = ((y + r * 0.094 + 1.) as usize).min(f.height);
    for row in start..end {
        let dist = (row as f32 - y).abs() / r;
        let section = (1. - dist * 51.).max(0.).powi(2);
        let halo = (1. - dist * 10.9).max(0.).powi(3);
        for (i, color) in f.radiance[row * f.width..(row + 1) * f.width].iter_mut().enumerate() {
            let dx = ((i as f32 - center.0) / r).abs();
            let gate = ((dx - 0.048) * 18.).clamp(0., 1.) * u;
            let bright = color.0 + color.1 + color.2;
            if bright > 0. && gate > 0. {
                *color = *color * (1. - (halo * 0.69 + section * 0.24) * gate)
                    + (amber * (halo * 1.01) + pearl * (section * 2.87)) * (bright.sqrt() * gate);
            }
        }
    }
    f.mist(center, r * 1.08, r * 0.18, amber * (0.060 * strength));
    let point = |t: f32, radius: f32, elevation: f32| {
        let (s, c) = (TAU * t).sin_cos();
        center + V(c * r * radius, (s * tilt * radius + elevation) * r, s)
    };
    // Fine teeth run around a bevel. They do not represent ticks of
    // price. The diameter and edge index are exactly on the ruler.
    for jaw in [0., 0.5] {
        let mut last = point(jaw, 1., 0.);
        for i in 1..=448u32 {
            let q = i as f32 / 448.;
            let t = jaw + u * 0.5 * q;
            let at = point(t, 1., 0.);
            let facing = (at.2 * 0.47 + 0.53).max(0.);
            let shine = ((t * 2. + 0.75 * (1. - u) - 0.5) * TAU).cos().max(0.).powi(18);
            let k = strength * (0.27 + 0.73 * facing);
            let ink = amber.blend(pearl, 0.24 + 0.73 * shine);
            f.line(last, at, ink * (k * (2.4 + 3.7 * shine)));
            let prev = t - u / 896.;
            for (radius, dy, power) in [(0.906, 0., 0.77), (0.958, 0., 0.69), (1., 0.026, 0.99)] {
                f.line(point(prev, radius, dy), point(t, radius, dy), ink * (power * k));
            }
            if i % 2 == 0 {
                let v = if i % 28 == 0 {
                    0.884
                } else if i % 7 == 0 {
                    0.914
                } else {
                    0.966
                };
                f.line(point(t, v, 0.), at, ink * (k * (0.45 + hash(i))));
                f.line(at, point(t, 1., 0.026), ink * (k * 0.31));
            }
            if i % 4 == 0 {
                let fine = 0.15 + hash(i + 47) * 0.64;
                f.line(point(t, fine, 0.), point(t, 0.90, 0.), amber * (k * 0.059));
            }
            last = at;
        }
        f.star(last, r * 0.031, pearl * (strength * 1.3));
    }
    // Reflected rim: only the line at y has an exact mapping to price.
    for sign in [-1., 1.] {
        let tip = center + V(r * sign, 0., 0.);
        f.line(center + V(r * sign * 0.066, 0., 0.), tip, pearl * (strength * 0.78));
        f.mist(tip, r * 0.14, r * 0.055, amber * (strength * 0.35));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_is_registered_to_the_price_axis_and_has_no_clamped_edge_reading() {
        let mut f = Film::default();
        for (width, height) in [(286, 210), (250, 178), (714, 523)] {
            let v = View { width, height, dark: true, yaw: 1.2, pitch: -0.33, open: 1. };
            f.start(width, height);
            draw(&mut f, v, -1.001, 1.);
            draw(&mut f, v, 1.001, 1.);
            draw(&mut f, v, 0.4, 0.);
            assert!(f.radiance.iter().all(|c| *c == V::default()));
            for value in [-1., -0.034, 0., 0.57, 1.] {
                for t in [0.11, 0.51, 1.] {
                    f.start(width, height);
                    draw(&mut f, v, value, t);
                    let x = width / 2 + height / 5;
                    let y = (height as f32 * 0.5
                        - value * Reading::axis(width as f32, height as f32))
                    .round() as usize;
                    assert!(f.radiance[width * y + x].0 > 0.01);
                }
            }
        }
    }
}
