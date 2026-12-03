//! Background daemon: global keyboard hook plus the system-tray icon.
//!
//! This is the only long-lived Vime process. The Slint settings window is a
//! separate, short-lived process, so the UI toolkit, its OpenGL context and
//! the font cache are not kept resident while the user types.
//!
//! Tray events, hotkey toggles and config-change pings are polled from a Win32
//! message loop (see [`vime_windows::run_message_loop`]); everything here runs
//! on the daemon's main thread. The hook itself lives on its own thread.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder};

use vime_config::Settings;

const ICON_SIZE: u32 = 32;

/// How long a first click waits in case the user is double-clicking. A fixed
/// 300ms window: long enough that fast double clicks cancel the toggle, short
/// enough that the single-click toggle still feels snappy.
const CLICK_DELAY_MS: u128 = 300;

// 32x32 RGBA, rendered by assets/generate-icons.ps1.
const ICON_VI: &[u8] = include_bytes!("../assets/tray-vi.rgba");
const ICON_EN: &[u8] = include_bytes!("../assets/tray-en.rgba");

thread_local! {
    static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    static SETTINGS: RefCell<Option<Settings>> = const { RefCell::new(None) };
    static OPEN_ID: RefCell<Option<MenuId>> = const { RefCell::new(None) };
    static QUIT_ID: RefCell<Option<MenuId>> = const { RefCell::new(None) };
    /// Moment of the first click that has not been acted on yet.
    static PENDING_CLICK: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Set after a double click: the trailing WM_LBUTTONUP that follows it
    /// must not re-arm the single-click toggle.
    static SUPPRESS_NEXT_CLICK: Cell<bool> = const { Cell::new(false) };
    /// Last mode shown on the tray, so hotkey toggles are picked up too.
    static SHOWN_ENABLED: Cell<bool> = const { Cell::new(true) };
}

/// Whether this process was launched as the background daemon.
///
/// `--minimized` is what the login entry uses; `--daemon` is the explicit
/// spelling for shortcuts and scripts.
pub fn requested() -> bool {
    std::env::args().any(|arg| arg == "--minimized" || arg == "--daemon")
}

/// Run the daemon until "Thoát Vime" is chosen from the tray menu.
pub fn run() {
    // The tray menu is a native Win32 menu; ask for per-monitor DPI awareness
    // first, otherwise Windows stretches it from 96 DPI and the text is blurry.
    vime_windows::set_dpi_awareness();

    if !vime_windows::ensure_daemon_instance() {
        // Another daemon already owns the hook and the tray icon.
        return;
    }

    let settings = Settings::load_or_default();
    vime_windows::apply_settings(&settings);
    vime_windows::VimeState::set_enabled(settings.enabled);
    // Keep the login entry pointing at the current executable.
    if settings.autostart {
        let _ = vime_windows::set_autostart(true);
    }
    SHOWN_ENABLED.with(|shown| shown.set(settings.enabled));
    SETTINGS.with(|cell| *cell.borrow_mut() = Some(settings.clone()));

    // The hook must run on a thread with its own message queue; the main
    // thread stays free for the tray and the config poller.
    std::thread::spawn(vime_windows::run);

    install_tray(&settings);
    vime_windows::run_message_loop(poll);

    // Drop the icon explicitly so Explorer removes it immediately on quit.
    TRAY.with(|cell| {
        cell.borrow_mut().take();
    });
}

fn install_tray(settings: &Settings) {
    if TRAY.with(|tray| tray.borrow().is_some()) {
        return;
    }

    let menu = Menu::new();
    let open = MenuItem::new("Mở cài đặt", true, None);
    let quit = MenuItem::new("Thoát Vime", true, None);
    let separator = PredefinedMenuItem::separator();

    if menu.append_items(&[&open, &separator, &quit]).is_err() {
        eprintln!("vime: could not build tray menu");
        return;
    }

    OPEN_ID.with(|id| *id.borrow_mut() = Some(open.id().clone()));
    QUIT_ID.with(|id| *id.borrow_mut() = Some(quit.id().clone()));

    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        // Left click must toggle the language instead of opening the menu.
        .with_menu_on_left_click(false)
        .with_tooltip(tooltip(settings.enabled, settings.toggle_hotkey.label()))
        .with_icon(make_icon(settings.enabled))
        .build()
    {
        Ok(tray) => tray,
        Err(err) => {
            eprintln!("vime: could not create tray icon: {err}");
            return;
        }
    };

    TRAY.with(|cell| *cell.borrow_mut() = Some(tray));
}

/// Periodic work: deferred clicks, hotkey sync, tray events, config reloads.
fn poll() {
    // A single click acts after the double-click window closes; a double click
    // cancels it before it fires.
    let toggle_now = PENDING_CLICK.with(|cell| {
        let pending = cell.get();
        if let Some(at) = pending {
            if at.elapsed().as_millis() >= CLICK_DELAY_MS {
                cell.set(None);
                return true;
            }
        }
        false
    });
    if toggle_now {
        set_enabled(!vime_windows::is_enabled());
    }

    // The hook can toggle the mode with the hotkey; keep the tray in sync and
    // persist the new mode so it survives a restart.
    let current = vime_windows::is_enabled();
    let shown = SHOWN_ENABLED.with(|cell| cell.get());
    if current != shown {
        SHOWN_ENABLED.with(|cell| cell.set(current));
        update_tray(current);
        save_enabled(current);
    }

    while let Ok(event) = MenuEvent::receiver().try_recv() {
        let is_open = OPEN_ID.with(|id| id.borrow().as_ref() == Some(&event.id));
        let is_quit = QUIT_ID.with(|id| id.borrow().as_ref() == Some(&event.id));
        if is_open {
            open_settings();
        } else if is_quit {
            quit();
        }
    }

    while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
        match event {
            tray_icon::TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                PENDING_CLICK.with(|cell| cell.set(None));
                SUPPRESS_NEXT_CLICK.with(|cell| cell.set(true));
                open_settings();
            }
            tray_icon::TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                // Swallow the button-up that trails a double click.
                let suppressed = SUPPRESS_NEXT_CLICK.with(|cell| cell.replace(false));
                if !suppressed {
                    PENDING_CLICK.with(|cell| cell.set(Some(Instant::now())));
                }
            }
            _ => {}
        }
    }

    // The settings window saved a new config: apply it without restarting.
    if vime_windows::take_config_changed() {
        reload_config();
    }
}

/// Toggle from the tray click or the tray-driven state change.
fn set_enabled(next: bool) {
    vime_windows::VimeState::set_enabled(next);
    SHOWN_ENABLED.with(|cell| cell.set(next));
    update_tray(next);
    save_enabled(next);
}

/// Re-read the config written by the settings window.
fn reload_config() {
    let settings = Settings::load_or_default();
    vime_windows::apply_settings(&settings);
    if vime_windows::is_enabled() != settings.enabled {
        vime_windows::VimeState::set_enabled(settings.enabled);
    }
    SHOWN_ENABLED.with(|cell| cell.set(settings.enabled));
    SETTINGS.with(|cell| *cell.borrow_mut() = Some(settings.clone()));
    update_tray(settings.enabled);
}

/// Persist the live mode without clobbering unrelated settings.
///
/// The file is re-read first: the settings window may have saved macros or
/// engine options since the daemon last loaded them.
fn save_enabled(enabled: bool) {
    let mut settings = Settings::load_or_default();
    settings.enabled = enabled;
    if let Err(err) = settings.save() {
        eprintln!("vime: could not save the tray mode: {err}");
    }
    SETTINGS.with(|cell| {
        if let Some(cached) = cell.borrow_mut().as_mut() {
            cached.enabled = enabled;
        }
    });
}

/// Update the tooltip and icon after a mode change.
fn update_tray(enabled: bool) {
    let hotkey = SETTINGS.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|settings| settings.toggle_hotkey.label())
            .unwrap_or("Alt + Z")
    });
    TRAY.with(|cell| {
        if let Some(tray) = cell.borrow().as_ref() {
            let _ = tray.set_icon(Some(make_icon(enabled)));
            let _ = tray.set_tooltip(Some(tooltip(enabled, hotkey)));
        }
    });
}

fn open_settings() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let Err(err) = std::process::Command::new(exe).arg("--settings").spawn() {
        eprintln!("vime: could not open settings: {err}");
    }
}

fn quit() {
    vime_windows::signal_quit();
    vime_windows::quit_message_loop();
}

fn tooltip(enabled: bool, hotkey: &str) -> String {
    if enabled {
        format!("Vime — Tiếng Việt ({hotkey} hoặc nhấp để chuyển)")
    } else {
        format!("Vime — English ({hotkey} hoặc nhấp để chuyển)")
    }
}

fn make_icon(enabled: bool) -> Icon {
    let data = if enabled { ICON_VI } else { ICON_EN };
    Icon::from_rgba(data.to_vec(), ICON_SIZE, ICON_SIZE).expect("valid tray icon")
}
