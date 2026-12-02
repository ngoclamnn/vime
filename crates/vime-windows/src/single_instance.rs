//! Single-instance guard.
//!
//! A named mutex held for the lifetime of the process marks this instance as
//! the only one. When another Vime is already running, the new process exits
//! after pinging the running one through a named event, which then shows its
//! settings window: the user's second click becomes "open Vime" instead of a
//! second hook and a duplicate tray icon.

use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
};

/// Per-session names: one Vime per user session.
const MUTEX_NAME: &str = "Local\\vime-single-instance";
const ACTIVATE_NAME: &str = "Local\\vime-single-instance-activate";

/// Auto-reset event created by the first instance, pinged by later ones.
static ACTIVATION_EVENT: AtomicUsize = AtomicUsize::new(0);

fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Returns `true` when this process owns the instance guard and may continue;
/// `false` when another Vime is already running (this process should exit,
/// optionally after calling [`signal_already_running`]).
pub fn ensure_single_instance() -> bool {
    // The running instance must listen for activation pings, so create the
    // event before the mutex check.
    let activate = wide(ACTIVATE_NAME);
    unsafe {
        // Auto-reset, initially non-signaled.
        let handle = CreateEventW(std::ptr::null(), 0, 0, activate.as_ptr());
        if !handle.is_null() {
            ACTIVATION_EVENT.store(handle as usize, Ordering::Relaxed);
        }
    }

    let name = wide(MUTEX_NAME);
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0 /* no early ownership */, name.as_ptr()) };
    if handle.is_null() {
        // The guard could not be created; prefer running over blocking.
        return true;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(handle) };
        return false;
    }
    // Both handles are intentionally never closed: the mutex must mark this
    // instance and the event must stay receive-able for its whole lifetime.
    // The kernel releases them at process exit.
    true
}

/// Ping the running instance so it brings its settings window to the front.
/// Called by a second instance right before it exits.
pub fn signal_already_running() {
    let name = wide(ACTIVATE_NAME);
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !handle.is_null() {
            SetEvent(handle);
            CloseHandle(handle);
        }
    }
}

/// Poll-style check for the running instance: `true` exactly when another
/// process asked this one to come to the front, and consumes the request.
pub fn take_activation_request() -> bool {
    let handle = ACTIVATION_EVENT.load(Ordering::Relaxed) as HANDLE;
    if handle.is_null() {
        return false;
    }
    unsafe { WaitForSingleObject(handle, 0) == WAIT_OBJECT_0 }
}
