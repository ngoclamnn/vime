//! Linux input-method backend — **phase 5, not implemented yet**.
//!
//! Vime's engine (`vime-core`) and configuration (`vime-config`) are already
//! platform independent, so the Linux backend only has to translate input
//! events into [`vime_core::Step`] values and apply them to the focused text
//! field. Two integration paths were evaluated:
//!
//! * **IBus** — a small `ibus-engine-simple` process using
//!   `org.freedesktop.IBus.Engine`; every key press goes through the engine and
//!   the resulting `Step` becomes a `commit_text` (plus `delete_surrounding`
//!   for backspaces).
//! * **Fcitx5** — an addon written against the Fcitx5 C API, following the same
//!   `Step { consumed, backspace, text }` contract.
//!
//! IBus is the more portable choice for Ubuntu/GNOME and is the planned first
//! target. The GUI can still be built and run on Linux without this crate; it
//! only powers global typing outside the Vime window.
//!
//! The module intentionally contains no platform bindings yet so that the
//! workspace builds on every host. When the backend lands it should depend on
//! `vime-core`/`vime-config` and be gated behind `cfg(target_os = "linux")`.
#![forbid(unsafe_code)]

/// Current implementation state of the Linux backend.
pub const IMPLEMENTED: bool = false;

/// Short status string suitable for diagnostics or the settings window.
pub fn status() -> &'static str {
    "Linux input backend (IBus/Fcitx5) is planned for phase 5 and not implemented yet"
}
