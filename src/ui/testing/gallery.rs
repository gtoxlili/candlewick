//! Workspace, navigation and preferences across system appearances and languages.
use super::*;

use super::{
    accounts::{asset_overview_samples, holdings_samples, longbridge_samples},
    analysis::{chart_toolbar_samples, overlay_sample},
    live::{chart_live_samples, chart_reform_samples},
    panels::{panels_samples, stock_book_samples},
};
struct Gallery {
    app: App,
}
impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(&self.app, cx);
        div()
            .size_full()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .text_color(p.foreground)
            .child(widgets::pill_tabs(
                "tabs",
                [SharedString::from("Day"), SharedString::from("Week")],
                0,
                |_, _, _| {},
            ))
            .child(widgets::panel(
                div()
                    .p_4()
                    .flex()
                    .gap_3()
                    .child(div().text_color(p.up).child("+1.23%"))
                    .child(div().text_color(p.down).child("−1.23%"))
                    .child(div().text_color(p.muted).child("0.00%")),
                p,
            ))
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(widgets::status_dot(widgets::Status::Live, p))
                    .child(widgets::status_dot(widgets::Status::Busy, p))
                    .child(widgets::status_dot(widgets::Status::Error, p))
                    .child(widgets::status_dot(widgets::Status::Stale, p)),
            )
    }
}

pub fn run() {
    let (_runtime, mut cx, app) = fixture();
    {
        let mut model = app.shared().model();
        for (id, last, open) in [
            ("binance:BTCUSDT", 84_049.95, 83_025.45),
            ("binance:ETHUSDT", 3_182.41, 3_229.80),
            ("binance:SOLUSDT", 142.37, 139.92),
        ] {
            let quote = crate::model::Quote { last, open, ..Default::default() };
            crate::market::record_quote(&mut model, id.to_owned(), quote, None);
        }
        model.feeds.entry(crate::market::ProviderId::Binance).or_default().status =
            crate::model::Status::Live;
    }
    overlay_sample(&mut cx, &app);
    let mut windows = Vec::new();
    for (kind, width, height) in [
        ("chart", 1200., 760.),
        ("chart-narrow", 880., 560.),
        ("holdings", 1200., 760.),
        ("widgets", 460., 640.),
    ] {
        let handle = app.clone();
        let options = cx.update(|cx| {
            if kind == "widgets" {
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Default::default(),
                        size: size(px(width), px(height)),
                    })),
                    ..Default::default()
                }
            } else if kind == "chart-narrow" {
                let mut options = crate::window::window_options(
                    cx,
                    crate::window::Kind::Workspace,
                    kind.to_owned(),
                );
                options.window_bounds = Some(WindowBounds::Windowed(Bounds {
                    origin: Default::default(),
                    size: size(px(width), px(height)),
                }));
                options
            } else {
                crate::window::window_options(cx, crate::window::Kind::Workspace, kind.to_owned())
            }
        });
        let window = match kind {
            "chart" | "chart-narrow" => {
                open_sample(&mut cx, options, move |window, cx| {
                    let instrument = handle.shared().model().settings.watchlist[0].clone();
                    let spec = crate::api::chart_spec(&instrument);
                    let mut market = ui::chart::market::Market::new(spec.intervals[0]);
                    market.apply(crate::market::LiveEvent::Stats {
                        stats: crate::market::Stats {
                            last: 84_049.95,
                            high: Some(85_000.),
                            low: Some(82_000.),
                            volume: Some(12_345.6),
                            turnover: Some(987_654_321.),
                            source_time: None,
                            change: Some(1_024.5),
                            change_pct: Some(1.23),
                            intraday: false,
                            onchain: None,
                        },
                    });
                    market.apply(crate::market::LiveEvent::Book {
                        books: vec![crate::market::Book {
                            bids: (1..=4)
                                .map(|i| crate::market::Level {
                                    price: 84_049. - f64::from(i),
                                    qty: 12. * f64::from(i),
                                })
                                .collect(),
                            asks: (1..=4)
                                .map(|i| crate::market::Level {
                                    price: 84_050. + f64::from(i),
                                    qty: 9. * f64::from(i),
                                })
                                .collect(),
                        }]
                        .into(),
                    });
                    let model = cx.new(|_| {
                        ui::chart::model_state::ChartModel::with_market(
                            handle.clone(),
                            Some(instrument),
                            spec,
                            market,
                        )
                    });
                    model.update(cx, |model, cx| {
                        model.set_visible_stats(
                            Some(ui::chart::market::VisibleStats {
                                live: true,
                                span: 3600.,
                                from: 0.,
                                to: 0.,
                                change_pct: 1.23,
                                amplitude_pct: 3.68,
                            }),
                            cx,
                        );
                    });
                    let view = cx.new(|cx| {
                        ui::workspace::Workspace::with_chart(handle.clone(), model, window, cx)
                    });
                    backdrop(view, &handle, cx)
                })
                .0
            }
            "holdings" => {
                open_sample(&mut cx, options, move |window, cx| {
                    let view = cx.new(|cx| {
                        ui::workspace::Workspace::new(
                            handle.clone(),
                            crate::window::Route::Portfolio,
                            window,
                            cx,
                        )
                    });
                    backdrop(view, &handle, cx)
                })
                .0
            }
            _ => {
                open_sample(&mut cx, options, move |_, cx| {
                    let view = cx.new(|_| Gallery { app: handle.clone() });
                    backdrop(view, &handle, cx)
                })
                .0
            }
        };
        cx.update_window(window, |_, window, _| {
            assert_eq!(window.viewport_size(), size(px(width), px(height)));
        })
        .unwrap();
        windows.push((kind, window));
    }
    chart_toolbar_samples(&mut cx, &app);

    let original = crate::api::get_settings(&app);
    let error = ui::settings::parts::update_settings(&app, |settings| {
        settings.watchlist.push(settings.watchlist[0].clone());
    });
    assert!(error.is_err(), "duplicate watchlist entries must be rejected");
    assert_eq!(crate::api::get_settings(&app), original);

    ui::settings::samples::pages(&mut cx, &app, &render_png);
    crate::i18n::set(crate::i18n::Locale::En);
    app.notify(crate::app::Topic::Locale);
    cx.run_until_parked();
    for (name, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(&app, dark, cx));
        for (kind, window) in &windows {
            render_png(&mut cx, *window, &format!("{kind}-{name}"));
        }
    }
    let locale = crate::i18n::current();
    let chart_windows: Vec<_> = windows
        .iter()
        .filter(|(kind, _)| kind.starts_with("chart"))
        .map(|(kind, window)| (*kind, *window))
        .collect();
    for (tag, locale) in [("ja", crate::i18n::Locale::Ja), ("zh", crate::i18n::Locale::ZhCn)] {
        crate::i18n::set(locale);
        app.notify(crate::app::Topic::Locale);
        cx.run_until_parked();
        for (name, dark) in [("light", false), ("dark", true)] {
            cx.update(|cx| ui::theme::apply(&app, dark, cx));
            for (kind, window) in &chart_windows {
                render_png(&mut cx, *window, &format!("{kind}-{tag}-{name}"));
            }
        }
    }
    crate::i18n::set(locale);
    holdings_samples(&mut cx, &app);
    longbridge_samples(&mut cx, &app);
    keys_samples(&mut cx, &app);
    crate::ui::settings::settings_samples(&mut cx, &app, &render_png);
    panels_samples(&mut cx, &app);
    stock_book_samples(&mut cx, &app);
    collapsed_sidebar_sample(&mut cx, &app, &windows);
    chart_live_samples(&mut cx, &app);
    chart_reform_samples(&mut cx, &app);
    ui::settings::display_samples(&mut cx, &app, &render_png);
    palette_sample(&mut cx, &app, &windows);
    asset_overview_samples(&mut cx, &app);
    app.shared().model().settings.color_scheme = ColorScheme::RedUp;
    app.notify(crate::app::Topic::Settings);
    cx.run_until_parked();
    let active = Palette::new(true, ColorScheme::RedUp);
    cx.update(|cx| {
        assert_eq!(gpui_kit::component::Theme::global(cx).colors.chart_bullish, active.up)
    });
    let normal = Palette::new(false, ColorScheme::GreenUp);
    let reversed = Palette::new(false, ColorScheme::RedUp);
    assert_eq!(normal.up, reversed.down);
    assert_eq!(normal.down, reversed.up);
}

/// Collapsing the workspace sidebar keeps the toggle button clear of the
/// navigation arrows in the title bar.
fn collapsed_sidebar_sample(
    cx: &mut HeadlessAppContext,
    app: &App,
    windows: &[(&str, AnyWindowHandle)],
) {
    let workspace = windows.iter().find(|(kind, _)| *kind == "chart").unwrap().1;
    let bounds = |cx: &mut HeadlessAppContext| {
        cx.update_window(workspace, |_, window, cx| {
            window.render_frame(cx);
            let toggle = window.find("toggle-sidebar").bounds();
            let back = window.find("nav-back").bounds();
            (toggle, back)
        })
        .unwrap()
    };
    let (open_toggle, open_back) = bounds(cx);
    assert!(
        open_toggle.right() < open_back.left(),
        "open sidebar title bar buttons must not overlap: toggle={open_toggle:?} back={open_back:?}"
    );
    cx.update_window(workspace, |_, window, cx| window.click("toggle-sidebar", cx)).unwrap();
    cx.run_until_parked();
    let (closed_toggle, closed_back) = bounds(cx);
    assert!(
        (f32::from(closed_toggle.origin.x) - f32::from(open_toggle.origin.x)).abs() < 1.0,
        "sidebar toggle stays anchored: open={open_toggle:?} closed={closed_toggle:?}"
    );
    assert!(
        closed_toggle.right() < closed_back.left(),
        "collapsed sidebar title bar buttons must not overlap: toggle={closed_toggle:?} back={closed_back:?}"
    );
    for (name, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render_png(cx, workspace, &format!("workspace-collapsed-{name}"));
    }
    // Restore the open sidebar for subsequent samples on this window.
    cx.update_window(workspace, |_, window, cx| window.click("toggle-sidebar", cx)).unwrap();
    cx.run_until_parked();
}

/// The search palette over a workspace, empty and with a query.
fn palette_sample(cx: &mut HeadlessAppContext, app: &App, windows: &[(&str, AnyWindowHandle)]) {
    let workspace = windows.iter().find(|(kind, _)| *kind == "chart").unwrap().1;
    // A still frame shows the dialog where its entrance ends.
    use crate::ui::theme::DisplayOptions;
    let previous = cx.update(|cx| DisplayOptions::current(cx));
    let still = DisplayOptions { reduce_motion: true, ..previous };
    cx.update(|cx| still.install(app, cx));
    // Show a saved inverse quote alongside the native markets without
    // contacting any exchange from the headless renderer.
    let inverse = crate::market::ProviderId::Binance.provider().bare("~BTC-ETH").unwrap();
    {
        let mut model = app.shared().model();
        model.settings.watchlist.push(inverse.clone());
        model.quotes.insert(
            inverse.id(),
            crate::model::Quote { last: 26.395, open: 25.69, ..Default::default() },
        );
    }
    let options = |cx: &mut gpui_kit::App| {
        crate::window::window_options(cx, crate::window::Kind::Search, String::new())
    };
    let handle = app.clone();
    let bare_options = cx.update(options);
    let (bare_search, _) = open_sample(cx, bare_options, move |window, cx| {
        cx.new(|cx| ui::workspace::palette::SearchWindow::new(handle, window, cx))
    });
    let handle = app.clone();
    let search_options = cx.update(options);
    let (search, _) = open_sample(cx, search_options, move |window, cx| {
        let view =
            cx.new(|cx| ui::workspace::palette::SearchWindow::new(handle.clone(), window, cx));
        backdrop(view, &handle, cx)
    });
    cx.run_until_parked();
    for (name, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        // Test both compositing modes on every platform. The bare render
        // starts from black. A light translucent root must transmit some
        // of that black, and the fallback must be opaque.
        for solid in [true, false] {
            cx.update(|cx| DisplayOptions { solid, ..still }.install(app, cx));
            cx.update_window(bare_search, |_, window, cx| window.render_frame(cx)).unwrap();
            let bare = cx.capture_screenshot(bare_search).expect("offscreen renderer");
            let glass_edge = bare.get_pixel(bare.width() / 2, 1);
            let command_area = bare.get_pixel(bare.width() / 2, bare.height() * 3 / 4);
            assert_eq!(command_area, glass_edge, "search ({name}, solid={solid}) command surface");
            if !dark {
                assert!(
                    if solid { command_area[0] > 236 } else { command_area[0] < 210 },
                    "search light {command_area:?}, solid={solid}"
                );
            }
        }
        cx.update(|cx| still.install(app, cx));
        render_png(cx, search, &format!("search-{name}"));
    }
    let original = crate::i18n::current();
    for (tag, locale) in [("zh-CN", crate::i18n::Locale::ZhCn), ("ja", crate::i18n::Locale::Ja)] {
        ui::settings::samples::locale(cx, app, locale);
        ui::settings::samples::themes(cx, app, search, &format!("search-{tag}"), &render_png);
    }
    ui::settings::samples::locale(cx, app, original);
    {
        let mut model = app.shared().model();
        assert_eq!(model.settings.watchlist.pop(), Some(inverse.clone()));
        model.quotes.remove(&inverse.id());
    }
    cx.update_window(bare_search, |_, window, _| window.remove_window()).unwrap();
    cx.update_window(search, |_, window, _| window.remove_window()).unwrap();
    let btc = app.shared().model().settings.watchlist[0].clone();
    crate::api::create_alert(app, btc.clone(), 90_000., None).expect("an alert above the price");
    let below = crate::api::create_alert(app, btc, 80_000., None).expect("an alert below");
    crate::api::remove_alert(app, &below.id).unwrap();
    cx.update_window(workspace, |_, window, cx| window.click("chart-alerts-trigger", cx)).unwrap();
    cx.run_until_parked();
    for (name, dark) in [("light", false), ("dark", true)] {
        cx.update(|cx| ui::theme::apply(app, dark, cx));
        render_png(cx, workspace, &format!("alerts-{name}"));
    }
    cx.update(|cx| previous.install(app, cx));
    cx.run_until_parked();
}

fn keys_samples(cx: &mut HeadlessAppContext, app: &App) {
    use crate::{
        credentials::ApiKey,
        i18n::{self, Locale},
        market::ProviderId,
        ui::settings::{Page, samples},
    };

    let original = i18n::current();
    let (window, view) = samples::open(cx, app, 680., 480.);
    samples::navigate(cx, window, &view, Page::Accounts);
    let section = cx.update(|cx| view.read(cx).keys());
    let states = [
        ("none", None, false, false),
        ("editing", Some(ProviderId::Okx), false, false),
        ("saving", Some(ProviderId::Okx), true, false),
        ("error", Some(ProviderId::Bybit), false, true),
        ("saved", None, false, false),
    ];
    for (state, editing, busy, error) in states {
        if state == "saved" {
            app.shared().credentials().exchanges.insert(
                ProviderId::Binance,
                ApiKey {
                    key: "aV3ryLongSavedKey123456".into(),
                    secret: "fixture-secret".into(),
                    passphrase: None,
                },
            );
            app.notify(crate::app::Topic::Settings);
            cx.run_until_parked();
        }
        for (tag, language) in [("en", Locale::En), ("zh-CN", Locale::ZhCn), ("ja", Locale::Ja)] {
            samples::locale(cx, app, language);
            cx.update_window(window, |_, window, cx| {
                section.update(cx, |section, cx| {
                    let problem = error.then(|| SharedString::from(t!("error.noReadPermission")));
                    section.testing_state(editing, busy, problem, window, cx);
                });
            })
            .unwrap();
            let name = format!("settings-accounts-{state}-{tag}");
            samples::themes(cx, app, window, &name, &render_png);
        }
    }
    app.shared().credentials().exchanges.clear();
    app.notify(crate::app::Topic::Settings);
    samples::locale(cx, app, original);
    cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
}
