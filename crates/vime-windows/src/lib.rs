//! Windows keyboard hook, Unicode injection and the daemon/settings plumbing.
//!
//! The public surface is intentionally small so the GUI can drive it:
//!
//! * [`run`] installs a low-level keyboard hook (`WH_KEYBOARD_LL`) and pumps
//!   messages until the process exits.
//! * [`apply_settings`] pushes a loaded [`vime_config::Settings`] into the hook.
//! * [`VimeState`] toggles Vietnamese input from the tray or a hotkey.
//! * [`ipc`] exposes the named objects used by the two Vime processes.
//!
//! Everything is `cfg(windows)`; on other platforms the module only keeps the
//! no-ops needed so the workspace still builds on Linux for development.

#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod dpi;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod icon;
#[cfg(windows)]
mod ipc;
#[cfg(windows)]
mod message_loop;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use autostart::set_autostart;
#[cfg(windows)]
pub use dpi::set_dpi_awareness;
#[cfg(windows)]
pub use hook::{
    apply_settings, disable, enable, is_enabled, run, set_config, set_fix_browser_omnibox,
    set_toggle_hotkey, ToggleHotkey, VimeState,
};
#[cfg(windows)]
pub use icon::apply_window_icon;
#[cfg(windows)]
pub use ipc::{
    daemon_running, ensure_daemon_instance, ensure_settings_instance, signal_config_changed,
    signal_quit, signal_settings_instance, take_config_changed, take_quit_request,
    take_settings_activation,
};
#[cfg(windows)]
pub use message_loop::{quit_message_loop, run_message_loop};
#[cfg(windows)]
pub use window::{apply_window_chrome, minimize_window};

/// No-op on other platforms; keeps the GUI platform-independent.
#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> std::io::Result<()> {
    Ok(())
}

/// No-op on other platforms.
#[cfg(not(windows))]
pub fn set_dpi_awareness() {}

/// No-op on other platforms.
#[cfg(not(windows))]
pub fn apply_window_icon() -> bool {
    false
}

/// No-op on other platforms.
#[cfg(not(windows))]
pub fn minimize_window() -> bool {
    false
}

/// No-op on other platforms.
#[cfg(not(windows))]
pub fn apply_window_chrome() -> bool {
    false
}

/// Placeholder for non-Windows builds.
#[cfg(not(windows))]
pub fn unsupported() -> &'static str {
    "vime-windows only supports Windows; use the IBus/Fcitx5 backend on Linux"
}
