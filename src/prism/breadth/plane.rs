//! The movable cross section uses its own short strip of light. All
//! projected x positions and surface contacts use the main field's scale.
//! Moving the gauge does not re-rasterize the full height of the glass.

use super::*;
use crate::{Renderer, loom::Calibration};

impl Renderer {
    /// 'level' is a fraction of the normalized price scale. 'height' is
    /// the main field's physical height, not this small texture's height.
    pub fn section(
        &mut self,
        view: View,
        field: &Field,
        level: f32,
        height: usize,
        reveal: f32,
    ) -> &[u8] {
        self.film.start(view.width.max(2), view.height.max(2));
        draw(&mut self.film, view, field, level, height as f32, reveal);
        self.film.resolve(view.dark)
    }
}

fn draw(film: &mut Film, view: View, field: &Field, at: f32, height: f32, reveal: f32) {
    let proj = field.projection;
    let scale = view.width as f32 / field.width;
    let r = field.radius_at(scale, height);
    let y = film.height as f32 * 0.5;
    let plane = proj.y(at) * scale;
    let u = scale.min(2.);
    let span = (field.width * 0.5 - proj.left) * scale;
    let middle = V(film.width as f32 * 0.5, y, 0.);
    let white = V(1., 0.91, 0.70);
    let tint = V(1., 0.44, 0.08);
    let fall = (span * 0.067).min(u * 16.);
    let gain = reveal.sqrt();
    film.mist(middle, span * 1.64, fall * 2., GOLD * (gain * 0.093));

    // Two edges of a narrow glass sheet. The actual gauge mark and
    // numeric readout are on the centreline, independent of depth.
    let depth = (u * 13.5).min(r * 0.34).min(field.height * scale * 0.05).max(2. * u) * reveal;
    let ends = |z: f32| {
        let dx = V(span - (1. - z) * u * 3.5, 0., 0.);
        let origin = middle + V(0., z * depth, z);
        (origin - dx, origin + dx)
    };
    for z in [-1., -0.87, 0.87, 1.] {
        let (a, b) = ends(z);
        let ink = GOLD * (gain * if z > 0.9 { 0.86 } else { 0.26 });
        film.line(a, b, ink);
    }
    let n = ((span / (u * 8.)).round() as usize).max(1);
    let (near, far) = (ends(-1.), ends(1.));
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let s = near.0.blend(near.1, t);
        let b = far.0.blend(far.1, t);
        film.line(s, b, GOLD * (0.10 * gain));
        film.line(b, b.blend(s, if i % 4 == 0 { 0.16 } else { 0.066 }), white * gain);
    }
    for (i, col) in field.columns.iter().enumerate() {
        let x = proj.x(i) * scale;
        let Some(mark) = col.reading else { continue };
        let hot = field.focus == Some(i);
        let power = (if hot { 1.18 } else { 0.84 }) * gain;
        let center = V(x, y, 0.);
        let ray = V((proj.stride * 0.45) * scale, 0., 0.);
        film.line(center - ray, center + ray, GOLD * (1.14 * power));
        if field.tracks.is_some() || view.open < 0.01 {
            continue;
        }
        let Some((lo, hi)) = mark.range else { continue };
        let (high, low) = (proj.y(hi) * scale, proj.y(lo) * scale);
        if low - high < 0.8 * scale || at < lo || at > hi {
            continue;
        }
        let radius = contact_radius(r, low - high);
        let body = Calibration {
            target: V(x, proj.y(mark.last) * scale, 0.),
            high,
            low,
            radius,
            phase: col.calibration,
            unit: scale,
            hot,
        };
        let dz = (radius * 0.41).min(2.38 * depth) * view.open;
        let pos = |v: V| V(v.0, y + dz * v.2, v.2);
        let mut edge = (x, x);
        body.section(plane, col.cut, view, |a, b| {
            let a = pos(a);
            let b = pos(b);
            let glint = (0.60 + a.2).clamp(0.24, 1.);
            let color = tint.blend(white, glint.powi(3));
            let shift = V(0., 1.24 * u, 0.);
            let focus = power * view.open * (0.46 + glint);
            film.line(a, b, color * (2.85 * focus));
            film.line(a + shift, b + shift, GOLD * (1.14 * focus));
            film.line(a - shift, b - shift, white * (0.61 * focus));
            // Project the cut back onto its exact contact along the ruler.
            let contact = V(a.0, y, 0.);
            film.line(a, contact, GOLD * (0.082 * focus));
            film.scatter(contact, white * (2.45 * focus));
            edge.0 = edge.0.min(a.0);
            edge.1 = edge.1.max(a.0);
        });
        if edge.1 - edge.0 > 4. * u {
            for end in [edge.0, edge.1] {
                film.star(V(end, y, 0.), 3.6 * u, GOLD * power);
            }
            film.mist(center, radius * 1.35, dz + u * 2., tint * (0.34 * power));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Form;

    #[test]
    fn a_scan_cannot_light_up_a_surface_outside_its_extremes() {
        let mut renderer = Renderer::default();
        let view = View { width: 480, height: 72, dark: true, yaw: 0., pitch: 0., open: 1. };
        let mut field = Field {
            projection: Projection::new(480., 300., 1, (-1., 1.)),
            width: 480.,
            height: 300.,
            focus: Some(0),
            tracks: None,
            columns: vec![Column {
                cut: Cut::for_asset(Form::Exchange, "crypto:BTC"),
                calibration: 1.,
                reading: Some(Reading { last: -0.1, color: [1.; 3], range: Some((-0.3, 0.7)) }),
            }],
        };
        let mut section = |f: &Field, level| renderer.section(view, f, level, 360, 1.).to_vec();
        let outside = section(&field, 0.8);
        assert_ne!(section(&field, 0.27), outside);
        assert_ne!(section(&field, -0.2), outside);
        assert_eq!(section(&field, -0.33), outside);
        field.columns[0].reading.as_mut().unwrap().range = None;
        assert_eq!(section(&field, 0.27), outside);
    }
}
