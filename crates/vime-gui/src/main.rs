//! Vime settings application.
//!
//! This binary has two roles:
//!
//! * `--minimized` / `--daemon` starts the background daemon (global hook and
//!   tray icon). It does not create a Slint window, so the UI toolkit, the
//!   OpenGL context and the font cache stay out of the always-on footprint.
//! * Anything else (the desktop shortcut, `--settings`) opens the settings
//!   window. It is a short-lived process: closing the window exits it and the
//!   daemon keeps running.
//!
//! The two processes talk through the config file plus a named event; see
//! `vime_windows::ipc`.

// A GUI app should not open a console window (it would steal focus at launch).
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use slint::{CloseRequestResponse, ModelRc, VecModel};
use vime_config::{MacroEntry, Settings, ToggleHotkey, ToneStyle};
use vime_core::{Engine, EngineConfig, Step};

#[cfg(windows)]
mod daemon;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    #[cfg(windows)]
    if daemon::requested() {
        daemon::run();
        return Ok(());
    }

    run_settings()
}

fn run_settings() -> Result<(), slint::PlatformError> {
    #[cfg(windows)]
    {
        // Only one settings window: a second launch pokes the open one and
        // exits quietly.
        if !vime_windows::ensure_settings_instance() {
            vime_windows::signal_settings_instance();
            return Ok(());
        }
        // Opening the settings window also starts the input daemon when it is
        // not running yet (fresh install, or after "Thoát Vime").
        if !vime_windows::daemon_running() {
            spawn_daemon();
        }
    }

    let ui = AppWindow::new()?;
    let settings = Rc::new(RefCell::new(Settings::load_or_default()));

    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_config_path(vime_config::default_path().display().to_string().into());
    ui.set_backend_note(backend_note().into());
    sync_ui(&ui, &settings.borrow());
    refresh_preview(&ui, &settings.borrow());

    // The settings window is a short-lived process: closing it frees the UI
    // toolkit instead of hiding it into a tray this process does not own.
    ui.window().on_close_requested(|| {
        let _ = slint::quit_event_loop();
        CloseRequestResponse::KeepWindowShown
    });

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_toggle_enabled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let enabled = ui.get_enabled();
            settings.borrow_mut().enabled = enabled;
            // The toggle is the new truth: do not adopt a stale disk value.
            save_direct(&ui, &settings);
        });
    }

    ui.on_minimize_requested(|| {
        // The frameless window has no system caption button, so the one
        // drawn in the header has to reach the Win32 window itself.
        #[cfg(windows)]
        vime_windows::minimize_window();
    });

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_tone_style_changed(move |style| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().tone_style = if style == 1 {
                ToneStyle::Modern
            } else {
                ToneStyle::Traditional
            };
            refresh_preview(&ui, &settings.borrow());
            persist(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_auto_restore_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().auto_restore = enabled;
            refresh_preview(&ui, &settings.borrow());
            persist(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_restore_priority_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().restore_priority = enabled;
            refresh_preview(&ui, &settings.borrow());
            persist(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_macros_enabled_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().macros_enabled = enabled;
            refresh_preview(&ui, &settings.borrow());
            persist(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_fix_browser_omnibox_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().fix_browser_omnibox = enabled;
            persist(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_autostart_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().autostart = enabled;
            #[cfg(windows)]
            if let Err(err) = vime_windows::set_autostart(enabled) {
                settings.borrow_mut().autostart = !enabled;
                ui.set_autostart(!enabled);
                ui.set_status_text(format!("Không đổi được khởi động cùng Windows: {err}").into());
                return;
            }
            persist(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_hotkey_changed(move |index| {
            let Some(ui) = weak.upgrade() else { return };
            let hotkey = if index == 0 {
                ToggleHotkey::CtrlShift
            } else {
                ToggleHotkey::AltZ
            };
            settings.borrow_mut().toggle_hotkey = hotkey;
            persist(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_macro_changed(move |index, trigger, replacement, enabled| {
            let Some(ui) = weak.upgrade() else { return };
            {
                let mut guard = settings.borrow_mut();
                if let Some(entry) = guard.macros.get_mut(index as usize) {
                    entry.trigger = trigger.to_string();
                    entry.replacement = replacement.to_string();
                    entry.enabled = enabled;
                }
                sync_macros(&ui, &guard);
                refresh_preview(&ui, &guard);
            }
            // Macro edits used to be applied live and only persisted by the
            // "Lưu" button. Across processes the daemon can only read them
            // from disk, so save quietly on every edit.
            save_quietly(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_add_macro(move || {
            let Some(ui) = weak.upgrade() else { return };
            {
                let mut guard = settings.borrow_mut();
                guard.macros.push(MacroEntry {
                    trigger: String::new(),
                    replacement: String::new(),
                    enabled: true,
                    immediate: false,
                });
                sync_macros(&ui, &guard);
            }
            ui.set_status_text("Đã thêm cụm gõ tắt".into());
            save_quietly(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_remove_macro(move |index| {
            let Some(ui) = weak.upgrade() else { return };
            {
                let mut guard = settings.borrow_mut();
                let index = index as usize;
                if index < guard.macros.len() {
                    guard.macros.remove(index);
                }
                sync_macros(&ui, &guard);
                refresh_preview(&ui, &guard);
            }
            ui.set_status_text("Đã xoá cụm gõ tắt".into());
            save_quietly(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_try_input_changed(move |text| {
            let Some(ui) = weak.upgrade() else { return };
            let output = preview(&settings.borrow().engine_config(), text.as_str());
            ui.set_try_output(output.into());
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_save_requested(move || {
            let Some(ui) = weak.upgrade() else { return };
            persist(&ui, &settings);
        });
    }

    ui.on_open_config_folder(move || {
        let path = vime_config::default_path();
        let dir = path.parent().unwrap_or(Path::new("."));
        open_folder(dir);
    });

    #[cfg(windows)]
    watch_activation(&ui);

    ui.show()?;
    #[cfg(windows)]
    ensure_window_icon();
    #[cfg(windows)]
    ensure_window_chrome();
    slint::run_event_loop_until_quit()?;
    Ok(())
}

/// Save the settings and ask the daemon to reload them.
///
/// Before writing, adopt the live on/off mode from disk when the tray changed
/// it while this window was open; otherwise an unrelated save would revert the
/// user's toggle.
fn persist(ui: &AppWindow, settings: &Rc<RefCell<Settings>>) {
    adopt_tray_toggle(ui, settings);
    save_direct(ui, settings);
}

/// Save without touching the on/off mode (used right after toggling it).
fn save_direct(ui: &AppWindow, settings: &Rc<RefCell<Settings>>) {
    match settings.borrow().save() {
        Ok(()) => ui.set_status_text("Đã lưu cài đặt".into()),
        Err(err) => ui.set_status_text(format!("Không lưu được: {err}").into()),
    }
    notify_daemon();
}

/// Save without overwriting the status line (macro rows edit on every key).
fn save_quietly(ui: &AppWindow, settings: &Rc<RefCell<Settings>>) {
    adopt_tray_toggle(ui, settings);
    if let Err(err) = settings.borrow().save() {
        eprintln!("vime: could not save config: {err}");
    }
    notify_daemon();
}

fn adopt_tray_toggle(ui: &AppWindow, settings: &Rc<RefCell<Settings>>) {
    let Ok(Some(disk)) = Settings::load() else {
        return;
    };
    let mut settings = settings.borrow_mut();
    if disk.enabled != settings.enabled {
        settings.enabled = disk.enabled;
        ui.set_enabled(disk.enabled);
    }
}

fn notify_daemon() {
    #[cfg(windows)]
    vime_windows::signal_config_changed();
}

#[cfg(windows)]
fn spawn_daemon() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--minimized").spawn();
    }
}

#[cfg(windows)]
fn watch_activation(ui: &AppWindow) {
    // A second launch pings us through named events: bring the window up, or
    // close with the daemon when the tray says "Thoát Vime".
    let weak = ui.as_weak();
    let timer = Box::leak(Box::new(slint::Timer::default()));
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(200),
        move || {
            if vime_windows::take_quit_request() {
                let _ = slint::quit_event_loop();
                return;
            }
            if vime_windows::take_settings_activation() {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.show();
                    ensure_window_icon();
                }
            }
        },
    );
}

fn sync_ui(ui: &AppWindow, settings: &Settings) {
    ui.set_enabled(settings.enabled);
    ui.set_modern_tone(settings.tone_style == ToneStyle::Modern);
    ui.set_auto_restore(settings.auto_restore);
    ui.set_restore_priority(settings.restore_priority);
    ui.set_macros_enabled(settings.macros_enabled);
    ui.set_fix_browser_omnibox(settings.fix_browser_omnibox);
    ui.set_autostart(settings.autostart);
    ui.set_hotkey(match settings.toggle_hotkey {
        ToggleHotkey::CtrlShift => 0,
        ToggleHotkey::AltZ => 1,
    });
    ui.set_try_input("".into());
    ui.set_try_output("".into());
    sync_macros(ui, settings);
}

fn sync_macros(ui: &AppWindow, settings: &Settings) {
    let rows: Vec<MacroRow> = settings
        .macros
        .iter()
        .map(|entry| MacroRow {
            trigger: entry.trigger.clone().into(),
            replacement: entry.replacement.clone().into(),
            enabled: entry.enabled,
        })
        .collect();
    ui.set_macros(ModelRc::new(VecModel::from(rows)));
}

/// Run the engine over a typed string and return what a text field would show.
///
/// Used by the “Thử gõ” preview so the settings window can demonstrate Telex
/// without the global hook (which intentionally ignores Vime's own window).
fn preview(config: &EngineConfig, input: &str) -> String {
    let mut engine = Engine::new(config.clone());
    let mut out = String::new();
    for c in input.chars() {
        if c.is_ascii_alphabetic() {
            let step = engine.type_char(c);
            apply_step(&mut out, &step);
        } else {
            let step = engine.boundary();
            apply_step(&mut out, &step);
            out.push(c);
        }
    }
    out
}

fn apply_step(out: &mut String, step: &Step) {
    for _ in 0..step.backspace {
        out.pop();
    }
    out.push_str(&step.text);
}

fn refresh_preview(ui: &AppWindow, settings: &Settings) {
    let input = ui.get_try_input();
    let output = preview(&settings.engine_config(), input.as_str());
    ui.set_try_output(output.into());
}

/// The window handle only exists after the toolkit mapped the window, so poll
/// briefly from a worker thread until the icon is applied.
#[cfg(windows)]
pub(crate) fn ensure_window_icon() {
    std::thread::spawn(|| {
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            if vime_windows::apply_window_icon() {
                break;
            }
        }
    });
}

/// Windows 11 rounds the corners of framed windows; a window that draws its
/// own title bar has to ask DWM for it once the handle exists.
#[cfg(windows)]
pub(crate) fn ensure_window_chrome() {
    std::thread::spawn(|| {
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            if vime_windows::apply_window_chrome() {
                break;
            }
        }
    });
}

fn backend_note() -> &'static str {
    #[cfg(windows)]
    {
        "Đang dùng keyboard hook toàn cục (WH_KEYBOARD_LL) và SendInput Unicode."
    }
    #[cfg(target_os = "linux")]
    {
        "Backend IBus/Fcitx5 trên Linux đang được phát triển (Giai đoạn 5). Cài đặt vẫn được lưu và giao diện chạy được để thử nghiệm."
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        "Nền tảng này chưa có backend nhập liệu."
    }
}

fn open_folder(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
    }
}
