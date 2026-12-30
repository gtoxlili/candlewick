//! A synthetic series across several orders of magnitude. Use mouse
//! events at actual axis pixels, including during a scale transition.
use super::*;
use crate::{
    market::{Candle, FeedState, LiveEvent, Stats},
    ui::chart::{geometry, market::Market},
};

impl Studio {
    pub(super) fn axis(&mut self) {
        for (tag, wide) in [("orders", true), ("quiet", false)] {
            self.populate(true);
            let mut item = self.app.shared().model().settings.watchlist[0].clone();
            item.symbol = "ARCUSDT".into();
            item.base = "ARC".into();
            item.decimals = Some(if wide { 6 } else { 2 });
            item.pinned = false;
            let spec = crate::api::chart_spec(&item);
            let period = *spec.intervals.iter().find(|i| i.secs == 60).unwrap();
            let mut m = Market::new(period).for_source(spec.source);
            let token = m.begin_history();
            let last = chart::TIME - (chart::TIME % 60.);
            let data: Vec<Candle> = (0..=80)
                .rev()
                .map(|n| {
                    let n = n as f64;
                    let q = |t: f64| {
                        let motion = (t * 0.37).sin() * 0.78 + (t * 1.35).cos() * 0.14;
                        if wide {
                            325. * (-0.204 * t + motion).exp()
                        } else {
                            80. + motion + 0.013 * t
                        }
                    };
                    let close = q(n);
                    let open = q(n + 1.);
                    Candle {
                        time: last - n * 60.,
                        open,
                        close,
                        high: open.max(close) * 1.004,
                        low: open.min(close) * 0.996,
                        turnover: crate::market::Turnover::spot(
                            Some(3.),
                            Some(open + 2. * close),
                            None,
                        ),
                        origin: Default::default(),
                    }
                })
                .collect();
            let bar = data[48];
            let price = data.last().unwrap().close;
            m.finish_history(token, data);
            m.apply(LiveEvent::State { state: FeedState::Live });
            m.apply(LiveEvent::Stats {
                stats: Stats {
                    last: price,
                    source_time: Some(chart::TIME * 1000.),
                    high: None,
                    low: None,
                    volume: None,
                    turnover: None,
                    change: None,
                    change_pct: None,
                    intraday: false,
                    onchain: None,
                },
            });
            let (win, chart) = self.prepared((1160., 734.), item, spec, m, chart::TIME);
            let frame = |s: &mut Self| s.cx.update(|cx| chart.read(cx).frame.get()).unwrap();
            let read = |s: &mut Self| s.cx.update(|cx| chart.read(cx).axis_test());
            let rect = self.cx.update_window(win, |_, w, _| w.find("Overlay").bounds()).unwrap();
            let px_at = |f: geometry::Frame, price: f64| {
                let map = geometry::mapping(&f);
                rect.origin + point(px(map.x(bar.time + 30.) as f32), px(map.y(price) as f32))
            };
            self.theme(Locale::ZhCn, true);
            self.frame(win, 46);
            self.shoot(win, &format!("axis-linear-{tag}"));
            self.press(win, "l");
            assert_eq!(read(self), (true, None));
            let mut costs = vec![];
            for i in 0..30 {
                let start = Instant::now();
                self.frame(win, 16);
                costs.push(start.elapsed().as_micros());
                let f = frame(self);
                let map = geometry::mapping(&f);
                for v in [bar.close, bar.high, bar.low, price] {
                    assert!((map.price(map.y(v)) / v - 1.).abs() < 1e-8);
                }
                if self.motion && wide {
                    self.shoot(win, &format!("axis-turn-{i:03}"));
                }
            }
            self.settle_chart(win);
            self.matrix(win, &format!("axis-log-{tag}"));
            self.theme(Locale::ZhCn, true);
            self.frame(win, 16);
            let f = frame(self);
            if wide {
                let map = geometry::mapping(&f);
                let fall = |n| map.y(n) - map.y(n * 2.);
                assert!((fall(0.1) - fall(100.)).abs() < 1e-7);
            }
            self.cx
                .update_window(win, |_, w, cx| {
                    w.pointer_move(px_at(f, bar.low), None, cx);
                })
                .unwrap();
            self.frame(win, 16);
            self.press(win, "0");
            assert_eq!(read(self), (true, Some(bar.close)));
            for i in 0..24 {
                self.frame(win, 16);
                if self.motion && wide {
                    self.shoot(win, &format!("axis-unfold-{i:03}"));
                }
            }
            self.settle_chart(win);
            self.shoot(win, &format!("axis-relative-{tag}"));
            let f = frame(self);
            let start = rect.origin
                + point(rect.size.width - px(22.), px((f.plot_y + f.plot_h * 0.23) as f32));
            self.cx
                .update_window(win, |_, w, cx| {
                    w.pointer_move(start, None, cx);
                    w.pointer_down(start, MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(win, 16);
            for i in 0..68 {
                let f = frame(self);
                let pt = if i == 67 {
                    px_at(f, bar.high)
                } else {
                    point(
                        start.x,
                        rect.origin.y
                            + px((f.plot_y + f.plot_h * (0.12 + 0.82 * i as f64 / 67.)) as f32),
                    )
                };
                let then = Instant::now();
                self.cx
                    .update_window(win, |_, w, cx| w.pointer_move(pt, Some(MouseButton::Left), cx))
                    .unwrap();
                self.frame(win, 16);
                costs.push(then.elapsed().as_micros());
                if self.motion && wide {
                    self.shoot(win, &format!("axis-grip-{i:03}"));
                }
            }
            let end = px_at(frame(self), bar.high);
            self.cx
                .update_window(win, |_, w, cx| {
                    w.pointer_up(end, MouseButton::Left, cx);
                    w.pointer_move(point(px(27.), px(11.)), None, cx);
                })
                .unwrap();
            self.settle_chart(win);
            assert_eq!(read(self), (true, Some(bar.high)));
            self.matrix(win, &format!("axis-held-{tag}"));
            if self.measure {
                costs.sort_unstable();
                println!(
                    "Price axis {tag} draw p50={}us p95={}us n={} no readback",
                    costs[costs.len() / 2],
                    costs[costs.len() * 95 / 100],
                    costs.len()
                );
            }
            self.cx
                .update_window(win, |_, w, cx| {
                    Self::resize(w, cx, [880., 560.]);
                })
                .unwrap();
            self.settle_chart(win);
            self.matrix(win, &format!("axis-short-{tag}"));
            self.cx.update_window(win, |_, w, cx| w.click("axis-log", cx)).unwrap();
            self.frame(win, 140);
            self.press(win, "l");
            self.settle_chart(win);
            assert_eq!(read(self), (true, Some(bar.high)));
            self.press(win, "escape");
            self.settle_chart(win);
            assert_eq!(read(self), (true, None));
            self.cx.update_window(win, |_, w, cx| w.click("axis-zero", cx)).unwrap();
            self.settle_chart(win);
            assert!(read(self).1.is_some());
            self.close(win);
        }
    }
}
