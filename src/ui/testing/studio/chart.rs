//! A deterministic set of histories for measuring strokes, time alignment,
//! session holes, order-book depth and alert editing on the real workspace.
use super::*;
use crate::{
    market::{Book, Candle, ChartSpec, FeedState, Level, LiveEvent, Presentation, Stats, Trade},
    model::Instrument,
    ui::{
        chart::{market::Market, model_state::ChartModel},
        prefs::{Mode, SideTab},
    },
};

pub(super) const TIME: f64 = EPOCH_MS as f64 / 1000.;

fn sample(spec: &ChartSpec, price: f64, open: f64, day_gap: bool, time: f64) -> Market {
    let period = spec.intervals.iter().find(|i| i.secs == 60).copied().unwrap_or(spec.intervals[0]);
    let secs = f64::from(period.secs);
    let nav = spec.presentation == Presentation::NetAssetValue;
    let daily = secs >= 86400.;
    let offset = if daily { spec.day_offset as f64 } else { 0. };
    let end = ((time + offset) / secs).floor() * secs - offset;
    let mut market = Market::new(period).for_source(spec.source);
    let token = market.begin_history();
    let mut rng = 37372_u64;
    let mut noise = || {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        (rng >> 33) as f64 / i32::MAX as f64
    };
    let mut bars = Vec::new();
    let mut last = price;
    let mut high = price;
    let mut low = price;
    for back in 0..350 {
        if (daily && matches!(back % 7, 5 | 6)) || (day_gap && (33..40).contains(&back)) {
            continue;
        }
        let jump = match back {
            7 => -0.0017,
            19 => 0.0033,
            36 => 0.0027,
            _ => 0.,
        };
        let level = if (15..25).contains(&back) { 0.0018 } else { 0.00072 };
        let jitter = (noise() + noise() + noise() - 1.45) * level;
        let body = last * (1. - (jump + jitter) * if daily { 8. } else { 1. });
        let peak = body.max(last) + noise().powi(2) * price * level * 0.91;
        let trough = body.min(last) - noise().powi(2) * price * level * 1.1;
        low = low.min(trough);
        high = high.max(peak);
        let turnover = if nav || (day_gap && back == 8) {
            Default::default()
        } else {
            let k = f64::from(back);
            let vol = (0.15 + 0.39 * (k * 5.78).sin().powi(4) + 1.28 * level * 300.)
                * if back == 19 {
                    13.
                } else if (16..=25).contains(&back) {
                    3.8
                } else {
                    1.
                };
            let amt = vol * (0.43 * body + 0.57 * last);
            if spec.source.is_exchange() {
                let taken = 0.49 + 0.31 * (k * 0.77).sin();
                let both =
                    (spec.source == ProviderId::Binance).then_some((vol * taken, amt * taken));
                crate::market::Turnover::spot(Some(vol), Some(amt), both)
            } else {
                crate::market::Turnover::reported(Some(amt * 187_342.))
            }
        };
        bars.push(Candle {
            time: end - secs * f64::from(back),
            open: if nav { last } else { body },
            high: if nav { last } else { peak },
            low: if nav { last } else { trough },
            close: last,
            turnover,
            origin: Default::default(),
        });
        last = if nav && back == 0 { open } else { body };
    }
    bars.reverse();
    market.finish_history(token, bars);
    market.apply(LiveEvent::State { state: FeedState::Live });
    let stats = Stats {
        last: price,
        high: (!nav).then_some(high.max(open) + price * 0.0037),
        low: (!nav).then_some(low.min(open) - price * 0.0043),
        volume: (!daily).then_some(24_826.172),
        turnover: (!daily).then_some(24_820. * price * 0.9974),
        source_time: Some(if nav { end } else { time } * 1000.),
        change: Some(price - open),
        change_pct: Some((price / open - 1.) * 100.),
        intraday: false,
        onchain: None,
    };
    if spec.book {
        let ticks = if spec.book_steps.is_empty() { vec![0.01] } else { spec.book_steps.clone() };
        let books: Vec<Book> = ticks
            .iter()
            .map(|step| {
                let mut side = |ask: bool| {
                    let mut tick = (price / step).round() + if ask { 1. } else { 0. };
                    let count = if spec.book_steps.is_empty() { 5 } else { 20 };
                    (0..count)
                        .map(|i| {
                            let price = tick * step;
                            tick += (1. + (noise() * 1.35).floor()) * if ask { 1. } else { -1. };
                            let size = (noise().powi(4) * 1820. + 3.).round();
                            let qty = if spec.book_steps.is_empty() {
                                size * 100.
                            } else if ask && i == 6 {
                                0.8185
                            } else if !ask && i == 10 {
                                0.486
                            } else {
                                size * 0.0001
                            };
                            Level { price, qty }
                        })
                        .collect()
                };
                Book { bids: side(false), asks: side(true) }
            })
            .collect();
        market.apply(LiveEvent::Stats { stats });
        let at = Instant::now();
        for sample in (0..=24).rev() {
            let mut frame = books.clone();
            for b in &mut frame {
                for (i, level) in b.bids.iter_mut().chain(b.asks.iter_mut()).enumerate() {
                    if sample == 0 {
                        continue;
                    }
                    level.qty *= (noise() * 0.89 + 0.5).powi(2);
                    if i == 6 && (9..16).contains(&sample) {
                        level.qty += 0.63;
                    }
                    if i == 26 && sample > 12 {
                        level.qty *= 0.1;
                    }
                }
            }
            market.record_book(at - Duration::from_millis(sample * 500), frame);
        }
    }
    if spec.trades {
        let trades = (0..60)
            .map(|i| {
                let sell = noise() > 0.54;
                let delta =
                    if i == 59 { 0. } else { noise() * 0.00017 * if sell { -1. } else { 1. } };
                Trade {
                    id: 9000 + i,
                    price: price * (1. + delta),
                    qty: if spec.book_steps.is_empty() {
                        (noise() * 20.).ceil() * 100.
                    } else {
                        (noise().powi(5) * 2100. + 5.).round() * 0.0001
                    },
                    time: time * 1000. - (59 - i) as f64 * 306.,
                    direction: crate::market::TradeDirection::from_sell(sell),
                    extended: false,
                }
            })
            .collect();
        market.apply(LiveEvent::Trades { trades });
    }
    market.apply(LiveEvent::Stats { stats });
    market
}

impl Studio {
    pub(super) fn instrument(
        &mut self,
        size: (f32, f32),
        item: Instrument,
        price: f64,
        open: f64,
        gap: bool,
    ) -> (AnyWindowHandle, Entity<ChartModel>) {
        let spec = crate::api::chart_spec(&item);
        let time = crate::calendar::now().as_secs_f64();
        let published = if spec.presentation == Presentation::NetAssetValue {
            self.app
                .shared()
                .model()
                .quotes
                .get(&item.id())
                .and_then(|q| q.time.source)
                .map(|ms| ms / 1000.)
        } else {
            None
        };
        let mut market = sample(&spec, price, open, gap, published.unwrap_or(time));
        if item.provider == ProviderId::Longbridge {
            market.apply(LiveEvent::Sessions(Arc::new(crate::market::longbridge::specimen(
                time as i64,
            ))));
        }
        self.prepared(size, item, spec, market, time)
    }

    pub(super) fn prepared(
        &mut self,
        size: (f32, f32),
        item: Instrument,
        spec: ChartSpec,
        market: Market,
        time: f64,
    ) -> (AnyWindowHandle, Entity<ChartModel>) {
        let app = self.app.clone();
        let chart = self.cx.update(|cx| {
            cx.new(|cx| {
                let mut m = ChartModel::with_market(app, Some(item), spec, market);
                m.observe_position(cx);
                m.sample_time = Some(time);
                m
            })
        });
        let model = chart.clone();
        let (window, _) = self.open(Kind::Workspace, size.0, size.1, move |app, w, cx| {
            cx.new(|cx| ui::workspace::Workspace::with_chart(app, model, w, cx))
        });
        self.settle_chart(window);
        (window, chart)
    }

    pub(super) fn settle_chart(&mut self, window: AnyWindowHandle) {
        assert!(super::super::chart_settle(&mut self.cx, window, 220), "history settles");
    }

    pub(super) fn charts(&mut self) {
        self.populate(true);
        let list = self.app.shared().model().settings.watchlist.clone();
        let price = 84_049.95;
        for target in [84320., 83666., 84100.] {
            api_create(&self.app, list[0].clone(), target);
        }
        for size in [(1200., 760.), (880., 600.), (1540., 928.)] {
            let width = size.0;
            self.theme(Locale::ZhCn, true);
            let (w, chart) = self.instrument(size, list[0].clone(), price, 83025.45, false);
            self.matrix(w, &format!("candles-{width}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.render_frame(cx);
                    w.click("chart-mode-line", cx);
                })
                .unwrap();
            if self.motion && width == 1200. {
                for i in 0..=35 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("refract-{i:03}"));
                }
            }
            self.settle_chart(w);
            self.cx.update(|cx| assert_eq!(chart.read(cx).mode(), Mode::Line));
            self.shoot(w, &format!("line-{width}"));
            if width == 880. {
                self.cx.update_window(w, |_, w, cx| w.click("chart-inspector", cx)).unwrap();
                self.frame(w, 260);
                self.frame(w, 16);
                self.shoot(w, "chart-compact-side");
                self.cx
                    .update_window(w, |_, w, cx| {
                        assert!(w.try_find("depth-history").is_some());
                        w.click("chart-close-sheet", cx);
                        w.render_frame(cx);
                        assert!(w.try_find("chart-sheet").is_none());
                    })
                    .unwrap();
            }
            if width == 1200. {
                let start = self
                    .cx
                    .update_window(w, |_, w, cx| {
                        let b = w.find("depth-history").bounds();
                        let start = b.origin + point(px(192.), px(100.));
                        w.pointer_move(start, None, cx);
                        start
                    })
                    .unwrap();
                self.frame(w, 16);
                self.shoot(w, "depth-read");
                self.cx
                    .update_window(w, |_, w, cx| w.pointer_down(start, MouseButton::Left, cx))
                    .unwrap();
                for i in 0..if self.motion { 25 } else { 2 } {
                    let pos =
                        start + point(px(0.), px(-(i as f32) * if self.motion { 4. } else { 60. }));
                    self.cx
                        .update_window(w, |_, w, cx| {
                            w.pointer_move(pos, Some(MouseButton::Left), cx)
                        })
                        .unwrap();
                    self.frame(w, 16);
                    if self.motion {
                        self.shoot(w, &format!("depth-pull-{i:03}"));
                    }
                }
                self.shoot(w, "depth-back");
                self.cx
                    .update_window(w, |_, w, _| assert!(w.try_find("depth-archived").is_some()))
                    .unwrap();
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.pointer_up(start, MouseButton::Left, cx);
                        w.render_frame(cx);
                        assert!(w.try_find("depth-archived").is_none());
                    })
                    .unwrap();
                self.frame(w, 16);
                let at = self
                    .cx
                    .update_window(w, |_, w, cx| {
                        let b = w.find("depth-history").bounds();
                        let at = b.center() + point(px(64.), px(85. - 106.));
                        w.pointer_move(at, None, cx);
                        at
                    })
                    .unwrap();
                self.frame(w, 16);
                self.shoot(w, "quantity-hover");
                self.cx
                    .update_window(w, |_, w, cx| w.pointer_down(at, MouseButton::Left, cx))
                    .unwrap();
                self.frame(w, 16);
                self.shoot(w, "quantity-start");
                self.cx
                    .update_window(w, |_, w, cx| {
                        assert!(w.try_find("depth-quantity").is_some());
                        w.pointer_move(at - point(px(108.), px(0.)), Some(MouseButton::Left), cx);
                    })
                    .unwrap();
                self.frame(w, 16);
                self.shoot(w, "quantity-history");
                self.cx
                    .update_window(w, |_, w, cx| {
                        w.pointer_up(at, MouseButton::Left, cx);
                        w.render_frame(cx);
                        assert!(w.try_find("depth-quantity").is_none());
                    })
                    .unwrap();
            }
            self.cx
                .update_window(w, |_, w, cx| {
                    w.render_frame(cx);
                    w.pointer_move(w.find("PriceCanvas").bounds().center(), None, cx);
                })
                .unwrap();
            self.settle_chart(w);
            self.shoot(w, &format!("trace-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.click("show-bands", cx);
                })
                .unwrap();
            if self.motion && width == 1200. {
                for i in 0..=40 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("rays-{i:03}"));
                }
            } else {
                self.frame(w, 690);
            }
            self.frame(w, 16);
            self.shoot(w, &format!("bands-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("price-bands").bounds();
                    w.pointer_move(
                        b.origin + point(b.size.width * 0.79, b.size.height * 0.28),
                        None,
                        cx,
                    );
                    w.press("down", cx);
                })
                .unwrap();
            self.frame(w, 16);
            self.shoot(w, &format!("picked-{width}"));
            self.cx.update_window(w, |_, w, cx| w.press("escape", cx)).unwrap();
            self.frame(w, 420);
            self.frame(w, 25);
            self.cx
                .update_window(w, |_, w, _| assert!(w.try_find("price-bands").is_none()))
                .unwrap();
            self.cx
                .update(|cx| chart.update(cx, |chart, cx| chart.set_side_tab(SideTab::Trades, cx)));
            self.cx
                .update_window(w, |_, w, cx| w.pointer_move(point(px(20.), px(5.)), None, cx))
                .unwrap();
            self.theme(Locale::En, false);
            self.settle_chart(w);
            self.shoot(w, &format!("tape-{width}"));
            if width == 1200. {
                self.cx
                    .update_window(w, |_, w, cx| {
                        let b = w.find("recent-prints").bounds();
                        let pos = b.center();
                        w.pointer_down(pos, MouseButton::Left, cx);
                        w.pointer_move(pos - point(px(57.), px(0.)), Some(MouseButton::Left), cx);
                    })
                    .unwrap();
                self.frame(w, 16);
                self.shoot(w, "tape-read");
                self.cx
                    .update_window(w, |_, w, cx| {
                        let b = w.find("recent-prints").bounds();
                        w.pointer_up(b.center(), MouseButton::Left, cx);
                    })
                    .unwrap();
                self.frame(w, 16);
            }
            if width == 1200. {
                let before = crate::api::get_alerts(&self.app).unwrap();
                self.cx
                    .update_window(w, |_, w, cx| {
                        let point = w.find("Overlay").bounds().center();
                        w.pointer_down(point, MouseButton::Right, cx);
                        w.pointer_up(point, MouseButton::Right, cx);
                    })
                    .unwrap();
                self.frame(w, 250);
                self.frame(w, 170);
                self.shoot(w, "from-crosshair");
                assert_eq!(crate::api::get_alerts(&self.app).unwrap(), before);
                self.cx.update_window(w, |_, w, cx| w.click("alert-add", cx)).unwrap();
                self.frame(w, 50);
                let rows = crate::api::get_alerts(&self.app).unwrap();
                let new = rows
                    .iter()
                    .find(|a| before.iter().all(|b| b.id != a.id))
                    .expect("crosshair adds one alert");
                assert!(new.target > 83400. && new.target < 83900.);
                crate::api::remove_alert(&self.app, &new.id).unwrap();
                self.cx.update_window(w, |_, w, cx| w.press("escape", cx)).unwrap();
                self.frame(w, 250);
            }
            self.cx.update_window(w, |_, w, cx| w.click("chart-alerts-trigger", cx)).unwrap();
            self.frame(w, 250);
            self.frame(w, 250);
            self.shoot(w, &format!("bell-{width}"));
            self.cx.update_window(w, |_, w, _| assert!(w.try_find("alert-add").is_some())).unwrap();
            self.close(w);
        }
        for width in [1200., 880.] {
            let item = Instrument {
                provider: ProviderId::Longbridge,
                symbol: "NVDA.US".into(),
                base: "NVDA".into(),
                quote: "USD".into(),
                name: Some("NVIDIA".into()),
                decimals: Some(2),
                pinned: false,
                venue: None,
            };
            self.theme(Locale::ZhCn, true);
            let (w, _) = self.instrument((width, 716.), item, 147.83, 143.51, false);
            self.matrix(w, &format!("sessions-{width}"));
            self.cx.update_window(w, |_, w, cx| w.click("session-2", cx)).unwrap();
            self.frame(w, 350);
            self.frame(w, 16);
            self.shoot(w, &format!("regular-{width}"));
            self.cx.update_window(w, |_, w, cx| w.click("session-detail", cx)).unwrap();
            self.frame(w, 16);
            self.cx.update_window(w, |_, w, _| assert!(w.try_find("session-3").is_some())).unwrap();
            self.close(w);
        }
        let mut tiny = list[0].clone();
        tiny.symbol = "MICROUSDT".into();
        tiny.base = "MICRO".into();
        tiny.decimals = Some(12);
        tiny.pinned = false;
        for (which, item, price, prior) in [
            ("small", tiny, 0.000000103264, 0.000000102214),
            ("nav", list[5].clone(), 3.005, 3.003),
            ("etf", list[4].clone(), 4.231, 4.19),
            ("gold", list[3].clone(), 874., 868.57),
            ("stock", list[6].clone(), 1473.52, 1498.21),
        ] {
            self.theme(Locale::ZhCn, true);
            let (w, chart) = self.instrument((1200., 760.), item, price, prior, which == "stock");
            self.theme(Locale::ZhCn, true);
            self.frame(w, 16);
            if self.motion && which == "stock" {
                for i in 0..=52 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("equity-{i:03}"));
                }
            } else {
                self.frame(w, 860);
            }
            self.frame(w, 16);
            self.shoot(w, &format!("data-{which}"));
            if matches!(which, "nav" | "gold") {
                let before =
                    self.cx.update(|cx| chart.read(cx).visible_observations(false).to_vec());
                self.cx.update_window(w, |_, w, cx| w.click("date-axis", cx)).unwrap();
                for i in 0..=30 {
                    self.frame(w, 16);
                    if self.motion && which == "nav" {
                        self.shoot(w, &format!("dates-{i:03}"));
                    }
                }
                self.settle_chart(w);
                self.shoot(w, &format!("calendar-{which}"));
                self.cx.update(|cx| {
                    let model = chart.read(cx);
                    assert!(!model.equal_dates());
                    assert_eq!(model.frame.get().unwrap().spacing, 0.);
                    let after = model.visible_observations(false);
                    assert!(after.len() > 35 && after.len() == before.len());
                    assert!(
                        after
                            .iter()
                            .zip(&before)
                            .all(|(a, b)| (a.time, a.close) == (b.time, b.close))
                    );
                });
                self.cx.update_window(w, |_, w, cx| w.click("date-axis", cx)).unwrap();
                self.settle_chart(w);
                self.cx.update(|cx| assert_eq!(chart.read(cx).frame.get().unwrap().spacing, 1.));
                self.shoot(w, &format!("packed-{which}"));
            }
            if which == "nav" {
                self.cx
                    .update_window(w, |_, w, cx| {
                        let pos = w.find("chart-drawdown").bounds().center();
                        w.pointer_move(pos, None, cx);
                    })
                    .unwrap();
                self.frame(w, 16);
                self.frame(w, 16);
                self.shoot(w, "nav-drawdown");
                self.cx
                    .update_window(w, |_, w, cx| w.pointer_move(point(px(10.), px(20.)), None, cx))
                    .unwrap();
            }
            self.cx.update(|cx| chart.update(cx, |chart, cx| chart.set_mode(Mode::Line, cx)));
            self.theme(Locale::Ja, false);
            self.settle_chart(w);
            self.shoot(w, &format!("data-{which}-ja"));
            self.reverse(w);
            self.cx.update_window(w, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            self.frame(w, 680);
            self.shoot(w, &format!("bands-{which}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("price-bands").is_some(), "space opens {which}");
                    w.key_up("space", cx);
                })
                .unwrap();
            self.frame(w, 410);
            self.cx
                .update_window(w, |_, w, _| assert!(w.try_find("price-bands").is_none()))
                .unwrap();
            self.close(w);
        }
    }
}
impl Studio {
    pub(super) fn gold(&mut self) {
        self.populate(true);
        let item = self.app.shared().model().settings.watchlist[3].clone();
        for size in [(1200., 760.), (800., 500.), (980., 640.), (1540., 925.)] {
            let width = size.0;
            self.theme(Locale::ZhCn, true);
            let (w, m) = self.instrument(size, item.clone(), 874., 868.57, false);
            let selected = |studio: &mut Self| studio.cx.update(|cx| m.read(cx).overview_days());
            let before = selected(self);
            self.shoot(w, &format!("gold-entry-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    if width == 1200. { w.click("gold-open", cx) } else { w.press("s", cx) }
                })
                .unwrap();
            self.cx.run_until_parked();
            if self.motion && width == 1200. {
                for i in 0..=45 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("gold-rise-{i:03}"));
                }
            }
            self.frame(w, 780);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.change_modifiers(
                        gpui_kit::Modifiers { shift: true, ..Default::default() },
                        cx,
                    );
                })
                .unwrap();
            self.frame(w, 510);
            self.shoot(w, &format!("gold-sync-{width}"));
            self.cx
                .update_window(w, |_, w, cx| w.change_modifiers(Default::default(), cx))
                .unwrap();
            self.frame(w, 510);
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("gold-field").is_some());
                    w.click(("gold-row", 2usize), cx);
                    w.press("m", cx);
                })
                .unwrap();
            self.frame(w, 60);
            self.matrix(w, &format!("gold-{width}"));
            self.theme(Locale::ZhCn, true);
            self.cx
                .update_window(w, |_, w, cx| {
                    w.key_down("space", false, cx);
                })
                .unwrap();
            self.frame(w, 590);
            self.shoot(w, &format!("gold-flat-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.key_up("space", cx);
                    w.press("enter", cx);
                    w.press("h", cx);
                })
                .unwrap();
            if self.motion && width == 1200. {
                for i in 0..=30 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("gold-turn-{i:03}"));
                }
            }
            self.frame(w, 650);
            self.shoot(w, &format!("gold-fine-{width}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    let b = w.find("gold-field").bounds();
                    let a = b.center() - point(b.size.width * 0.20, px(20.));
                    let end = b.center() + point(b.size.width * 0.25, px(30.));
                    w.pointer_down(a, MouseButton::Left, cx);
                    w.pointer_move(end, Some(MouseButton::Left), cx);
                    w.pointer_up(end, MouseButton::Left, cx);
                    w.press("right", cx);
                })
                .unwrap();
            self.frame(w, 32);
            self.shoot(w, &format!("gold-pick-{width}"));
            self.cx.update_window(w, |_, w, cx| w.press("escape", cx)).unwrap();
            self.frame(w, 550);
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("gold-field").is_some());
                    w.press("s", cx);
                })
                .unwrap();
            self.cx.run_until_parked();
            self.frame(w, 385);
            self.cx.update_window(w, |_, w, _| assert!(w.try_find("gold-open").is_some())).unwrap();
            assert_eq!(before, selected(self));
            self.close(w);
        }
    }
}

impl Studio {
    pub(super) fn turnover(&mut self) {
        self.populate(true);
        let list = self.app.shared().model().settings.watchlist.clone();
        for (index, size, gap, label) in [
            (0, (1200., 760.), false, "spot"),
            (0, (800., 500.), false, "small"),
            (0, (880., 560.), true, "gap"),
            (3, (1200., 760.), false, "gold"),
            (6, (1040., 640.), false, "stock"),
        ] {
            let q = self.app.shared().model().quotes[&list[index].id()];
            self.theme(Locale::ZhCn, true);
            let (w, m) = self.instrument(size, list[index].clone(), q.last, q.open, gap);
            self.shoot(w, &format!("cash-entry-{label}"));
            let original = self.cx.update(|cx| m.read(cx).viewport().view.span);
            self.cx
                .update_window(w, |_, w, cx| {
                    if size.0 == 1200. {
                        w.click("turnover-open", cx);
                    } else {
                        w.press("v", cx);
                    }
                })
                .unwrap();
            self.frame(w, 16);
            self.cx
                .update_window(w, |_, w, _| assert!(w.try_find("turnover-plot").is_some()))
                .unwrap();
            if self.motion && label == "spot" {
                for i in 0..=41 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("notional-{i:03}"));
                }
            }
            self.frame(w, 650);
            self.frame(w, 20);
            assert_eq!(self.frame(w, 20), 0);
            self.matrix(w, &format!("cash-{label}"));
            self.theme(Locale::ZhCn, true);
            self.cx.update_window(w, |_, w, cx| w.press("h", cx)).unwrap();
            self.frame(w, 22);
            self.shoot(w, &format!("cash-half-{label}"));
            self.cx.update_window(w, |_, w, cx| w.key_down("space", false, cx)).unwrap();
            if self.motion && label == "spot" {
                for i in 0..=24 {
                    self.frame(w, 16);
                    self.shoot(w, &format!("notional-fall-{i:03}"));
                }
            }
            self.frame(w, 500);
            self.shoot(w, &format!("cash-even-{label}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.key_up("space", cx);
                    if !gap {
                        w.press("escape", cx);
                    }
                    let bounds = w.find("turnover-plot").bounds();
                    let at = |x: f32| {
                        bounds.origin + point(bounds.size.width * x, bounds.size.height * 0.87)
                    };
                    w.pointer_down(at(0.44), MouseButton::Left, cx);
                    w.pointer_move(at(0.67), Some(MouseButton::Left), cx);
                    w.pointer_up(at(0.67), MouseButton::Left, cx);
                })
                .unwrap();
            self.frame(w, 420);
            self.shoot(w, &format!("cash-drag-{label}"));
            self.cx.update_window(w, |_, w, cx| w.press("enter", cx)).unwrap();
            self.frame(w, 455);
            self.shoot(w, &format!("cash-zoom-{label}"));
            self.cx
                .update_window(w, |_, w, cx| {
                    w.press("m", cx);
                    w.press("shift-right", cx);
                })
                .unwrap();
            self.frame(w, 18);
            self.shoot(w, &format!("cash-peak-{label}"));
            self.cx.update_window(w, |_, w, cx| w.click("turnover-locate", cx)).unwrap();
            self.settle_chart(w);
            self.shoot(w, &format!("cash-focus-{label}"));
            self.cx.update(|cx| {
                assert!(
                    m.read(cx).viewport().view.span < original,
                    "locate {label} on the same chart"
                )
            });
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("turnover-panel").is_none());
                    w.press("escape", cx);
                    w.press("v", cx);
                })
                .unwrap();
            self.frame(w, 715);
            self.cx
                .update_window(w, |_, w, cx| {
                    assert!(w.try_find("turnover-panel").is_some());
                    w.press("v", cx);
                })
                .unwrap();
            self.settle_chart(w);
            self.close(w);
        }
    }
}

impl Studio {
    pub(super) fn faults(&mut self) {
        use ui::chart::market::recovery::Reason;
        self.populate(false);
        let item = self.app.shared().model().settings.watchlist[0].clone();
        let (w, chart) = self.instrument((880., 560.), item, 84_049.95, 83025.45, false);
        self.cx.update(|cx| {
            chart.update(cx, |m, cx| {
                let v = m.market_mut().unwrap();
                let token = v.begin_history();
                v.fail_history(token, Reason::Interrupted, cx.background_executor().now());
                cx.notify();
            })
        });
        self.matrix(w, "retry-held");
        self.cx.update_window(w, |_, w, _| assert!(w.try_find("turnover-open").is_none())).unwrap();
        let token = self.cx.update(|cx| {
            chart.update(cx, |m, cx| {
                m.select_interval(300, cx);
                let market = m.market_mut().unwrap();
                let token = market.begin_history();
                market.fail_history(
                    token,
                    Reason::Throttled(Some(100)),
                    cx.background_executor().now(),
                );
                cx.notify();
                token
            })
        });
        self.settle_chart(w);
        self.matrix(w, "retry-offline");
        self.cx.update(|cx| {
            chart.update(cx, |m, cx| {
                let old = m.generation();
                let market = m.market_mut().unwrap();
                assert!(market.current().fault().unwrap().limited());
                let latest = market.begin_history();
                assert!(!m.accept_history(old, token, vec![], false));
                let mut prices = Vec::new();
                for j in 0..62 {
                    let open = 83821. + f64::from(j) * 3.58;
                    prices.push(Candle {
                        time: (TIME / 300.).floor() * 300. - 300. * f64::from(61 - j),
                        open,
                        close: open + 2.,
                        low: open - 3.,
                        high: open + 3.,
                        turnover: Default::default(),
                        origin: Default::default(),
                    });
                }
                assert!(m.accept_history(old, latest, prices, false));
                assert!(m.market().unwrap().current().fault().is_none());
                cx.notify();
            })
        });
        self.settle_chart(w);
        self.shoot(w, "retry-success");
        self.cx.update_window(w, |_, w, _| assert!(w.try_find("turnover-open").is_some())).unwrap();
        self.close(w);
    }
}
