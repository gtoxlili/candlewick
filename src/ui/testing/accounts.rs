//! Wallet, asset audit and Longbridge access states.
use super::*;

struct SectionStage {
    section: Entity<ui::settings::LongbridgeSection>,
}
impl Render for SectionStage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().px_5().pt_3().flex().flex_col().child(self.section.clone())
    }
}

/// The holdings window over a realistic portfolio: both window sizes, both
/// themes, and every language at the sizes its strings must fit.
pub(super) fn holdings_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::i18n::Locale;

    {
        let mut model = app.shared().model();
        model.accounts = crate::ui::holdings::fixtures::accounts();
    }
    app.notify(crate::app::Topic::Portfolio);
    cx.run_until_parked();

    let mut sample_windows = Vec::new();
    for (width, height) in [(980., 640.), (800., 500.)] {
        let options = cx.update(|cx| {
            let mut options = crate::window::window_options(
                cx,
                crate::window::Kind::Workspace,
                "holdings".to_owned(),
            );
            options.window_bounds = Some(WindowBounds::Windowed(Bounds {
                origin: Default::default(),
                size: size(px(width), px(height)),
            }));
            options
        });
        let handle = app.clone();
        let window = open_sample(cx, options, move |window, cx| {
            let view = cx.new(|cx| ui::holdings::HoldingsView::new(handle.clone(), window, cx));
            backdrop(view, &handle, cx)
        })
        .0;
        sample_windows.push((width, window));
    }

    for (tag, locale) in [("en", Locale::En), ("zh", Locale::ZhCn), ("ja", Locale::Ja)] {
        cx.update(|_| crate::i18n::set(locale));
        app.notify(crate::app::Topic::Locale);
        cx.run_until_parked();
        for (name, dark) in [("light", false), ("dark", true)] {
            cx.update(|cx| ui::theme::apply(app, dark, cx));
            for (width, window) in &sample_windows {
                render_png(cx, *window, &format!("holdings-{width:.0}-{name}-{tag}"));
            }
        }
    }
    cx.update(|_| crate::i18n::set(Locale::En));
    app.notify(crate::app::Topic::Locale);
    cx.run_until_parked();
}

/// What a signed-in Longbridge account may quote.
fn longbridge_account() -> Account {
    Account {
        markets: vec![
            MarketAccess {
                market: "US",
                packages: vec!["LV1 Real-time Quotes".into(), "LV2 Real-time Quotes".into()],
                note: None,
            },
            MarketAccess {
                market: "HK",
                packages: vec!["LV1 Real-time Quotes".into()],
                note: None,
            },
            MarketAccess { market: "CN", packages: Vec::new(), note: None },
        ],
    }
}

fn longbridge_state(state: &str) -> (api::LongbridgeView, bool, Option<SharedString>) {
    let key = Some("LB-8f2c…6d1a".to_owned());
    match state {
        "saved" => {
            (api::LongbridgeView { app_key: key, account: Some(longbridge_account()) }, false, None)
        }
        "checking" => (api::LongbridgeView { app_key: key, account: None }, true, None),
        "error" => (
            api::LongbridgeView { app_key: key, account: None },
            false,
            Some(t!("error.sourceSays", source = "Longbridge", message = "invalid app key").into()),
        ),
        _ => (api::LongbridgeView { app_key: None, account: None }, false, None),
    }
}

/// Longbridge's empty, editing, saved, checking and error states.
pub(super) fn longbridge_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::i18n::Locale;

    let handle = app.clone();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Default::default(),
            size(px(460.), px(440.)),
        ))),
        ..Default::default()
    };
    let (section_window, stage) = open_sample(cx, options, move |window, cx| {
        let section = cx.new(|cx| {
            ui::settings::LongbridgeSection::with_view(
                handle.clone(),
                longbridge_state("empty").0,
                window,
                cx,
            )
        });
        backdrop(cx.new(|_| SectionStage { section }), &handle, cx)
    });
    let section = cx.update(|cx| stage.read(cx).view.read(cx).section.clone());

    let (settings_window, settings) = ui::settings::samples::open(cx, app, 680., 480.);
    ui::settings::samples::navigate(cx, settings_window, &settings, ui::settings::Page::MarketData);
    let settings_section = cx.update(|cx| settings.read(cx).longbridge());

    for (tag, locale) in [("en", Locale::En), ("zh-CN", Locale::ZhCn), ("ja", Locale::Ja)] {
        cx.update(|_| crate::i18n::set(locale));
        app.notify(crate::app::Topic::Locale);
        cx.run_until_parked();
        for state in ["empty", "editing", "saved", "checking", "error"] {
            let (view, checking, error) = longbridge_state(state);
            let (settings_view, settings_checking, settings_error) = longbridge_state(state);
            cx.update(|cx| {
                section.update(cx, |this, cx| this.show(view, checking, error, cx));
                settings_section.update(cx, |this, cx| {
                    this.show(settings_view, settings_checking, settings_error, cx)
                });
                settings.update(cx, |_, cx| cx.notify());
            });
            if state == "editing" {
                for window in [section_window, settings_window] {
                    cx.update_window(window, |_, window, cx| {
                        window.render_frame(cx);
                        window.click(("longbridge", 2usize), cx);
                    })
                    .unwrap();
                }
            }
            for (name, dark) in [("light", false), ("dark", true)] {
                cx.update(|cx| ui::theme::apply(app, dark, cx));
                render_png(cx, section_window, &format!("longbridge-{state}-{name}-{tag}"));
                render_png(
                    cx,
                    settings_window,
                    &format!("settings-longbridge-{state}-{name}-{tag}"),
                );
            }
        }
    }
    cx.update(|_| crate::i18n::set(Locale::En));
    app.notify(crate::app::Topic::Locale);
    cx.run_until_parked();
    for window in [section_window, settings_window] {
        cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
    }
}

/// The asset overview's real render and input boundary. Prepared source samples
/// keep the check offline; no provider workers or production settings are opened.
pub(super) fn asset_overview_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::market::{Candle, FeedState, LiveEvent, ProviderId, Stats};
    use ui::chart::{market::Market, model_state::ChartModel};
    let locale = crate::i18n::current();
    crate::i18n::set(crate::i18n::Locale::ZhCn);
    for (symbol, label) in [("150.110022", "fund"), ("118.AU9999", "gold")] {
        for (width, height) in [(980., 640.), (760., 480.)] {
            let nav = label == "fund";
            let provider = ProviderId::Eastmoney.provider();
            let mut instrument = provider.bare(symbol).unwrap();
            instrument.name = Some(if nav { "易方达消费行业股票" } else { "黄金9999" }.into());
            let spec = provider.chart_spec(&instrument);
            let mut market = Market::new(spec.intervals[0]);
            let last_time = 1_793_894_400.; // 2026-11-06 Shanghai midnight.
            let points = (0..400)
                .map(|index| {
                    let value = if nav { 3.005 } else { 874. };
                    let close = value
                        * (1. - f64::from(399 - index) * 0.0003
                            + ((f64::from(index) / 15.).sin() - (399_f64 / 15.).sin()) * 0.01);
                    Candle {
                        time: last_time - f64::from(399 - index) * 86400.,
                        open: if nav { close } else { close - 2. },
                        high: if nav { close } else { close + 3. },
                        low: if nav { close } else { close - 4. },
                        close,
                        turnover: Default::default(),
                        origin: Default::default(),
                    }
                })
                .collect();
            let load = market.begin_history();
            market.finish_history(load, points);
            let older = market.begin_older().unwrap();
            market.finish_older(older.load, Vec::new());
            market.apply(LiveEvent::Stats {
                stats: Stats {
                    last: if nav { 3.005 } else { 874. },
                    high: (!nav).then_some(874.),
                    low: (!nav).then_some(865.),
                    volume: None,
                    turnover: (!nav).then_some(343430928.),
                    source_time: Some((last_time + if nav { 0. } else { 10. * 3600. }) * 1000.),
                    change: Some(if nav { 0.002 } else { 5.43 }),
                    change_pct: Some(if nav { 0.0666 } else { 0.625 }),
                    intraday: false,
                    onchain: None,
                },
            });
            market.apply(LiveEvent::State { state: FeedState::Live });
            let model = cx.update(|cx| {
                cx.new(|_| ChartModel::with_market(app.clone(), Some(instrument), spec, market))
            });
            cx.update(|cx| model.update(cx, |model, cx| model.select_overview_range(90, cx)));
            let window = chart_live_window(cx, app, width, height, model.clone());
            for (theme, dark) in [("light", false), ("dark", true)] {
                cx.update(|cx| ui::theme::apply(app, dark, cx));
                assert!(chart_settle(cx, window, 400));
                chart_png(cx, window, &format!("overview-{label}-{width}-{theme}"));
                cx.update_window(window, |_, window, _| {
                    assert!(window.try_find("asset-overview").is_some());
                    assert!(window.try_find("chart-indicators-button").is_none());
                    assert!(window.try_find("chart-mode-candle").is_some() != nav);
                })
                .unwrap();
            }
            if width == 980. {
                for (tag, locale) in
                    [("en", crate::i18n::Locale::En), ("ja", crate::i18n::Locale::Ja)]
                {
                    crate::i18n::set(locale);
                    app.notify(crate::app::Topic::Locale);
                    cx.run_until_parked();
                    for (theme, dark) in [("light", false), ("dark", true)] {
                        cx.update(|cx| ui::theme::apply(app, dark, cx));
                        chart_png(cx, window, &format!("overview-{label}-{tag}-{theme}"));
                    }
                }
                crate::i18n::set(crate::i18n::Locale::ZhCn);
                app.notify(crate::app::Topic::Locale);
                cx.run_until_parked();
            }
            // Real keyboard routing cannot enable hidden drawing tools.
            cx.update_window(window, |_, window, cx| window.press("alt-t", cx)).unwrap();
            assert_eq!(
                cx.update(|cx| model.read(cx).analysis().tool),
                ui::chart::analysis::Tool::Cursor
            );
            cx.update(|cx| {
                model.update(cx, |model, cx| {
                    model.select_overview_range(365, cx);
                    assert_eq!(model.overview_days(), Some(365));
                    assert_eq!(model.chart_now(last_time + 4. * 86400.), last_time + 86400.);
                })
            });
            // Verify what the user can see, including both endpoints. The
            // plot also reserves some room after the latest observation.
            assert!(chart_settle(cx, window, 400));
            cx.update(|cx| {
                let chart = model.read(cx);
                let visible = chart.visible_observations(false);
                assert_eq!(visible.first().unwrap().time, last_time - 365. * 86_400.);
                assert_eq!(visible.last().unwrap().time, last_time);
                assert_eq!(visible.len(), 366);
            });
            if !nav {
                cx.update_window(window, |_, window, cx| window.click("chart-mode-candle", cx))
                    .unwrap();
                assert_eq!(cx.update(|cx| model.read(cx).mode()), ui::prefs::Mode::Candle);
                chart_png(cx, window, &format!("overview-gold-{width}-candles"));
            }
            cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
        }
    }
    ui::holdings::fixtures::registered_samples(cx, app, &render_png);
    crate::i18n::set(locale);
}
