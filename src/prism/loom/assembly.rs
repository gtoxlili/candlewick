//! Fine solid and optical parts that give a cut a recognizable profile.
mod aperture;
mod crystal;
mod tape;

use super::*;

struct Lathe<'a> {
    film: &'a mut Film,
    lens: &'a Lens,
    intensity: f32,
    angle: (f32, f32),
    amount: f32,
}
impl Lathe<'_> {
    fn point(&self, pt: V) -> V {
        self.lens.project(pt.yaw(self.angle) * self.amount)
    }
    fn wire(&mut self, a: V, b: V, ink: V) {
        let (a, b) = (self.point(a), self.point(b));
        let gain = (0.66 + 0.76 * (a.2 + b.2)).max(0.086);
        self.film.line(a, b, ink * (self.intensity * gain));
    }
    fn dot(&mut self, pt: V, size: f32, color: V) {
        let p = self.point(pt);
        let k = (p.2 * 1.72 + 0.72).max(0.1);
        self.film.star(p, size * self.lens.scale, color * (self.intensity * k));
    }
    fn fleck(&mut self, pt: V, color: V) {
        let p = self.point(pt);
        self.film.scatter(p, color * ((p.2 + 0.64) * self.intensity));
    }
}

fn round(theta: f32, r: f32, y: f32) -> V {
    let (s, c) = theta.sin_cos();
    V(c * r, y, s * r)
}

pub(super) fn shutter(film: &mut Film, lens: &Lens, close: f32, phase: f32, light: f32) {
    if close < 0.005 || light < 0.01 {
        return;
    }
    let mut lathe = Lathe {
        film,
        lens,
        intensity: close * light,
        angle: (0., 1.),
        amount: 0.94 + 0.06 * close,
    };
    aperture::aperture(&mut lathe, close, phase);
}

pub(super) fn etch(film: &mut Film, lens: &Lens, cut: Cut, amount: f32, light: f32) {
    if amount < 0.01 || light < 0.01 {
        return;
    }
    let angle = ((1. - amount) * 2.68).sin_cos();
    let intensity = amount * light * cut.exposure();
    let mut j = Lathe { film, lens, intensity, angle, amount };
    match cut.form {
        Form::Exchange => match cut.profile {
            Profile::Iris => unreachable!("The shutter belongs to the instrument, not an asset"),
            Profile::Hourglass => hourglass(&mut j, cut),
            Profile::Doublet => gem(&mut j, cut),
            Profile::Fins => fins(&mut j, cut),
            _ => (),
        },
        Form::Metal => crystal::crystal(&mut j),
        Form::Equity => tape::tape(&mut j, cut),
        Form::Fund => iris(&mut j, cut),
        Form::Basket => basket(&mut j, cut),
        Form::Pool | Form::Index => orbit(&mut j, cut),
    }
}

fn hourglass(j: &mut Lathe, cut: Cut) {
    let rose = V(1., 0.25, 0.057);
    let brass = V(1., 0.69, 0.21);
    let p = |u: f32, v: f32| surface(cut, Rib::at(cut, u, 0), Latitude::at(cut, v, 1.));
    for rim in [0., 1.] {
        let shape = |u: f32, v: f32| p(u, rim + v * (1. - 2. * rim));
        let mut b = shape(0., 0.);
        for i in 1..=512 {
            let x = i as f32 / 512.;
            let a = shape(x, 0.);
            let k = (1. + (x * TAU * 7.3).cos()).powi(2);
            let col = ICE.blend(AQUA, 0.42).blend(
                rose.blend(brass, k * 0.25),
                ((x * TAU * 1.82 + 0.5).cos() * 0.58 + 0.56).clamp(0., 1.),
            );
            for (scale, gain) in
                [(1.056, 0.1), (1.052, 0.48), (1.013, 0.45), (1.042, 0.12), (1.032, 0.1)]
            {
                j.wire(a * scale, b * scale, col * (gain * (0.36 + k * 0.36)));
            }
            if i % 2 == 0 {
                j.wire(a * 1.017, a * 1.042, col * 0.64);
            }
            if i % 8 == 0 {
                j.wire(a * 1.013, a * 1.054, col * (0.86 + k * 0.3));
            }
            if i % 32 == 0 {
                j.dot(a * 1.050, 0.0095, GOLD * 0.82);
            }
            b = a;
        }
        for i in 0..24 {
            let t = i as f32 / 24.;
            let energy = cut.sample(48 + i);
            let shade = if i % 6 == 0 { brass } else { AQUA.blend(ICE, 0.46) };
            let mut prev = shape(t, 0.);
            let mut edge = prev;
            let end = (0.048 + 0.441 * energy).min(0.46);
            for k in 1..=46 {
                let v = k as f32 / 46. * end;
                let a = shape(t, v);
                let b = shape(t + 0.008, v);
                let c = shade * ((0.84 - v) * (1.74 - 0.021 * k as f32));
                j.wire(a, prev, c);
                j.wire(b, edge, c * 0.52);
                if k % 3 == 1 {
                    j.fleck(b * 1.037, c * 2.31);
                }
                if k % 12 == 0 {
                    j.wire(b, a, c);
                }
                edge = b;
                prev = a;
            }
            j.dot(prev, 0.0068, shade * 0.98);
        }
    }
}

fn gem(j: &mut Lathe, cut: Cut) {
    let p = |u: f32, v: f32| surface(cut, Rib::at(cut, u, 0), Latitude::at(cut, v, 1.));
    for side in [1., -1.] {
        let shoulder = 0.5 + side * 0.100;
        let top = 0.5 + side * 0.5;
        for i in 0..6 {
            let u = i as f32 / 6.;
            let tint = ICE.blend(V(0.46, 0.11, 1.), cut.sample(621 + i));
            let a = p(u, shoulder);
            let b = p(u + 1. / 6., shoulder);
            let h = p(u, top);
            j.wire(a, b, tint * 3.65);
            j.dot(a, 0.015, ICE * 2.34);
            j.wire(a, h, ICE * 2.51);
            j.wire(a * 1.029, h * 1.029, AQUA * 1.17);
            j.wire(a * 0.83, h * 0.83, IRIS * 1.56);
            j.wire(a * 0.913, b * 0.913, BLUE * 1.3);
            for s in 0..44 {
                let w = s as f32 / 44.;
                let edge = a.blend(b, w);
                let rib = h.blend(edge, 0.82);
                j.wire(edge, rib, IRIS * (0.49 * w));
                j.fleck(edge * 1.018, AQUA * 2.);
                j.wire(edge, edge * (1. + if s % 5 == 0 { 0.056 } else { 0.03 }), tint * 0.63);
                let z = a.blend(h, w);
                let r = b.blend(h, w);
                j.wire(z, z.blend(r, 0.25 * w + 0.045), ICE * 0.27);
                j.wire(z, z * 0.951, AQUA * if s % 4 == 0 { 2.18 } else { 0.61 });
                if s % 4 == 0 {
                    j.wire(z, r, tint * 0.46);
                }
            }
            let mid = a.blend(b, 0.5);
            j.wire(mid, h, tint * 0.6);
        }
    }
}

fn fins(j: &mut Lathe, cut: Cut) {
    let p = |u: f32, v: f32| surface(cut, Rib::at(cut, u, 0), Latitude::at(cut, v, 1.));
    for level in 0..3 {
        let t = (level as f32 + 0.5) / 3.;
        let side = if level == 1 { -1. } else { 1. };
        let ink = [AQUA, V(0.06, 1., 0.64), IRIS][level];
        let mut last = p(0., t);
        for i in 1..=288 {
            let u = i as f32 / 288.;
            let a = p(u, t);
            let focus = (u * TAU * 2. + 0.71 * t).cos().abs().powi(3);
            for (scale, tone) in [(1.11, 0.78), (1.068, 0.16), (1.045, 0.29), (1., 1.32)] {
                let shade = ink.blend(ICE, focus * 0.78) * (tone * (0.46 + focus));
                j.wire(a * scale, last * scale, shade);
            }
            j.wire(a, a * 1.109, ink * if i % 8 == 0 { 1.45 } else { 0.21 });
            if i % 36 == 0 {
                j.dot(a * 1.09, 0.012, ink.blend(ICE, 0.71) * 1.78);
            }
            if i % 12 == 7 {
                let joint = round(TAU * (u + 0.068 * side), 0.084, a.1 * 0.86);
                j.wire(joint, a, ICE * 0.43);
                j.fleck(joint, ink * 2.4);
            }
            last = a;
        }
    }
}

fn sphere(j: &mut Lathe, pos: V, r: f32, ink: V) {
    let p = j.point(pos);
    let visibility = (p.2 * 1.76 + 0.62).max(0.06);
    let radius = r * j.amount * j.lens.scale / (1. - p.2 * 0.27);
    if radius < 0.75 {
        return;
    }
    let k = visibility * j.intensity;
    let light = ink.blend(ICE, 0.37);
    let extent = radius.ceil() as i32;
    for u in -extent..=extent {
        let nx = u as f32 / radius;
        let h = 1. - nx * nx;
        if h < 0. {
            continue;
        }
        let stop = (radius * h.sqrt()) as i32;
        for q in -stop..=stop {
            let ny = q as f32 / radius;
            let z = (h - ny * ny).max(0.).sqrt();
            let spec = (-0.46 * nx - 0.49 * ny + 0.741 * z).max(0.).powi(36);
            let fire = (0.72 * nx + 0.48 * ny + 0.502 * z).max(0.).powi(21);
            let rim = (1. - z).powi(2);
            let ring = 0.18 * (0.55 + ny * 0.3 - nx * 0.12);
            let col = light * (spec * 2.81 + rim * 1.21) + ink * (fire * 1.5 + ring);
            j.film.scatter(p + V(u as f32, q as f32, 0.), col * k);
        }
    }
    j.film.star(p + V(-0.46 * radius, -0.49 * radius, 0.), radius * 0.64, light * (k * 0.93));
}

fn iris(j: &mut Lathe, cut: Cut) {
    let petals = 6 + (cut.signature % 3);
    let base = IRIS.blend(V(1., 0.14, 0.51), 0.36 + cut.sample(262) * 0.48);
    let copper = V(1., 0.72, 0.19);
    for n in 0..petals {
        let p = n as f32 * TAU / petals as f32;
        let ix = cut.sample(74 + n);
        let mut prev = [V::default(); 21];
        let shade = base.blend(AQUA, ix * 0.78);
        for i in 0..=105 {
            let t = i as f32 / 105.;
            let (s, c) = (t * PI).sin_cos();
            let stem = p + t * (0.875 + 0.35 * ix);
            let radius = 0.036 + (1. - t) * (0.21 + 0.18 * ix) + 0.123 * s * s;
            let y = 0.353 - 0.71 * (1. - t) * (1. - ix * 0.26) - 0.112 * s;
            let mut a = V::default();
            for (k, prior) in prev.iter_mut().enumerate() {
                let u = k as f32 / 10. - 1.;
                let scallop = 1. - u * u;
                let b = round(
                    stem + s * u * 0.29,
                    radius + 0.03 * s * scallop + 0.049 * u * s,
                    y - 0.21 * u * s,
                );
                let b = b * (0.50 / (b.0 * b.0 + b.1 * b.1 + b.2 * b.2).sqrt()).min(1.);
                let hue = shade.blend(ICE, (0.19 + 0.64 * scallop * c.abs()).min(1.));
                let coeff = if k == 0 {
                    1.21
                } else if k == 20 {
                    1.42
                } else if k == 10 {
                    0.52
                } else {
                    0.151
                };
                if i > 0 {
                    let color = if k == 20 { hue.blend(copper, c * c * 0.74) } else { hue };
                    j.wire(*prior, b, color * (coeff * (0.6 + 0.4 * s)));
                }
                if k != 0 && i % 7 == 4 {
                    j.wire(a, b, hue * 0.23);
                }
                if hash((i * 313 + n * 57) + k as u32) < 0.18 {
                    j.fleck(b * (0.904 + 0.17 * hash(i + k as u32 * 3)), hue * 0.82);
                }
                a = b;
                *prior = b;
            }
            if i == 0 {
                j.dot(prev[10], 0.019, copper * 1.53);
            }
            if i % 7 == 0 {
                j.fleck(prev[20] * 1.039, ICE * 3.);
                j.fleck(prev[0] * 1.039, AQUA * 3.);
            }
            if i == 68 || i == 92 {
                j.dot(prev[10], 0.008, ICE * 1.24);
            }
        }
    }
}

fn basket(j: &mut Lathe, cut: Cut) {
    let p = |u: f32, v: f32| surface(cut, Rib::at(cut, u, 0), Latitude::at(cut, v, 1.));
    for i in 0..5 {
        let edge = (i as f32 + 0.5) / 5.;
        let light = ICE.blend(IRIS, i as f32 / 5.);
        let tint = AQUA.blend(GOLD, if i == 2 { 1. } else { 0. });
        let mut last = p(0., edge);
        for t in 1..=264 {
            let u = t as f32 / 264.;
            let a = p(u, edge);
            let s = 0.43 + 0.46 * (u * TAU * 4. - 1.1 * edge).sin();
            let hue = light.blend(tint, s);
            let push = V(0., 0.021, 0.);
            let scale = 1.084;
            j.wire(a * scale, last * scale, hue * (1.32 + s * 0.5));
            j.wire(a * scale + push, last * scale + push, light * 0.39);
            j.wire(a, last, light * 0.52);
            for q in [0.92, 0.62, 0.51] {
                j.wire(a * q, last * q, hue * 0.36);
            }
            if t % 33 == 0 {
                j.dot(a * scale, 0.012, ICE * 1.1);
            }
            if t % 4 == 0 {
                j.wire(a * scale, a * scale + push, tint * 0.74);
            }
            if t % 11 == 0 {
                j.wire(a * scale, a * 0.56, light * 0.45);
            }
            if t % 33 == 0 && i != 4 {
                let b = p(u, edge + 0.2) * 1.084;
                j.wire(a * scale, b, ICE * 0.46);
                j.wire(a, b * 0.94, hue * 0.57);
            }
            last = a;
        }
    }
}

fn orbit(j: &mut Lathe, cut: Cut) {
    let pool = cut.form == Form::Pool;
    let count = if pool { 2 } else { 3 };
    let lead = cut.sample(212);
    for i in 0..count {
        let phase = (i as f32) * TAU / count as f32;
        let slant = if pool { 1.16 } else { 0.91 + lead * 0.49 };
        let tip = (phase + lead * PI).sin_cos();
        let tilt = slant.sin_cos();
        let point = |u: f32, r: f32, y: f32| {
            if pool {
                let t = u.sin();
                let amp = 0.881 - 0.46 * t.powi(2);
                let v = round(u + phase * 0.23, r * amp, y + 0.369 * u.sin());
                v.yaw(tip).pitch((slant * 0.23).sin_cos())
            } else {
                round(u, r, y).pitch(tilt).yaw(tip)
            }
        };
        let tint = if pool { [V(1., 0.26, 0.64), AQUA][i] } else { [ICE, AQUA, GOLD][i] };
        let mut prev = point(0., 0.46, 0.);
        for step in 1..=360 {
            let u = step as f32 / 360. * TAU;
            let p = point(u, 0.46, 0.);
            let color = tint.blend(ICE, (0.51 + 0.48 * (phase + u * 1.47).sin()).powi(2));
            for k in [0.90f32, 0.98, 1.01] {
                j.wire(p * k, prev * k, color * if k == 0.98 { 0.74 } else { 0.31 });
            }
            if step % 3 == 0 {
                j.wire(p * 0.984, p * (if step % 30 == 0 { 0.896 } else { 0.951 }), color * 0.52);
            }
            if step % 30 == 0 {
                j.dot(p, 0.009, tint * 0.88);
            }
            if pool {
                for q in 0..16 {
                    let k = hash(q * 3159);
                    let pt =
                        point(u - k * 0.09, 0.46 - k * 0.036, (k * 32. + u * 8.).sin() * 0.009);
                    j.fleck(pt, color * (hash(step * 5 + q) * 0.76));
                }
            }
            if step == 16 && pool {
                sphere(j, p, 0.050, tint);
            }
            if !pool && step % 10 == 0 {
                let h = point(u + 0.043, 0.41, 0.);
                j.wire(p * 0.90, h, tint * 0.42);
                j.fleck(h, color * 2.3);
            }
            prev = p;
        }
    }
}
