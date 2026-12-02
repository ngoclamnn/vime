//! Low-level keyboard hook and Unicode injection (Windows only).
//!
//! The hook is installed with `WH_KEYBOARD_LL`, which requires no elevated
//! privileges for normal input. Every intercepted key is fed to the shared
//! [`Engine`](vime_core::Engine); the resulting [`Step`] is applied with
//! `SendInput`. Injected events carry `LLKHF_INJECTED` and are ignored, which
//! prevents feedback loops.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};

use vime_core::{Engine, EngineConfig, Step};
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, GetKeyboardState, SendInput, ToUnicodeEx, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VK_BACK, VK_CAPITAL,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LCONTROL, VK_LEFT, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, SetWindowsHookExW,
    UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

static ENABLED: AtomicBool = AtomicBool::new(true);
static ALT_Z_DOWN: AtomicBool = AtomicBool::new(false);

/// Selected toggle hotkey: 0 = Alt+Z, 1 = Ctrl + Left Shift.
const HOTKEY_ALT_Z: u8 = 0;
const HOTKEY_CTRL_SHIFT: u8 = 1;
static TOGGLE_HOTKEY: AtomicU8 = AtomicU8::new(HOTKEY_ALT_Z);
/// Set when a non-modifier key was pressed between Ctrl and Shift, which
/// disqualifies the combination from toggling (e.g. Ctrl+Shift+A).
static COMBO_DIRTY: AtomicBool = AtomicBool::new(false);

/// Marker `dwExtraInfo` used by scripted keystrokes so the hook can process
/// them during testing while still ignoring its own synthetic input.
const TEST_MARKER: usize = 0x5649_4D45; // "VIME"

/// Set `VIME_DEBUG_ACCEPT_INJECTED=1` to let synthetic input tagged with
/// [`TEST_MARKER`] through (the hook normally ignores every injected event to
/// avoid feedback loops). This writes nothing anywhere; it is purely a test
/// gate.
fn accept_injected() -> bool {
    std::env::var_os("VIME_DEBUG_ACCEPT_INJECTED").is_some()
}

/// Re-export so the GUI can configure injection without depending on
/// `vime-config` directly.
pub use vime_config::ToggleHotkey;

struct EngineState {
    engine: Engine,
    config: EngineConfig,
}

static STATE: LazyLock<Mutex<EngineState>> = LazyLock::new(|| {
    Mutex::new(EngineState {
        engine: Engine::new(EngineConfig::default()),
        config: EngineConfig::default(),
    })
});

/// Public handle used by the GUI.
pub struct VimeState;

impl VimeState {
    pub fn enabled() -> bool {
        ENABLED.load(Ordering::Relaxed)
    }

    pub fn set_enabled(enabled: bool) {
        ENABLED.store(enabled, Ordering::Relaxed);
        if !enabled {
            if let Ok(mut state) = STATE.lock() {
                state.engine.cancel_word();
            }
        }
    }

    pub fn set_engine_config(config: EngineConfig) {
        if let Ok(mut state) = STATE.lock() {
            state.config = config.clone();
            state.engine = Engine::new(config);
        }
    }

    pub fn set_toggle_hotkey(hotkey: ToggleHotkey) {
        TOGGLE_HOTKEY.store(
            match hotkey {
                ToggleHotkey::AltZ => HOTKEY_ALT_Z,
                ToggleHotkey::CtrlShift => HOTKEY_CTRL_SHIFT,
            },
            Ordering::Relaxed,
        );
    }
}

pub fn enable() {
    VimeState::set_enabled(true);
}

pub fn disable() {
    VimeState::set_enabled(false);
}

pub fn is_enabled() -> bool {
    VimeState::enabled()
}

pub fn set_config(config: EngineConfig) {
    VimeState::set_engine_config(config);
}

pub fn set_toggle_hotkey(hotkey: ToggleHotkey) {
    VimeState::set_toggle_hotkey(hotkey);
}

/// Install the hook and run the Windows message loop until the process exits.
///
/// This blocks the calling thread and must run on a thread that has a message
/// queue. Call it from a dedicated thread, then run the Slint event loop on the
/// main thread.
pub fn run() {
    unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), std::ptr::null_mut(), 0);
        if hook.is_null() {
            eprintln!(
                "vime-windows: SetWindowsHookExW failed with error {}",
                GetLastError()
            );
            return;
        }

        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            // The hook runs from the message loop.
        }

        UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    let info = &*(lparam as *const KBDLLHOOKSTRUCT);
    if info.flags & LLKHF_INJECTED != 0 && !(accept_injected() && info.dwExtraInfo == TEST_MARKER) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    let msg = wparam as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = info.vkCode as u16;

    // Toggle VI/EN with the configured hotkey. Track key state to avoid
    // auto-repeat.
    match TOGGLE_HOTKEY.load(Ordering::Relaxed) {
        HOTKEY_CTRL_SHIFT => {
            if is_down && !is_modifier(vk as u32) {
                // Any ordinary key inside the combination disqualifies it
                // (Ctrl+Shift+A, Ctrl+Shift+Left, ...).
                COMBO_DIRTY.store(true, Ordering::Relaxed);
            }
            if is_up
                && (vk == VK_LSHIFT as u16 && ctrl_down() || vk == VK_LCONTROL as u16 && shift_down())
                && !COMBO_DIRTY.load(Ordering::Relaxed)
            {
                let next = !ENABLED.load(Ordering::Relaxed);
                VimeState::set_enabled(next);
            }
            if !ctrl_down() && !shift_down() {
                COMBO_DIRTY.store(false, Ordering::Relaxed);
            }
        }
        _ => {
            // Alt+Z.
            if is_up && vk == 'Z' as u16 {
                ALT_Z_DOWN.store(false, Ordering::Relaxed);
            }
            if is_down && vk == 'Z' as u16 && alt_down() && !ctrl_down() {
                let first_press = !ALT_Z_DOWN.swap(true, Ordering::Relaxed);
                if first_press {
                    let next = !ENABLED.load(Ordering::Relaxed);
                    VimeState::set_enabled(next);
                }
                return 1;
            }
        }
    }

    // Never interfere with shortcuts or our own settings window.
    if ctrl_down() || win_down() || is_own_foreground() {
        if let Ok(mut state) = STATE.lock() {
            state.engine.cancel_word();
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    if !ENABLED.load(Ordering::Relaxed) {
        if is_down {
            if let Ok(mut state) = STATE.lock() {
                state.engine.cancel_word();
            }
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    if is_down {
        match vk {
            VK_BACK => {
                let step = with_engine(|e| e.backspace());
                // With no word in progress the engine has nothing to replay;
                // let the application handle the key itself.
                if step.is_noop() {
                    return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
                }
                apply_step(step);
                return 1;
            }
            VK_SPACE | VK_RETURN | VK_TAB => {
                let step = with_engine(|e| e.boundary());
                apply_step(step);
                // Let the original key through after the replacement.
                return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
            }
            VK_ESCAPE => {
                // First Esc undoes the word being typed (`việt` -> `vieett`);
                // with no word in progress the step is a no-op and the key is
                // given to the application as usual.
                let step = with_engine(|e| e.undo_word());
                if step.is_noop() {
                    return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
                }
                apply_step(step);
                return 1;
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_DELETE
            | VK_PRIOR | VK_NEXT => {
                if let Ok(mut state) = STATE.lock() {
                    state.engine.cancel_word();
                }
                return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
            }
            _ => {}
        }

        // Translate the virtual key into a character using the active layout.
        let mut buffer = [0u16; 8];
        let mut keys = [0u8; 256];
        GetKeyboardState(keys.as_mut_ptr());
        // Our thread never dispatches ordinary key messages, so its cached
        // keyboard state can be stale. Take the modifiers from the physical
        // state so shifted letters are not lower-cased by mistake.
        keys[VK_SHIFT as usize] = if shift_down() { 0x80 } else { 0 };
        keys[VK_CAPITAL as usize] = unsafe { (GetAsyncKeyState(VK_CAPITAL as i32) & 1) as u8 };
        let foreground = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(foreground, std::ptr::null_mut());
        let layout = GetKeyboardLayout(thread);
        let count = ToUnicodeEx(
            vk as u32,
            info.scanCode as u32,
            keys.as_ptr(),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
            0,
            layout,
        );

        if count <= 0 {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        let chars: Vec<char> = match String::from_utf16(&buffer[..count as usize]) {
            Ok(s) => s.chars().collect(),
            Err(_) => return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam),
        };

        if chars.len() != 1 {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }
        let c = chars[0];

        if c.is_ascii_alphabetic() {
            let step = with_engine(|e| e.type_char(c));
            if step.consumed {
                apply_step(step);
                return 1;
            }
            // The key itself is about to reach the application, so the character
            // that ends `step.text` must not be injected a second time. Any
            // preceding text is a real replacement and still has to be sent.
            let mut replacement = step.text;
            replacement.pop();
            if step.backspace > 0 || !replacement.is_empty() {
                apply_step(Step {
                    backspace: step.backspace,
                    text: replacement,
                    ..Step::pass()
                });
            }
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        // Punctuation, digits and symbols end the current word.
        let step = with_engine(|e| e.boundary());
        apply_step(step);
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

fn with_engine(f: impl FnOnce(&mut Engine) -> Step) -> Step {
    match STATE.lock() {
        Ok(mut state) => f(&mut state.engine),
        Err(_) => Step::pass(),
    }
}

fn alt_down() -> bool {
    unsafe { GetAsyncKeyState(VK_MENU as i32) < 0 }
}

fn shift_down() -> bool {
    unsafe { GetAsyncKeyState(VK_SHIFT as i32) < 0 }
}

fn ctrl_down() -> bool {
    unsafe { GetAsyncKeyState(VK_CONTROL as i32) < 0 }
}

fn win_down() -> bool {
    unsafe { GetAsyncKeyState(VK_LWIN as i32) < 0 || GetAsyncKeyState(VK_RWIN as i32) < 0 }
}

/// True for the virtual keys that may appear inside the Ctrl+Shift toggle
/// combination without disqualifying it.
fn is_modifier(vk: u32) -> bool {
    matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5
    )
}

/// Avoid transforming text inside Vime's own settings window.
fn is_own_foreground() -> bool {
    unsafe {
        let mut pid = 0u32;
        let window: HWND = GetForegroundWindow();
        if window.is_null() {
            return false;
        }
        GetWindowThreadProcessId(window, &mut pid);
        pid == GetCurrentProcessId()
    }
}

/// Apply an engine step by sending `KEYEVENTF_UNICODE` text.
fn apply_step(step: Step) {
    if step.backspace > 0 {
        send_backspaces(step.backspace);
    }
    if !step.text.is_empty() {
        send_unicode(&step.text);
    }
}

fn send_backspaces(count: usize) {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(count * 2);
    for _ in 0..count {
        inputs.push(key_input(VK_BACK as u16, 0));
        inputs.push(key_input(VK_BACK as u16, KEYEVENTF_KEYUP));
    }
    send(&inputs);
}

fn send_unicode(text: &str) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let mut inputs: Vec<INPUT> = Vec::with_capacity(utf16.len() * 2);
    for unit in utf16 {
        inputs.push(key_input_scan(0, KEYEVENTF_UNICODE, unit));
        inputs.push(key_input_scan(0, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, unit));
    }
    send(&inputs);
}

fn key_input(vk: u16, flags: u32) -> INPUT {
    key_input_scan(vk, flags, 0)
}

fn key_input_scan(vk: u16, flags: u32, scan: u16) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    unsafe {
        let sent = SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
        if sent as usize != inputs.len() {
            eprintln!("vime-windows: SendInput sent {sent}/{}", inputs.len());
        }
    }
}
