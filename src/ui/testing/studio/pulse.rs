//! Change a price without changing selection, then crowd a second of
//! receipt time with updates. Check actual paint, clock and idle behavior.
use super::*;

impl Studio {
    fn quote(&mut self, index: usize, price: f64) {
        let mut model = self.app.shared().model();
        let id = model.settings.watchlist[index].id();
        let q = model.quotes.get_mut(&id).unwrap();
        q.last = price;
        let next = *q;
        model.tape.record(&id, next);
        drop(model);
        self.app.notify(Topic::Quotes);
        self.cx.run_until_parked();
    }

    pub(super) fn pulse(&mut self) {
        use crate::ui::theme::DisplayOptions;
        for (dark, mode) in [(true, "dark"), (false, "light")] {
            self.populate(false);
            let (window, _) = self.glass_panel();
            self.theme(Locale::ZhCn, dark);
            self.frame(window, 910);
            self.frame(window, 16);
            self.quote(2, 143.);
            assert_eq!(self.frame(window, 16), 0, "ignore changes in the background");
            self.quote(0, 84051.96);
            assert!(self.frame(window, 33) > 0);
            self.shoot(window, &format!("pulse-{mode}"));
            let lit = self.cx.capture_screenshot(window).unwrap();
            if self.motion {
                for i in 0..=25 {
                    self.shoot(window, &format!("pulse-{mode}-{i:03}"));
                    self.frame(window, 16);
                }
            }
            self.frame(window, 420);
            assert_eq!(self.frame(window, 16), 0);
            let still = self.cx.capture_screenshot(window).unwrap();
            self.shoot(window, &format!("pulse-{mode}-rest"));
            let changed = |left: f32, right: f32| {
                let coord = |x| (self.scale * x) as u32;
                (coord(101.)..coord(137.)).any(|y| {
                    (coord(left)..coord(right))
                        .any(|x| lit.get_pixel(x, y) != still.get_pixel(x, y))
                })
            };
            assert!(!changed(16., 78.), "84,0 is unchanged and must stay put");
            assert!(changed(88., 180.), "the changed places need to catch the light");
            assert!(changed(305., 420.), "the ruler should carry a matching pulse");
            self.frame(window, 1200);
            let mut busy = 0;
            let mut timings = vec![];
            for i in 0..60 {
                let start = Instant::now();
                self.quote(0, 84199.98 + i as f64 * 0.01);
                busy += usize::from(self.frame(window, 16) != 0);
                timings.push(start.elapsed().as_micros());
            }
            assert!((20..=41).contains(&busy), "bounded pulse duty, {busy}/60");
            if self.measure {
                timings.sort_unstable();
                println!(
                    "Glance {mode} quote + draw, n=60, p50={}us p95={}us, extra frame {busy}/60 (no readback)",
                    timings[30], timings[57]
                );
            }
            let previous = self.cx.update(|cx| DisplayOptions::current(cx));
            self.cx.update(|cx| {
                DisplayOptions { reduce_motion: true, ..previous }.install(&self.app, cx)
            });
            self.frame(window, 1);
            self.frame(window, 80);
            self.quote(0, 84014.18);
            assert_eq!(self.frame(window, 16), 0, "reduced motion leaves a still quote");
            self.cx.update(|cx| previous.install(&self.app, cx));
            self.close(window);
        }
    }
}
