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
mod hook;

#[cfg(windows)]
pub use hook::{
    disable, enable, is_enabled, run, set_config, set_injection, InjectionMethod, VimeState,
};

/// Placeholder for non-Windows builds.
#[cfg(not(windows))]
pub fn unsupported() -> &'static str {
    "vime-windows only supports Windows; use the IBus/Fcitx5 backend on Linux"
}
