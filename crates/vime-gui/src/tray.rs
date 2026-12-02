//! Windows system-tray icon and context menu.
//!
//! Left-clicking the icon toggles Vietnamese input; right-clicking opens the
//! menu (open settings, quit). Menu and tray events are polled from a Slint
//! [`Timer`], which keeps all UI access on the UI thread and avoids non-`Send`
//! captures.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, Timer, TimerMode};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder};

use vime_config::Settings;

use crate::AppWindow;

thread_local! {
    static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    static POLLER: RefCell<Option<Timer>> = const { RefCell::new(None) };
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
        .with_tooltip(tooltip(enabled))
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
        move |next: bool| {
            vime_windows::VimeState::set_enabled(next);
            {
                let mut settings = settings.borrow_mut();
                settings.enabled = next;
                let _ = settings.save();
            }
            update(next);
            if let Some(ui) = weak.upgrade() {
                ui.set_enabled(next);
                ui.set_status_text(status_text(next).into());
            }
        }
    };

    let timer = Timer::default();
    timer.start(
        TimerMode::Repeated,
        std::time::Duration::from_millis(120),
        move || {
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
                if let tray_icon::TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    let next = !vime_windows::is_enabled();
                    set_mode(next);
                }
            }
        },
    );
    POLLER.with(|cell| *cell.borrow_mut() = Some(timer));
}

/// Update the tooltip and icon after a mode change.
pub fn update(enabled: bool) {
    TRAY.with(|cell| {
        if let Some(tray) = cell.borrow().as_ref() {
            let _ = tray.set_icon(Some(make_icon(enabled)));
            let _ = tray.set_tooltip(Some(tooltip(enabled)));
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

fn tooltip(enabled: bool) -> String {
    if enabled {
        "Vime — Tiếng Việt (Alt+Z hoặc nhấp để chuyển)".to_string()
    } else {
        "Vime — English (Alt+Z hoặc nhấp để chuyển)".to_string()
    }
}

fn make_icon(enabled: bool) -> Icon {
    let data = if enabled { ICON_VI } else { ICON_EN };
    Icon::from_rgba(data.to_vec(), ICON_SIZE, ICON_SIZE).expect("valid tray icon")
}
