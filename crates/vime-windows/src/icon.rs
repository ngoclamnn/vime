//! Window icon.
//!
//! The `.exe` already carries the icon resource (see `vime-gui/build.rs`), but
//! the taskbar button and Alt-Tab use the *window* icon, which the toolkit does
//! not set. Assigning it explicitly also refreshes the shell's cached entry.

use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::UI::Shell::ExtractIconExW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SendMessageW,
    ICON_BIG, ICON_SMALL, WM_SETICON,
};

static FOUND: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn find_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let pid = lparam as *const u32;
    let mut window_pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut window_pid);

    if window_pid != *pid || IsWindowVisible(hwnd) == 0 {
        return 1;
    }

    // The Slint window is the only visible top-level window with a title.
    let mut title = [0u16; 8];
    let len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
    if len > 0 {
        FOUND.store(hwnd as isize, Ordering::Relaxed);
        return 0;
    }
    1
}

/// Apply the executable's icon to Vime's main window.
///
/// Returns `false` while the window is not created yet, so callers can retry.
pub fn apply_window_icon() -> bool {
    unsafe {
        let pid = std::process::id();
        FOUND.store(0, Ordering::Relaxed);
        EnumWindows(Some(find_window), &pid as *const u32 as LPARAM);

        let hwnd = FOUND.load(Ordering::Relaxed) as HWND;
        if hwnd.is_null() {
            return false;
        }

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
