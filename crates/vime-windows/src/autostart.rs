//! Login autostart through the per-user `Run` registry key.
//!
//! Uses `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, so no elevation
//! is required and the entry is removed cleanly on toggle-off.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "Vime";

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

fn open_run_key() -> std::io::Result<HKEY> {
    let subkey = wide(RUN_KEY);
    let mut key: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(std::io::Error::from_raw_os_error(status as i32));
    }
    Ok(key)
}

/// Add or remove the login entry pointing at the running executable.
pub fn set_autostart(enabled: bool) -> std::io::Result<()> {
    let key = open_run_key()?;
    let name = wide(VALUE_NAME);

    let result = unsafe {
        if enabled {
            let exe = std::env::current_exe()?;
            let command = format!("\"{}\" --minimized", exe.display());
            let data: Vec<u16> = OsStr::new(&command)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let status = RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr() as *const u8,
                (data.len() * std::mem::size_of::<u16>()) as u32,
            );
            if status == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(std::io::Error::from_raw_os_error(status as i32))
            }
        } else {
            let status = RegDeleteValueW(key, name.as_ptr());
            if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(std::io::Error::from_raw_os_error(status as i32))
            }
        }
    };

    unsafe { RegCloseKey(key) };
    result
}
