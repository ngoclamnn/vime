//! Vime settings application.

// A GUI app should not open a console window (it would steal focus at launch).
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use slint::{CloseRequestResponse, ModelRc, VecModel};
use vime_config::{MacroEntry, Settings, ToggleHotkey, ToneStyle};
use vime_core::{Engine, EngineConfig, Step};

#[cfg(windows)]
mod tray;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    // Only one Vime at a time: the hook, the tray and the settings window
    // belong to the first instance. A second launch tells the running one to
    // show its settings window and exits quietly.
    #[cfg(windows)]
    if !vime_windows::ensure_single_instance() {
        // Started from the login entry the popup would be noise, not signal.
        if !std::env::args().any(|arg| arg == "--minimized") {
            vime_windows::signal_already_running();
        }
        return Ok(());
    }

    let ui = AppWindow::new()?;
    let settings = Rc::new(RefCell::new(Settings::load_or_default()));

    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_config_path(vime_config::default_path().display().to_string().into());
    ui.set_backend_note(backend_note().into());
    sync_ui(&ui, &settings.borrow());
    apply_backend(&settings.borrow());
    refresh_preview(&ui, &settings.borrow());

    #[cfg(windows)]
    {
        // Keep the login entry pointing at the current executable.
        if settings.borrow().autostart {
            let _ = vime_windows::set_autostart(true);
        }
        start_backend();
    }

    // Closing the window keeps Vime running in the tray.
    ui.window()
        .on_close_requested(|| CloseRequestResponse::HideWindow);

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_toggle_enabled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let enabled = ui.get_enabled();
            let hotkey = settings.borrow().toggle_hotkey.label().to_string();
            settings.borrow_mut().enabled = enabled;
            #[cfg(windows)]
            {
                vime_windows::VimeState::set_enabled(enabled);
                crate::tray::update(enabled, &hotkey);
            }
            persist(&ui, &settings.borrow());
        });
    }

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
            apply_backend(&settings.borrow());
            refresh_preview(&ui, &settings.borrow());
            persist(&ui, &settings.borrow());
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_auto_restore_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().auto_restore = enabled;
            apply_backend(&settings.borrow());
            refresh_preview(&ui, &settings.borrow());
            persist(&ui, &settings.borrow());
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_restore_priority_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().restore_priority = enabled;
            apply_backend(&settings.borrow());
            refresh_preview(&ui, &settings.borrow());
            persist(&ui, &settings.borrow());
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_macros_enabled_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().macros_enabled = enabled;
            apply_backend(&settings.borrow());
            refresh_preview(&ui, &settings.borrow());
            persist(&ui, &settings.borrow());
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_fix_browser_omnibox_changed(move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().fix_browser_omnibox = enabled;
            apply_backend(&settings.borrow());
            persist(&ui, &settings.borrow());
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
            persist(&ui, &settings.borrow());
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
            apply_backend(&settings.borrow());
            #[cfg(windows)]
            crate::tray::update(settings.borrow().enabled, hotkey.label());
            persist(&ui, &settings.borrow());
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_macro_changed(move |index, trigger, replacement, enabled| {
            let Some(ui) = weak.upgrade() else { return };
            let mut settings = settings.borrow_mut();
            if let Some(entry) = settings.macros.get_mut(index as usize) {
                entry.trigger = trigger.to_string();
                entry.replacement = replacement.to_string();
                entry.enabled = enabled;
            }
            sync_macros(&ui, &settings);
            apply_backend(&settings);
            refresh_preview(&ui, &settings);
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_add_macro(move || {
            let Some(ui) = weak.upgrade() else { return };
            settings.borrow_mut().macros.push(MacroEntry {
                trigger: String::new(),
                replacement: String::new(),
                enabled: true,
                immediate: false,
            });
            sync_macros(&ui, &settings.borrow());
            ui.set_status_text("Đã thêm cụm gõ tắt".into());
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_remove_macro(move |index| {
            let Some(ui) = weak.upgrade() else { return };
            let mut settings = settings.borrow_mut();
            let index = index as usize;
            if index < settings.macros.len() {
                settings.macros.remove(index);
            }
            sync_macros(&ui, &settings);
            apply_backend(&settings);
            refresh_preview(&ui, &settings);
            ui.set_status_text("Đã xoá cụm gõ tắt".into());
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
            match settings.borrow().save() {
                Ok(()) => ui.set_status_text("Đã lưu cài đặt".into()),
                Err(err) => ui.set_status_text(format!("Không lưu được: {err}").into()),
            }
        });
    }

    ui.on_open_config_folder(move || {
        let path = vime_config::default_path();
        let dir = path.parent().unwrap_or(Path::new("."));
        open_folder(dir);
    });

    #[cfg(windows)]
    tray::install(&ui, settings.clone());

    #[cfg(windows)]
    {
        // A second launch pings us through a named event: bring the settings
        // window up so the user sees that Vime is already running.
        let weak = ui.as_weak();
        let timer = Box::leak(Box::new(slint::Timer::default()));
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(200),
            move || {
                if vime_windows::take_activation_request() {
                    if let Some(ui) = weak.upgrade() {
                        let _ = ui.show();
                        ensure_window_icon();
                    }
                }
            },
        );
    }

    // Keep running in the tray when the window is closed: the close callback
    // only hides it, and the event loop must not quit with the last window.
    // Started from the login entry, Vime goes straight to the tray instead of
    // popping the settings window in the user's face.
    let start_hidden = std::env::args().any(|arg| arg == "--minimized");
    if !start_hidden {
        ui.show()?;
        #[cfg(windows)]
        ensure_window_icon();
    }
    slint::run_event_loop_until_quit()?;
    Ok(())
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

fn persist(ui: &AppWindow, settings: &Settings) {
    match settings.save() {
        Ok(()) => ui.set_status_text("Đã lưu cài đặt".into()),
        Err(err) => ui.set_status_text(format!("Không lưu được: {err}").into()),
    }
}

fn apply_backend(settings: &Settings) {
    #[cfg(windows)]
    {
        vime_windows::set_config(settings.engine_config());
        vime_windows::set_toggle_hotkey(settings.toggle_hotkey);
        vime_windows::set_fix_browser_omnibox(settings.fix_browser_omnibox);
    }
    #[cfg(not(windows))]
    {
        let _ = settings;
    }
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

#[cfg(windows)]
fn start_backend() {
    // Install the hook on a dedicated thread with its own message loop; the
    // main thread stays free for Slint.
    std::thread::spawn(|| vime_windows::run());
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
