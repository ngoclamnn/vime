//! Vime settings application.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use slint::{ModelRc, VecModel};
use vime_config::{InjectionMethod, MacroEntry, Settings, ToneStyle};

#[cfg(windows)]
mod tray;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let settings = Rc::new(RefCell::new(Settings::load_or_default()));

    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_config_path(vime_config::default_path().display().to_string().into());
    ui.set_backend_note(backend_note().into());
    sync_ui(&ui, &settings.borrow());
    apply_backend(&settings.borrow());

    #[cfg(windows)]
    start_backend();

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_toggle_enabled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let enabled = ui.get_enabled();
            settings.borrow_mut().enabled = enabled;
            #[cfg(windows)]
            {
                vime_windows::VimeState::set_enabled(enabled);
                crate::tray::update(enabled);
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
            persist(&ui, &settings.borrow());
        });
    }

    {
        let settings = settings.clone();
        let weak = ui.as_weak();
        ui.on_injection_changed(move |method| {
            let Some(ui) = weak.upgrade() else { return };
            let method = if method == 1 {
                InjectionMethod::Clipboard
            } else {
                InjectionMethod::Unicode
            };
            settings.borrow_mut().injection = method;
            apply_backend(&settings.borrow());
            persist(&ui, &settings.borrow());
        });
    }

    {
        let settings = settings.clone();
        ui.on_hotkey_changed(move |hotkey| {
            settings.borrow_mut().toggle_hotkey = hotkey.to_string();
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
            ui.set_status_text("Đã xoá cụm gõ tắt".into());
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

    ui.run()
}

fn sync_ui(ui: &AppWindow, settings: &Settings) {
    ui.set_enabled(settings.enabled);
    ui.set_modern_tone(settings.tone_style == ToneStyle::Modern);
    ui.set_auto_restore(settings.auto_restore);
    ui.set_macros_enabled(settings.macros_enabled);
    ui.set_injection(match settings.injection {
        InjectionMethod::Unicode => 0,
        InjectionMethod::Clipboard => 1,
    });
    ui.set_hotkey(settings.toggle_hotkey.clone().into());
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
        vime_windows::set_injection(match settings.injection {
            InjectionMethod::Unicode => vime_windows::InjectionMethod::Unicode,
            InjectionMethod::Clipboard => vime_windows::InjectionMethod::Clipboard,
        });
    }
    #[cfg(not(windows))]
    {
        let _ = settings;
    }
}

#[cfg(windows)]
fn start_backend() {
    // Install the hook on a dedicated thread with its own message loop; the
    // main thread stays free for Slint.
    std::thread::spawn(|| vime_windows::run());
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
