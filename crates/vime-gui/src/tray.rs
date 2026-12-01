//! Windows system-tray icon and context menu.
//!
//! The tray is created on the thread that runs the Slint event loop. Menu and
//! tray events are polled from a Slint [`Timer`], which keeps all UI access on
//! the UI thread and avoids non-`Send` captures.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, Timer, TimerMode};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder};

use vime_config::Settings;

use crate::AppWindow;

thread_local! {
    static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    static CHECK_ITEM: RefCell<Option<CheckMenuItem>> = const { RefCell::new(None) };
    static POLLER: RefCell<Option<Timer>> = const { RefCell::new(None) };
}

const CFG_WINDOWS: u32 = 32;

/// Create the tray icon and start polling its events.
pub fn install(ui: &AppWindow, settings: Rc<RefCell<Settings>>) {
    if TRAY.with(|tray| tray.borrow().is_some()) {
        return;
    }

    let enabled = settings.borrow().enabled;
    let menu = Menu::new();
    let toggle = CheckMenuItem::new("Bật tiếng Việt", true, enabled, None);
    let open = MenuItem::new("Mở cài đặt", true, None);
    let hide = MenuItem::new("Ẩn cửa sổ", true, None);
    let quit = MenuItem::new("Thoát Vime", true, None);
    let separator = PredefinedMenuItem::separator();

    if menu
        .append_items(&[&toggle, &open, &hide, &separator, &quit])
        .is_err()
    {
        eprintln!("vime: could not build tray menu");
        return;
    }

    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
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

    let toggle_id = toggle.id().clone();
    let open_id = open.id().clone();
    let hide_id = hide.id().clone();
    let quit_id = quit.id().clone();

    TRAY.with(|cell| *cell.borrow_mut() = Some(tray));
    CHECK_ITEM.with(|cell| *cell.borrow_mut() = Some(toggle));

    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(
        TimerMode::Repeated,
        std::time::Duration::from_millis(120),
        move || {
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if event.id == toggle_id {
                    let next = !vime_windows::is_enabled();
                    vime_windows::VimeState::set_enabled(next);
                    {
                        let mut settings = settings.borrow_mut();
                        settings.enabled = next;
                        let _ = settings.save();
                    }
                    update(next);
                    if let Some(ui) = weak.upgrade() {
                        ui.set_enabled(next);
                        ui.set_status_text(
                            if next {
                                "Đã bật tiếng Việt"
                            } else {
                                "Đã tắt tiếng Việt"
                            }
                            .into(),
                        );
                    }
                } else if event.id == open_id {
                    if let Some(ui) = weak.upgrade() {
                        let _ = ui.show();
                    }
                } else if event.id == hide_id {
                    if let Some(ui) = weak.upgrade() {
                        let _ = ui.hide();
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
                    if let Some(ui) = weak.upgrade() {
                        let _ = ui.show();
                    }
                }
            }
        },
    );
    POLLER.with(|cell| *cell.borrow_mut() = Some(timer));
}

/// Update the tooltip, icon and menu check mark after a mode change.
pub fn update(enabled: bool) {
    TRAY.with(|cell| {
        if let Some(tray) = cell.borrow().as_ref() {
            let _ = tray.set_icon(Some(make_icon(enabled)));
            let _ = tray.set_tooltip(Some(tooltip(enabled)));
        }
    });
    CHECK_ITEM.with(|cell| {
        if let Some(item) = cell.borrow().as_ref() {
            item.set_checked(enabled);
        }
    });
}

fn tooltip(enabled: bool) -> String {
    if enabled {
        "Vime — Tiếng Việt (Alt+Z để chuyển)".to_string()
    } else {
        "Vime — English (Alt+Z để chuyển)".to_string()
    }
}

/// Draw a simple 32x32 icon: coloured background with a white “V”.
fn make_icon(enabled: bool) -> Icon {
    let (r, g, b) = if enabled {
        (37u8, 99u8, 235u8)
    } else {
        (100u8, 116u8, 139u8)
    };
    let size = CFG_WINDOWS;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = 255;

            let yy = y as i32;
            if (8..24).contains(&yy) {
                let t = yy - 8;
                let left = 8 + t * 7 / 16;
                let right = 24 - t * 7 / 16;
                if (x as i32 - left).abs() <= 1 || (x as i32 - right).abs() <= 1 {
                    rgba[i] = 255;
                    rgba[i + 1] = 255;
                    rgba[i + 2] = 255;
                }
            }
        }
    }

    Icon::from_rgba(rgba, size, size).expect("valid tray icon")
}
