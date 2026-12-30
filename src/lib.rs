//! Candlewick: live market prices in the macOS menu bar and the Windows
//! taskbar.
//!
//! One resident process owns the feeds, the native bar and its context
//! menu. The primary action opens a GPUI glance. Workspaces, floating
//! instruments and settings share the model and exist only while open.
//! The binary only calls [`run`].

// First, so `t!` reaches every module after it.
#[macro_use]
mod i18n;

mod agent;
mod alerts;
mod api;
mod app;
mod bar;
mod calendar;
mod credentials;
mod currency;
mod format;
mod http;
mod manual;
mod market;
mod model;
mod net;
#[macro_use]
mod platform;
mod portfolio;
mod sign;
mod tape;
mod ui;
mod update;
mod valuation;
mod window;

#[cfg(feature = "test-support")]
pub mod test_support;

use crate::{market::ProviderId, model::Shared};

/// Runs the app until it quits.
pub fn run() {
    #[cfg(debug_assertions)]
    init_debug_logger();

    platform::claim_single_instance();

    // A few websockets need one worker thread, not one per core.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("candlewick-io")
        .enable_all()
        .build()
        .expect("failed to start the tokio runtime");
    let runtime_handle = runtime.handle().clone();
    let application = gpui_kit::application().with_assets(ui::assets::Assets);
    application.on_reopen(|cx| {
        let handle = cx.global::<AppGlobal>().0.clone();
        if let Err(error) = window::reopen(&handle) {
            log::error!("cannot reopen a window: {error}");
        }
    });
    application.run(move |cx| {
        gpui_kit::init(cx);
        cx.set_quit_mode(gpui_kit::QuitMode::Explicit);
        cx.set_activation_policy(gpui_kit::ActivationPolicy::Accessory);
        let config_dir = app::config_dir();
        let settings_path = config_dir.join("settings.json");
        let credentials_path = config_dir.join("credentials.json");
        let (settings, credentials) = app::load_profile(&settings_path, &credentials_path);
        i18n::set(settings.language.locale());
        market::ths::configure(settings.ths_enabled);
        let (shared, control) = Shared::new(settings, settings_path, credentials, credentials_path);
        let handle = app::App::new(cx, runtime_handle, shared);
        cx.set_global(AppGlobal(handle.clone()));
        alerts::init(&handle, cx);
        window::init(&handle, cx);
        platform::window::init(&handle, cx);
        if !app::PREVIEW {
            agent::sync(&handle);
        }
        let cleanup = handle.clone();
        cx.on_app_quit(move |_| {
            if !app::PREVIEW {
                agent::shutdown(&cleanup);
            }
            platform::bar::shutdown();
            async {}
        })
        .detach();

        let pause_handle = handle.clone();
        platform::observe_pauses(move |reason, paused| {
            pause_handle.shared().set_paused(reason as u8, paused);
            if !paused && pause_handle.shared().control.borrow().paused == 0 {
                pause_handle.notify(app::Topic::Portfolio);
                pause_handle.notify(app::Topic::Quotes);
                bar::request_render(&pause_handle);
            }
        });

        #[cfg(target_os = "macos")]
        platform::bar::install_event_handlers();
        platform::bar::create(&handle).expect("failed to create the bar");
        for provider in ProviderId::ALL {
            let quotes = provider.provider().watch(handle.clone(), control.clone());
            handle.spawn(quotes);
        }
        market::watch_accounts(&handle, &control);
        handle.spawn(currency::watch(handle.clone(), control.clone()));
        if app::PREVIEW {
            if let Err(error) = window::reopen(&handle) {
                log::error!("cannot open preview: {error}");
            }
            return;
        }
        update::start(&handle);

        let marker = config_dir.join("login-item-registered");
        if platform::is_installed() && !marker.exists() {
            if let Err(e) = platform::set_login_item(true) {
                log::warn!("cannot register login item: {e}");
            }
            if let Err(e) =
                std::fs::create_dir_all(&config_dir).and_then(|()| std::fs::write(&marker, b""))
            {
                log::warn!("cannot write {}: {e}", marker.display());
            }
            // Show the market once on installation. Subsequent logins
            // leave the desktop alone on both platforms.
            if let Err(e) = window::reopen(&handle) {
                log::error!("cannot open a window: {e}");
            }
        }
    });
}

struct AppGlobal(app::App);
impl gpui_kit::Global for AppGlobal {}

#[cfg(debug_assertions)]
fn init_debug_logger() {
    struct Stderr;
    impl log::Log for Stderr {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.target().starts_with("candlewick")
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                eprintln!("[{}] {}", record.level(), record.args());
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: Stderr = Stderr;
    let _ = log::set_logger(&LOGGER);
    let level = std::env::var("CANDLEWICK_LOG").ok().and_then(|l| l.parse().ok());
    log::set_max_level(level.unwrap_or(log::LevelFilter::Debug));
}
