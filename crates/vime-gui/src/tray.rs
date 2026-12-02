//! Windows system-tray icon and context menu.
//!
//! Single-clicking the icon toggles Vietnamese input; double-clicking opens
//! the settings window; right-clicking opens the menu (open settings, quit).
//! Because Windows reports a double click as "click, click, double click", the
//! single-click action is deferred by the system double-click time and
//! cancelled when the second click arrives. Menu and tray events are polled
//! from a Slint [`Timer`], which keeps all UI access on the UI thread and
//! avoids non-`Send` captures.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use slint::{ComponentHandle, Timer, TimerMode};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder};

use vime_config::Settings;

use crate::AppWindow;

thread_local! {
    static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    static POLLER: RefCell<Option<Timer>> = const { RefCell::new(None) };
    /// Moment of the first click that has not been acted on yet.
    static PENDING_CLICK: RefCell<Option<Instant>> = const { RefCell::new(None) };
    /// Set after a double click: the trailing WM_LBUTTONUP that follows it
    /// must not re-arm the single-click toggle.
    static SUPPRESS_NEXT_CLICK: RefCell<bool> = const { RefCell::new(false) };
    /// Last mode shown on the tray, so hotkey toggles are picked up too.
    static SHOWN_ENABLED: RefCell<bool> = const { RefCell::new(true) };
}

const ICON_SIZE: u32 = 32;

// 32x32 RGBA, rendered by assets/generate-icons.ps1.
const ICON_VI: &[u8] = include_bytes!("../assets/tray-vi.rgba");
const ICON_EN: &[u8] = include_bytes!("../assets/tray-en.rgba");

/// Create the tray icon and start polling its events.
pub fn install(ui: &AppWindow, settings: Rc<RefCell<Settings>>) {
    if TRAY.with(|tray| tray.borrow().is_some()) {
        return;
    }

    let enabled = settings.borrow().enabled;
    SHOWN_ENABLED.replace(enabled);
    let menu = Menu::new();
    let open = MenuItem::new("Mở cài đặt", true, None);
    let quit = MenuItem::new("Thoát Vime", true, None);
    let separator = PredefinedMenuItem::separator();

    if menu.append_items(&[&open, &separator, &quit]).is_err() {
        eprintln!("vime: could not build tray menu");
        return;
    }

    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        // Left click must toggle the language instead of opening the menu.
        .with_menu_on_left_click(false)
        .with_tooltip(tooltip(enabled, hotkey_label(&settings)))
        .with_icon(make_icon(enabled))
        .build()
    {
        Ok(tray) => tray,
        Err(err) => {
            eprintln!("vime: could not create tray icon: {err}");
            return;
        }
    };

    let open_id = open.id().clone();
    let quit_id = quit.id().clone();

    TRAY.with(|cell| *cell.borrow_mut() = Some(tray));

    let weak = ui.as_weak();
    let set_mode = {
        let weak = weak.clone();
        let settings = settings.clone();
        Rc::new(move |next: bool| {
            vime_windows::VimeState::set_enabled(next);
            {
                let mut settings = settings.borrow_mut();
                settings.enabled = next;
                let _ = settings.save();
            }
            update(next, hotkey_label(&settings));
            if let Some(ui) = weak.upgrade() {
                ui.set_enabled(next);
                ui.set_status_text(status_text(next).into());
            }
        })
    };

    let timer = Timer::default();
    timer.start(
        TimerMode::Repeated,
        std::time::Duration::from_millis(120),
        {
            let weak = weak.clone();
            let set_mode = set_mode.clone();
            move || {
                // A single click acts after the double-click window closes;
                // a double click cancels it before it fires.
                let toggle_now = PENDING_CLICK.with(|cell| {
                    let mut pending = cell.borrow_mut();
                    let fire = matches!(*pending, Some(at) if at.elapsed().as_millis() >= click_delay_ms());
                    if fire {
                        *pending = None;
                    }
                    fire
                });
                if toggle_now {
                    set_mode(!vime_windows::is_enabled());
                }

                // The hook can toggle the mode with the hotkey; keep the tray
                // and the window status in sync.
                let current = vime_windows::is_enabled();
                let shown = SHOWN_ENABLED.with(|cell| *cell.borrow());
                if current != shown {
                    SHOWN_ENABLED.replace(current);
                    set_mode(current);
                }

                while let Ok(event) = MenuEvent::receiver().try_recv() {
                    if event.id == open_id {
                        if let Some(ui) = weak.upgrade() {
                            let _ = ui.show();
                            crate::ensure_window_icon();
                        }
                    } else if event.id == quit_id {
                        let _ = slint::quit_event_loop();
                    }
                }

                while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                    match event {
                        tray_icon::TrayIconEvent::DoubleClick {
                            button: MouseButton::Left,
                            ..
                        } => {
                            PENDING_CLICK.with(|cell| *cell.borrow_mut() = None);
                            SUPPRESS_NEXT_CLICK.replace(true);
                            if let Some(ui) = weak.upgrade() {
                                let _ = ui.show();
                                crate::ensure_window_icon();
                            }
                        }
                        tray_icon::TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } => {
                            // Swallow the button-up that trails a double click.
                            let suppressed = SUPPRESS_NEXT_CLICK.replace(false);
                            if !suppressed {
                                PENDING_CLICK.with(|cell| *cell.borrow_mut() = Some(Instant::now()));
                            }
                        }
                        _ => {}
                    }
                }
            }
        },
    );
    POLLER.with(|cell| *cell.borrow_mut() = Some(timer));
}

/// Update the tooltip and icon after a mode change.
pub fn update(enabled: bool, hotkey: &str) {
    SHOWN_ENABLED.replace(enabled);
    TRAY.with(|cell| {
        if let Some(tray) = cell.borrow().as_ref() {
            let _ = tray.set_icon(Some(make_icon(enabled)));
            let _ = tray.set_tooltip(Some(tooltip(enabled, hotkey)));
        }
    });
}

fn status_text(enabled: bool) -> &'static str {
    if enabled {
        "Đã bật tiếng Việt"
    } else {
        "Đã tắt tiếng Việt"
    }
}

fn hotkey_label(settings: &Rc<RefCell<Settings>>) -> &'static str {
    settings.borrow().toggle_hotkey.label()
}

fn tooltip(enabled: bool, hotkey: &str) -> String {
    if enabled {
        format!("Vime — Tiếng Việt ({hotkey} hoặc nhấp để chuyển)")
    } else {
        format!("Vime — English ({hotkey} hoặc nhấp để chuyển)")
    }
}

/// How long a first click waits in case the user is double-clicking. A fixed
/// 300ms window: long enough that fast double clicks cancel the toggle, short
/// enough that the single-click toggle still feels snappy.
fn click_delay_ms() -> u128 {
    300
}

fn make_icon(enabled: bool) -> Icon {
    let data = if enabled { ICON_VI } else { ICON_EN };
    Icon::from_rgba(data.to_vec(), ICON_SIZE, ICON_SIZE).expect("valid tray icon")
}
