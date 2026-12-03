//! Process DPI awareness for the daemon.
//!
//! The daemon no longer opens a Slint window, so winit never asks Windows for
//! per-monitor DPI awareness in that process. Without it DWM bitmap-stretches
//! the native tray menu from 96 DPI, which looks blurred on a scaled display.
//! `muda` (tray-icon's menu backend) detects the unaware process and assumes
//! 96 DPI on purpose, so awareness has to be set before the tray is built.

use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

/// Opt this process into per-monitor v2 DPI awareness.
///
/// Does nothing when the awareness was already set (manifest or an earlier
/// call); the failure is harmless and there is no useful fallback.
pub fn set_dpi_awareness() {
    // SAFETY: plain Win32 call, no pointers or borrowed state.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}
