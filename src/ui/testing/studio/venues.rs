//! One instrument on several spot venues. Exercise discovery, ranked
//! search and real settings mutations with no exchange or account access.
use super::*;
use crate::{
    api,
    market::{Candidate, Search},
    model::{Instrument, Venue},
    ui::workspace::palette::{HEIGHT, SearchWindow, WIDTH},
    window::Route,
};

impl Studio {
    pub(super) fn venues(&mut self) {
        self.populate(false);
        self.theme(Locale::ZhCn, true);
        let app = self.app.clone();
        let pair = |provider: ProviderId| {
            let mut pair = provider.provider().usdt_pair("BTC").unwrap();
            pair.decimals = Some(2);
            pair
        };
        let [binance, bybit, okx] = ProviderId::EXCHANGES.map(pair);
        api::add_to_watchlist(&app, okx.clone()).unwrap();

        // Repeat two local entries and put the remaining USDT market
        // last. Exact matches on other venues precede other currencies.
        let mut secondary = binance.clone();
        secondary.quote = "USDC".into();
        secondary.symbol = "BTCUSDC".into();
        let reply = Search {
            candidates: [secondary, okx.clone(), binance.clone(), bybit.clone()]
                .into_iter()
                .map(|instrument| Candidate { instrument, manual: false, liquidity: None })
                .collect(),
            ..Default::default()
        };
        let (find, _) = self.open(Kind::Search, WIDTH, HEIGHT, |app, w, cx| {
            cx.new(|cx| {
                let mut search = SearchWindow::new(app, w, cx);
                search.fixture = Some(reply);
                search
            })
        });
        self.frame(find, 500);
        self.cx.update_window(find, |_, w, cx| w.input("BTC", cx)).unwrap();
        self.cx.run_until_parked();
        self.frame(find, 250);
        self.frame(find, 540);
        for (i, expected) in [&binance, &okx, &bybit].into_iter().enumerate() {
            if i != 0 {
                self.press(find, "down");
            }
            self.cx
                .update_window(find, |_, w, cx| {
                    w.render_frame(cx);
                    assert_eq!(w.find("finder-source").label(), Some(expected.provider.name()));
                    assert_eq!(
                        w.find("watch-item").description(),
                        Some(expected.quote_label().as_str())
                    );
                })
                .unwrap();
            self.press(find, primary!("j"));
            self.frame(find, 80);
        }
        self.matrix(find, "venues-search");
        self.press(find, "alt-enter");
        self.frame(find, 540);
        self.press(find, "alt-enter");
        assert_eq!(api::get_settings(&app).watchlist.last(), Some(&bybit));
        self.close(find);

        api::move_in_watchlist(&app, &bybit.id(), 1).unwrap();
        api::move_in_watchlist(&app, &okx.id(), 2).unwrap();
        api::pin(&app, &bybit.id()).unwrap();
        let mut pool = Instrument::bare(ProviderId::DexScreener, "solana/StudioPoolA");
        pool.base = "SOL".into();
        pool.venue = Some(Venue { chain: "Solana".into(), dex: Some("Raydium".into()) });
        api::add_to_watchlist(&app, pool).unwrap();
        for source in [ProviderId::Ths, ProviderId::Longbridge] {
            let mut stock = source.provider().bare("600519.SH").unwrap();
            stock.name = Some("贵州茅台".into());
            api::add_to_watchlist(&app, stock).unwrap();
        }
        let settings = api::get_settings(&app);
        assert_eq!(settings.pinned().unwrap().id(), bybit.id());
        assert_eq!(crate::model::load(&app.shared().settings_path), settings);

        // Three correlated paths with separate prices and reference bases.
        let now = portfolio::now_ms();
        {
            let mut m = app.shared().model();
            m.tape = crate::tape::Tape::new(&settings);
            let prices = [84049.95, 84052.21, 84048.30, 3182.41, 142.37, 142.41, 1473.52, 1473.52];
            let bases = [83025.45, 83012., 83091., 3229.80, 139.92, 139.86, 1498.21, 1498.21];
            for step in (0..=180).rev() {
                let t = f64::from(step);
                for (i, item) in settings.watchlist.iter().enumerate() {
                    let mut quote = Quote { open: bases[i], ..Default::default() };
                    let phase = i as f64;
                    let motion = (t / 21.).sin() * 0.003 + (t / 3.).sin() * 0.0007;
                    quote.last = prices[i] * (1. + motion + 0.0003 * (t * (phase + 1.)).sin());
                    quote.time.received = now - 20000. * t;
                    m.feeds.entry(item.provider).or_default().status = Status::Live;
                    m.tape.record(&item.id(), quote);
                    m.quotes.insert(item.id(), quote);
                }
            }
        }
        for (item, target) in [(&bybit, 84100.), (&binance, 84100.), (&okx, 83900.)] {
            api_create(&app, item.clone(), target);
        }
        for (name, route, width, height) in [
            ("market", Route::Market, 1200., 760.),
            ("compact", Route::Market, 880., 546.),
            ("comparison", Route::Comparison, 880., 560.),
            ("alarms", Route::Alerts, 1120., 720.),
        ] {
            let (win, _) = self.open(Kind::Workspace, width, height, move |app, w, cx| {
                cx.new(|cx| ui::workspace::Workspace::new(app, route, w, cx))
            });
            self.frame(win, 850);
            self.frame(win, 32);
            self.matrix(win, &format!("venues-{name}"));
            self.close(win);
        }
        let (quick, _) =
            self.open(Kind::Glance, ui::glance::WIDTH, ui::glance::height(&app), |app, w, cx| {
                cx.new(|cx| ui::glance::Glance::new(app, w, cx))
            });
        self.frame(quick, 720);
        self.matrix(quick, "venues-glance");
        self.close(quick);
        let settings = api::remove_from_watchlist(&app, &bybit.id()).unwrap();
        assert!(settings.instrument(&bybit.id()).is_none());
        assert_eq!(settings.pinned().unwrap().id(), binance.id());
        assert!(
            app.shared().model().instrument(&bybit.id()).is_some(),
            "a live alert keeps its own feed"
        );
    }
}

impl Studio {
    /// Explicit network scene only. No account workers or user symbols.
    pub(super) fn public_venues(&mut self) {
        let app = self.app.clone();
        api::save_settings(&app, Settings { watchlist: Vec::new(), ..Settings::default() })
            .unwrap();
        let streams = ProviderId::EXCHANGES.map(|id| {
            app.spawn(id.provider().watch(app.clone(), app.shared().control.subscribe()))
        });
        self.theme(Locale::ZhCn, true);
        let (window, view) = self.open(Kind::Search, WIDTH, HEIGHT, |app, w, cx| {
            cx.new(|cx| SearchWindow::new(app, w, cx))
        });
        self.frame(window, 480);
        self.cx.update_window(window, |_, w, cx| w.input("BTC/USDT", cx)).unwrap();
        self.cx.run_until_parked();
        self.frame(window, 220);
        let start = Instant::now();
        let ids = loop {
            self.frame(window, 32);
            if let Some(ids) = self.cx.update(|cx| {
                view.read(cx).listings(cx).map(|items| {
                    items
                        .iter()
                        .take(3)
                        .filter(|c| !c.manual)
                        .map(|c| c.instrument.id())
                        .collect::<Vec<_>>()
                })
            }) {
                break ids;
            }
            assert!(start.elapsed() < Duration::from_secs(45), "waiting for listings");
            std::thread::park_timeout(Duration::from_millis(32));
        };
        assert_eq!(ids, ["binance:BTCUSDT", "bybit:BTCUSDT", "okx:BTC-USDT"]);
        self.frame(window, 510);
        self.shoot(window, "live-venues-found");
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                self.press(window, "down");
            }
            self.press(window, "alt-enter");
            assert_eq!(&api::get_settings(&app).watchlist[i].id(), id);
        }
        self.close(window);
        let (glance, _) =
            self.open(Kind::Glance, ui::glance::WIDTH, ui::glance::height(&app), |app, w, cx| {
                cx.new(|cx| ui::glance::Glance::new(app, w, cx))
            });
        let limit = Instant::now() + Duration::from_secs(30);
        let mut first = [None; 3];
        loop {
            self.frame(glance, 40);
            let ready = {
                let m = app.shared().model();
                let mut ready = 0;
                for (i, id) in ids.iter().enumerate() {
                    if let Some(q) = m.current_quote(&m.settings.watchlist[i], id) {
                        let seen = first[i].get_or_insert(q.time.received);
                        if q.time.received > *seen {
                            ready += 1;
                        }
                    }
                }
                ready
            };
            if ready == ids.len() {
                break;
            }
            assert!(Instant::now() < limit, "received first quotes {first:?}, {ready} updated");
            std::thread::park_timeout(Duration::from_millis(40));
        }
        self.frame(glance, 650);
        self.shoot(glance, "live-venues-glance");
        self.close(glance);
        for task in streams {
            task.abort();
        }
    }
}
