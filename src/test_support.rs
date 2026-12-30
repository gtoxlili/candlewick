//! Isolated visual tests on Metal and Direct3D 11. Run the AppKit checks
//! from the main thread, outside libtest's worker pool.

// Each harness is its own process. A feature-enabled production binary
// does not enter this mode merely by being built with test support.
static OFFLINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
static CLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) fn wall_clock() -> Option<std::time::Duration> {
    let millis = CLOCK.load(std::sync::atomic::Ordering::Relaxed);
    (millis > 0).then(|| std::time::Duration::from_millis(millis))
}
pub(crate) fn set_clock(epoch_ms: u64) {
    assert!(offline() && epoch_ms > 0);
    CLOCK.store(epoch_ms, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn isolated_session() -> bool {
    OFFLINE.get().is_some()
}
pub(crate) fn offline() -> bool {
    OFFLINE.get() == Some(&true)
}

/// A unique profile per main-thread harness, removed even on a failed
/// assertion. Create the output directory before any renderer runs.
fn isolated(offline: bool) -> tempfile::TempDir {
    OFFLINE.set(offline).expect("one isolated profile per visual harness");
    if let Some(dir) = std::env::var_os("CANDLEWICK_RENDER_DIR") {
        std::fs::create_dir_all(dir).expect("create CANDLEWICK_RENDER_DIR");
    }
    let profile = tempfile::tempdir().unwrap();
    // SAFETY: main-thread harness, before the renderer or runtime starts.
    unsafe { std::env::set_var("CANDLEWICK_CONFIG_DIR", profile.path()) };
    profile
}

/// Exercise the actual UI on a simulated clock and the platform renderer.
pub fn run_studio() {
    let online = matches!(
        std::env::var("CANDLEWICK_STUDIO").as_deref(),
        Ok("public" | "public-venues" | "settlement")
    );
    let _profile = isolated(!online);
    crate::ui::testing::studio::run();
}

/// Renders the windows headlessly, then checks that the topics notify and that
/// the menu-bar item refreshes without a click. Nothing here touches the real
/// configuration directory, feeds or credentials.
#[cfg(target_os = "macos")]
pub fn run_native_checks() {
    use crate::{app, model, platform, ui};

    let _profile = isolated(true);
    ui::testing::run();
    platform::bar::install_event_handlers();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let runtime_handle = runtime.handle().clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let (shared, _) = model::Shared::new(
            model::Settings::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let handle = app::App::new(cx, runtime_handle, shared);
        verify_topics(&handle);
        platform::bar::create(&handle).unwrap();
        platform::bar::tests::verify_accessory_policy();
        platform::bar::tests::verify_closed_menu_refresh(&handle);
        println!("macos_bar: prices, settings and menu rows refresh without a click");
        platform::bar::shutdown();
        cx.quit();
    });
}

#[cfg(target_os = "macos")]
fn verify_topics(app: &crate::app::App) {
    use crate::app::Topic;

    let topics = [Topic::Settings, Topic::Locale, Topic::Portfolio, Topic::Update, Topic::Quotes];
    for topic in topics {
        app.notify(topic);
        let mut receiver = app.subscribe(topic);
        assert_eq!(*receiver.borrow_and_update(), 1);
        app.clone().notify(topic);
        assert!(receiver.has_changed().unwrap());
        assert_eq!(*receiver.borrow_and_update(), 2);
    }
}

/// The legacy harness also owns a set of shared component checks.
#[cfg(windows)]
pub fn run_native_checks() {
    let _profile = isolated(true);
    crate::ui::testing::run();
}

/// Render only the asset feature's affected windows. No menu bar, user state,
/// credentials, provider workers, or other native regression checks are started.
pub fn run_asset_ui_checks() {
    let _profile = isolated(true);
    crate::ui::testing::run_asset_ui_checks();
}
