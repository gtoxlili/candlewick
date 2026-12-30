//! Multiple clocks, including bursts with identical millisecond stamps.
use super::*;
use crate::market::{FeedState, LiveEvent, Stats, Trade, TradeDirection};

fn samples(stats: Stats, burst: bool) -> Vec<LiveEvent> {
    let start = stats.source_time.unwrap() + 31_000.;
    let mut events = vec![];
    let curve = |t: f64| {
        let impulse = |center: f64, tau: f64| (-(t - center).powi(2) / tau.powi(2)).exp();
        let x =
            0.0021 * (t * 0.35).sin() + 0.0005 * (t * 1.53).cos() + 0.0023 * impulse(6.14, 0.28)
                - 0.0028 * impulse(11.68, 0.27)
                + 0.0036 * impulse(22.318, 0.54)
                - 0.001 * impulse(26.713, 0.466)
                + 0.0003 * (t * 3.3).cos();
        (stats.last * (1. + x) * 100.).round() / 100.
    };
    for second in 0..30 {
        let last = curve(second as f64 - 0.041);
        events.push(LiveEvent::Stats {
            stats: Stats {
                last,
                source_time: Some(start + second as f64 * 1000.),
                change: stats.change.map(|v| v + last - stats.last),
                change_pct: stats
                    .change
                    .and_then(|v| crate::format::change_pct(last, stats.last - v)),
                ..stats
            },
        });
        let count = if burst {
            256
        } else {
            4 + ((second * 7) % 14) + if [11, 22].contains(&second) { 43 } else { 0 }
        };
        let trades = (0..count)
            .map(|i| {
                let id = second * 300 + i;
                let fraction = if i > 11 && i < 45 {
                    318.
                } else {
                    (985. * (i as f64 + 0.71) / count as f64).floor()
                };
                let t = second as f64 + fraction * 0.001;
                let delta = (id as f64 * 2.7).sin();
                Trade {
                    id: 20_000 + id,
                    time: start + (t * 1000.).round(),
                    price: curve(t) + (delta * 108.).round() * 0.01,
                    qty: if second == 11 && i == 6 {
                        0.815
                    } else {
                        ((delta + 1.028).powi(3) * 521.).round() * 0.0001 + 0.0001
                    },
                    direction: TradeDirection::from_sell(delta < 0.),
                    extended: false,
                }
            })
            .collect();
        events.push(LiveEvent::Trades { trades });
    }
    events
}

impl Studio {
    pub(super) fn exposure(&mut self) {
        self.populate(true);
        let item = self.app.shared().model().settings.watchlist[0].clone();
        for (name, width, height, burst) in [
            ("wide", 1300., 828., false),
            ("small", 800., 500., false),
            ("crowded", 1050., 670., true),
        ] {
            self.theme(Locale::ZhCn, true);
            let (w, m) =
                self.instrument((width, height), item.clone(), 84_337.42, 84_045.18, false);
            self.cx.update(|cx| {
                m.update(cx, |m, cx| {
                    let events = samples(m.market().unwrap().stats().unwrap(), burst);
                    for e in events {
                        m.apply_event(e, cx);
                    }
                })
            });
            self.frame(w, 55);
            self.settle_chart(w);
            self.shoot(w, &format!("shutter-clock-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    if name == "wide" {
                        w.click("source-clock", cx);
                    } else {
                        w.press("z", cx)
                    }
                })
                .unwrap();
            self.frame(w, 72);
            self.frame(w, 420);
            self.cx
                .update_window(w, |_, w, _| assert!(w.try_find("exposure-plot").is_some()))
                .unwrap();
            if self.measure && (burst || name == "wide") {
                self.measure_exposure(w, name);
            }
            self.matrix(w, &format!("shutter-{name}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("d", cx);
                    w.key_down("space", false, cx);
                })
                .unwrap();
            if self.motion && name == "wide" {
                for i in 0..=35 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("shutter-fold-{i:03}"));
                }
            }
            self.frame(w, 660);
            self.shoot(w, &format!("shutter-open-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.key_up("space", cx);
                    w.press("enter", cx);
                })
                .unwrap();
            if self.motion && name == "wide" {
                for i in 0..=28 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("shutter-zoom-{i:03}"));
                }
            }
            self.frame(w, 710);
            self.shoot(w, &format!("shutter-detail-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("]", cx);
                    w.press("m", cx);
                })
                .unwrap();
            self.frame(w, 571);
            self.shoot(w, &format!("shutter-largest-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("exposure-plot").bounds();
                    let a = b.origin + point(b.size.width * 0.3, b.size.height * 0.912);
                    let z = b.origin + point(b.size.width * 0.6, b.size.height * 0.912);
                    w.pointer_down(a, MouseButton::Left, cx);
                    w.pointer_move(z, Some(MouseButton::Left), cx);
                    w.pointer_up(z, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(w, 567);
            self.shoot(w, &format!("shutter-drag-{name}"));
            self.cx.update(|cx| {
                m.update(cx, |m, cx| {
                    m.apply_event(LiveEvent::State { state: FeedState::Offline }, cx)
                })
            });
            self.frame(w, 99);
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("exposure-plot").is_some());
                    w.press("r", cx);
                })
                .unwrap();
            self.frame(w, 55);
            self.shoot(w, &format!("shutter-empty-{name}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("exposure-plot").is_none());
                    w.press("z", cx);
                })
                .unwrap();
            self.frame(w, 45);
            self.cx
                .update_window(w, |_, w, _| assert!(w.try_find("exposure-panel").is_none()))
                .unwrap();
            self.close(w);
        }
    }
    fn measure_exposure(&mut self, w: AnyWindowHandle, name: &str) {
        let b = self.cx.update_window(w, |_, w, _| w.find("exposure-plot").bounds()).unwrap();
        for open in [false, true] {
            let mut measurements = vec![];
            for n in 0_u32..100 {
                let start = Instant::now();
                self.cx
                    .update_window(w, |_, w, cx| {
                        if open {
                            if n.is_multiple_of(50_u32) {
                                w.key_down("space", false, cx);
                            } else if n % 50 == 25 {
                                w.key_up("space", cx);
                            }
                        } else {
                            let p = b.origin
                                + point(
                                    b.size.width * (0.08 + 0.71 * n as f32 / 100.),
                                    b.size.height * 0.4,
                                );
                            w.pointer_move(p, None, cx);
                        }
                    })
                    .unwrap();
                self.frame(w, 16);
                if n >= 4 {
                    measurements.push(start.elapsed().as_micros());
                }
            }
            measurements.sort_unstable();
            println!(
                "Prints {name}, {}+draw n={} p50={}us p95={}us (no readback)",
                if open { "unfold" } else { "move" },
                measurements.len(),
                measurements[measurements.len() / 2],
                measurements[measurements.len() * 95 / 100]
            );
            self.frame(w, 620);
        }
    }
}
