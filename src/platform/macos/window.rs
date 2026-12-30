use std::time::Duration;

use gpui_kit::{ActivationPolicy, AnyWindowHandle, KeyBinding, Menu, MenuItem, Window, actions};
use objc2::{AnyThread, MainThreadMarker, runtime::AnyObject};
use objc2_app_kit::{NSAboutPanelOptionCredits, NSApplication, NSView};
use objc2_foundation::{NSAttributedString, NSDictionary, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{app::App, window};

actions!(candlewick, [About, Settings, Hide, HideOthers, ShowAll, Minimize, Close, Quit]);

/// Where a title bar's own content starts: after the traffic lights on
/// macOS, after a margin on Windows.
pub const TITLE_BAR_LEADING: f32 = 80.;

/// Shows or hides a workspace's sidebar.
pub const TOGGLE_SIDEBAR: &str = "ctrl-cmd-s";

pub const ACTIVATION_RAISES_WINDOWS: bool = true;

fn display_options() -> crate::ui::theme::DisplayOptions {
    let workspace = objc2_app_kit::NSWorkspace::sharedWorkspace();
    crate::ui::theme::DisplayOptions {
        reduce_motion: workspace.accessibilityDisplayShouldReduceMotion(),
        solid: workspace.accessibilityDisplayShouldReduceTransparency(),
        contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
    }
}

fn observe_display(app: &App, cx: &mut gpui_kit::App) {
    use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
    use objc2_foundation::NSNotification;
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let app = app.clone();
    display_options().install(&app, cx);
    let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        let handle = app.clone();
        app.on_gpui(move |cx| display_options().install(&handle, cx));
    });
    // SAFETY: a process-lifetime observer of a constant notification.
    // The posting thread only queues an update on the GPUI main thread.
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
            None,
            None,
            &block,
        )
    };
    std::mem::forget(token);
}

pub fn init(app: &App, cx: &mut gpui_kit::App) {
    observe_display(app, cx);
    let handle = app.clone();
    cx.on_action(move |_: &Settings, _| {
        let _ = window::open_settings(&handle);
    });
    cx.on_action(|_: &About, _| {
        let mtm = MainThreadMarker::new().expect("menu actions run on the main thread");
        let text = NSString::from_str(&format!(
            "{}\n© 2026 Hangzhou Healing Era Technology Co., Ltd",
            t!("appMenu.tagline")
        ));
        let credits = NSAttributedString::initWithString(NSAttributedString::alloc(), &text);
        let credits: &NSAttributedString = &credits;
        let object: &AnyObject = credits.as_ref();
        // SAFETY: the credits option accepts an attributed string.
        unsafe {
            let options = NSDictionary::<NSString, AnyObject>::from_slices(
                &[NSAboutPanelOptionCredits],
                &[object],
            );
            NSApplication::sharedApplication(mtm).orderFrontStandardAboutPanelWithOptions(&options);
        }
    });
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.minimize_window());
        }
    });
    cx.on_action(|_: &Close, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    });
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([
        KeyBinding::new("cmd-,", Settings, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-w", Close, None),
    ]);
    relabel(cx);
}

pub fn relabel(cx: &mut gpui_kit::App) {
    use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
    cx.set_menus([
        Menu::new(crate::app::NAME).items([
            MenuItem::action(t!("appMenu.about"), About),
            MenuItem::action(t!("tray.settings"), Settings),
            MenuItem::separator(),
            MenuItem::action(t!("appMenu.hide"), Hide),
            MenuItem::action(t!("appMenu.hideOthers"), HideOthers),
            MenuItem::action(t!("appMenu.showAll"), ShowAll),
            MenuItem::separator(),
            MenuItem::action(t!("tray.quit"), Quit),
        ]),
        Menu::new(t!("appMenu.edit")).items([
            MenuItem::action(t!("appMenu.undo"), Undo),
            MenuItem::action(t!("appMenu.redo"), Redo),
            MenuItem::separator(),
            MenuItem::action(t!("appMenu.cut"), Cut),
            MenuItem::action(t!("appMenu.copy"), Copy),
            MenuItem::action(t!("appMenu.paste"), Paste),
            MenuItem::action(t!("appMenu.selectAll"), SelectAll),
        ]),
        Menu::new(t!("appMenu.view")).items([
            MenuItem::action(t!("workspace.search"), crate::ui::workspace::actions::Search),
            MenuItem::action(t!("appMenu.newWindow"), crate::ui::workspace::actions::NewWindow),
            MenuItem::separator(),
            MenuItem::action(
                t!("workspace.toggleSidebar"),
                crate::ui::workspace::actions::ToggleSidebar,
            ),
            MenuItem::action(t!("watch.market"), crate::ui::workspace::actions::ShowMarket),
            MenuItem::action(t!("study.title"), crate::ui::workspace::actions::ShowComparison),
            MenuItem::action(t!("recap.title"), crate::ui::workspace::actions::ShowRecap),
            MenuItem::action(t!("watch.alarm"), crate::ui::workspace::actions::ShowAlerts),
            MenuItem::action(t!("workspace.holdings"), crate::ui::workspace::actions::ShowHoldings),
            MenuItem::action(t!("workspace.back"), crate::ui::workspace::actions::Back),
            MenuItem::action(t!("workspace.forward"), crate::ui::workspace::actions::Forward),
        ]),
        Menu::new(t!("appMenu.window")).items([
            MenuItem::action(t!("guide.title"), crate::ui::workspace::actions::Guide),
            MenuItem::separator(),
            MenuItem::action(t!("appMenu.minimize"), Minimize),
            MenuItem::action(t!("appMenu.closeWindow"), Close),
        ]),
    ]);
    // AppKit otherwise discovers only the literal English menu title.
    // A language change replaces the entire NSMenu tree.
    gpui_kit::component::menu::set_window_menu(t!("appMenu.window"), cx);
}

/// A window is about to open: the app shows in the Dock and the app switcher
/// while it does.
pub fn will_show(cx: &mut gpui_kit::App) {
    cx.set_activation_policy(ActivationPolicy::Regular);
}

/// The search panel is about to show: a panel of an accessory app, it
/// leaves the Dock and the app switcher alone.
pub fn will_show_panel(_cx: &mut gpui_kit::App) {}

/// Brings `window` forward. Right after the app leaves the accessory policy
/// AppKit ignores an activation, so it is asked once more a moment later.
pub fn raise(app: &App, cx: &mut gpui_kit::App, window: AnyWindowHandle) {
    let _ = window.update(cx, |_, window, _| bring_to_front(window));
    let handle = app.clone();
    app.spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        handle.on_gpui(move |cx| {
            cx.activate(true);
            let _ = window.update(cx, |_, window, _| bring_to_front(window));
        });
    });
}

fn with_native_window<R>(
    window: &Window,
    f: impl FnOnce(&objc2_app_kit::NSWindow) -> R,
) -> Option<R> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    // SAFETY: GPUI owns this NSView and calls this function on its main thread.
    let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
    view.window().map(|window| f(&window))
}

pub fn is_unminimized(window: &Window) -> bool {
    with_native_window(window, |window| !window.isMiniaturized()).unwrap_or(true)
}

pub fn bring_to_front(window: &Window) {
    with_native_window(window, |native| {
        if native.isMiniaturized() {
            native.deminiaturize(None);
        }
        native.orderFrontRegardless();
    });
    window.activate_window();
}

pub fn did_close_all(cx: &mut gpui_kit::App) {
    cx.set_activation_policy(ActivationPolicy::Accessory);
}

/// A desktop quote is an accessory panel. It stays below menus and
/// transient popovers, including our own quick view. Keeping it visible
/// never activates Candlewick or opts an ordinary window into this level.
pub(crate) fn keep_visible(window: &Window) {
    with_native_window(window, |native| {
        native.setLevel(objc2_app_kit::NSFloatingWindowLevel);
        native.setHidesOnDeactivate(false);
        native.orderFrontRegardless();
    });
}
