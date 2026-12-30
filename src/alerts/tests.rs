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

fn origin(app: &App, p: ProviderId) -> market::Origin {
    market::Origin::begin(p, app.shared().control.borrow().chart_epoch(p))
}

fn quote(app: &App, instrument: &Instrument, last: f64, source_time: Option<f64>) {
    market::record_live_quotes(
        app,
        origin(app, instrument.provider),
        [(instrument.id(), Quote { last, ..Quote::default() }, source_time)],
    );
}

#[test]
fn one_machine_step_from_a_saved_alert_is_still_short_of_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts.json");
    let target: f64 = 1.216532402219974e-10;
    let mut store = Store::default();
    let alert = |direction, id: &str| Alert {
        target,
        direction,
        id: id.to_owned(),
        instrument: btc(),
        triggered: None,
    };
    store
        .commit(&path, vec![alert(Direction::Above, "above"), alert(Direction::Below, "below")])
        .unwrap();
    let reloaded = Store::load(&path);
    let [above, below] = reloaded.all().unwrap() else { panic!() };
    assert_eq!(above.target.to_bits(), target.to_bits());
    assert!(above.reached(target) && below.reached(target));
    assert!(!above.reached(target.next_down()));
    assert!(!below.reached(target.next_up()));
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

#[test]
fn a_pre_sleep_request_cannot_renew_a_stale_quote_or_write_a_trace() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let item = btc();
    let key = item.id();
    market::set_status(&app, item.provider, Status::Live);
    quote(&app, &item, 100., None);
    let started = origin(&app, item.provider);
    let shared = app.shared();
    shared.model().mark_look(crate::portfolio::now_ms() as u64);
    let subscription = app.subscribe(Topic::Quotes);
    app.set_window_count(1);
    // A first unchanged reading is still an observation in an open window.
    quote(&app, &item, 100., None);
    assert!(subscription.has_changed().unwrap());
    assert!(shared.model().tape.since(&key).unwrap().observed);
    let subscribed = market::wanted(&shared.control.borrow(), item.provider);
    shared.set_paused(1, true);
    quote(&app, &item, 103., None);
    shared.set_paused(1, false);
    assert!(subscribed != market::wanted(&shared.control.borrow(), item.provider));
    assert!(!market::record_poll(&app, started, [], vec![(key.clone(), 3)]));
    assert!(shared.model().feeds[&item.provider].failed.is_empty());
    let changed = market::record_live_quotes(
        &app,
        started,
        [(key.clone(), Quote { last: 202., ..Default::default() }, None)],
    );
    assert!(!changed);
    {
        let m = shared.model();
        assert!(m.current_quote(&item, &key).is_none());
        assert_eq!(m.quotes[&key].last, 100.);
        assert_eq!(m.tape.since(&key).unwrap().high.price, 100.);
    }
    quote(&app, &item, 102., None);
    let m = shared.model();
    assert_eq!(m.current_quote(&item, &key).unwrap().last, 102.);
    assert!(m.tape.samples(&key, 0).last().unwrap().gap);
}

#[test]
fn ticker_clock_advances_quietly_and_a_late_message_cannot_fire_an_alert() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let item = btc();
    let key = item.id();
    market::set_status(&app, item.provider, Status::Live);
    let on_tick = |price, time| {
        market::record_live_quotes(
            &app,
            origin(&app, item.provider),
            [(key.clone(), Quote { last: price, ..Default::default() }, Some(time))],
        )
    };
    let time = 1_790_827_843_818.;
    assert!(on_tick(100., time));
    api::create_alert(&app, item.clone(), 105., None).unwrap();
    assert!(!on_tick(100., time + 80.));
    assert!(!on_tick(106., time));
    let value = app.shared().model().quotes[&key];
    assert_eq!((value.last, value.time.source), (100., Some(time + 80.)));
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_none());
    assert!(on_tick(106., time + 80.));
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_some());
}

#[test]
fn a_failed_nav_poll_cannot_stale_a_gold_price_or_disable_its_alert() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let id = ProviderId::Eastmoney;
    let gold = id.provider().bare("118.AU9999").unwrap();
    let nav = id.provider().bare("150.110022").unwrap();
    let app = app(
        &cx,
        dir.path(),
        Settings { watchlist: vec![gold.clone(), nav.clone()], ..Default::default() },
    );
    let record = |item: &Instrument, price| {
        (item.id(), Quote { last: price, ..Default::default() }, Some(1_793_952_000_000.))
    };
    let poll = |quotes, failed| market::record_poll(&app, origin(&app, id), quotes, failed);
    let holding = |item: &Instrument| crate::manual::Holding {
        id: "sample".into(),
        updated: 100.,
        input: crate::manual::Input {
            instrument: item.clone(),
            platform: "sample".into(),
            amount: 100.,
            cost: None,
        },
    };
    poll(vec![record(&gold, 799.), record(&nav, 1.2)], vec![]);
    {
        let mut m = app.shared().model();
        let before = holding(&gold).valued(&m.manual_prices()).1;
        assert_eq!(before.price, Some(799.));
        assert!(before.value.is_none() && before.error.is_some());
        assert!(!before.price_cached && !before.conversion_cached);
        m.exchange_rates.snapshot = Some(crate::currency::Snapshot {
            date: "2026-11-06".into(),
            usd: crate::currency::Rates { cny: 7., hkd: 7.8, jpy: 151. },
        });
    }
    let alert = api::create_alert(&app, gold.clone(), 800., None).unwrap();
    assert!(poll(vec![record(&gold, 801.)], vec![(nav.id(), 5)]));
    assert_eq!(api::get_alerts(&app).unwrap()[0].id, alert.id);
    assert_eq!(api::get_alerts(&app).unwrap()[0].triggered.unwrap().price, 801.);
    {
        let m = app.shared().model();
        assert_eq!(m.feeds[&id].status_for(&gold.id()), Status::Live);
        assert_eq!(
            m.feeds[&id].status_for(&nav.id()),
            Status::Partial { count: 1, retry_in_secs: 5 }
        );
        assert!(m.current_quote(&gold, &gold.id()).is_some());
        assert!(m.current_quote(&nav, &nav.id()).is_none());
        assert!(holding(&nav).valued(&m.manual_prices()).1.stale);
        assert!(!holding(&gold).valued(&m.manual_prices()).1.stale);
    }
    assert!(matches!(api::create_alert(&app, nav.clone(), 1.1, None), Err(Error::NoQuote)));
    assert!(poll(vec![record(&nav, 1.2)], vec![]));
    let m = app.shared().model();
    assert_eq!(m.feeds[&id].summary(), Status::Live);
    assert!(m.current_quote(&nav, &nav.id()).is_some());
    assert!(m.current_quote(&gold, &gold.id()).is_some());
}

#[test]
fn a_stopped_source_cannot_fill_a_new_session_or_fire_an_alert() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let provider = ProviderId::Ths;
    let item = provider.provider().bare("510300.SH").unwrap();
    let app = app(
        &cx,
        dir.path(),
        Settings { ths_enabled: true, watchlist: vec![item.clone()], ..Default::default() },
    );
    let shared = app.shared();
    market::set_status(&app, provider, Status::Live);
    quote(&app, &item, 4., None);
    api::create_alert(&app, item.clone(), 4.1, None).unwrap();
    let key = item.id();
    let old = origin(&app, provider);
    let deliver = |batch| {
        market::record_poll(
            &app,
            batch,
            [(key.clone(), Quote { last: 4.12, ..Default::default() }, None)],
            vec![],
        )
    };
    let switch = |enabled| {
        let mut m = shared.model();
        m.settings.ths_enabled = enabled;
        shared.publish_instruments(&mut m);
    };
    switch(false);
    assert!(!deliver(old));
    assert!(!deliver(origin(&app, provider)));
    assert_eq!(api::alert_baseline(&app, &item, Some(5.)), None);
    assert!(shared.model().current_quote(&item, &key).is_none());
    switch(true);
    market::set_status(&app, provider, Status::Live);
    assert!(!deliver(old));
    assert_eq!(shared.model().quotes[&key].last, 4.);
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_none());
    assert!(deliver(origin(&app, provider)));
    assert!(api::get_alerts(&app).unwrap()[0].triggered.is_some());
    assert!(shared.model().tape.samples(&key, 0).last().unwrap().gap);
}
#[test]
fn a_nav_crossing_uses_the_fund_date_and_separates_threshold_from_observation() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let id = ProviderId::Eastmoney;
    let fund = id.provider().bare("150.110022").unwrap();
    let app =
        app(&cx, dir.path(), Settings { watchlist: vec![fund.clone()], ..Default::default() });
    let day = crate::calendar::days_from_civil(2026, 11, 6) * 86400;
    let record = |date: i64, last| {
        let source = ((date - 8 * 3600) * 1000) as f64;
        let q = Quote { last, ..Default::default() };
        market::record_poll(&app, origin(&app, id), vec![(fund.id(), q, Some(source))], vec![])
    };
    assert!(record(day - 86400, 3.));
    let armed = api::create_alert(&app, fund.clone(), 3.00042, None).unwrap();
    let route = crate::window::Route::alert(&armed);
    assert_eq!(route, crate::window::Route::chart(fund.clone()));
    assert!(record(day, 3.005));
    cx.run_until_parked();
    let notifications = cx.shown_system_notifications();
    assert_eq!(notifications.len(), 1);
    assert!(notifications[0].title.contains("3.00042"));
    assert!(notifications[0].body.contains("3.005"));
    assert!(notifications[0].body.contains("2026-11-06"));
    assert!(!notifications[0].body.contains(':'));
    let hit = api::get_alerts(&app).unwrap().remove(0);
    assert!(matches!(
        crate::window::Route::alert(&hit),
        crate::window::Route::Instrument(_, Some(_))
    ));
}
#[test]
fn a_new_price_may_change_the_distance_but_not_the_confirmed_direction() {
    let cx = TestAppContext::single();
    let dir = tempfile::tempdir().unwrap();
    let app = app(&cx, dir.path(), Settings::default());
    let item = btc();
    market::set_status(&app, item.provider, Status::Live);
    let request = |shown| {
        api::create_alert(&app, item.clone(), Target { price: 101., displayed: Some(shown) }, None)
    };
    let changes = app.subscribe(Topic::Alerts);
    quote(&app, &item, 102., None);
    assert!(matches!(request(100.), Err(Error::ChangedSide)));
    assert!(matches!(request(101.), Err(Error::ChangedSide)));
    assert!(!changes.has_changed().unwrap());
    assert!(!path(app.shared()).exists());
    quote(&app, &item, 99.5, None);
    assert!(matches!(request(102.), Err(Error::ChangedSide)));
    assert!(api::get_alerts(&app).unwrap().is_empty());
    assert_eq!(request(100.).unwrap().direction, Direction::Above);
    assert!(changes.has_changed().unwrap());
}
