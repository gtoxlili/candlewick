//! The windows: workspaces, which show the holdings and charts beside the
//! watchlist, and the settings.

use std::{
    future::Future,
    pin::Pin,
    sync::LazyLock,
    task::{Context as TaskContext, Poll},
};

use gpui_kit::{
    Context, FontFeatureTag, FontFeatures, Hsla, Rgba, Styled, Task, Window, WindowAppearance,
};

use crate::app::{App, Topic};

mod access;
pub mod alarms;
pub mod assets;
pub mod breadth;
pub mod changes;
pub mod chart;
mod closes;
pub(crate) mod desktop;
mod discovery;
pub mod glance;
mod grid;
pub mod holdings;
pub(crate) mod hours;
pub(crate) mod instrument_picker;
mod keymap;
pub mod optics;
pub mod prefs;
pub mod prism;
pub mod recap;
pub mod settings;
pub mod study;
#[cfg(feature = "test-support")]
pub mod testing;
pub mod theme;
mod ticker;
pub mod watch;
pub mod widgets;
pub mod workspace;

/// Hold the returned task in the view; dropping it stops observation.
pub fn observe<V: 'static>(
    app: &App,
    topic: Topic,
    cx: &mut Context<V>,
    mut changed: impl FnMut(&mut V, &mut Context<V>) + 'static,
) -> Task<()> {
    on_change(app, topic, cx, move |view, cx| {
        changed(view, cx);
        cx.notify();
    })
}

/// For a selective subscription the caller decides whether a visible value
/// actually changed. In particular live quotes needn't redraw history.
fn on_change<V: 'static>(
    app: &App,
    topic: Topic,
    cx: &mut Context<V>,
    mut changed: impl FnMut(&mut V, &mut Context<V>) + 'static,
) -> Task<()> {
    let mut receiver = app.subscribe(topic);
    cx.spawn(async move |view, cx| {
        while receiver.changed().await.is_ok() {
            if view.update(cx, |view, cx| changed(view, cx)).is_err() {
                break;
            }
        }
    })
}

/// High-rate readings: unsubscribe entirely while the OS cannot show a
/// single pixel, then read the latest state once on return. The callback
/// owns invalidation so a frozen selection can stay completely still.
fn while_visible<V: 'static>(
    app: &App,
    topic: Topic,
    w: &mut Window,
    cx: &mut Context<V>,
    read: fn(&mut V, &mut Context<V>),
) -> gpui_kit::Subscription {
    let app = app.clone();
    let mut live = w.is_visible().then(|| on_change(&app, topic, cx, read));
    cx.observe_window_visibility(w, move |this, state, _, cx| {
        if state.is_visible() {
            live = Some(on_change(&app, topic, cx, read));
            read(this, cx);
        } else {
            live.take();
        }
    })
}

/// Hold the returned task in the view; dropping it stops observation.
pub fn observe_in<V: 'static>(
    app: &App,
    topic: Topic,
    window: &Window,
    cx: &mut Context<V>,
    mut changed: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Task<()> {
    let mut receiver = app.subscribe(topic);
    cx.spawn_in(window, async move |view, cx| {
        while receiver.changed().await.is_ok() {
            if view
                .update_in(cx, |view, window, cx| {
                    changed(view, window, cx);
                    cx.notify();
                })
                .is_err()
            {
                break;
            }
        }
    })
}

/// Update the native title on locale changes. Hold the task in the view.
pub fn observe_title<V: 'static>(
    app: &App,
    window: &Window,
    cx: &mut Context<V>,
    mut title: impl FnMut(&mut V, &mut Context<V>) -> String + 'static,
) -> Task<()> {
    observe_in(app, Topic::Locale, window, cx, move |view, window, cx| {
        window.set_window_title(&title(view, cx));
    })
}

/// Future wrapper that aborts the underlying Tokio task if the GPUI `Task` is dropped.
pub struct RunTask<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for RunTask<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl<T> Future for RunTask<T> {
    type Output = Result<T, tokio::task::JoinError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx)
    }
}

/// Run an API future on Tokio. Await it in `cx.spawn`, then use `view.update(cx, ...)` and `cx.notify()`.
/// Dropping the enclosing GPUI `Task` aborts the Tokio task automatically.
pub fn run<F>(app: &App, future: F) -> RunTask<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    RunTask(app.spawn(future))
}

/// Shared OpenType `tnum` feature list without per-call heap allocations.
pub fn tabular_features() -> FontFeatures {
    const TNUM: FontFeatureTag = FontFeatureTag::expect_valid(*b"tnum");
    static TABULAR: LazyLock<FontFeatures> = LazyLock::new(|| FontFeatures::new([(TNUM, 1)]));
    TABULAR.clone()
}

/// Keep the system font while making digits equal width.
pub fn tabular<T: Styled>(element: T) -> T {
    element.font_features(tabular_features())
}

/// Cubic ease-out on `0..=1`.
pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// Interpolate two colors in RGBA space so contrasting hues never rainbow through intermediate hues.
pub fn mix_color(a: Hsla, b: Hsla, t: f64) -> Hsla {
    let t = t.clamp(0., 1.) as f32;
    let a: Rgba = a.into();
    let b: Rgba = b.into();
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

fn dark(appearance: WindowAppearance) -> bool {
    matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

/// Install appearance and settings observers; keep the returned tasks in the view.
pub fn setup<V: 'static>(app: &App, window: &mut Window, cx: &mut Context<V>) -> Vec<Task<()>> {
    theme::apply(app, dark(window.appearance()), cx);
    let handle = app.clone();
    cx.observe_window_appearance(window, move |_, window, cx| {
        theme::apply(&handle, dark(window.appearance()), cx);
        cx.notify();
    })
    .detach();
    let handle = app.clone();
    let mut appearance = app.shared().model().settings.appearance;
    vec![observe_in(app, Topic::Settings, window, cx, move |_, w, cx| {
        let pref = handle.shared().model().settings.appearance;
        let is_dark = if pref != appearance {
            dark(w.appearance())
        } else {
            gpui_kit::component::Theme::global(cx).is_dark()
        };
        appearance = pref;
        theme::apply(&handle, is_dark, cx);
    })]
}

/// Draw the common window title bar over the system material.
pub fn frame(title: String, cx: &gpui_kit::App) -> gpui_kit::Div {
    use gpui_kit::{ParentElement, component::TitleBar, div};
    div().size_full().flex().flex_col().bg(theme::glass(cx)).child(
        TitleBar::new()
            .bg(gpui_kit::component::Theme::global(cx).transparent)
            .child(div().whitespace_nowrap().child(title)),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Settings, Shared};
    use gpui_kit::{AppContext, TestAppContext, WindowVisibility};

    #[test]
    fn covered_readers_stop_and_receive_one_fresh_snapshot_on_return() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut test = TestAppContext::single();
        let (shared, _) = Shared::new(
            Settings::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let app = test.update(|cx| App::new(cx, runtime.handle().clone(), shared));
        let cx = test.add_empty_window();
        struct Count {
            reads: u64,
            lease: Option<gpui_kit::Subscription>,
        }
        let view = cx.update(|w, cx| {
            cx.new(|cx| Count {
                reads: 0,
                lease: Some(while_visible(&app, Topic::Quotes, w, cx, |this: &mut Count, _| {
                    this.reads += 1;
                })),
            })
        });
        let seen = |cx: &gpui_kit::App| view.read(cx).reads;
        app.notify(Topic::Quotes);
        cx.run_until_parked();
        assert_eq!(cx.read(seen), 1);
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        for _ in 0..70 {
            app.notify(Topic::Quotes);
            cx.run_until_parked();
        }
        assert_eq!(cx.read(seen), 1);
        cx.simulate_visibility_change(WindowVisibility::Visible);
        cx.run_until_parked();
        assert_eq!(cx.read(seen), 2);
        app.notify(Topic::Quotes);
        cx.run_until_parked();
        assert_eq!(cx.read(seen), 3);
        cx.update(|_, cx| view.update(cx, |v, _| v.lease = None));
        app.notify(Topic::Quotes);
        cx.run_until_parked();
        assert_eq!(cx.read(seen), 3, "a collapsed sidebar owns no high-frequency tasks");
    }
}
