//! Compare the exact same GPUI scene with only the input below the
//! material changed. The percentages are medians of pixel differences
//! in sRGB between white and black, not a claim about an OS compositor.

use super::super::Backdrop;
use super::*;
use crate::ui::glance::{self, Glance};

/// Relative luminance of the sRGB test image (WCAG 2.2). Compare typical
/// background and the interior of glyphs, not antialiased edge pixels.
/// This sampling check is specific to the studio scene and font scale.
fn luminance(color: [u8; 4]) -> f32 {
    let linear = |channel: u8| {
        let c = channel as f32 / 255.;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    linear(color[0]) * 0.2126 + linear(color[1]) * 0.7152 + linear(color[2]) * 0.0722
}

impl Studio {
    pub(super) fn glass_panel(&mut self) -> (AnyWindowHandle, Entity<Backdrop<Glance>>) {
        self.surface(Kind::Glance, glance::WIDTH, glance::height(&self.app), |app, w, cx| {
            cx.new(|cx| Glance::new(app, w, cx))
        })
    }

    pub(super) fn place<V: Render>(&mut self, stage: &Entity<Backdrop<V>>, desktop: Desktop) {
        self.cx.update(|cx| {
            stage.update(cx, |s, cx| {
                s.desktop = Some(desktop);
                cx.notify();
            })
        });
    }

    pub(super) fn materials(&mut self) {
        use crate::ui::theme::DisplayOptions;
        self.populate(true);
        let previous = self.cx.update(|cx| DisplayOptions::current(cx));
        let (panel, glass) = self.glass_panel();
        let (desk, rail) = self.surface(Kind::Workspace, 1120., 720., |app, w, cx| {
            cx.new(|cx| ui::workspace::Workspace::new(app, window::Route::Market, w, cx))
        });
        for (mode, dark) in [("dark", true), ("light", false)] {
            self.cx.update(|cx| DisplayOptions { solid: true, ..previous }.install(&self.app, cx));
            self.theme(Locale::ZhCn, dark);
            self.frame(panel, 902);
            self.frame(desk, 18);
            self.frame(panel, 42);
            self.place(&glass, Desktop::White);
            self.frame(panel, 32);
            let solid = self.cx.capture_screenshot(panel).unwrap();
            self.shoot(panel, &format!("panel-{mode}-solid"));
            self.place(&glass, Desktop::Black);
            self.frame(panel, 32);
            assert!(
                solid == self.cx.capture_screenshot(panel).unwrap(),
                "opaque fallback leaked the desktop"
            );
            self.cx.update(|cx| DisplayOptions { solid: false, ..previous }.install(&self.app, cx));
            self.frame(panel, 32);
            self.frame(desk, 32);
            let mut pair = vec![];
            for (tag, bg) in [
                ("white", Desktop::White),
                ("black", Desktop::Black),
                ("cobalt", Desktop::Cobalt),
                ("apricot", Desktop::Apricot),
                ("horizon", Desktop::Horizon),
            ] {
                self.place(&glass, bg);
                self.place(&rail, bg);
                self.frame(panel, 1);
                self.frame(desk, 1);
                self.shoot(panel, &format!("panel-{mode}-{tag}"));
                self.shoot(desk, &format!("desk-{mode}-{tag}"));
                if pair.len() < 2 {
                    pair.push(self.cx.capture_screenshot(panel).unwrap());
                }
            }
            let (white, black) = (&pair[0], &pair[1]);
            assert_eq!(white.dimensions(), black.dimensions());
            let coord = |x: f32| (self.scale * x).round() as u32;
            let transmission = |x, y, w, h| {
                let mut response = Vec::new();
                for j in coord(y)..coord(y + h) {
                    for i in coord(x)..coord(x + w) {
                        let a = white.get_pixel(i, j);
                        let b = black.get_pixel(i, j);
                        response.push(a[1].abs_diff(b[1]));
                    }
                }
                let middle = response.len() / 2;
                f32::from(*response.select_nth_unstable(middle).1) / 2.55
            };
            let data = transmission(18., 70., 174., 143.);
            let optic = transmission(228., 70., 137., 164.);
            let rows = transmission(28., 412., 380., 177.);
            println!("studio {mode}: type {data:.1}%  optic {optic:.1}%  ledger {rows:.1}%");
            assert!(
                optic > data + 10. && optic > rows + 10.,
                "the figure must remain clearer than type"
            );
            if self.scale == 2. {
                let worst = if dark { white } else { black };
                for (name, x, y, w, h) in [
                    ("move", 18., 153., 70., 21.),
                    ("low", 69., 219., 42., 14.),
                    ("selected", 372., 410., 50., 20.),
                    ("fall", 369., 456., 54., 20.),
                    ("history", 350., 233., 74., 17.),
                    ("coverage", 36., 348., 107., 17.),
                ] {
                    let mut v = Vec::new();
                    for row in coord(y)..coord(y + h) {
                        for col in coord(x)..coord(x + w) {
                            v.push(luminance(worst.get_pixel(col, row).0));
                        }
                    }
                    v.sort_unstable_by(f32::total_cmp);
                    let base = v[v.len() / 2];
                    let glyph = v[if dark { v.len() - 1 - v.len() / 100 } else { v.len() / 100 }];
                    let ratio = (base.max(glyph) + 0.05) / (base.min(glyph) + 0.05);
                    println!("studio {mode} {name}: {ratio:.2}");
                    assert!(ratio >= 4.5, "{mode} {name}: review the rendered contrast");
                }
            }
        }
        self.cx.update(|cx| previous.install(&self.app, cx));
        self.close(desk);
        self.close(panel);
    }
}
