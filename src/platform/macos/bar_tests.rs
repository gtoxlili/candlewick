//! Repro from the 0.7.0 macOS tray freeze, 2026-09-27.

use crate::app::App;

use super::*;

/// A menu-bar app is an accessory from launch, so the second call here is the
/// one a launched app makes: the system refuses to set the policy it has.
pub(crate) fn verify_accessory_policy() {
    let mtm = MainThreadMarker::new().unwrap();
    become_accessory(mtm).unwrap();
    become_accessory(mtm).unwrap();
}

pub(crate) fn verify_closed_menu_refresh(app: &App) {
    use crate::model::Quote;

    // Repro: 0.7.0 froze prices and display settings until the tray was
    // clicked. All assertions inspect AppKit while its menu is detached.
    let mtm = MainThreadMarker::new().unwrap();
    let shared = app.shared();
    let button = UI.with_borrow(|ui| {
        // UX contract: the update entry exists before any update is found.
        let menu = ui.as_ref().unwrap().menu.as_ref().unwrap();
        assert!(
            (0..menu.numberOfItems())
                .any(|i| menu.itemAtIndex(i).unwrap().title().to_string() == t!("tray.checkUpdate"))
        );
        let item = &ui.as_ref().unwrap().status_item;
        assert!(item.menu(mtm).is_none(), "exercise the closed dropdown");
        item.button(mtm).unwrap()
    });
    // Fixtures that deliver real-time ticks have a live connection.
    shared.model().feeds.entry(crate::market::ProviderId::Binance).or_default().status =
        crate::model::Status::Live;
    let mut previous_width = None;
    for (price, expected) in [(84_001.0, "BTC 84,001"), (84_002.0, "BTC 84,002")] {
        shared.model().quotes.insert(
            "binance:BTCUSDT".into(),
            Quote { last: price, open: 84_000.0, session: None, ..Default::default() },
        );
        bar::request_render(app);
        assert_eq!(button.title().to_string(), expected);
        let width = button.attributedTitle().size().width;
        assert!(width > 0.0);
        if let Some(previous) = previous_width.replace(width) {
            assert_eq!(previous, width, "equal-length quotes keep a stable menu bar width");
        }
    }
    UI.with_borrow(|ui| {
        let menu = ui.as_ref().unwrap().menu.as_ref().unwrap();
        let row = menu.itemAtIndex(0).unwrap().attributedTitle().unwrap().string().to_string();
        assert!(row.contains("84,002.00"), "closed menu must already hold the new quote: {row}");
    });

    shared.model().settings.show_symbol = false;
    bar::request_render(app);
    assert_eq!(button.title().to_string(), "84,002");
    assert!(button.image().is_none());
    assert_eq!(button.toolTip().unwrap().to_string(), "BTC 84,002");

    shared.model().settings.show_change = true;
    bar::request_render(app);
    assert!(button.title().is_empty());
    let two_rows = button.image().expect("two-row ticker image");
    shared.model().settings.color_scheme = ColorScheme::RedUp;
    bar::request_render(app);
    let recolored = button.image().unwrap();
    assert_ne!(Retained::as_ptr(&two_rows), Retained::as_ptr(&recolored));

    {
        let mut model = shared.model();
        model.settings.show_change = false;
        model.settings.show_symbol = true;
        model.settings.watchlist[0].pinned = false;
        model.settings.watchlist[1].pinned = true;
        model.quotes.insert(
            "binance:ETHUSDT".into(),
            Quote { last: 3_001.0, open: 3_000.0, session: None, ..Default::default() },
        );
    }
    bar::request_render(app);
    assert_eq!(button.title().to_string(), "ETH 3,001");
    assert!(button.image().unwrap().isTemplate());

    verify_candles(app, &button);
    shared.model().settings.watchlist.clear();
    bar::request_render(app);
    assert!(button.title().is_empty());
    let icon = button.image().expect("no pinned instrument shows the template icon");
    assert!(icon.isTemplate(), "the status icon follows the system appearance");
    UI.with_borrow(|ui| {
        let ui = ui.as_ref().unwrap();
        assert!(ui.status_item.menu(mtm).is_none());
        assert_eq!(
            ui.menu.as_ref().unwrap().itemAtIndex(0).unwrap().title().to_string(),
            t!("tray.emptyWatchlist")
        );
    });

    verify_holdings_menu(app);
}

/// An exchange account leads the menu with the total and a submenu of what
/// it holds; both update in place, and the total can take the bar.
fn verify_holdings_menu(app: &App) {
    use crate::{
        format,
        i18n::{self, Locale},
        market::ProviderId,
        portfolio::{self, Balance, Price, Wallet},
    };
    use std::collections::HashMap;

    let mtm = MainThreadMarker::new().unwrap();
    let shared = app.shared();
    let button = UI.with_borrow(|ui| ui.as_ref().unwrap().status_item.button(mtm).unwrap());
    let holdings = |btc: f64| {
        let prices: HashMap<String, Price> =
            [("BTC".to_owned(), Price { last: btc, open: 80_000.0 })].into();
        portfolio::value(
            ProviderId::Binance,
            &[Balance::new(Wallet::Spot, "BTC", 1.0), Balance::new(Wallet::Spot, "USDT", 500.0)],
            &[],
            &prices,
        )
    };
    shared.model().accounts.insert(
        ProviderId::Binance,
        portfolio::Account {
            holdings: Some(holdings(84_000.0)),
            updated: Some(1_700_000_000_000.0),
            ..portfolio::Account::new(ProviderId::Binance)
        },
    );
    bar::request_render(app);
    let titles = |menu: &NSMenu| -> Vec<String> {
        (0..menu.numberOfItems())
            .map(|i| {
                let item = menu.itemAtIndex(i).unwrap();
                item.attributedTitle()
                    .map_or_else(|| item.title().to_string(), |t| t.string().to_string())
            })
            .collect()
    };
    UI.with_borrow(|ui| {
        let ui = ui.as_ref().unwrap();
        let menu = ui.menu.as_ref().unwrap();
        let total = titles(menu)[0].clone();
        let label = t!("common.holdings.total");
        assert!(total.starts_with(&format!("{label} USD\t84,500.00\t")), "{total}");
        let submenu = menu.itemAtIndex(0).unwrap().submenu().expect("a holdings submenu");
        let rows = titles(&submenu);
        assert_eq!(rows[0], t!("tray.viewHoldings"));
        let day = format!("{}\t+4,000.00", t!("common.holdings.dayPnl"));
        assert!(rows.iter().any(|r| r.starts_with(&day)), "{rows:?}");
        assert!(rows.iter().any(|r| *r == t!("common.holdings.assets")), "header: {rows:?}");
        assert!(rows.iter().any(|r| r.starts_with("BTC  1\t84,000.00\t+5.00%")), "{rows:?}");
        assert!(rows.iter().any(|r| r.starts_with("USDT  500\t500.00")), "{rows:?}");
        let updated = t!("common.holdings.updated", time = format::clock(1_700_000_000_000.0));
        assert_eq!(rows.last().unwrap(), &updated, "{rows:?}");
    });

    // A price tick updates the open menu's rows without rebuilding it.
    let (menu_before, submenu_before) = UI.with_borrow(|ui| {
        let ui = ui.as_ref().unwrap();
        (
            Retained::as_ptr(ui.menu.as_ref().unwrap()),
            Retained::as_ptr(ui.submenu.as_ref().unwrap()),
        )
    });
    shared.model().accounts.get_mut(&ProviderId::Binance).unwrap().holdings =
        Some(holdings(85_000.0));
    bar::request_render(app);
    UI.with_borrow(|ui| {
        let ui = ui.as_ref().unwrap();
        assert_eq!(Retained::as_ptr(ui.menu.as_ref().unwrap()), menu_before);
        assert_eq!(Retained::as_ptr(ui.submenu.as_ref().unwrap()), submenu_before);
        let rows = titles(ui.submenu.as_ref().unwrap());
        assert!(rows.iter().any(|r| r.starts_with("BTC  1\t85,000.00\t+6.25%")), "{rows:?}");
    });

    // The total takes the bar when asked, with the change in two rows.
    {
        let mut model = shared.model();
        model.settings.holdings_in_bar = true;
        model.settings.show_change = false;
    }
    bar::request_render(app);
    assert_eq!(button.title().to_string(), "$85,500");
    assert!(button.image().unwrap().isTemplate());
    assert_eq!(button.toolTip().unwrap().to_string(), "Total $85,500");
    shared.model().settings.show_symbol = false;
    bar::request_render(app);
    assert_eq!(button.title().to_string(), "$85,500");
    assert!(button.image().is_none());
    shared.model().settings.show_symbol = true;
    shared.model().settings.show_change = true;
    bar::request_render(app);
    assert!(button.title().is_empty());
    let total = button.image().expect("two-row total");
    assert_eq!(total.accessibilityDescription().unwrap().to_string(), "Total $85,500 +6.21%");
    let width = total.size().width;
    shared.model().accounts.get_mut(&ProviderId::Binance).unwrap().error = Some("timeout".into());
    bar::request_render(app);
    assert_eq!(button.image().unwrap().size().width, width, "an error replaces the icon");
    assert!(button.toolTip().unwrap().to_string().contains("timeout"));
    shared.model().accounts.get_mut(&ProviderId::Binance).unwrap().error = None;
    bar::request_render(app);
    assert_eq!(button.image().unwrap().size().width, width);

    verify_indicator_images(app);
    shared.model().settings.cover_balances = true;
    bar::request_render(app);
    assert_eq!(button.title().to_string(), "••••");
    assert!(!button.accessibilityLabel().unwrap().to_string().contains("85,500"));
    UI.with_borrow(|ui| {
        let ui = ui.as_ref().unwrap();
        assert!(!titles(ui.menu.as_ref().unwrap())[0].contains("85,500"));
        let rows = titles(ui.submenu.as_ref().unwrap());
        assert!(!rows.iter().any(|r| r.contains("BTC") || r.contains("USDT")));
    });
    shared.model().settings.cover_balances = false;
    bar::request_render(app);

    // The same subtotal is still readable in compact mode. Its status stays
    // in the menu and in the button's accessible label.
    i18n::set(Locale::ZhCn);
    shared.model().manual.entries.push(crate::manual::Holding {
        id: "etf".into(),
        updated: 1.,
        input: crate::manual::Input {
            platform: "Broker".into(),
            instrument: ProviderId::Ths.provider().bare("510300.SH").unwrap(),
            amount: 100.,
            cost: None,
        },
    });
    bar::request_render(app);
    let label = "总资产 $85,500 +6.21% · 同花顺未连接 · 部分持仓未计入";
    assert_eq!(button.toolTip().unwrap().to_string(), label);
    assert_eq!(button.image().unwrap().size().width, width);
    shared.model().settings.show_symbol = false;
    bar::request_render(app);
    assert!(button.image().unwrap().size().width < width);
    assert_eq!(button.accessibilityLabel().unwrap().to_string(), label);
    UI.with_borrow(|ui| {
        let ui = ui.as_ref().unwrap();
        let total = ui.menu.as_ref().unwrap().itemAtIndex(0).unwrap();
        assert!(total.image().unwrap().isTemplate());
        assert_eq!(
            titles(ui.submenu.as_ref().unwrap()).last().unwrap(),
            "同花顺未连接 · 部分持仓未计入"
        );
    });
    shared.model().manual.entries.clear();
    shared.model().settings.show_symbol = true;

    // Another language rebuilds the menu in it, submenu headers included.
    i18n::set(Locale::Ja);
    bar::request_render(app);
    UI.with_borrow(|ui| {
        let ui = ui.as_ref().unwrap();
        let menu = ui.menu.as_ref().unwrap();
        assert!(button.toolTip().unwrap().to_string().starts_with("総資産 "));
        assert!(titles(menu)[0].starts_with("総資産 USD\t"), "{:?}", titles(menu));
        assert_eq!(titles(menu).last().unwrap(), "Candlewick を終了");
        let rows = titles(ui.submenu.as_ref().unwrap());
        assert_eq!(rows[0], "保有資産を表示…");
        assert!(rows.iter().any(|r| r == "資産"), "header: {rows:?}");
    });
    i18n::set(Locale::En);
    bar::request_render(app);
}

/// Exercise the actual drawing handler. Merely inspecting the status button's
/// image doesn't run it, and wouldn't catch a missing dark-mode glyph.
fn verify_indicator_images(app: &App) {
    use crate::bar::Glyph;
    let mut sample = bar::view(app).ticker.unwrap();
    sample.price = "CN¥128,640".into();
    sample.change = Some(("−1.83%".into(), crate::format::Direction::Down));
    for (theme, appearance) in appearances() {
        let mut images = std::collections::HashSet::new();
        for glyph in Glyph::ALL {
            sample.indicator.glyph = glyph;
            let image = ticker::image(&sample, ColorScheme::GreenUp);
            let png = render(&image, &appearance, 2, &format!("{glyph:?}-{theme}"));
            assert!(images.insert(png), "{theme}: {glyph:?} should have its own silhouette");
        }
    }
}

fn appearances() -> [(&'static str, Retained<objc2_app_kit::NSAppearance>); 2] {
    use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua};
    // SAFETY: immutable system appearance names.
    let themes = unsafe { [("light", NSAppearanceNameAqua), ("dark", NSAppearanceNameDarkAqua)] };
    themes.map(|(name, key)| (name, NSAppearance::appearanceNamed(key).unwrap()))
}

fn render(
    image: &objc2_app_kit::NSImage,
    appearance: &objc2_app_kit::NSAppearance,
    scale: usize,
    name: &str,
) -> Vec<u8> {
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext,
    };
    use objc2_foundation::{NSPoint, NSRect};
    let size = image.size();
    // SAFETY: null planes ask AppKit to allocate an RGBA bitmap.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), (scale as f64 * size.width) as isize,
            (scale as f64 * size.height) as isize, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        ).unwrap()
    };
    rep.setSize(size);
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep).unwrap();
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    appearance.performAsCurrentDrawingAppearance(&block2::StackBlock::new(|| {
        image.drawInRect(NSRect::new(NSPoint::new(0., 0.), size));
    }));
    NSGraphicsContext::restoreGraphicsState_class();
    // SAFETY: the properties dictionary is empty.
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
            .unwrap()
    }
    .to_vec();
    if let Some(dir) = std::env::var_os("CANDLEWICK_RENDER_DIR").map(std::path::PathBuf::from) {
        std::fs::write(dir.join(format!("tray-{name}.png")), &png).unwrap();
    }
    png
}

fn verify_candles(app: &App, button: &NSStatusBarButton) {
    use crate::model::{Quote, WatchScale};
    let previous = app.shared().model().settings.clone();
    for count in [7, 30] {
        let ids = {
            let mut m = app.shared().model();
            for i in m.settings.watchlist.len()..count {
                let mut item = m.settings.watchlist[0].clone();
                item.symbol = format!("C{i}USDT");
                item.base = format!("C{i}");
                m.settings.watchlist.push(item);
            }
            m.settings.watch_scale = Some(WatchScale::One);
            m.settings.color_scheme = ColorScheme::GreenUp;
            m.settings.show_change = true;
            app.shared().publish_instruments(&mut m);
            let ids = m.settings.watchlist.iter().map(Instrument::id).collect::<Vec<_>>();
            for id in &ids {
                m.quotes.insert(id.clone(), Quote { last: 100., open: 102., ..Default::default() });
            }
            let at = count * 1_000;
            m.mark_look(at as u64);
            for (i, id) in ids.iter().enumerate() {
                if i == 5 {
                    continue;
                }
                if i == 6 {
                    m.quotes.remove(id);
                    continue;
                }
                let d = i as f64 * 1.8;
                let close = if i == 3 { 100. } else { 100. + d.cos() * 0.72 };
                let low = if i == 3 { 98. } else { close - 0.38 };
                for (j, price) in [low, close + 0.26, close].into_iter().enumerate() {
                    let mut q = m.quotes[id];
                    q.last = price;
                    q.time.received = (at + 1 + j) as f64;
                    m.tape.record(id, q);
                    m.quotes.insert(id.clone(), q);
                }
            }
            ids
        };
        bar::request_render(app);
        assert!(button.toolTip().unwrap().to_string().contains("−2.00%"));
        for (tag, stacked, pin) in
            [("double", true, true), ("lead", false, true), ("solo", false, false)]
        {
            {
                let mut m = app.shared().model();
                m.settings.show_change = stacked;
                m.settings.watchlist[1].pinned = pin;
            }
            bar::request_render(app);
            let image = button.image().unwrap();
            assert!(!image.isTemplate());
            button.layoutSubtreeIfNeeded();
            let rect = button.cell().unwrap().imageRectForBounds(button.bounds());
            let width =
                f64::from(bar::preview(&app.shared().model()).unwrap().wicks.unwrap().width());
            let point = |x| rect.origin.x + x * rect.size.width / image.size().width;
            assert!(rect.size.width > 0., "{tag} {count} {rect:?}");
            assert!(watch_at(button, point(-0.5)).is_none());
            for (i, id) in ids.iter().enumerate() {
                let at = point((i as f64 + 0.5) * width / count as f64);
                assert_eq!(watch_at(button, at).as_ref(), Some(id));
            }
            assert!(watch_at(button, point(width + 0.5)).is_none());
            let mut variants = std::collections::HashSet::new();
            for (theme, appearance) in appearances() {
                for scale in 1..=2 {
                    let frame = render(
                        &image,
                        &appearance,
                        scale,
                        &format!("candles-{count}-{tag}-{theme}-{scale}"),
                    );
                    assert!(variants.insert(frame), "{tag} {count} {theme} {scale}");
                }
            }
            if !stacked {
                app.shared().model().settings.color_scheme = ColorScheme::RedUp;
                bar::request_render(app);
                let recolored = button.image().unwrap();
                assert_ne!(Retained::as_ptr(&image), Retained::as_ptr(&recolored));
                app.shared().model().settings.color_scheme = ColorScheme::GreenUp;
                bar::request_render(app);
            }
        }
    }
    app.shared().model().settings = previous;
}
