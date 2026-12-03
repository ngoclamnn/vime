//! Windows keyboard hook and Unicode injection.
//!
//! The public surface is intentionally small so the GUI can drive it:
//!
//! * [`run`] installs a low-level keyboard hook (`WH_KEYBOARD_LL`) and pumps
//!   messages until the process exits.
//! * [`enable`] / [`disable`] toggle Vietnamese input from the tray or a hotkey.
//!
//! Everything is `cfg(windows)`; on other platforms the module is empty so the
//! workspace still builds on Linux for development.

#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod icon;
#[cfg(windows)]
mod single_instance;

#[cfg(windows)]
pub use autostart::set_autostart;
#[cfg(windows)]
pub use hook::{
    disable, enable, is_enabled, run, set_config, set_fix_browser_omnibox, set_toggle_hotkey,
    ToggleHotkey, VimeState,
};
#[cfg(windows)]
pub use icon::apply_window_icon;
#[cfg(windows)]
pub use single_instance::{
    ensure_single_instance, signal_already_running, take_activation_request,
};

/// No-op on other platforms; keeps the GUI platform-independent.
#[cfg(not(windows))]
pub fn ensure_single_instance() -> bool {
    true
}

/// No-op on other platforms; keeps the GUI platform-independent.
#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> std::io::Result<()> {
    Ok(())
}

/// No-op on other platforms.
#[cfg(not(windows))]
pub fn apply_window_icon() -> bool {
    false
}

/// Placeholder for non-Windows builds.
#[cfg(not(windows))]
pub fn unsupported() -> &'static str {
    "vime-windows only supports Windows; use the IBus/Fcitx5 backend on Linux"
}
