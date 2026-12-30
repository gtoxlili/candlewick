//! Order book, fills, statistics and the stock session views.
use super::*;

/// A fixed, plausible market: candles, statistics, a grouped book and enough
/// trades to fill the list. No network, no stream.
fn panels_candles(secs: u32) -> Vec<crate::market::Candle> {
    use crate::market::Candle;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs() as f64);
    let end = (now / f64::from(secs)).floor() * f64::from(secs);
    let base = 67_400.0;
    (0..140)
        .map(|i| {
            let open = base + (i as f64 * 0.7).sin() * 140.0;
            let close = base + ((i + 1) as f64 * 0.7).sin() * 140.0;
            Candle {
                time: end - f64::from(secs) * (139 - i) as f64,
                open,
                high: open.max(close) + 12.0 + (i % 7) as f64 * 4.0,
                low: open.min(close) - 10.0 - (i % 5) as f64 * 3.0,
                close,
                turnover: Default::default(),
                origin: Default::default(),
            }
        })
        .collect()
}

pub(super) fn panels_book(steps: &[f64], last: f64) -> Vec<crate::market::Book> {
    use crate::market::{Book, Level};
    let steps: Vec<f64> = if steps.is_empty() { vec![1.0] } else { steps.to_vec() };
    steps
        .iter()
        .map(|step| {
            let level = |side: f64, i: usize| Level {
                price: last + side * step * (i as f64 + 0.5),
                qty: 0.004 + ((i * 7 + side as usize) % 17) as f64 * 0.0023,
            };
            Book {
                bids: (0..26).map(|i| level(-1.0, i)).collect(),
                asks: (0..26).map(|i| level(1.0, i)).collect(),
            }
        })
        .collect()
}

pub(super) fn panels_trades(last: f64, end: f64) -> Vec<crate::market::Trade> {
    use crate::market::Trade;
    let newest = end * 1000.0;
    (0..60)
        .map(|i| Trade {
            id: 9_000 + i,
            price: last + (i as f64 * 1.7).sin() * 36.0,
            qty: 0.002 + (i % 9) as f64 * 0.007,
            time: newest - (59 - i) as f64 * 2_100.0,
            direction: crate::market::TradeDirection::from_sell(i % 2 == 0),
            extended: false,
        })
        .collect()
}

fn panels_market(spec: &crate::market::ChartSpec) -> ui::chart::market::Market {
    use crate::market::{FeedState, LiveEvent, Onchain, Stats};
    use ui::chart::market::Market;
    let interval = spec
        .intervals
        .iter()
        .copied()
        .find(|interval| interval.secs == 60)
        .unwrap_or(spec.intervals[0]);
    let candles = panels_candles(interval.secs);
    let end = candles.last().map_or(0.0, |candle| candle.time);
    let last = candles.last().map_or(0.0, |candle| candle.close);
    let first = candles.first().map_or(last, |candle| candle.open);
    let high = candles.iter().map(|candle| candle.high).fold(f64::MIN, f64::max);
    let low = candles.iter().map(|candle| candle.low).fold(f64::MAX, f64::min);
    let mut market = Market::new(interval);
    let token = market.begin_history();
    market.finish_history(token, candles);
    market.apply(LiveEvent::State { state: FeedState::Live });
    market.apply(LiveEvent::Stats {
        stats: Stats {
            intraday: false,
            last,
            high: Some(high),
            low: Some(low),
            volume: Some(18_420.0),
            turnover: Some(1_246_000_000.0),
            source_time: None,
            change: Some(last - first),
            change_pct: Some((last - first) / first * 100.0),
            onchain: spec.onchain.then_some(Onchain {
                liquidity: Some(42_800_000.0),
                market_cap: None,
                fdv: Some(918_000_000.0),
                buys: 7_431,
                sells: 5_208,
            }),
        },
    });
    if spec.book {
        market.apply(LiveEvent::Book { books: panels_book(&spec.book_steps, last).into() });
    }
    market.apply(LiveEvent::Trades { trades: panels_trades(last, end).into() });
    market
}

fn panels_model(
    app: &App,
    cx: &mut HeadlessAppContext,
    pool: bool,
    width: f64,
) -> Entity<ui::chart::model_state::ChartModel> {
    use ui::chart::{geometry::Frame, model::Anchor};
    let instrument = app.shared().model().settings.watchlist[0].clone();
    let mut spec = crate::api::chart_spec(&instrument);
    if pool {
        spec.book = false;
        spec.onchain = true;
        spec.book_steps.clear();
        spec.volume_unit = None;
        spec.turnover_unit = "USD".to_owned();
    }
    let secs = spec
        .intervals
        .iter()
        .find(|interval| interval.secs == 60)
        .map_or(spec.intervals[0].secs, |interval| interval.secs);
    let market = panels_market(&spec);
    let app = app.clone();
    cx.update(move |cx| {
        cx.new(move |_| {
            let mut model = ui::chart::model_state::ChartModel::with_market(
                app,
                Some(instrument),
                spec,
                market,
            );
            let candles = model
                .market_mut()
                .map(|market| market.chart_data().candles.to_vec())
                .unwrap_or_default();
            if let Some(last) = candles.last().copied() {
                model.analysis_mut().set_candles(candles.clone());
                for id in ["ma1", "ma2", "boll"] {
                    model.analysis_mut().set_indicator(id, Some(true), None);
                }
                // The plot is narrower by the price axis and the window's side
                // column; keep the pointer in the canvas coordinate system.
                let plot_w = width - 340.0;
                let plot_h = if width >= 900.0 { 360.0 } else { 205.0 };
                let pointer = if width >= 900.0 {
                    (plot_w * 0.45, 120.0)
                } else {
                    (plot_w - 20.0, plot_h - 25.0)
                };
                model.frame.set(Some(Frame {
                    left: candles[0].time,
                    right: last.time + f64::from(secs),
                    axis: ui::chart::scale::PriceAxis::linear(
                        candles.iter().map(|candle| candle.low).fold(f64::MAX, f64::min),
                        candles.iter().map(|candle| candle.high).fold(f64::MIN, f64::max),
                    ),
                    plot_x: 0.0,
                    plot_y: 0.0,
                    plot_w,
                    plot_h,
                    width: plot_w,
                    height: plot_h,
                    now: last.time + f64::from(secs),
                    candle_width: f64::from(secs),
                    hover_x: Some(pointer.0),
                    scrub: 1.0,
                    line_mode: 0.,
                    spacing: 0.,
                    hover: Some(last),
                    settled: 1.0,
                }));
                model.analysis_mut().pointer =
                    Some(ui::chart::geometry::Point { x: pointer.0, y: pointer.1 });
                model.analysis_mut().snapped =
                    Some(Anchor { time: last.time + f64::from(secs) / 2.0, price: last.close });
            }
            model
        })
    })
}

/// The chart's side panels with a book, the trades tab and a pool's flow
/// header: both window widths, both themes, the two longest languages.
pub(super) fn panels_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::i18n::Locale;
    use ui::prefs::SideTab;

    let original = crate::i18n::current();
    for (width, height) in [(980.0, 640.0), (760.0, 480.0)] {
        let book = panels_model(app, cx, false, width);
        let trades = panels_model(app, cx, false, width);
        let flow = panels_model(app, cx, true, width);
        book.update(cx, |model, cx| model.set_side_tab(SideTab::Book, cx));
        trades.update(cx, |model, cx| model.set_side_tab(SideTab::Trades, cx));
        let book_window = chart_live_window(cx, app, width, height, book);
        let trades_window = chart_live_window(cx, app, width, height, trades);
        let flow_window = chart_live_window(cx, app, width, height, flow);
        for (tag, locale) in [("en", Locale::En), ("ja", Locale::Ja)] {
            crate::i18n::set(locale);
            app.notify(crate::app::Topic::Locale);
            cx.run_until_parked();
            for (name, dark) in [("light", false), ("dark", true)] {
                cx.update(|cx| ui::theme::apply(app, dark, cx));
                render_png(cx, book_window, &format!("panels-{width:.0}-book-{name}-{tag}"));
                render_png(cx, trades_window, &format!("panels-{width:.0}-trades-{name}-{tag}"));
                render_png(cx, flow_window, &format!("panels-{width:.0}-flow-{name}-{tag}"));
            }
        }
    }
    crate::i18n::set(original);
    app.notify(crate::app::Topic::Locale);
    cx.run_until_parked();
}

/// Longbridge stocks: US LV1 (single top-of-book quote) shows live trades with
/// a compact BBO strip and no ladder tab; HK LV2 (multi-level depth) keeps the
/// full order book tab with whole-share quantities.
pub(super) fn stock_book_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::{
        i18n::Locale,
        market::{Book, FeedState, Level, LiveEvent, ProviderId, Stats, Trade},
    };
    use ui::chart::{market::Market, model_state::ChartModel};

    let original = crate::i18n::current();
    let provider = ProviderId::Longbridge.provider();

    let mut nvda = provider.bare("NVDA.US").unwrap();
    nvda.quote = "USD".into();
    nvda.name = Some("NVIDIA".into());
    nvda.decimals = Some(2);
    let nvda_spec = provider.chart_spec(&nvda);
    let mut nvda_market = Market::new(nvda_spec.intervals[2]);
    let candles: Vec<_> = panels_candles(nvda_spec.intervals[2].secs)
        .into_iter()
        .map(|c| crate::market::Candle {
            time: c.time,
            open: 150.5 + (c.open - 67_400.) * 0.015,
            high: 150.5 + (c.high - 67_400.) * 0.015,
            low: 150.5 + (c.low - 67_400.) * 0.015,
            close: 150.5 + (c.close - 67_400.) * 0.015,
            turnover: Default::default(),
            origin: Default::default(),
        })
        .collect();
    let end = candles.last().map_or(0.0, |c| c.time);
    let load = nvda_market.begin_history();
    nvda_market.finish_history(load, candles);
    nvda_market.apply(LiveEvent::State { state: FeedState::Live });
    nvda_market.apply(LiveEvent::Stats {
        stats: Stats {
            last: 150.50,
            high: Some(151.98),
            low: Some(145.39),
            volume: Some(186_000_000.0),
            turnover: Some(27_653_000_000.0),
            source_time: None,
            change: Some(0.01),
            change_pct: Some(0.01),
            intraday: false,
            onchain: None,
        },
    });
    nvda_market.apply(LiveEvent::Book {
        books: vec![Book {
            bids: vec![Level { price: 150.52, qty: 52.0 }],
            asks: vec![Level { price: 150.56, qty: 63.0 }],
        }]
        .into(),
    });
    let newest = end * 1000.0;
    let trades: Vec<_> = (0..40)
        .map(|i| Trade {
            id: 50_000 + i,
            price: 150.48 + (i % 5) as f64 * 0.02,
            qty: [52.0, 100.0, 25.0, 1_250.0, 300.0][i as usize % 5],
            time: newest - (39 - i) as f64 * 1_500.0,
            direction: crate::market::TradeDirection::from_sell(i % 2 == 0),
            extended: false,
        })
        .collect();
    nvda_market.apply(LiveEvent::Trades { trades: trades.into() });

    let nvda_model = cx.update(|cx| {
        let model =
            cx.new(|_| ChartModel::with_market(app.clone(), Some(nvda), nvda_spec, nvda_market));
        model.update(cx, |m, cx| {
            m.set_visible_stats(
                Some(ui::chart::market::VisibleStats {
                    live: true,
                    span: 3.8 * 86_400.,
                    from: 0.,
                    to: 0.,
                    change_pct: -0.63,
                    amplitude_pct: 7.98,
                }),
                cx,
            );
        });
        model
    });
    let nvda_window = chart_live_window(cx, app, 980.0, 640.0, nvda_model);
    assert!(chart_settle(cx, nvda_window, 400));
    cx.update_window(nvda_window, |_, window, _| {
        assert!(window.try_find("bbo-strip").is_some(), "top-of-book shows compact BBO strip");
        assert!(
            window.try_find("chart-side-tabs").is_none(),
            "single-level book does not show the ladder tab switcher"
        );
    })
    .unwrap();
    for (tag, locale) in [("en", Locale::En), ("zh", Locale::ZhCn), ("ja", Locale::Ja)] {
        crate::i18n::set(locale);
        app.notify(crate::app::Topic::Locale);
        cx.run_until_parked();
        for (name, dark) in [("light", false), ("dark", true)] {
            cx.update(|cx| ui::theme::apply(app, dark, cx));
            chart_png(cx, nvda_window, &format!("stock-bbo-{name}-{tag}"));
        }
    }
    cx.update_window(nvda_window, |_, window, _| window.remove_window()).unwrap();

    // Multi-level Longbridge HK LV2 stock keeps the ladder tab with whole shares.
    let mut hk = provider.bare("700.HK").unwrap();
    hk.quote = "HKD".into();
    hk.name = Some("腾讯控股".into());
    hk.decimals = Some(2);
    let hk_spec = provider.chart_spec(&hk);
    let mut hk_market = Market::new(hk_spec.intervals[2]);
    let hk_load = hk_market.begin_history();
    hk_market.finish_history(
        hk_load,
        panels_candles(hk_spec.intervals[2].secs)
            .into_iter()
            .map(|c| crate::market::Candle {
                time: c.time,
                open: 410. + (c.open - 67_400.) * 0.02,
                high: 410. + (c.high - 67_400.) * 0.02,
                low: 410. + (c.low - 67_400.) * 0.02,
                close: 410. + (c.close - 67_400.) * 0.02,
                turnover: Default::default(),
                origin: Default::default(),
            })
            .collect(),
    );
    hk_market.apply(LiveEvent::State { state: FeedState::Live });
    hk_market.apply(LiveEvent::Stats {
        stats: Stats {
            last: 410.20,
            high: Some(414.00),
            low: Some(406.40),
            volume: Some(12_400_000.0),
            turnover: Some(5_090_000_000.0),
            source_time: None,
            change: Some(3.80),
            change_pct: Some(0.94),
            intraday: false,
            onchain: None,
        },
    });
    hk_market.apply(LiveEvent::Book {
        books: vec![Book {
            bids: (0..10)
                .map(|i| Level { price: 410.0 - i as f64 * 0.2, qty: (i + 1) as f64 * 200.0 })
                .collect(),
            asks: (0..10)
                .map(|i| Level { price: 410.2 + i as f64 * 0.2, qty: (i + 2) as f64 * 100.0 })
                .collect(),
        }]
        .into(),
    });
    let hk_trades: Vec<_> = (0..40)
        .map(|i| Trade {
            id: 60_000 + i,
            price: 409.80 + (i % 5) as f64 * 0.20,
            qty: [200.0, 400.0, 1_000.0, 600.0, 200.0][i as usize % 5],
            time: newest - (39 - i) as f64 * 1_500.0,
            direction: crate::market::TradeDirection::from_sell(i % 2 == 0),
            extended: false,
        })
        .collect();
    hk_market.apply(LiveEvent::Trades { trades: hk_trades.into() });
    let hk_model = cx.update(|cx| {
        cx.new(|_| ChartModel::with_market(app.clone(), Some(hk), hk_spec, hk_market))
    });
    let hk_window = chart_live_window(cx, app, 980.0, 640.0, hk_model);
    assert!(chart_settle(cx, hk_window, 400));
    cx.update_window(hk_window, |_, window, _| {
        assert!(window.try_find("chart-side-tabs").is_some(), "multi-level stock keeps ladder tab");
        assert!(window.try_find("bbo-strip").is_none());
    })
    .unwrap();
    crate::i18n::set(Locale::ZhCn);
    app.notify(crate::app::Topic::Locale);
    cx.run_until_parked();
    for (name, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        chart_png(cx, hk_window, &format!("stock-depth-{name}-zh"));
    }
    cx.update_window(hk_window, |_, window, _| window.remove_window()).unwrap();

    crate::i18n::set(original);
    app.notify(crate::app::Topic::Locale);
    cx.run_until_parked();
}
