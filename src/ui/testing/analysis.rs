//! Drawing, tool selection and indicator menus.
use super::*;

pub(super) fn overlay_sample(cx: &mut HeadlessAppContext, app: &App) {
    use ui::chart::{
        geometry::Frame,
        market::Market,
        model::{Anchor, Drawing},
        model_state::ChartModel,
        overlay::Overlay,
    };

    let instrument = app.shared().model().settings.watchlist[0].clone();
    let spec = crate::api::chart_spec(&instrument);
    let interval = spec.intervals[0];
    let step = f64::from(interval.secs);
    let start = 1_700_000_000.;
    let candles: Vec<_> = (0..100)
        .map(|i| {
            let close = 100. + (f64::from(i) / 7.).sin() * 8. + f64::from(i) * 0.1;
            crate::market::Candle {
                time: start + f64::from(i) * step,
                open: close - 1.,
                high: close + 2.,
                low: close - 2.,
                close,
                turnover: Default::default(),
                origin: Default::default(),
            }
        })
        .collect();
    let mut market = Market::new(interval);
    let load = market.begin_history();
    market.finish_history(load, candles);
    let frame = Frame {
        left: start + step * 25.,
        right: start + step * 100.,
        axis: ui::chart::scale::PriceAxis::linear(85., 125.),
        plot_x: 20.,
        plot_y: 20.,
        plot_w: 680.,
        plot_h: 360.,
        width: 800.,
        height: 400.,
        now: start + step * 100.,
        candle_width: step,
        hover_x: None,
        scrub: 0.,
        line_mode: 0.,
        spacing: 0.,
        hover: None,
        settled: 1.,
    };
    let handle = app.clone();
    let options = cx.update(|cx| {
        let mut options =
            crate::window::window_options(cx, crate::window::Kind::Workspace, "overlay".to_owned());
        options.window_bounds = Some(WindowBounds::Windowed(Bounds {
            origin: Default::default(),
            size: size(px(800.), px(430.)),
        }));
        options
    });
    let window = open_sample(cx, options, move |_, cx| {
        let mut model = ChartModel::with_market(handle.clone(), Some(instrument), spec, market);
        model.frame.set(Some(frame));
        let a = Anchor { time: start + step * 38., price: 95. };
        let b = Anchor { time: start + step * 56., price: 115. };
        let analysis = model.analysis_mut();
        analysis.drawings = vec![
            Drawing::Level { id: "level".into(), price: 104. },
            Drawing::Trend { id: "trend".into(), a, b },
            Drawing::Fib {
                id: "fib".into(),
                a: Anchor { time: start + step * 60., price: 98. },
                b: Anchor { time: start + step * 80., price: 120. },
            },
            Drawing::Measure {
                id: "measure".into(),
                a: Anchor { time: start + step * 30., price: 90. },
                b: Anchor { time: start + step * 45., price: 100. },
            },
        ];
        analysis.selected = Some("trend".into());
        analysis.set_indicator("ma1", Some(true), None);
        analysis.set_indicator("boll", Some(true), None);
        analysis.pointer_move(
            ui::chart::geometry::Point { x: 500., y: 150. },
            Some(&frame),
            step,
            false,
        );
        let model = cx.new(|_| model);
        let overlay = cx.new(|cx| Overlay::new(model, cx));
        backdrop(overlay, &handle, cx)
    })
    .0;
    for (name, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render_png(cx, window, &format!("overlay-{name}"));
    }
}

/// The analysis toolbar over the chart: nothing drawn, drawings with an undo
/// step, a tool pressed, and the indicators menu open. Both themes, the menu
/// also in Japanese.
pub(super) fn chart_toolbar_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::ui::chart::{
        ChartView,
        analysis::Tool,
        market::Market,
        model::{Anchor, Drawing, DrawingKind},
        model_state::ChartModel,
    };

    let options = cx.update(|cx| {
        crate::window::window_options(cx, crate::window::Kind::Workspace, "chart".to_owned())
    });
    let handle = app.clone();
    let instrument = app.shared().model().settings.watchlist[0].clone();
    let spec = crate::api::chart_spec(&instrument);
    let market = Market::new(spec.intervals[0]);
    let model = cx.update(|cx| {
        cx.new(|_| ChartModel::with_market(handle.clone(), Some(instrument), spec, market))
    });
    let chart = model.clone();
    let (window, _) = open_sample(cx, options, move |window, cx| {
        cx.new(|cx| ChartView::with_model(handle, chart, window, cx))
    });
    cx.update_window(window, |_, window, _| {
        assert_eq!(window.viewport_size(), size(px(1200.), px(760.)));
    })
    .unwrap();

    for (theme, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render_png(cx, window, &format!("chart-toolbar-plain-{theme}"));
    }

    // Two drawings, one of them removed again: an eraser and an undo step.
    let drawings = vec![
        Drawing::Level { id: "level".to_owned(), price: 100.0 },
        Drawing::Trend {
            id: "trend".to_owned(),
            a: Anchor { time: 1_000.0, price: 98.0 },
            b: Anchor { time: 1_300.0, price: 104.0 },
        },
    ];
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            let analysis = model.analysis_mut();
            analysis.drawings = drawings;
            analysis.selected = Some("level".to_owned());
            analysis.remove_selected();
            cx.notify();
        });
    });
    for (theme, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render_png(cx, window, &format!("chart-toolbar-drawings-{theme}"));
    }

    // A drawing tool pressed, and an indicator on so the menu trigger lifts.
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            let analysis = model.analysis_mut();
            analysis.set_tool(Tool::Drawing(DrawingKind::Trend));
            analysis.set_indicator("ma1", Some(true), Some(7));
            analysis.take_changed();
            analysis.take_persist();
            cx.notify();
        });
    });
    for (theme, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render_png(cx, window, &format!("chart-toolbar-tool-{theme}"));
    }

    // The trigger opens the menu.
    cx.update_window(window, |_, window, cx| {
        assert!(window.try_find("chart-indicator-menu").is_none());
        window.click("chart-indicators-button", cx);
    })
    .unwrap();
    cx.run_until_parked();
    for (theme, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render_png(cx, window, &format!("chart-toolbar-menu-{theme}"));
    }
    cx.update_window(window, |_, window, _| {
        assert!(window.try_find("chart-indicator-menu").is_some(), "the menu opens");
    })
    .unwrap();
    cx.update(|_| crate::i18n::set(crate::i18n::Locale::Ja));
    app.notify(crate::app::Topic::Locale);
    cx.run_until_parked();
    for (theme, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render_png(cx, window, &format!("chart-toolbar-menu-ja-{theme}"));
    }
    cx.update(|_| crate::i18n::set(crate::i18n::Locale::En));
    app.notify(crate::app::Topic::Locale);

    // A tool in the pill reaches the model, and the click away closes the menu.
    cx.update_window(window, |_, window, cx| window.click(("chart-tool", 4usize), cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| model.read(cx).analysis().tool), Tool::Drawing(DrawingKind::Measure));
    cx.update_window(window, |_, window, _| {
        assert!(window.try_find("chart-indicator-menu").is_none(), "a click away closes the menu");
    })
    .unwrap();
}
