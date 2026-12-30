use gpui_kit::{AnyWindowHandle, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, ShowWindow},
};

use crate::app::App;

/// Where a title bar's own content starts: after the traffic lights on
/// macOS, after a margin on Windows.
pub const TITLE_BAR_LEADING: f32 = 12.;

/// Shows or hides a workspace's sidebar.
pub const TOGGLE_SIDEBAR: &str = "ctrl-b";

pub const ACTIVATION_RAISES_WINDOWS: bool = false;

pub fn init(app: &App, cx: &mut gpui_kit::App) {
    // GPUI Fast's D3D11 hooks are shared by every window. They can run on
    // the frame thread. Record a generation only, never call into GPUI.
    use crate::ui::prism::device::DEVICE;
    gpui_renderer_d3d11::fast::set_device_removed_hook(|_| DEVICE.lost());
    gpui_renderer_d3d11::fast::set_present_hook(|_, _, status| {
        if status >= 0 {
            DEVICE.presented();
        } else {
            DEVICE.lost();
        }
    });
    super::theme::display_options().install(app, cx);
}
pub fn relabel(_cx: &mut gpui_kit::App) {}

pub fn will_show(_cx: &mut gpui_kit::App) {
    super::set_efficiency_mode(false);
}

pub fn will_show_panel(_cx: &mut gpui_kit::App) {
    super::set_efficiency_mode(false);
}

pub fn raise(_app: &App, cx: &mut gpui_kit::App, window: AnyWindowHandle) {
    let _ = window.update(cx, |_, window, _| bring_to_front(window));
}

fn hwnd(window: &Window) -> Option<HWND> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { return None };
    Some(HWND(handle.hwnd.get() as *mut _))
}

pub fn is_unminimized(window: &Window) -> bool {
    hwnd(window).is_none_or(|hwnd| {
        // SAFETY: the handle belongs to the live GPUI window.
        !unsafe { IsIconic(hwnd) }.as_bool()
    })
}

pub fn bring_to_front(window: &Window) {
    if let Some(hwnd) = hwnd(window) {
        // SAFETY: the handle belongs to the live GPUI window.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
        }
    }
    window.activate_window();
}

pub fn did_close_all(_cx: &mut gpui_kit::App) {
    super::set_efficiency_mode(true);
}

/// Reuse an existing topmost tool window without taking focus from
/// the document or application behind it.
pub(crate) fn keep_visible(window: &Window) {
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    if let Some(hwnd) = hwnd(window) {
        // SAFETY: GPUI owns this HWND. No position or size is changed.
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}
