//! Changing one watched quote must not invalidate every stationary series.
//! Compare the same update at 3, 7 and 30 columns with a simultaneous burst.
use super::*;
use crate::{model::PriceRange, window::Route};

impl Studio {
    fn desk(&mut self, width: f32, height: f32) -> AnyWindowHandle {
        let (win, _) = self.open(Kind::Workspace, width, height, |app, w, cx| {
            cx.new(|cx| ui::workspace::Workspace::new(app, Route::Market, w, cx))
        });
        self.frame(win, 1);
        self.frame(win, 800);
        self.frame(win, 20);
        win
    }
    pub(super) fn stream(&mut self) {
        for n in [3, 7, 30] {
            self.populate(n != 3);
            let shared = self.app.shared();
            let identifiers = {
                let mut m = shared.model();
                for i in m.settings.watchlist.len()..n {
                    let item = Self::synthetic(&m.settings, i);
                    let mut quote = m.quotes[&m.settings.watchlist[0].id()];
                    let k = i as f64;
                    quote.last = quote.open * (1. + (k * 0.89).sin() * 0.015);
                    quote.range = PriceRange::new(
                        quote.open * (0.979 + 0.004 * (k * 1.27).cos()),
                        quote.last,
                        quote.open * (1.027 + 0.009 * (k * 1.49).sin()),
                    );
                    m.quotes.insert(item.id(), quote);
                    m.settings.watchlist.push(item);
                }
                shared.publish_instruments(&mut m);
                m.settings.watchlist.iter().map(|item| item.id()).collect::<Vec<_>>()
            };
            self.theme(Locale::ZhCn, true);
            let size = if n == 7 { (1496., 914.) } else { (1200., 760.) };
            let win = self.desk(size.0, size.1);
            self.shoot(win, &format!("stream-start-{n}"));
            for all in [false, true] {
                let mut samples = Vec::new();
                let steps = if self.measure { 68 } else { 6 };
                for j in 0..steps {
                    let t = Instant::now();
                    {
                        let mut m = self.app.shared().model();
                        let selected = (j * 17 + 1) % n;
                        for (i, id) in identifiers.iter().enumerate() {
                            if !(all || i == selected) || i == 5 {
                                continue;
                            }
                            let q = m.quotes.get_mut(id).unwrap();
                            let PriceRange { low, high } = q.range.unwrap();
                            let d = 0.5 + 0.41 * (j as f64 * 0.107 + i as f64 * 2.63).sin();
                            q.last = low + (high - low) * d;
                            q.time.received = portfolio::now_ms();
                            let quote = *q;
                            m.tape.record(id, quote);
                        }
                    }
                    self.app.notify(Topic::Quotes);
                    self.cx.run_until_parked();
                    self.frame(win, 16);
                    if j >= 4 {
                        samples.push(t.elapsed().as_micros());
                    }
                }
                samples.sort_unstable();
                if self.measure {
                    let mode = if all { "burst" } else { "single" };
                    println!(
                        "Live market {n} columns {mode} n={} p50={}us p95={}us (no readback)",
                        samples.len(),
                        samples[samples.len() / 2],
                        samples[samples.len() * 95 / 100]
                    );
                }
                self.frame(win, 1250);
                assert_eq!(self.frame(win, 20), 0, "idle market must settle after quotes");
                self.shoot(win, &format!("stream-{n}-{all}"));
                if !all {
                    let bounds = self
                        .cx
                        .update_window(win, |_, w, cx| {
                            w.render_frame(cx);
                            w.find("breadth-field").bounds()
                        })
                        .unwrap();
                    let retained = self.cx.capture_screenshot(win).unwrap();
                    let other = self.desk(size.0, size.1);
                    let new = self.cx.capture_screenshot(other).unwrap();
                    self.close(other);
                    let pixel = |v: gpui_kit::Pixels| (self.scale * f32::from(v)).round() as u32;
                    for y in pixel(bounds.top())..pixel(bounds.bottom()) {
                        for x in pixel(bounds.left())..pixel(bounds.right()) {
                            assert_eq!(
                                retained.get_pixel(x, y),
                                new.get_pixel(x, y),
                                "partial upload disagrees with fresh exposure at {x},{y} ({n})"
                            );
                        }
                    }
                }
            }
            self.close(win);
        }
    }
}
