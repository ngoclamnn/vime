//! Native chrome helpers for the settings window.
//!
//! The window draws its own title bar (see `crates/vime-gui/ui/main.slint`),
//! so the caption buttons have no toolkit API to call: they have to reach the
//! Win32 window directly. DWM also provides the Windows 11 frame (rounded
//! corners and the hairline border) that the drawn frame replaces.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, ShowWindow, SW_MINIMIZE,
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

/// The handle of this process's only visible top-level window.
///
/// Returns `None` while the window is not created yet.
pub fn window_handle() -> Option<HWND> {
    unsafe {
        let pid = std::process::id();
        FOUND.store(0, Ordering::Relaxed);
        EnumWindows(Some(find_window), &pid as *const u32 as LPARAM);

        let hwnd = FOUND.load(Ordering::Relaxed) as HWND;
        if hwnd.is_null() {
            None
        } else {
            Some(hwnd)
        }
    }
}

/// Minimize the settings window to the taskbar.
///
/// The frameless window has no system caption button, so the one drawn in the
/// app header ends up here.
pub fn minimize_window() -> bool {
    let Some(hwnd) = window_handle() else {
        return false;
    };
    unsafe { ShowWindow(hwnd, SW_MINIMIZE) != 0 }
}

/// Give the window the Windows 11 look: rounded corners and the hairline
/// border that follows them.
///
/// Windows 11 only rounds the corners of windows that keep their frame, so a
/// window that draws its own title bar has to ask DWM for it explicitly
/// (`DWMWA_WINDOW_CORNER_PREFERENCE`, Windows 11 22H2 and later). The radius
/// itself stays the system one.
pub fn apply_window_chrome() -> bool {
    let Some(hwnd) = window_handle() else {
        return false;
    };

    let preference = DWMWCP_ROUND;
    // COLORREF for #F0DFB4, the warm border colour of the window.
    let border: u32 = 0x00B4_DFF0;

    unsafe {
        let rounded = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &preference as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        ) == 0;
        let bordered = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        ) == 0;
        // The border colour needs Windows 11 as well, but it is only a
        // nicety: the rounded corners are what matters.
        rounded || bordered
    }
}
