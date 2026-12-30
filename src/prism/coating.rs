//! A thin continuous tint for a translucent panel. The native compositor
//! supplies the backdrop. Vary attenuation smoothly across the surface,
//! keeping contrast behind tight figures while letting the graphic breathe.

use super::{View, light::hash};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Coating {
    Quote,
    Mark,
    Wallet,
    History,
    Hours,
}

pub(crate) fn render(dst: &mut Vec<u8>, view: View, kind: Coating) -> &[u8] {
    let (w, h) = (view.width.max(1), view.height.max(1));
    dst.resize(w * h * 4, 0);
    // Reference coordinates are in points at 440 pt panel width. A
    // low-frequency surface needs only a half-resolution texture.
    let pitch = 440. / w as f32;
    let panel_height = h as f32 * pitch;
    let (x0, y0, half_w, half_h) = match kind {
        Coating::Quote => (294., 147., 121., 134.),
        Coating::History => {
            (220., panel_height * 0.5 - 6., 255., (panel_height * 0.5 - 107.).max(115.))
        }
        Coating::Hours => (220., panel_height * 0.37, 223., (panel_height * 0.34).max(135.)),
        Coating::Mark => (220., 147., 179., 133.),
        Coating::Wallet => (220., 134. + (panel_height * 0.17).clamp(66., 120.), 193., 134.),
    };
    let (base, exposure) = if view.dark { (0.677, 0.435) } else { (0.768, 0.362) };
    let soft = |r: f32| {
        let t = (1. - r).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    for (i, dst) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % w) as f32 * pitch + pitch * 0.5;
        let y = (i / w) as f32 * pitch + pitch * 0.5;
        let u = (x - x0) / half_w;
        let v = (y - y0) / half_h;
        let edge = soft(u * u + v * v);
        let clear = soft(u * u + v * v) * 0.48 + soft(u * u) * soft(v * v) * 0.52;
        let sky = soft((y - 135.).powi(2) / 44400.);
        let lower = soft(((y - panel_height + 36.) / 90.).powi(2));
        let glint = soft((u * 0.8 + v * 0.48 + 0.54).powi(2)) * sky;
        let blue = soft((u - 0.07).powi(2) + (v + 0.23).powi(2)) * sky;
        let violet = soft((u + 0.26).powi(2) + (v - 0.61).powi(2)) * sky;
        let well = soft((x - 225.).powi(2) / 61000. + ((y - 298.) / 134.).powi(2));
        // Stabilise the substrate behind small signed figures and clocks.
        let rail = soft(((x - 17.) / 73.).powi(2) + (y - 450.).powi(2) / 48600.);
        let label = soft(((x - 105.) / 174.).powi(2) + ((y - 214.) / 102.).powi(2));
        let spine = soft(((x - 410.) / 55.).powi(2) + ((y - 150.) / 150.).powi(2));
        let clearing = if kind == Coating::Quote {
            0.046 * soft(((x - 157.) / 194.).powi(2) + ((y - 455.) / 223.).powi(2))
                + 0.065 * soft(((y - 267.) / 44.).powi(2))
        } else {
            0.
        };
        let steady = if kind == Coating::Quote {
            soft(((x - 421.) / 112.).powi(2)) * soft(((y - 473.) / 268.).powi(2))
        } else {
            0.
        };
        let a = (base - exposure * clear - 0.036 * sky
            + 0.022 * lower
            + 0.058 * label
            + 0.038 * spine
            + 0.048 * steady
            - clearing)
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
            for kind in
                [Coating::Mark, Coating::Quote, Coating::Wallet, Coating::History, Coating::Hours]
            {
                let sample = render(&mut pixels, view, kind);
                assert_eq!(sample.len(), 220 * 340 * 4);
                let alpha = |x: usize, y: usize| sample[(y * 220 + x) * 4 + 3];
                // Labels and numbers stay on the more opaque part of the material.
                let (x, y) = match kind {
                    Coating::Mark => (110, 73),
                    Coating::Quote => (149, 73),
                    Coating::Wallet | Coating::Hours => (110, 125),
                    Coating::History => (110, 166),
                };
                assert!(alpha(17, 280) > alpha(x, y) + 72);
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
