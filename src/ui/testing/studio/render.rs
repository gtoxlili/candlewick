//! Reused textures, partial uploads and independent desktop targets.
use super::*;

impl Studio {
    pub(super) fn texture_burst(&mut self) {
        #[derive(Default)]
        struct Dial {
            surface: ui::prism::Prism,
            phase: f32,
        }
        impl Render for Dial {
            fn render(
                &mut self,
                _: &mut Window,
                cx: &mut gpui_kit::Context<Self>,
            ) -> impl IntoElement {
                self.surface
                    .element(
                        candlewick_prism::Glass::Mark,
                        *cx.global::<ui::theme::Palette>(),
                        self.phase,
                        (self.phase * 0.85 - 0.42, -0.3),
                    )
                    .size_full()
            }
        }
        self.theme(Locale::En, true);
        let (window, dial) =
            self.open(Kind::Glance, 241., 181., |_, _, cx| cx.new(|_| Dial::default()));
        let redraw = |cx: &mut HeadlessAppContext, step: u8| {
            cx.update_window(window, |_, w, cx| {
                dial.update(cx, |d, cx| {
                    d.phase = f32::from(step) / 9.;
                    cx.notify();
                });
                w.render_frame(cx);
            })
            .unwrap();
        };
        redraw(&mut self.cx, 0);
        let before = self.cx.capture_screenshot(window).unwrap();
        for step in 1..=9 {
            redraw(&mut self.cx, step);
        }
        let burst = self.cx.capture_screenshot(window).unwrap();
        redraw(&mut self.cx, 9);
        let settled = self.cx.capture_screenshot(window).unwrap();
        assert!(before != settled, "the optical instrument moved");
        assert!(
            burst == settled,
            "the first presented frame after a burst must have the final geometry"
        );

        // Atlas storage and dynamic textures must belong to the device
        // drawing each scene, including after a differently sized window.
        for (width, height) in [(811., 423.), (241., 181.)] {
            let (peer, _) = self.open(Kind::Glance, width, height, |_, _, cx| {
                cx.new(|_| Dial { phase: 1., ..Default::default() })
            });
            self.frame(peer, 1);
            let copy = self.cx.capture_screenshot(peer).unwrap();
            if width == 241. {
                assert!(copy == settled, "a second window must draw the same optical surface");
            }
            assert!(
                settled == self.cx.capture_screenshot(window).unwrap(),
                "a different target size must not contaminate a retained scene"
            );
            self.close(peer);
        }

        // Simulate a resource loss without resetting any system device.
        // The price and pose remain unchanged, so the normal cache path
        // alone would never submit the replacement pixels.
        self.cx.update(|cx| dial.read(cx).surface.discard_upload());
        ui::prism::device::DEVICE.lost();
        redraw(&mut self.cx, 9);
        assert!(settled == self.cx.capture_screenshot(window).unwrap());
        ui::prism::device::DEVICE.presented();
        redraw(&mut self.cx, 9);
        assert!(settled == self.cx.capture_screenshot(window).unwrap());
        self.close(window);
    }
}
