//! Minimal Win32 message pump with a periodic wake-up.
//!
//! The daemon needs a message loop because the tray icon lives in a hidden
//! window and menu clicks arrive through it, plus a periodic tick to poll tray
//! events, hotkey toggles and config-change notifications. Slint used to
//! provide both; the daemon no longer links a UI toolkit.

use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, PostQuitMessage, TranslateMessage,
    MSG, PM_REMOVE, QS_ALLINPUT, WM_QUIT,
};

/// How often `poll` runs when no window message arrives.
const TICK_MS: u32 = 120;

/// Pump messages on the calling thread and call `poll` after each burst.
///
/// `poll` runs on this thread, so it may touch thread-local tray state.
/// Returns when [`quit_message_loop`] is called.
pub fn run_message_loop(poll: fn()) {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        unsafe {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        poll();

        unsafe {
            // Sleeps until the next window message or the tick timeout; the
            // message is then picked up by the `PeekMessageW` loop above.
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, TICK_MS, QS_ALLINPUT);
        }
    }
}

/// Leave [`run_message_loop`].
pub fn quit_message_loop() {
    unsafe { PostQuitMessage(0) };
}
