//! Live price updates, chart tools and interval transitions.
use super::*;

use super::panels::{panels_book, panels_trades};

/// A market with a long enough history for a chart, a forming candle, and
/// nothing that reaches the network.
fn live_market(
    spec: &crate::market::ChartSpec,
) -> (ui::chart::market::Market, Vec<crate::market::Candle>) {
    use crate::market::{Candle, FeedState, LiveEvent, Stats};
    use ui::chart::market::Market;

    let interval = spec
        .intervals
        .iter()
        .copied()
        .find(|interval| interval.secs == 60)
        .unwrap_or(spec.intervals[0]);
    let secs = f64::from(interval.secs);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64());
    let end = (now / secs).floor() * secs;
    let candles: Vec<Candle> = (0..300)
        .map(|i| {
            let i = i as f64;
            let open = 84_000.0 + (i * 0.11).sin() * 140.0 + (i * 0.031).cos() * 30.0;
            let close =
                84_000.0 + ((i + 1.0) * 0.11).sin() * 140.0 + ((i + 1.0) * 0.031).cos() * 30.0;
            Candle {
                time: end - secs * (300.0 - i),
                open,
                high: open.max(close) + 25.0 + (i % 5.0) * 6.0,
                low: open.min(close) - 20.0 - (i % 3.0) * 5.0,
                close,
                turnover: Default::default(),
                origin: Default::default(),
            }
        })
        .collect();
    let mut market = Market::new(interval);
    let token = market.begin_history();
    market.finish_history(token, candles.clone());
    market.apply(LiveEvent::State { state: FeedState::Live });
    let last = candles.last().map_or(0.0, |candle| candle.close);
    let first = candles.first().map_or(last, |candle| candle.open);
    market.apply(LiveEvent::Stats {
        stats: Stats {
            last,
            high: Some(last + 180.0),
            low: Some(last - 160.0),
            volume: Some(12.0),
            turnover: Some(1.0e9),
            source_time: None,
            change: Some(last - first),
            change_pct: Some((last - first) / first * 100.0),
            intraday: false,
            onchain: None,
        },
    });
    if spec.book {
        market.apply(LiveEvent::Book { books: panels_book(&spec.book_steps, last).into() });
    }
    market.apply(LiveEvent::Trades { trades: panels_trades(last, end).into() });
    // The forming candle, opened by the first tick of its bucket.
    market.apply(LiveEvent::Tick { price: last + 12.0, time: (end + 1.0) * 1000.0 });
    (market, candles)
}

fn chart_live_model(
    cx: &mut HeadlessAppContext,
    app: &App,
) -> (
    Entity<ui::chart::model_state::ChartModel>,
    Vec<crate::market::Candle>,
    crate::market::ChartSpec,
) {
    let instrument = app.shared().model().settings.watchlist[0].clone();
    let spec = crate::api::chart_spec(&instrument);
    let (market, candles) = live_market(&spec);
    let kept = spec.clone();
    let handle = app.clone();
    let model = cx.update(move |cx| {
        cx.new(move |_| {
            ui::chart::model_state::ChartModel::with_market(handle, Some(instrument), spec, market)
        })
    });
    (model, candles, kept)
}

/// Where the overlay painted the price tag of the level drawing, in window
/// pixels. Tags are the only 18-pixel-tall quads drawn in the drawing colour.
fn level_tag_y(window: &Window, scale: f32, color: gpui_kit::Hsla) -> Option<f64> {
    let background = gpui_kit::solid_background(color);
    window
        .painted_quads()
        .iter()
        .filter(|quad| quad.background == background)
        .filter(|quad| (quad.bounds.size.height.0 - 18.0 * scale).abs() < 0.5)
        .map(|quad| f64::from(quad.bounds.origin.y.0))
        .next()
}

/// The chart window as a running window: a live feed of ticks, a candle
/// rollover, an older history page, a pan, a zoom, a trend line drawn with the
/// tool hotkey, an indicator switched on, the frame requests a settled chart
/// makes, and the overlay and readout following the frame the canvas wrote.
pub(super) fn chart_live_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::market::LiveEvent;
    use ui::chart::{
        analysis::Tool,
        geometry::mapping,
        model::{Anchor, Drawing},
        model_state::ChartModel,
    };

    let original = crate::i18n::current();
    let (model, candles, spec) = chart_live_model(cx, app);
    let window = chart_live_window(cx, app, 980.0, 640.0, model.clone());
    assert!(chart_settle(cx, window, 400), "the chart settles after loading");

    // A settled chart asks for no frames at all.
    assert_eq!(chart_frame(cx, window), 0, "a chart at rest requests no frames");

    // Within the two-column layout the plot follows the window pixel for pixel.
    let wide = cx.update(|cx| model.read(cx).frame.get()).expect("a painted frame").plot_w;
    cx.update_window(window, |_, window, cx| {
        window.resize(gpui_kit::size(px(840.), px(510.)));
        window.bounds_changed(cx);
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));
    let narrow = cx.update(|cx| model.read(cx).frame.get()).expect("a painted frame").plot_w;
    assert!((wide - narrow - 140.).abs() < 2., "two column layout: {wide} -> {narrow}");
    // Crossing the breakpoint moves the inspector into a slide-over. The
    // plot recovers the panel width even though the window is smaller.
    cx.update_window(window, |_, w, cx| {
        w.resize(gpui_kit::size(px(760.), px(480.)));
        w.bounds_changed(cx);
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));
    let compact = cx.update(|cx| model.read(cx).frame.get()).expect("a compact frame").plot_w;
    assert!(compact > narrow + 180. && compact < 760., "compact layout: {narrow} -> {compact}");
    cx.update_window(window, |_, w, cx| {
        assert!(w.try_find("chart-side-tabs").is_none());
        w.click("chart-inspector", cx);
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));
    cx.update_window(window, |_, w, cx| {
        assert!(w.try_find("chart-side-tabs").is_some());
        w.click("chart-close-sheet", cx);
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));
    cx.update_window(window, |_, window, cx| {
        window.resize(gpui_kit::size(px(980.), px(640.)));
        window.bounds_changed(cx);
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));

    // The overlay paints on the right axis the price of the level drawn here;
    // its position is the one the frame the canvas wrote maps.
    let a = cx.update(|cx| model.read(cx).frame.get()).expect("a painted frame");
    // Near the bottom of the range: a rolling range moves it visibly.
    let level = a.axis.price(0.05);
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            model.analysis_mut().drawings =
                vec![Drawing::Level { id: "level".to_owned(), price: level }];
            cx.notify();
        });
    });
    chart_frame(cx, window);

    // The forming candle eases toward a tick, and the frame moves with it.
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |elapsed| elapsed.as_secs_f64());
            // A spike far above the range: the eased range has to follow it
            // over several frames.
            let spike = a.axis.price(5.);
            model.apply_event(LiveEvent::Tick { price: spike, time: now * 1000.0 }, cx);
        });
    });
    assert!(chart_frame(cx, window) >= 1, "a tick starts the chart's animation");
    let frame_a = cx.update(|cx| model.read(cx).frame.get()).expect("a painted frame");
    let scale = cx.update_window(window, |_, window, _| window.scale_factor()).unwrap();
    let color = cx.update(|cx| ui::theme::Palette::current(app, cx).violet);
    let painted_a = cx
        .update_window(window, |_, window, _| level_tag_y(window, scale, color))
        .unwrap()
        .expect("the level tag is painted");
    // The next frames run on the chart's own requests; nothing notifies the
    // model between them, so only the frame it writes can move the overlay.
    for _ in 0..5 {
        assert!(chart_frame(cx, window) >= 1, "the chart animates without the model");
    }
    let frame_b = cx.update(|cx| model.read(cx).frame.get()).expect("a painted frame");
    assert_ne!(frame_a, frame_b, "the canvas keeps writing new frames");
    let painted_b = cx
        .update_window(window, |_, window, _| level_tag_y(window, scale, color))
        .unwrap()
        .expect("the level tag is painted");
    let moved = mapping(&frame_b).y(level) - mapping(&frame_a).y(level);
    assert!(moved.abs() > 2.0, "the frame moved far enough to see ({moved})");
    assert!(
        (painted_b - painted_a - f64::from(scale) * moved).abs() < f64::from(scale),
        "the overlay follows the frame it is notified of: painted {} vs {}",
        painted_b - painted_a,
        f64::from(scale) * moved
    );

    // A candle rollover and an older page leave the chart on its live edge and
    // painting.
    let end = candles.last().map_or(0.0, |candle| candle.time);
    let secs = f64::from(spec.intervals[0].secs);
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            model.apply_event(
                LiveEvent::Tick { price: 90_000.0, time: (end + 2.0 * secs) * 1000.0 },
                cx,
            );
        });
    });
    assert!(chart_settle(cx, window, 400));
    let older: Vec<_> = (0..60)
        .map(|i| crate::market::Candle {
            time: candles[0].time - secs * (60.0 - i as f64),
            open: 83_000.0,
            high: 83_200.0,
            low: 82_800.0,
            close: 83_100.0,
            turnover: Default::default(),
            origin: Default::default(),
        })
        .collect();
    let accepted = cx.update(|cx| {
        model.update(cx, |model, cx| {
            let page = model.begin_older().expect("a page to page in");
            let accepted = model.accept_history(model.generation(), page.load, older, true);
            model.viewport_changed(cx);
            accepted
        })
    });
    assert!(accepted, "the older page is accepted");
    assert!(chart_settle(cx, window, 400));

    // Pointer gestures: a pan leaves the live edge, a zoom changes the span,
    // and the double click returns to the live edge at the default zoom.
    let overlay = cx.update_window(window, |_, window, _| window.find("Overlay")).unwrap();
    let bounds = overlay.bounds();
    let at = |x: f32, y: f32| bounds.origin + gpui_kit::point(px(x), px(y));
    let mid = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    cx.update_window(window, |_, window, cx| {
        // Dragging the content to the right moves the window into history.
        window.drag(at(mid.0 * 0.35, mid.1 * 0.4), at(mid.0 * 0.65, mid.1 * 0.4), cx);
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));
    let panned = cx.update(|cx| model.read(cx).viewport().view.end.is_some());
    assert!(panned, "the drag pans the chart into history");
    let visible = cx.update(|cx| model.read(cx).visible_stats());
    assert!(visible.is_some(), "the window reports the stretch it shows");
    assert!(!visible.unwrap().live, "and it is no longer the live stretch");
    let span_before = cx.update(|cx| model.read(cx).viewport().view.span);
    cx.update_window(window, |_, window, cx| {
        // A wheel turned down, as AppKit reports it: a negative delta.
        window.scroll(
            "Overlay",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-40.))),
            cx,
        );
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));
    let span_after = cx.update(|cx| model.read(cx).viewport().view.span);
    assert!(span_after > span_before, "the wheel zooms out: {span_before} -> {span_after}");

    // A double click returns to live and the default zoom. The chart ignores
    // one within half a second of a drag, as a double click after flinging the
    // view would otherwise undo the fling.
    std::thread::sleep(std::time::Duration::from_millis(520));
    cx.update_window(window, |_, window, cx| {
        window.double_click("Overlay", cx);
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));
    let (live, span) = cx.update(|cx| {
        let viewport = model.read(cx).viewport();
        (viewport.live(), viewport.view.span)
    });
    assert!(live, "a double click follows the live edge again");
    assert!((span - 60.0 * 60.0).abs() < 1.0, "the default span: {span}");

    // The tool hotkey reaches the model through the window's key context, and
    // two clicks draw a trend line.
    cx.update_window(window, |_, window, cx| window.press("alt-t", cx)).unwrap();
    assert_eq!(
        cx.update(|cx| model.read(cx).analysis().tool),
        Tool::Drawing(ui::chart::model::DrawingKind::Trend)
    );
    let before = cx.update(|cx| model.read(cx).analysis().drawings.len());
    cx.update_window(window, |_, window, cx| {
        window.click_at("Overlay", gpui_kit::point(px(mid.0 * 0.4), px(mid.1 * 0.45)), cx);
        window.click_at("Overlay", gpui_kit::point(px(mid.0 * 0.6), px(mid.1 * 0.3)), cx);
    })
    .unwrap();
    assert!(chart_settle(cx, window, 400));
    assert_eq!(
        cx.update(|cx| model.read(cx).analysis().drawings.len()),
        before + 1,
        "the trend line is drawn"
    );
    // Escape leaves the tool, and the keyboard shortcut removes the drawing.
    cx.update_window(window, |_, window, cx| window.press("escape", cx)).unwrap();
    assert_eq!(cx.update(|cx| model.read(cx).analysis().tool), Tool::Cursor);
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            // Selecting by id picks the drawing the clicks made.
            let last = model.analysis().drawings.last().map(|drawing| drawing.id().to_owned());
            model.analysis_mut().selected = last;
            cx.notify();
        });
    });
    cx.update_window(window, |_, window, cx| window.press("backspace", cx)).unwrap();
    assert_eq!(
        cx.update(|cx| model.read(cx).analysis().drawings.len()),
        before,
        "delete removes the selected drawing"
    );
    cx.update_window(window, |_, window, cx| window.press(primary!("z"), cx)).unwrap();
    assert_eq!(
        cx.update(|cx| model.read(cx).analysis().drawings.len()),
        before + 1,
        "undo brings it back"
    );

    // An indicator switched on from the menu.
    cx.update_window(window, |_, window, cx| window.click("chart-indicators-button", cx)).unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| window.click("chart-indicator-ma1", cx)).unwrap();
    cx.run_until_parked();
    assert!(
        cx.update(|cx| model.read(cx).analysis().indicators.iter().any(|s| s.id == "ma1" && s.on)),
        "the menu switches the indicator on"
    );
    assert!(chart_settle(cx, window, 400));
    assert_eq!(chart_frame(cx, window), 0, "still at rest after all of that");

    // What the window looks like in both themes and both chart types, at both
    // sizes the window manager allows. Fresh models: no spike, no drawings,
    // no open menu.
    for (width, height, size) in [(980.0, 640.0, "980"), (760.0, 480.0, "760")] {
        let (shot, _, _) = chart_live_model(cx, app);
        let shot_window = chart_live_window(cx, app, width, height, shot.clone());
        assert!(chart_settle(cx, shot_window, 400));
        for (name, dark) in [("light", false), ("dark", true)] {
            cx.update(|cx| ui::theme::apply(app, dark, cx));
            chart_png(cx, shot_window, &format!("chart-live-{size}-candle-{name}"));
        }
        if size == "980" {
            // A hovered candle and the readout below it, clear of every price mark.
            let (frame, candle) = cx.update(|cx| {
                let model = shot.read(cx);
                let frame = model.frame.get().expect("a painted frame");
                let middle = (frame.left + frame.right) / 2.0;
                let candle = model
                    .analysis()
                    .candles()
                    .iter()
                    .copied()
                    .find(|candle| candle.time + frame.candle_width >= middle)
                    .expect("a candle under the pointer");
                (frame, candle)
            });
            let map = mapping(&frame);
            let pointer = ui::chart::geometry::Point {
                x: map.x(candle.time + frame.candle_width / 2.0),
                y: map.y(candle.close),
            };
            cx.update(|cx| {
                shot.update(cx, |model, cx| {
                    model.analysis_mut().pointer = Some(pointer);
                    model.analysis_mut().snapped = Some(Anchor {
                        time: candle.time + frame.candle_width / 2.0,
                        price: candle.close,
                    });
                    cx.notify();
                });
            });
            for (name, dark) in [("light", false), ("dark", true)] {
                cx.update(|cx| ui::theme::apply(app, dark, cx));
                chart_png(cx, shot_window, &format!("chart-live-{size}-hover-{name}"));
                cx.update_window(shot_window, |_, w, _| {
                    let canvas = w.find("PriceCanvas").bounds();
                    let strip = w.find("chart-inspection").bounds();
                    assert!(strip.origin.y >= canvas.bottom(), "inspection never covers the data");
                    assert!((strip.size.width - canvas.size.width).abs() < px(5.));
                })
                .unwrap();
            }
            cx.update(|cx| {
                shot.update(cx, |model, cx| {
                    model.analysis_mut().pointer = None;
                    model.analysis_mut().snapped = None;
                    model.set_mode(ui::prefs::Mode::Line, cx);
                });
            });
            assert!(chart_settle(cx, shot_window, 400));
            for (name, dark) in [("light", false), ("dark", true)] {
                cx.update(|cx| ui::theme::apply(app, dark, cx));
                chart_png(cx, shot_window, &format!("chart-live-{size}-line-{name}"));
            }
        }
    }
    // A symbol whose history loaded empty: the chart says so instead of
    // painting an empty plot.
    let instrument = app.shared().model().settings.watchlist[0].clone();
    let spec = crate::api::chart_spec(&instrument);
    let mut market = ui::chart::market::Market::new(spec.intervals[0]);
    let token = market.begin_history();
    market.finish_history(token, Vec::new());
    let handle = app.clone();
    let empty = cx.update(move |cx| {
        cx.new(move |_| ChartModel::with_market(handle, Some(instrument), spec, market))
    });
    let empty_window = chart_live_window(cx, app, 980.0, 640.0, empty);
    for (name, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        chart_png(cx, empty_window, &format!("chart-live-empty-{name}"));
    }
    crate::i18n::set(original);
    app.notify(crate::app::Topic::Locale);
    cx.run_until_parked();
}

/// Switching the candle interval re-forms the chart in place: the window asks
/// for frames until the new bars have landed, the price axis never leaves the
/// span of the two ranges on the way, and the drawings step aside meanwhile.
/// With `CANDLEWICK_RENDER_DIR` set, each switch is written as a filmstrip.
pub(super) fn chart_reform_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::market::{Candle, LiveEvent};
    use ui::chart::{model::Drawing, model_state::ChartModel};

    let instrument = app.shared().model().settings.watchlist[0].clone();
    let spec = crate::api::chart_spec(&instrument);
    let (mut market, _) = live_market(&spec);
    let minute = market.current().interval();
    let five = spec
        .intervals
        .iter()
        .copied()
        .find(|interval| interval.secs == 300)
        .expect("a five-minute interval");
    // The five-minute history is already there, so the switch does not wait.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64());
    let end = (now / 300.0).floor() * 300.0;
    let fives: Vec<Candle> = (0..200)
        .map(|i| {
            let i = f64::from(i);
            let at = |i: f64| 84_000.0 + (i * 0.23).sin() * 520.0 + (i * 0.05).cos() * 260.0;
            let (open, close) = (at(i), at(i + 1.0));
            Candle {
                time: end - 300.0 * (200.0 - i),
                open,
                high: open.max(close) + 60.0 + (i % 4.0) * 15.0,
                low: open.min(close) - 55.0 - (i % 3.0) * 12.0,
                close,
                turnover: Default::default(),
                origin: Default::default(),
            }
        })
        .collect();
    market.select_interval(five);
    let token = market.begin_history();
    market.finish_history(token, fives);
    market.select_interval(minute);
    let price = market.current().live().map_or(84_000.0, |live| live.close);
    market.apply(LiveEvent::Tick { price, time: now * 1000.0 });
    let handle = app.clone();
    let model = cx.update(move |cx| {
        cx.new(move |_| ChartModel::with_market(handle, Some(instrument), spec, market))
    });
    let window = chart_live_window(cx, app, 980.0, 640.0, model.clone());
    cx.update(|cx| ui::theme::apply(app, true, cx));
    assert!(chart_settle(cx, window, 400));
    let level = cx.update(|cx| model.read(cx).frame.get()).map(|f| f.axis.price(0.5));
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            model.analysis_mut().drawings =
                vec![Drawing::Level { id: "level".to_owned(), price: level.unwrap_or(price) }];
            cx.notify();
        });
    });
    assert!(chart_settle(cx, window, 400));

    for (name, secs, mode) in [
        ("candle", five.secs, ui::prefs::Mode::Candle),
        ("line", minute.secs, ui::prefs::Mode::Line),
    ] {
        // Both intervals in the mode under test, settled.
        for interval in [minute.secs, five.secs, minute.secs, five.secs] {
            cx.update(|cx| {
                model.update(cx, |model, cx| {
                    model.select_interval(interval, cx);
                    model.set_mode(mode, cx);
                })
            });
            assert!(chart_settle(cx, window, 400));
        }
        if secs == five.secs {
            cx.update(|cx| model.update(cx, |model, cx| model.select_interval(minute.secs, cx)));
            assert!(chart_settle(cx, window, 400));
        }
        let before = cx.update(|cx| model.read(cx).frame.get()).expect("a painted frame");
        render_png(cx, window, &format!("chart-reform-{name}-000"));
        cx.update(|cx| model.update(cx, |model, cx| model.select_interval(secs, cx)));
        let mut ranges = Vec::new();
        for frame in 1..=40 {
            assert!(chart_frame(cx, window) >= 1, "a re-form asks for frame {frame}");
            cx.run_until_parked();
            let drawn = cx.update(|cx| model.read(cx).frame.get()).expect("a painted frame");
            if frame <= 3 {
                assert!(drawn.settled < 0.05, "the drawings step aside");
            }
            ranges.push(drawn.axis.limits());
            if [2, 5, 8, 12, 16, 22, 30].contains(&frame) {
                render_png(cx, window, &format!("chart-reform-{name}-{:03}", frame * 16));
            }
        }
        assert!(chart_settle(cx, window, 400), "the re-form settles");
        assert_eq!(chart_frame(cx, window), 0, "and then asks for nothing");
        let after = cx.update(|cx| model.read(cx).frame.get()).expect("a painted frame");
        assert_eq!(after.settled, 1.0, "the drawings come back");
        let (a, b) = (before.axis.limits(), after.axis.limits());
        let hull = (a.0.min(b.0), a.1.max(b.1));
        for (lo, hi) in ranges {
            assert!(lo >= hull.0 - 1e-6 && hi <= hull.1 + 1e-6, "the axis stays between ranges");
        }
        render_png(cx, window, &format!("chart-reform-{name}-end"));
    }
    cx.update(|cx| ui::theme::apply(app, false, cx));
}
