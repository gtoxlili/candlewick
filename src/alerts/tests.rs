use gpui_kit::TestAppContext;

use super::*;
use crate::{
    api,
    app::Topic,
    market::{self, ProviderId},
    model::{Settings, Status},
};

fn app(cx: &TestAppContext, dir: &Path, settings: Settings) -> App {
    let (shared, _) = Shared::new(
        settings,
        dir.join("settings.json"),
        Default::default(),
        dir.join("credentials.json"),
    );
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    cx.update(|cx| {
        let app = App::new(cx, runtime.handle().clone(), shared);
        init(&app, cx);
        crate::window::init(&app, cx);
        app
    })
}

fn btc() -> Instrument {
    Settings::default().watchlist.remove(0)
}

fn quote(app: &App, instrument: &Instrument, last: f64, source_time: Option<f64>) {
    market::record_live_quotes(
        app,
        instrument.provider,
        std::time::Instant::now(),
        [(instrument.id(), Quote { last, ..Quote::default() }, source_time)],
    );
}

#[test]
fn direction_is_fixed_at_creation_and_recomputed_on_rearm() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let instrument = btc();
    market::set_status(&app, instrument.provider, Status::Live);
    assert!(matches!(api::create_alert(&app, instrument.clone(), 95., None), Err(Error::NoQuote)));
    quote(&app, &instrument, 100., None);
    assert!(matches!(
        api::create_alert(&app, instrument.clone(), 100., None),
        Err(Error::EqualPrice)
    ));
    let mut changes = app.subscribe(Topic::Alerts);
    let below = api::create_alert(&app, instrument.clone(), 95., None).unwrap();
    let above = api::create_alert(&app, instrument.clone(), 105., None).unwrap();
    assert_eq!(below.direction, Direction::Below);
    assert_eq!(above.direction, Direction::Above);
    assert!(changes.has_changed().unwrap());
    assert!(api::get_instrument_alerts(&app, "binance:ETHUSDT").unwrap().is_empty());
    assert_eq!(api::get_instrument_alerts(&app, &instrument.id()).unwrap(), [below, above.clone()]);

    quote(&app, &instrument, 105., None);
    assert!(matches!(api::rearm_alert(&app, &above.id, None), Err(Error::EqualPrice)));
    market::set_status(&app, instrument.provider, Status::Retrying { retry_in_secs: 1 });
    market::set_status(&app, instrument.provider, Status::Live);
    assert!(matches!(api::rearm_alert(&app, &above.id, None), Err(Error::NoQuote)));
    quote(&app, &instrument, 110., None);
    changes.borrow_and_update();
    let rearmed = api::rearm_alert(&app, &above.id, None).unwrap();
    assert!(changes.has_changed().unwrap());
    assert_eq!(rearmed.direction, Direction::Below);
    assert_eq!(rearmed.triggered, None);
    quote(&app, &instrument, 105., None);
    assert_eq!(api::get_alerts(&app).unwrap()[1].triggered.unwrap().price, 105.);
}

#[test]
fn crossing_persists_and_posts_once_then_drops_the_alert_only_subscription() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let running = app(&cx, dir.path(), Settings { watchlist: vec![], ..Default::default() });
    let instrument = btc();
    let holding = api::create_manual_holding(
        &running,
        crate::manual::Input {
            instrument: instrument.clone(),
            platform: "Cold wallet".into(),
            amount: 1.,
            cost: None,
        },
    )
    .unwrap();
    market::set_status(&running, instrument.provider, Status::Live);
    quote(&running, &instrument, 89_000., None);
    let alert = api::create_alert(&running, instrument.clone(), 90_000., None).unwrap();
    api::remove_manual_holding(&running, &holding.id).unwrap();

    let control = running.shared().control.subscribe();
    assert_eq!(control.borrow().symbols[&ProviderId::Binance], ["BTCUSDT"]);
    let (_, reloaded_control) = Shared::new(
        api::get_settings(&running),
        dir.path().join("settings.json"),
        Default::default(),
        dir.path().join("credentials.json"),
    );
    assert_eq!(reloaded_control.borrow().symbols[&ProviderId::Binance], ["BTCUSDT"]);

    let changes = running.subscribe(Topic::Alerts);
    quote(&running, &instrument, 89_999., None);
    assert!(!changes.has_changed().unwrap());
    let source_time = 1_793_952_000_000.;
    let before = crate::portfolio::now_ms();
    quote(&running, &instrument, 90_000., Some(source_time));
    assert!(changes.has_changed().unwrap());
    assert!(!control.borrow().symbols.contains_key(&ProviderId::Binance));
    assert_eq!(api::known_instrument(&running, &instrument.id()).unwrap(), instrument);
    assert!(matches!(api::rearm_alert(&running, &alert.id, None), Err(Error::NoQuote)));

    let fired = api::get_alerts(&running).unwrap().remove(0);
    let trigger = fired.triggered.unwrap();
    assert_eq!(trigger.price, 90_000.);
    assert_eq!(trigger.source_time, Some(source_time));
    assert!((before..=crate::portfolio::now_ms()).contains(&trigger.fired_at));

    // Even after the watchlist resumes supplying quotes, the fired alert stays silent.
    api::save_settings(&running, Settings::default()).unwrap();
    quote(&running, &instrument, 88_000., None);
    quote(&running, &instrument, 91_000., None);
    cx.run_until_parked();
    let notifications = cx.shown_system_notifications();
    assert_eq!(notifications.len(), 1);
    assert_eq!(notifications[0].tag.as_ref(), format!("alert/{}", alert.id));
    assert!(notifications[0].title.contains("BTC/USDT"));
    assert!(notifications[0].body.contains("90,000.00"));

    let reloaded = app(&cx, dir.path(), Settings { watchlist: vec![], ..Default::default() });
    assert_eq!(api::get_alerts(&reloaded).unwrap(), [fired]);
    assert!(!reloaded.shared().control.borrow().symbols.contains_key(&ProviderId::Binance));
    let removed = reloaded.subscribe(Topic::Alerts);
    api::remove_alert(&reloaded, &alert.id).unwrap();
    assert!(removed.has_changed().unwrap());
    assert!(api::get_alerts(&reloaded).unwrap().is_empty());
}

#[test]
fn stale_and_paused_quotes_cannot_trigger_or_replay_on_recovery() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let instrument = btc();
    let provider = instrument.provider;
    market::set_status(&app, provider, Status::Live);
    quote(&app, &instrument, 100., None);
    api::create_alert(&app, instrument.clone(), 105., None).unwrap();

    market::set_status(&app, provider, Status::Retrying { retry_in_secs: 1 });
    quote(&app, &instrument, 105., None);
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_none());

    market::set_status(&app, provider, Status::Live);
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_none());
    // A pause can reach feed control before the provider updates its status.
    app.shared().set_paused(1, true);
    quote(&app, &instrument, 106., None);
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_none());
    assert!(matches!(api::create_alert(&app, instrument.clone(), 110., None), Err(Error::NoQuote)));

    market::set_status(&app, provider, Status::Paused);
    app.shared().set_paused(1, false);
    quote(&app, &instrument, 107., None);
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_none());
    cx.run_until_parked();
    assert!(cx.shown_system_notifications().is_empty());

    market::set_status(&app, provider, Status::Live);
    // Respect the explicit freshness flag even if the provider says it is live.
    app.shared().model().feeds.get_mut(&provider).unwrap().stale = true;
    quote(&app, &instrument, 107., None);
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_none());
    app.shared().model().feeds.get_mut(&provider).unwrap().stale = false;
    quote(&app, &instrument, 107., None);
    assert_eq!(api::get_alerts(&app).unwrap()[0].triggered.unwrap().price, 107.);
}

#[test]
fn unreadable_alert_file_is_reported_and_preserved() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts.json");
    fs::write(&path, b"{damaged alerts").unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let instrument = btc();
    market::set_status(&app, instrument.provider, Status::Live);
    quote(&app, &instrument, 90., None);
    assert!(matches!(api::get_alerts(&app), Err(Error::Unavailable(_))));
    assert!(matches!(api::create_alert(&app, instrument, 100., None), Err(Error::Unavailable(_))));
    assert!(matches!(api::remove_alert(&app, "unknown"), Err(Error::Unavailable(_))));
    assert!(matches!(api::rearm_alert(&app, "unknown", None), Err(Error::Unavailable(_))));
    assert_eq!(fs::read(path).unwrap(), b"{damaged alerts");
}

// The product limit counts every alert, including multiple targets on one instrument.
#[test]
fn accepts_one_hundred_alerts_and_refuses_the_next() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let instrument = btc();
    market::set_status(&app, instrument.provider, Status::Live);
    quote(&app, &instrument, 90., None);
    for i in 0..100 {
        api::create_alert(&app, instrument.clone(), 100. + f64::from(i), None).unwrap();
    }
    let path = path(app.shared());
    let before = fs::read(&path).unwrap();
    assert!(matches!(api::create_alert(&app, instrument, 200., None), Err(Error::Limit)));
    assert_eq!(api::get_alerts(&app).unwrap().len(), 100);
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn failed_trigger_write_keeps_the_alert_armed_and_silent_until_retry() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let instrument = btc();
    market::set_status(&app, instrument.provider, Status::Live);
    quote(&app, &instrument, 90., None);
    let alert = api::create_alert(&app, instrument.clone(), 100., None).unwrap();
    let path = path(app.shared());
    let before = fs::read(&path).unwrap();
    let blocked = path.with_extension("json.tmp");
    fs::create_dir(&blocked).unwrap();
    let changes = app.subscribe(Topic::Alerts);
    quote(&app, &instrument, 100., None);
    cx.run_until_parked();
    assert!(cx.shown_system_notifications().is_empty());
    assert!(!changes.has_changed().unwrap());
    assert_eq!(api::get_alerts(&app).unwrap(), [alert]);
    assert_eq!(fs::read(path).unwrap(), before);

    fs::remove_dir(blocked).unwrap();
    quote(&app, &instrument, 100., None);
    cx.run_until_parked();
    assert!(changes.has_changed().unwrap());
    assert_eq!(cx.shown_system_notifications().len(), 1);
}

// contract: an instrument peeked in a chart has no shared quote yet; the
// chart's own live price sets the direction, and nothing else stands in.
#[test]
fn a_charts_live_price_sets_the_direction_without_a_shared_quote() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let instrument = btc();
    assert!(matches!(
        api::create_alert(&app, instrument.clone(), 95., Some(f64::NAN)),
        Err(Error::NoQuote)
    ));
    let alert = api::create_alert(&app, instrument, 95., Some(100.)).unwrap();
    assert_eq!(alert.direction, Direction::Below);
}
