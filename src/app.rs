use std::{
    future::Future,
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use tokio::{runtime::Handle, sync::watch, task::JoinHandle};

use crate::{agent::Agent, model::Shared};

/// A property of the executable, preserved through moves and renames.
/// Package production and preview independently; neither is a user setting.
pub(crate) const PREVIEW: bool = cfg!(feature = "preview");
pub(crate) fn offscreen() -> bool {
    #[cfg(feature = "test-support")]
    {
        crate::test_support::isolated_session()
    }
    #[cfg(not(feature = "test-support"))]
    {
        false
    }
}
pub(crate) const NAME: &str = if PREVIEW { "Candlewick Preview" } else { "Candlewick" };
pub(crate) const IDENTIFIER: &str =
    if PREVIEW { "com.influo.candlewick.preview" } else { "com.influo.candlewick" };

#[derive(Clone)]
pub struct App(Arc<Inner>);

// Finish an asynchronous window open before the next request looks up
// the active workspace or decides whether a singleton already exists.
type MainTask = Box<dyn FnOnce(&mut gpui_kit::App) -> gpui_kit::Task<()> + Send>;

struct Inner {
    main: tokio::sync::mpsc::UnboundedSender<MainTask>,
    windows: AtomicUsize,
    main_thread: std::thread::ThreadId,
    runtime: Handle,
    shared: Shared,
    charts: crate::market::channel::Pool,
    agent: Agent,
    topics: [watch::Sender<u64>; Topic::Alerts as usize + 1],
    updater: OnceLock<Arc<crate::update::Updater>>,
    #[cfg(feature = "test-support")]
    routed_scene: OnceLock<()>,
}

#[derive(Clone, Copy)]
pub enum Topic {
    Settings,
    Locale,
    Portfolio,
    Update,
    /// A quote or a feed's status changed: windows listing prices redraw.
    Quotes,
    /// A visit to the system bar has ended.
    Looks,
    Alerts,
}

impl App {
    pub(crate) fn new(cx: &mut gpui_kit::App, runtime: Handle, shared: Shared) -> Self {
        let (main, mut receiver) = tokio::sync::mpsc::unbounded_channel::<MainTask>();
        cx.spawn(async move |cx| {
            while let Some(task) = receiver.recv().await {
                cx.update(task).await;
            }
        })
        .detach();
        Self(Arc::new(Inner {
            main,
            windows: AtomicUsize::new(0),
            main_thread: std::thread::current().id(),
            runtime,
            shared,
            charts: Default::default(),
            agent: Agent::default(),
            topics: std::array::from_fn(|_| watch::channel(0).0),
            updater: OnceLock::new(),
            #[cfg(feature = "test-support")]
            routed_scene: OnceLock::new(),
        }))
    }

    pub fn shared(&self) -> &Shared {
        &self.0.shared
    }
    pub(crate) fn charts(&self) -> &crate::market::channel::Pool {
        &self.0.charts
    }
    pub fn agent(&self) -> &Agent {
        &self.0.agent
    }

    pub fn spawn<F>(&self, fut: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.0.runtime.spawn(fut)
    }

    pub fn spawn_blocking<F, R>(&self, f: F) -> JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        self.0.runtime.spawn_blocking(f)
    }

    /// Wakes subscribers, which then read the current state.
    pub fn notify(&self, topic: Topic) {
        self.0.topics[topic as usize].send_modify(|revision| *revision = revision.wrapping_add(1));
    }

    /// One cut across all the visit views, including the native strip.
    pub fn mark_look(&self) -> bool {
        let mut model = self.shared().model();
        if self.shared().control.borrow().paused != 0 {
            return false;
        }
        model.mark_look(crate::portfolio::now_ms() as u64);
        let strip = model.settings.watch_scale.is_some();
        drop(model);
        self.notify(Topic::Looks);
        if strip {
            crate::bar::request_render(self);
        }
        true
    }

    pub fn subscribe(&self, topic: Topic) -> watch::Receiver<u64> {
        self.0.topics[topic as usize].subscribe()
    }

    pub fn on_main(&self, f: impl FnOnce() + Send + 'static) -> bool {
        if std::thread::current().id() == self.0.main_thread {
            f();
            true
        } else {
            self.on_gpui(move |_| f())
        }
    }

    pub(crate) fn on_gpui(&self, f: impl FnOnce(&mut gpui_kit::App) + Send + 'static) -> bool {
        self.on_gpui_task(move |cx| {
            f(cx);
            gpui_kit::Task::ready(())
        })
    }

    /// Only the linked headless scenario has a window registry. Ordinary
    /// component samples must not create orphan windows on activation.
    #[cfg(feature = "test-support")]
    pub(crate) fn connect_scene(&self, cx: &mut gpui_kit::HeadlessAppContext) {
        assert!(crate::test_support::offline());
        assert_eq!(std::thread::current().id(), self.0.main_thread);
        cx.update(|cx| {
            assert!(cx.windows().is_empty());
            crate::window::init(self, cx);
        });
        self.0.routed_scene.set(()).expect("one window registry per scene");
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn routes_enabled(&self) -> bool {
        !offscreen() || self.0.routed_scene.get().is_some()
    }

    pub(crate) fn on_gpui_task(
        &self,
        f: impl FnOnce(&mut gpui_kit::App) -> gpui_kit::Task<()> + Send + 'static,
    ) -> bool {
        self.0.main.send(Box::new(f)).is_ok()
    }

    pub fn exit(&self) {
        self.on_gpui(|cx| cx.quit());
    }

    pub(crate) fn set_updater(&self, updater: Arc<crate::update::Updater>) {
        assert!(self.0.updater.set(updater).is_ok(), "updater already started");
    }

    pub(crate) fn updater(&self) -> Option<Arc<crate::update::Updater>> {
        self.0.updater.get().cloned()
    }

    pub(crate) fn windows_open(&self) -> bool {
        self.0.windows.load(Ordering::Acquire) != 0
    }

    pub(crate) fn set_window_count(&self, count: usize) {
        self.0.windows.store(count, Ordering::Release);
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn request_restart(&self) {
        self.on_gpui(|cx| cx.restart());
    }
}

pub fn config_dir() -> PathBuf {
    if let Some(root) = std::env::var_os("CANDLEWICK_CONFIG_DIR").map(PathBuf::from) {
        return if PREVIEW { root.join("preview") } else { root };
    }
    dirs::config_dir().expect("system config directory unavailable").join(IDENTIFIER)
}

/// The same policy applies on startup and on every settings write. A
/// copied settings file cannot enable an external integration in Preview.
pub(crate) fn scope(mut settings: crate::model::Settings) -> crate::model::Settings {
    if PREVIEW {
        settings.agent_access = false;
        settings.auto_update = false;
        settings.ths_enabled = false;
    }
    settings
}

pub(crate) fn load_profile(
    settings_path: &std::path::Path,
    credentials_path: &std::path::Path,
) -> (crate::model::Settings, crate::credentials::Credentials) {
    let settings = scope(crate::model::load(settings_path));
    let credentials =
        if PREVIEW { Default::default() } else { crate::credentials::load(credentials_path) };
    (settings, credentials)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_profiles_share_the_watchlist_but_preview_isolates_external_integrations() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let settings_path = root.join("settings.json");
        let credentials_path = root.join("credentials.json");
        let (fresh, _) = load_profile(&settings_path, &credentials_path);
        assert_eq!(fresh.watch_scale, Some(crate::model::WatchScale::One));
        assert_eq!(fresh.watchlist.len(), 5);
        assert!(fresh.instrument("eastmoney:118.AU9999").is_some());
        assert!(fresh.instrument("eastmoney:150.110022").is_some());
        assert_eq!(fresh.clone().validated().unwrap(), fresh);
        let configured = crate::model::Settings {
            ths_enabled: true,
            agent_access: true,
            auto_update: true,
            show_change: true,
            watch_scale: None,
            watchlist: Vec::new(),
            ..fresh
        };
        crate::model::save(&settings_path, &configured).unwrap();
        let credentials = crate::credentials::Credentials {
            coingecko: Some(crate::credentials::CoinGeckoKey { key: "fixture".into() }),
            ..Default::default()
        };
        crate::credentials::save(&credentials_path, &credentials).unwrap();
        let (settings, read) = load_profile(&settings_path, &credentials_path);
        assert_eq!(settings.agent_access, !PREVIEW);
        assert_eq!(settings.auto_update, !PREVIEW);
        assert_eq!(settings.ths_enabled, !PREVIEW);
        assert!(settings.show_change);
        assert!(settings.watchlist.is_empty());
        assert_eq!(settings.watch_scale, None);
        assert_eq!(read.coingecko.is_none(), PREVIEW);
        assert_eq!(crate::model::load(&settings_path), configured);
        assert_eq!(crate::credentials::load(&credentials_path), credentials);
        if let Some(profile) = std::env::var_os("CANDLEWICK_CONFIG_DIR") {
            let base = PathBuf::from(profile);
            assert_eq!(config_dir(), if PREVIEW { base.join("preview") } else { base });
        }
    }
}
