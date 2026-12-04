//! Window icon.
//!
//! The `.exe` already carries the icon resource (see `vime-gui/build.rs`), but
//! the taskbar button and Alt-Tab use the *window* icon, which the toolkit does
//! not set. Assigning it explicitly also refreshes the shell's cached entry.

use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::UI::Shell::ExtractIconExW;
use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, ICON_BIG, ICON_SMALL, WM_SETICON};

use crate::window::window_handle;

/// Apply the executable's icon to Vime's main window.
///
/// Returns `false` while the window is not created yet, so callers can retry.
pub fn apply_window_icon() -> bool {
    unsafe {
        let Some(hwnd) = window_handle() else {
            return false;
        };

        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let exe: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut big = std::ptr::null_mut();
        let mut small = std::ptr::null_mut();
        let count = ExtractIconExW(exe.as_ptr(), 0, &mut big, &mut small, 1);
        if count == 0 {
            return false;
        }

        if !big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, big as LPARAM);
        }
        if !small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small as LPARAM);
        }
        true
    }
}
