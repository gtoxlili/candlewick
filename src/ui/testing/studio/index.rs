//! A listed price briefly falls 8% and returns within one sampling bucket.
//! The closing print shows no change. Finding the excursion is the point.
use super::*;
use crate::{model::MAX_INSTRUMENTS, ui::glance::Glance};

const RETURNED: usize = 27;
const MARKET: usize = 12;

impl Studio {
    pub(super) fn index(&mut self) {
        self.populate(false);
        let mut jumps = Vec::new();
        let (items, dip) = {
            let shared = self.app.shared();
            let mut model = shared.model();
            for symbol in "AVAX XRP XMR TON AAVE NEAR ARB OP BNB LINK LTC TIA USDC DOGE UNI INJ ADA ZEC TRX APT WLD SUI POL ENA RAY DOT BGB".split_whitespace() {
                let mut item = model.settings.watchlist[0].clone();
                item.pinned = false;
                item.base = symbol.into();
                item.symbol = format!("{symbol}USDT");
                model.settings.watchlist.push(item);
            }
            let items = model.settings.watchlist.clone();
            assert_eq!(items.len(), MAX_INSTRUMENTS);
            shared.publish_instruments(&mut model);
            model.tape = crate::tape::Tape::new(&model.settings);
            let start = (portfolio::now_ms() as u64 / 5000 - 120) * 5000;
            for tick in 0..=120 {
                let now = start + tick * 5000;
                for (i, item) in items.iter().enumerate() {
                    if i == 9 || i == 19 {
                        continue;
                    }
                    let id = item.id();
                    let x = i as f64 * 1.651;
                    let t = (tick as f64 - 60.) / 60.;
                    let price = |u: f64| {
                        100. + x.cos() + 3.24 * (u * 1.8 - x).sin() + 0.61 * u * (u * 32. + x).cos()
                    };
                    let open = if i == MARKET { 78. } else { 100. };
                    let mut q = Quote {
                        last: if i == RETURNED { 100. } else { price(t) },
                        open,
                        ..Default::default()
                    };
                    q.time.received = now as f64;
                    if i == RETURNED && tick == 101 {
                        model.tape.record(&id, Quote { last: 92., ..q });
                        q.time.received += 1.;
                    }
                    model.tape.record(&id, q);
                    model.quotes.insert(id, q);
                }
                if tick == 60 {
                    model.mark_look(now);
                }
            }
            let id = items[RETURNED].id();
            let series = model.tape.samples(&id, 0);
            assert!(series.iter().all(|s| s.price == 100.));
            assert_eq!(model.tape.since(&id).unwrap().low.price, 92.);
            (items, start + 101 * 5_000)
        };
        {
            let strip = {
                let mut m = self.app.shared().model();
                m.settings.watch_scale = Some(crate::model::WatchScale::Five);
                let strip = crate::bar::preview(&m).unwrap().wicks.unwrap();
                m.settings.watch_scale = None;
                strip
            };
            assert!(strip.spoken.contains("−8.00%"), "{}", strip.spoken);
            let id = strip.hit((RETURNED as f32 + 0.5) * strip.width() / items.len() as f32);
            assert_eq!(id, Some(items[RETURNED].id()));
            let (w, v) = self.open(Kind::Glance, 388., 448., move |app, w, cx| {
                cx.new(|cx| Glance::new(app, w, cx).at_watch(id))
            });
            self.theme(Locale::ZhCn, true);
            self.frame(w, 720);
            self.shoot(w, "strip-native");
            self.cx
                .update_window(w, |_, w, cx| {
                    assert_eq!(v.read(cx).active(), RETURNED);
                    let pin = w.find("quick-row-27").bounds();
                    let list = w.find("quick-items").bounds();
                    let above = w.find("quick-row-26").bounds();
                    assert!(above.top() >= list.top() - px(0.5), "{list:?} / {above:?}");
                    assert!(
                        (pin.right() - list.right()).abs() < px(1.),
                        "watchlist width {list:?} / {pin:?}"
                    );
                    assert!(pin.bottom() < w.find("quick-search").bounds().top(), "{pin:?}");
                    assert!(pin.top() >= w.find("quick-strip").bounds().bottom());
                })
                .unwrap();
            self.close(w);
        }
        for (width, height) in [(440., ui::glance::height(&self.app)), (388., 448.)] {
            self.theme(Locale::ZhCn, true);
            let (w, v) = self.open(Kind::Glance, width, height, |app, w, cx| {
                cx.new(|cx| Glance::new(app, w, cx))
            });
            self.frame(w, 820);
            self.matrix(w, &format!("strip-{width}"));
            self.theme(Locale::ZhCn, true);
            self.frame(w, 24);
            self.cx
                .update_window(w, |_, w, cx| {
                    let row = w.find("quick-row-0").bounds();
                    w.pointer_move(row.center(), None, cx);
                    w.press("b", cx);
                })
                .unwrap();
            self.frame(w, 600);
            self.shoot(w, &format!("strip-returned-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    assert_eq!(v.read(cx).active(), RETURNED);
                    let pin = w.find("quick-row-27").bounds();
                    assert!(pin.bottom() < w.find("quick-search").bounds().top(), "{pin:?}");
                    assert!(pin.top() >= w.find("quick-strip").bounds().bottom());
                    let trace = w.find("quick-timeline").bounds();
                    let ratio = 505_000. / (portfolio::now_ms() - (dip - 505_000) as f64);
                    let at = point(
                        trace.left() + px(3.) + (trace.size.width - px(8.)) * ratio as f32,
                        trace.bottom() - px(8.),
                    );
                    w.pointer_move(at, None, cx);
                    w.render_frame(cx);
                    assert_eq!(v.read(cx).visit().unwrap().receipt, Some((dip, 92.)));
                    w.pointer_down(at, MouseButton::Left, cx);
                    w.pointer_up(at, MouseButton::Left, cx);
                    w.pointer_move(point(px(6.), px(6.)), None, cx);
                })
                .unwrap();
            self.frame(w, 415);
            self.shoot(w, &format!("strip-chosen-{width}"));
            let visit = self
                .cx
                .update_window(w, |_, w, cx| {
                    let visit = v.read(cx).visit().unwrap();
                    assert_eq!(visit.receipt, Some((dip, 92.)));
                    w.press("right", cx);
                    assert_eq!(v.read(cx).visit().unwrap().receipt, Some((dip + 1, 100.)));
                    w.press("left", cx);
                    assert_eq!(v.read(cx).visit(), Some(visit.clone()));
                    w.press("escape", cx);
                    w.press("right", cx);
                    w.press("b", cx);
                    visit
                })
                .unwrap();
            self.frame(w, 450);
            self.shoot(w, &format!("strip-market-{width}"));
            let range = self
                .cx
                .update_window(w, |_, w, cx| {
                    assert_eq!(v.read(cx).active(), MARKET);
                    w.find("quick-strip").bounds()
                })
                .unwrap();
            let slot = |i: usize| {
                point(range.left() + range.size.width * ((i as f32 + 0.5) / 30.), range.center().y)
            };
            self.cx
                .update_window(w, |_, w, cx| {
                    w.pointer_move(slot(0), None, cx);
                    w.pointer_down(slot(0), MouseButton::Left, cx);
                })
                .unwrap();
            for i in 0..30 {
                let start = Instant::now();
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.pointer_move(slot(i), Some(MouseButton::Left), cx);
                    })
                    .unwrap();
                self.frame(w, 32);
                jumps.push(start.elapsed().as_micros());
                self.cx.update(|cx| assert_eq!(v.read(cx).active(), i));
                if self.motion && width > 400. {
                    self.shoot(w, &format!("strip-pass-{i:03}"));
                }
            }
            self.cx
                .update_window(w, |_, w, cx| w.pointer_up(slot(29), MouseButton::Left, cx))
                .unwrap();
            if self.motion && width > 400. {
                for i in 0..28 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("strip-rise-{i:03}"));
                }
            }
            self.frame(w, 720);
            self.shoot(w, &format!("strip-last-{width}"));
            self.cx.update_window(w, |_, w, cx| w.press("/", cx)).unwrap();
            self.frame(w, 399);
            self.shoot(w, &format!("strip-legend-{width}"));
            assert_eq!(items, self.app.shared().model().settings.watchlist);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("escape", cx);
                    w.pointer_move(point(px(5.), px(5.)), None, cx);
                })
                .unwrap();
            self.frame(w, 450);
            for i in 0..50 {
                if let Some(key) = match i {
                    0 | 3 | 6 | 14 => Some("up"),
                    11 | 25 => Some("down"),
                    _ => None,
                } {
                    self.cx.update_window(w, |_, w, cx| w.press(key, cx)).unwrap();
                }
                self.frame(w, 16);
                if self.motion && width > 400. {
                    self.shoot(w, &format!("strip-reverse-{i:03}"));
                }
            }
            assert_eq!(self.frame(w, 32), 0);
            self.cx.update(|cx| cx.set_reduce_motion(true));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("up", cx);
                    w.press("up", cx);
                })
                .unwrap();
            self.frame(w, 1);
            assert_eq!(self.frame(w, 16), 0, "reduced motion never needs a settling frame");
            let off = self.cx.capture_screenshot(w).unwrap();
            self.frame(w, 516);
            assert!(off.as_raw() == self.cx.capture_screenshot(w).unwrap().as_raw());
            self.cx.update(|cx| cx.set_reduce_motion(false));
            self.close(w);
            if width < 400. {
                let (desk, _) = self.open(Kind::Workspace, 1180., 720., move |app, w, cx| {
                    let route = window::Route::Recap(Some(visit));
                    cx.new(|cx| ui::workspace::Workspace::new(app, route, w, cx))
                });
                self.frame(desk, 580);
                self.cx
                    .update_window(desk, |_, w, _| assert!(w.try_find("recap-release").is_some()))
                    .unwrap();
                self.app.shared().model().mark_look(portfolio::now_ms() as u64);
                self.app.notify(Topic::Looks);
                self.cx.run_until_parked();
                self.frame(desk, 580);
                self.cx
                    .update_window(desk, |_, w, _| assert!(w.try_find("recap-release").is_some()))
                    .unwrap();
                self.shoot(desk, "strip-visit");
                self.close(desk);
            }
        }
        if self.measure {
            jumps.sort_unstable();
            println!(
                "30-item scrub + select + draw n=60 p50={}us p95={}us (no readback)",
                jumps[30], jumps[57]
            );
        }
    }
}
