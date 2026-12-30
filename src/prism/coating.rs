//! A thin continuous tint for a translucent panel. The native compositor
//! supplies the backdrop. Vary attenuation smoothly across the surface,
//! keeping contrast behind tight figures while letting the graphic breathe.

use super::{View, light::hash};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Coating {
    Quote { height: f32 },
    Dial { height: f32 },
    Mark,
    Wallet,
    Plot { top: f32, bottom: f32 },
    Hours,
}

pub(crate) fn render(dst: &mut Vec<u8>, view: View, kind: Coating) -> &[u8] {
    let (w, h) = (view.width.max(1), view.height.max(1));
    dst.resize(w * h * 4, 0);
    // Horizontal distances scale with the panel. Vertical distances follow
    // the actual layout in points (the texture is sampled at half resolution).
    let pitch = 440. / w as f32;
    let panel_height = h as f32 * 2.;
    let (x0, y0, half_w, half_h, strength) = match kind {
        Coating::Quote { height } => (294., 42. + height * 0.5, 127., height * 0.64, 1.),
        Coating::Dial { height } => (272., 42. + height * 0.5, 131., height * 0.5, 0.75),
        Coating::Plot { top, bottom } => {
            (220., (top + bottom) * 0.5, 244., ((bottom - top) * 0.5).max(48.), 0.48)
        }
        Coating::Hours => {
            (220., panel_height * 0.37, 219., (panel_height * 0.5 - 111.).max(56.), 0.68)
        }
        Coating::Mark => (220., 147., 179., 133., 1.),
        Coating::Wallet => (220., 120. + (panel_height * 0.17).clamp(66., 120.), 163., 126., 0.68),
    };
    let half_h = half_h.max(1.);
    let base = if view.dark { 0.677 } else { 0.768 };
    let soft = |r: f32| {
        let t = (1. - r).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    for (i, dst) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % w) as f32 * pitch + pitch * 0.5;
        let y = (i / w) as f32 * 2. + 1.;
        let u = (x - x0) / half_w;
        let v = (y - y0) / half_h;
        let edge = soft(u * u + v * v);
        // Spread transmission towards the edges instead of letting one
        // bright patch of desktop bleach the price axis in the middle.
        let opening = edge * 0.48 + soft(u * u) * soft(v * v) * 0.52;
        let clear = opening * (2. - opening);
        let sky = soft((y - 135.).powi(2) / 44400.);
        let lower = soft(((y - panel_height + 36.) / 90.).powi(2));
        let glint = soft((u * 0.8 + v * 0.48 + 0.54).powi(2)) * sky;
        let blue = soft((u - 0.07).powi(2) + (v + 0.23).powi(2)) * sky;
        let violet = soft((u + 0.26).powi(2) + (v - 0.61).powi(2)) * sky;
        let well = soft((x - 225.).powi(2) / 61000. + ((y - 298.) / 134.).powi(2));
        // Stabilise the substrate behind small signed figures and clocks.
        let rail = soft(((x - 17.) / 73.).powi(2) + (y - 450.).powi(2) / 48600.);
        let protection = if let Coating::Quote { height } = kind {
            // Anchor the low/high labels, the right scale and the trace to
            // the bottom of the figure, including on a short display.
            let below = y - 42. - height;
            let label = soft(((x - 105.) / 174.).powi(2) + ((below + 38.) / 102.).powi(2));
            let spine = soft(((x - 398.) / 70.).powi(2) + ((y - y0 - 30.) / 157.).powi(2));
            let signed = soft(((x - 421.) / 112.).powi(2)) * soft(((below - 221.) / 268.).powi(2));
            let rows = soft(((x - 157.) / 194.).powi(2) + ((below - 232.) / 172.).powi(2));
            let trace = soft(((below - 15.) / 44.).powi(2));
            0.078 * label + 0.105 * spine + 0.048 * signed - 0.046 * rows - 0.065 * trace
        } else if kind == Coating::Wallet {
            // The leader lines end in two columns outside the lens.
            0.06 * soft(((u.abs() - 0.91) / 0.49).powi(2) + (v * 0.8).powi(2))
        } else {
            0.
        };
        let a = (base - strength * (0.32 * clear + 0.036 * sky) + 0.022 * lower + protection)
            .clamp(0., 1.);
        let (r, g, b) = if view.dark {
            (
                4. + 9. * glint + 27. * violet + 3. * rail,
                13. + 13. * glint + 22. * blue + 7. * well,
                28. + 10. * glint + 22. * blue + 26. * violet + 12. * well,
            )
        } else {
            (246. + 8. * glint - 11. * blue, 250. + 4. * glint - 5. * violet, 252. + 3. * edge)
        };
        // Stable one-code-value dither for the shallowest parts of a ramp.
        let noise = hash(i as u32);
        *dst = [(b + noise) as u8, (g + noise) as u8, (r + noise) as u8, (a * 255. + noise) as u8];
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stationary_tint_is_repeatable_and_has_no_visible_seam() {
        let mut pixels = vec![];
        for dark in [true, false] {
            let view = View { width: 220, height: 340, dark, yaw: 0., pitch: 0., open: 1. };
            // Sample the figure and its own first band of small text. In
            // particular the dial and the two time readers used to put the
            // clearest part of the glass directly under the first row.
            for (kind, x, y, text_y, separation) in [
                (Coating::Mark, 110, 73, 280, 72),
                (Coating::Quote { height: 210. }, 149, 73, 213, 72),
                (Coating::Dial { height: 210. }, 136, 73, 168, 55),
                (Coating::Wallet, 110, 117, 181, 45),
                (Coating::Plot { top: 98., bottom: 345. }, 110, 110, 194, 30),
                (Coating::Plot { top: 74., bottom: 370. }, 110, 110, 194, 30),
                (Coating::Plot { top: 144., bottom: 522. }, 110, 166, 275, 30),
                (Coating::Hours, 110, 125, 246, 45),
            ] {
                let sample = render(&mut pixels, view, kind);
                assert_eq!(sample.len(), 220 * 340 * 4);
                let alpha = |x: usize, y: usize| sample[(y * 220 + x) * 4 + 3];
                assert!(alpha(x, text_y) > alpha(x, y) + separation, "{kind:?}");
                for col in 0..220 {
                    assert!(alpha(col, text_y) >= if dark { 160 } else { 183 }, "{kind:?}");
                }
                for y in 1..340 {
                    for x in 1..220 {
                        assert!(alpha(x, y).abs_diff(alpha(x, y - 1)) <= 6);
                        assert!(alpha(x, y).abs_diff(alpha(x - 1, y)) <= 6);
                    }
                }
                assert_eq!(sample.to_vec(), render(&mut pixels, view, kind));
            }
        }
    }
}
