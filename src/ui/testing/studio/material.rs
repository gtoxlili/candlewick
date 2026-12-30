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
        let place = |this: &mut Self, bg| {
            this.place(&glass, bg);
            this.place(&rail, bg);
            this.frame(panel, 1);
            this.frame(desk, 1);
        };
        let capture =
            |this: &mut Self| [panel, desk].map(|w| this.cx.capture_screenshot(w).unwrap());
        for (mode, dark) in [("dark", true), ("light", false)] {
            self.theme(Locale::ZhCn, dark);
            self.frame(panel, 902);
            self.frame(desk, 18);
            self.frame(panel, 42);
            for options in [
                DisplayOptions { solid: true, ..previous },
                DisplayOptions { contrast: true, solid: false, ..previous },
            ] {
                self.cx.update(|cx| options.install(&self.app, cx));
                place(self, Desktop::White);
                let solid = capture(self);
                if options.solid {
                    self.shoot(panel, &format!("panel-{mode}-solid"));
                }
                place(self, Desktop::Black);
                assert!(solid == capture(self), "opaque fallback leaked the desktop");
            }
            self.cx.update(|cx| {
                use gpui_kit::component::Theme;
                DisplayOptions { solid: false, contrast: false, ..previous }.install(&self.app, cx);
                // Re-loading the same Kit mode resets its tokens. The next
                // setup must restore the translucent root even in that mode.
                Theme::change(Theme::global(cx).mode, None, cx);
                ui::theme::apply(&self.app, dark, cx);
            });
            let shoot = |this: &mut Self, tag, bg| {
                place(this, bg);
                this.shoot(panel, &format!("panel-{mode}-{tag}"));
                this.shoot(desk, &format!("desk-{mode}-{tag}"));
            };
            shoot(self, "white", Desktop::White);
            let [white, desk_white] = capture(self);
            shoot(self, "black", Desktop::Black);
            let [black, desk_black] = capture(self);
            shoot(self, "cobalt", Desktop::Cobalt);
            shoot(self, "apricot", Desktop::Apricot);
            shoot(self, "horizon", Desktop::Horizon);
            let coord = |x: f32| (self.scale * x).round() as u32;
            let view = [&white, &black];
            let workspace = [&desk_white, &desk_black];
            let transmission = |window, x, y, w, h| {
                let [a, b] = if window == panel { view } else { workspace };
                assert_eq!(a.dimensions(), b.dimensions());
                let mut response = Vec::new();
                for j in coord(y)..coord(y + h) {
                    for i in coord(x)..coord(x + w) {
                        response.push(a.get_pixel(i, j)[1].abs_diff(b.get_pixel(i, j)[1]));
                    }
                }
                let middle = response.len() / 2;
                f32::from(*response.select_nth_unstable(middle).1) / 2.55
            };
            let data = transmission(panel, 18., 70., 174., 143.);
            let optic = transmission(panel, 228., 70., 137., 164.);
            let rows = transmission(panel, 28., 412., 380., 177.);
            let main = transmission(desk, 450., 90., 470., 260.);
            let sidebar = transmission(desk, 20., 240., 206., 348.);
            println!(
                "studio {mode}: type {data:.1}%  optic {optic:.1}%  ledger {rows:.1}%  workspace {main:.1}%  sidebar {sidebar:.1}%"
            );
            assert!(main >= 22. && sidebar >= 18., "{mode} workspace lost its translucency");
            assert!(optic >= 33. && rows >= 18., "{mode} quick view lost its translucency");
            assert!(
                optic > data + 10. && optic > rows + 10.,
                "the figure must remain clearer than type"
            );
            if self.scale == 2. {
                let [quick, market] =
                    if dark { [&white, &desk_white] } else { [&black, &desk_black] };
                for (worst, name, x, y, w, h) in [
                    (quick, "move", 18., 153., 70., 21.),
                    (quick, "low", 69., 219., 42., 14.),
                    (quick, "selected", 372., 410., 50., 20.),
                    (quick, "fall", 369., 456., 54., 20.),
                    (quick, "history", 350., 233., 74., 17.),
                    (quick, "coverage", 36., 348., 107., 17.),
                    (market, "market rise", 315., 421., 64., 17.),
                    (market, "market fall", 421., 421., 69., 17.),
                    (market, "sidebar return", 182., 319., 44., 22.),
                    (market, "sidebar unit", 14., 318., 46., 21.),
                    (market, "active filter", 269., 46., 48., 20.),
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
