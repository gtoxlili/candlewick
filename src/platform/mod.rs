//! Everything that differs between macOS and Windows, behind one set of
//! names: the system bar (`bar`), window chrome (`window`), the system proxy
//! (`proxy`), login items, pauses and opening links. Each system's module
//! provides the same items; callers never branch on the platform.

#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("Candlewick runs on macOS and Windows.");

/// A key with the platform's command modifier: `primary!("k")` is ⌘K on
/// macOS and Ctrl+K on Windows.
#[cfg(target_os = "macos")]
macro_rules! primary {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! primary {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use self::macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

pub fn open_url(url: &str) {
    if !crate::app::offscreen() {
        launch_url(url);
    }
}

// The Windows code that makes no system calls, built for tests everywhere.
#[cfg(all(test, not(windows)))]
#[allow(dead_code)]
#[path = "windows/portable/mod.rs"]
mod windows_portable;

/// Why streaming is paused: in each case nobody can see the bar.
#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum Pause {
    SystemSleep = 1 << 0,
    DisplaySleep = 1 << 1,
    /// Another user's session is on screen (fast user switching), or, on
    /// Windows, the session is locked.
    SessionInactive = 1 << 2,
}
