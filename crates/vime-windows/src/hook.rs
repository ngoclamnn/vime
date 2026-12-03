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
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, GetKeyboardState, SendInput, ToUnicodeEx, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VK_BACK,
    VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LCONTROL, VK_LEFT,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP,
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

/// Use the Chromium-safe replacement (`Shift+Left` instead of backspaces) in
/// browser address bars. On by default; the settings window can turn it off.
static FIX_BROWSER_OMNIBOX: AtomicBool = AtomicBool::new(true);

/// Address bar owners that need the Chromium workaround (see
/// [`replacement_plan`]).
const CHROMIUM_BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "chromium.exe",
    "vivaldi.exe",
    "opera.exe",
    "coccoc.exe",
];

/// Cached answer for "is the foreground window a Chromium browser?", keyed by
/// window handle and process id so a recycled handle cannot reuse a stale
/// answer.
static FOREGROUND_BROWSER: Mutex<Option<(isize, u32, bool)>> = Mutex::new(None);

/// This executable's path, used to recognise Vime's own windows. The settings
/// window is a separate process running the same `.exe`, so a process-id
/// comparison is not enough.
static OWN_EXE: LazyLock<Option<String>> = LazyLock::new(|| {
    std::env::current_exe()
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
});

/// Cached [`is_own_foreground`] verdict, keyed like [`FOREGROUND_BROWSER`].
static OWN_FOREGROUND: Mutex<Option<(isize, u32, bool)>> = Mutex::new(None);

/// ClassName of the omnibox text field in Chromium browsers. The omnibox is a
/// native Views widget, so it shows up in the UI Automation tree under this
/// stable C++ class name while every web page input is exposed with web CSS
/// class names instead. Confirmed identical for Chrome and Edge; Chromium
/// forks keep the `chrome/browser/ui/views` layer and therefore the name.
const OMNIBOX_CLASS: &str = "OmniboxViewViews";

/// How long the omnibox-focus verdict may be reused. Focus normally stays put
/// while a word is being composed, so a short TTL collapses the burst of
/// engine steps per word into a single UIA query without letting a stale
/// verdict outlive a quick refocus.
const OMNIBOX_FOCUS_TTL: std::time::Duration = std::time::Duration::from_millis(150);

/// Cached omnibox-focus verdict, keyed like [`FOREGROUND_BROWSER`] plus the
/// time it was taken.
static OMNIBOX_FOCUS: Mutex<Option<(isize, u32, std::time::Instant, Option<bool>)>> =
    Mutex::new(None);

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

    /// Patch the way replacements are injected.
    ///
    /// With `enabled == false` every replacement deletes with plain backspaces
    /// again, which is what non-browser applications expect.
    pub fn set_fix_browser_omnibox(enabled: bool) {
        FIX_BROWSER_OMNIBOX.store(enabled, Ordering::Relaxed);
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

/// Configure the Chromium address-bar workaround (see
/// [`VimeState::set_fix_browser_omnibox`]).
pub fn set_fix_browser_omnibox(enabled: bool) {
    VimeState::set_fix_browser_omnibox(enabled);
}

/// Push a whole settings file into the hook.
///
/// Used by the daemon at startup and whenever the settings window reports a
/// save. The live on/off mode is deliberately *not* part of this: it is
/// carried separately so a tray toggle cannot be reverted by a stale copy.
pub fn apply_settings(settings: &vime_config::Settings) {
    VimeState::set_engine_config(settings.engine_config());
    VimeState::set_toggle_hotkey(settings.toggle_hotkey);
    VimeState::set_fix_browser_omnibox(settings.fix_browser_omnibox);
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

/// Avoid transforming text inside Vime's own windows.
///
/// The settings window is a separate process nowadays, so the foreground
/// process is compared by executable path instead of process id: the daemon
/// and the settings UI are the same `vime-gui.exe`. The verdict is cached per
/// foreground window because this runs for every key press.
fn is_own_foreground() -> bool {
    unsafe {
        let mut pid = 0u32;
        let window: HWND = GetForegroundWindow();
        if window.is_null() {
            return false;
        }
        GetWindowThreadProcessId(window, &mut pid);
        if pid == GetCurrentProcessId() {
            return true;
        }
        if let Ok(cache) = OWN_FOREGROUND.lock() {
            if let Some((handle, cached_pid, own)) = *cache {
                if handle == window as isize && cached_pid == pid {
                    return own;
                }
            }
        }
        let own = match (process_image_path(pid), OWN_EXE.as_deref()) {
            (Some(path), Some(own_exe)) => path.eq_ignore_ascii_case(own_exe),
            _ => false,
        };
        if let Ok(mut cache) = OWN_FOREGROUND.lock() {
            *cache = Some((window as isize, pid, own));
        }
        own
    }
}

/// Apply an engine step by sending `KEYEVENTF_UNICODE` text.
fn apply_step(step: Step) {
    if step.backspace > 0 {
        let fix = FIX_BROWSER_OMNIBOX.load(Ordering::Relaxed);
        // Restrict the workaround to the actual address bar: inside web page
        // fields plain backspaces are correct and the `Shift+Left` selection
        // would only flash. When the focus cannot be determined (UIA failure)
        // fall back to the workaround so letter duplication never returns.
        let omnibox = fix
            && is_chromium_browser_foreground()
            && is_omnibox_focused().unwrap_or(true);
        let plan = replacement_plan(
            step.backspace,
            !step.text.is_empty(),
            fix,
            omnibox,
            alt_down(),
        );
        if plan.select_left {
            send_select_left();
        }
        if plan.backspaces > 0 {
            send_backspaces(plan.backspaces);
        }
    }
    if !step.text.is_empty() {
        send_unicode(&step.text);
    }
}

/// How a replacement has to be injected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ReplacementPlan {
    /// Select the character before the caret with `Shift+Left` first.
    select_left: bool,
    /// Backspaces to send after the optional selection.
    backspaces: usize,
}

/// Decide how to replace `backspace` characters with `text`.
///
/// Chromium's address bar keeps its inline autocompletion *selected* while the
/// user types. A plain `Backspace` then deletes that suggestion instead of the
/// character the engine meant to replace, so the replacement text lands next to
/// the old text and letters are duplicated (`base` -> `baase`). Selecting the
/// character first and letting the following text replace the selection is a
/// single edit, which the omnibox handles correctly (the workaround OpenKey
/// uses, see tuyenvm/OpenKey#37).
///
/// Pure deletions use the same plan: the first backspace deletes the selected
/// character, the rest delete further characters, so no text is required.
///
/// `omnibox` is the pre-computed verdict that the focused element is the
/// Chromium address bar (see [`is_omnibox_focused`]); the selection plan is
/// never used elsewhere.
fn replacement_plan(
    backspace: usize,
    has_text: bool,
    fix_browser_omnibox: bool,
    omnibox: bool,
    alt_held: bool,
) -> ReplacementPlan {
    let plain = ReplacementPlan {
        select_left: false,
        backspaces: backspace,
    };
    if backspace == 0 || !fix_browser_omnibox || alt_held || !omnibox {
        return plain;
    }
    ReplacementPlan {
        select_left: true,
        // `Shift+Left` already selects one character and the inserted text
        // replaces it, so a single-character replacement needs no backspace.
        // A pure deletion cannot lean on typed text and must delete the
        // selection with the first backspace instead.
        backspaces: if has_text && backspace == 1 { 0 } else { backspace },
    }
}

/// `Shift+Left`: select the character before the caret.
///
/// When the user is already holding Shift (capital letters) only the arrow is
/// sent, so the physical Shift is neither released nor doubled.
fn send_select_left() {
    let shift_held = shift_down();
    if !shift_held {
        send(&[key_input(VK_LSHIFT as u16, 0)]);
    }
    send(&[
        key_input_scan(VK_LEFT as u16, KEYEVENTF_EXTENDEDKEY, 0),
        key_input_scan(VK_LEFT as u16, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0),
    ]);
    if !shift_held {
        send(&[key_input(VK_LSHIFT as u16, KEYEVENTF_KEYUP)]);
    }
}

/// Whether the focused window belongs to a Chromium-based browser.
fn is_chromium_browser_foreground() -> bool {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 {
            return false;
        }
        if let Ok(cache) = FOREGROUND_BROWSER.lock() {
            if let Some((handle, cached_pid, chromium)) = *cache {
                if handle == window as isize && cached_pid == pid {
                    return chromium;
                }
            }
        }
        let chromium = process_image_name(pid)
            .map(|name| {
                CHROMIUM_BROWSERS
                    .iter()
                    .any(|browser| name.eq_ignore_ascii_case(browser))
            })
            .unwrap_or(false);
        if let Ok(mut cache) = FOREGROUND_BROWSER.lock() {
            *cache = Some((window as isize, pid, chromium));
        }
        chromium
    }
}

/// Whether the focused element is the Chromium address bar.
///
/// `None` means the focus could not be determined (no UI Automation on this
/// system, COM failure, missing element) and the caller should keep the old
/// browser-wide behaviour.
fn is_omnibox_focused() -> Option<bool> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 {
            return None;
        }
        if let Ok(cache) = OMNIBOX_FOCUS.lock() {
            if let Some((handle, cached_pid, at, verdict)) = *cache {
                if handle == window as isize
                    && cached_pid == pid
                    && at.elapsed() < OMNIBOX_FOCUS_TTL
                {
                    return verdict;
                }
            }
        }
        let verdict = query_omnibox_focus();
        if let Ok(mut cache) = OMNIBOX_FOCUS.lock() {
            *cache = Some((window as isize, pid, std::time::Instant::now(), verdict));
        }
        verdict
    }
}

/// Ask UI Automation which element holds the keyboard focus right now and
/// compare its class name with [`OMNIBOX_CLASS`].
///
/// The query is made only when a Chromium browser is foreground and an engine
/// step actually needs a replacement, so its cost (one COM call plus one
/// property read) is paid a few times per word at most.
fn query_omnibox_focus() -> Option<bool> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};

    unsafe {
        // Apartment init on the hook thread; S_FALSE and RPC_E_CHANGED_MODE
        // both mean an apartment already exists, which is all we need.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let element = automation.GetFocusedElement().ok()?;
        let name = element.CurrentClassName().ok()?;
        Some(name == OMNIBOX_CLASS)
    }
}

/// Full image path of a process, e.g. `C:\...\vime-gui.exe`.
fn process_image_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

/// File name (no directory) of a process, e.g. `msedge.exe`.
fn process_image_name(pid: u32) -> Option<String> {
    process_image_path(pid).and_then(|path| path.rsplit(['\\', '/']).next().map(str::to_string))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn chromium_plan(backspace: usize, has_text: bool) -> ReplacementPlan {
        replacement_plan(backspace, has_text, true, true, false)
    }
    fn select(backspaces: usize) -> ReplacementPlan {
        ReplacementPlan {
            select_left: true,
            backspaces,
        }
    }

    fn plain(backspaces: usize) -> ReplacementPlan {
        ReplacementPlan {
            select_left: false,
            backspaces,
        }
    }

    #[test]
    fn chromium_replacements_select_the_character_first() {
        assert_eq!(chromium_plan(1, true), select(0));
        assert_eq!(chromium_plan(2, true), select(2));
        assert_eq!(chromium_plan(5, true), select(5));
    }

    #[test]
    fn chromium_pure_deletions_also_select_the_character_first() {
        // The first backspace deletes the selection, so a pure deletion needs
        // at least one backspace even for a single character.
        assert_eq!(chromium_plan(1, false), select(1));
        assert_eq!(chromium_plan(2, false), select(2));
        assert_eq!(chromium_plan(5, false), select(5));
    }

    #[test]
    fn other_windows_keep_plain_backspaces() {
        assert_eq!(replacement_plan(2, true, true, false, false), plain(2));
        assert_eq!(replacement_plan(2, true, false, true, false), plain(2));
    }

    #[test]
    fn chromium_web_page_fields_keep_plain_backspaces() {
        // The workaround only applies when the focused element is the address
        // bar itself, not a text field inside the web page.
        assert_eq!(replacement_plan(1, true, true, false, false), plain(1));
        assert_eq!(replacement_plan(3, false, true, false, false), plain(3));
    }

    #[test]
    fn alt_chords_and_zero_backspaces_are_not_selected() {
        assert_eq!(replacement_plan(2, true, true, true, true), plain(2));
        assert_eq!(replacement_plan(3, false, true, true, true), plain(3));
        assert_eq!(replacement_plan(0, true, true, true, false), plain(0));
    }
}
