//! Per-session kernel objects shared by the daemon and the settings window.
//!
//! Vime runs as two processes: a long-lived background daemon (tray + hook)
//! and a short-lived Slint settings window. They share no memory, only a few
//! named objects:
//!
//! * one mutex per role, so a second daemon stays silent and a second settings
//!   launch just pokes the window that is already open;
//! * `vime-settings-activate`, pinged by that second launch;
//! * `vime-config-changed`, pinged by the settings window after it saves, so
//!   the daemon reloads the config file;
//! * `vime-quit`, pinged by the daemon's “Thoát Vime” so an open settings
//!   window closes with it.
//!
//! The config file itself is the shared state (atomic temp-file + rename), so
//! the events only say "something changed", never carry a payload.

use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, SetEvent, WaitForSingleObject,
    EVENT_MODIFY_STATE, SYNCHRONIZATION_SYNCHRONIZE,
};

/// Background process guard.
const DAEMON_MUTEX: &str = "Local\\vime-daemon";
/// Settings window guard.
const SETTINGS_MUTEX: &str = "Local\\vime-settings";
/// Bring the running settings window to the front.
const ACTIVATE_EVENT: &str = "Local\\vime-settings-activate";
/// The settings window wrote the config file.
const CONFIG_EVENT: &str = "Local\\vime-config-changed";
/// The daemon is quitting; close the settings window too.
const QUIT_EVENT: &str = "Local\\vime-quit";

/// Handles are intentionally never closed: the kernel releases them when the
/// process exits, and the mutexes must stay alive for the process lifetime.
static ACTIVATION_EVENT_HANDLE: AtomicUsize = AtomicUsize::new(0);
static CONFIG_EVENT_HANDLE: AtomicUsize = AtomicUsize::new(0);
static QUIT_EVENT_HANDLE: AtomicUsize = AtomicUsize::new(0);

fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create_event(name: &str) -> HANDLE {
    let name = wide(name);
    // Auto-reset, initially non-signaled.
    unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) }
}

fn store_event(name: &str) -> usize {
    let handle = create_event(name);
    if handle.is_null() {
        0
    } else {
        handle as usize
    }
}

fn signal(name: &str) {
    let name = wide(name);
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !handle.is_null() {
            SetEvent(handle);
            CloseHandle(handle);
        }
    }
}

fn wait(handle: usize) -> bool {
    if handle == 0 {
        return false;
    }
    unsafe { WaitForSingleObject(handle as HANDLE, 0) == WAIT_OBJECT_0 }
}

/// Take a named mutex for the lifetime of the process.
///
/// Returns `true` when this process is the first one; `false` when another
/// instance already owns the name (the extra handle is closed again).
fn acquire(name: &str) -> bool {
    let name = wide(name);
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0 /* no early ownership */, name.as_ptr()) };
    if handle.is_null() {
        // The guard could not be created; prefer running over blocking.
        return true;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(handle) };
        return false;
    }
    true
}

/// Take the daemon guard and create the events the daemon listens on.
pub fn ensure_daemon_instance() -> bool {
    QUIT_EVENT_HANDLE.store(store_event(QUIT_EVENT), Ordering::Relaxed);
    CONFIG_EVENT_HANDLE.store(store_event(CONFIG_EVENT), Ordering::Relaxed);
    acquire(DAEMON_MUTEX)
}

/// Whether a Vime daemon is already running in this user session.
pub fn daemon_running() -> bool {
    let name = wide(DAEMON_MUTEX);
    unsafe {
        let handle = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if handle.is_null() {
            return false;
        }
        CloseHandle(handle);
        true
    }
}

/// Take the settings guard and create the events it listens on.
pub fn ensure_settings_instance() -> bool {
    let handle = store_event(ACTIVATE_EVENT);
    ACTIVATION_EVENT_HANDLE.store(handle, Ordering::Relaxed);
    QUIT_EVENT_HANDLE.store(store_event(QUIT_EVENT), Ordering::Relaxed);
    acquire(SETTINGS_MUTEX)
}

/// Ask the running settings window to come to the front.
pub fn signal_settings_instance() {
    signal(ACTIVATE_EVENT);
}

/// Consume an activation request, if any.
pub fn take_settings_activation() -> bool {
    wait(ACTIVATION_EVENT_HANDLE.load(Ordering::Relaxed))
}

/// Tell the daemon that the config file was rewritten.
pub fn signal_config_changed() {
    signal(CONFIG_EVENT);
}

/// Consume a config-change notification, if any.
pub fn take_config_changed() -> bool {
    wait(CONFIG_EVENT_HANDLE.load(Ordering::Relaxed))
}

/// Tell an open settings window that the daemon is shutting down.
pub fn signal_quit() {
    signal(QUIT_EVENT);
}

/// Consume a quit request, if any.
pub fn take_quit_request() -> bool {
    wait(QUIT_EVENT_HANDLE.load(Ordering::Relaxed))
}
