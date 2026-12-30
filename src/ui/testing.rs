//! Offscreen checks for window and widget rendering.

mod accounts;
mod analysis;
mod gallery;
mod live;
mod panels;
pub use gallery::run;
#[cfg(windows)]
mod d3d;
pub(crate) mod studio;

use std::{path::Path, sync::Arc};

use crate::{
    api,
    app::App,
    market::longbridge::{Account, MarketAccess},
    model::{ColorScheme, Settings, Shared},
    ui::{self, assets::Assets, theme::Palette, widgets},
};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Context, Entity, HeadlessAppContext, IntoElement,
    ParentElement, Render, SharedString, Styled, Window, WindowBounds, WindowOptions, div, px,
    size, test::TestWindowExt,
};

/// The Windows platform created in headless mode uses a stub for text.
/// Obtain DirectWrite (or Core Text) independently of window creation.
fn headless() -> HeadlessAppContext {
    let text = gpui_kit::platform::current_text_system();
    #[cfg(windows)]
    let factory = d3d::factory();
    #[cfg(target_os = "macos")]
    let factory = gpui_kit::platform::current_headless_renderer;
    HeadlessAppContext::with_platform(text, Arc::new(Assets), factory)
}

/// Drive the same Kit root and window options as the app on the headless
/// executor. Only tests wait synchronously for a window to be ready.
pub(crate) fn open_sample<V: Render>(
    cx: &mut HeadlessAppContext,
    mut options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut gpui_kit::App) -> Entity<V> + 'static,
) -> (AnyWindowHandle, Entity<V>) {
    options.show = false;
    options.focus = false;
    let opening = cx.update(|cx| gpui_kit::open_window(options, cx, build));
    cx.foreground_executor().block_test(opening).unwrap()
}

pub(crate) struct Backdrop<V> {
    app: App,
    pub(crate) view: Entity<V>,
    desktop: Option<studio::Desktop>,
}
impl<V: Render> Render for Backdrop<V> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let base = div().relative().size_full();
        let base = if let Some(behind) = self.desktop {
            base.child(behind.draw(cx).absolute().inset_0())
        } else {
            base.bg(Palette::current(&self.app, cx).background)
        };
        base.child(self.view.clone())
    }
}

pub(crate) fn backdrop<V: Render>(
    view: Entity<V>,
    app: &App,
    cx: &mut gpui_kit::App,
) -> Entity<Backdrop<V>> {
    cx.new(|_| Backdrop { app: app.clone(), view, desktop: None })
}

/// Each entry point owns one isolated profile. Keep the executor
/// alive until after the app and its windows are dropped.
fn fixture() -> (tokio::runtime::Runtime, HeadlessAppContext, App) {
    assert!(crate::test_support::isolated_session());
    let mut cx = headless();
    cx.update(gpui_kit::init);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let config = crate::app::config_dir();
    let (shared, _) = Shared::new(
        Settings::default(),
        config.join("settings.json"),
        Default::default(),
        config.join("credentials.json"),
    );
    let app = cx.update(|cx| App::new(cx, runtime.handle().clone(), shared));
    (runtime, cx, app)
}

fn render_png(cx: &mut HeadlessAppContext, window: AnyWindowHandle, name: &str) {
    cx.update_window(window, |_, window, cx| window.render_frame(cx)).unwrap();
    let image = cx.capture_screenshot(window).expect("offscreen renderer");
    assert!(image.width() > 0 && image.height() > 0);
    if let Some(dir) = std::env::var_os("CANDLEWICK_RENDER_DIR") {
        image.save(Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
}

fn chart_live_window(
    cx: &mut HeadlessAppContext,
    app: &App,
    width: f64,
    height: f64,
    model: Entity<ui::chart::model_state::ChartModel>,
) -> AnyWindowHandle {
    let handle = app.clone();
    let options = cx.update(|cx| {
        let mut options = crate::window::window_options(
            cx,
            crate::window::Kind::Workspace,
            "chart-live".to_owned(),
        );
        options.window_bounds = Some(WindowBounds::Windowed(Bounds {
            origin: Default::default(),
            size: size(px(width as f32), px(height as f32)),
        }));
        options
    });
    open_sample(cx, options, move |window, cx| {
        let view = cx.new(|cx| ui::chart::ChartView::with_model(handle.clone(), model, window, cx));
        backdrop(view, &handle, cx)
    })
    .0
}

/// Draw one frame and deliver the frame requests it made. Returns how many
/// animation frames the chart asked for.
fn chart_frame(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> usize {
    // One frame of animation time: the chart measures how long it has been
    // since it last advanced, and the offscreen renderer draws instantly.
    cx.advance_clock(std::time::Duration::from_millis(16));
    cx.update_window(window, |_, window, cx| {
        window.draw(cx).clear(cx);
        window.simulate_next_frame(cx)
    })
    .unwrap()
}

/// Draw frames until the chart stops asking for more. Returns whether it
/// settled within `limit` frames.
fn chart_settle(cx: &mut HeadlessAppContext, window: AnyWindowHandle, limit: usize) -> bool {
    for _ in 0..limit {
        let pending = chart_frame(cx, window);
        cx.run_until_parked();
        if pending == 0 {
            return true;
        }
    }
    false
}

fn chart_png(cx: &mut HeadlessAppContext, window: AnyWindowHandle, name: &str) {
    // The offscreen renderer refreshes the window, which lays every view out
    // again; settle first so the captured frame is the one the chart paints.
    chart_settle(cx, window, 400);
    render_png(cx, window, name);
}

/// A separate entry point keeps visual checks for this feature focused.
pub fn run_asset_ui_checks() {
    let (_runtime, mut cx, app) = fixture();
    accounts::asset_overview_samples(&mut cx, &app);
    println!("asset_ui: focused detail, registration, portfolio and search checks passed");
}
