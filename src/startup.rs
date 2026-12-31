//! Adds or removes the app from the current user's Windows startup list (HKCU Run key).
use crate::win::{from_wide, wide};
use std::{io, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::*,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "BatteryTray";

fn exe_command() -> io::Result<String> {
    Ok(format!("\"{}\"", std::env::current_exe()?.display()))
}

pub fn is_enabled() -> bool {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide(VALUE_NAME).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    result == ERROR_SUCCESS
        && exe_command().is_ok_and(|exe| exe.to_lowercase() == from_wide(&buffer).to_lowercase())
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(VALUE_NAME));
    let result = if enabled {
        let command = wide(&exe_command()?);
        let size = size_of_val(&command[..]) as u32;
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                size,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
    };
    match result {
        ERROR_SUCCESS => Ok(()),
        ERROR_FILE_NOT_FOUND if !enabled => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}
