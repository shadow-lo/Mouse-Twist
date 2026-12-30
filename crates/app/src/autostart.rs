//! Starts the program when the user signs in.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("MouseTwist");

/// True if this very program file is started.
pub fn is_on() -> bool {
    command().is_ok_and(|command| read(KEY).as_deref() == Some(&command))
}

pub fn set(on: bool) -> Result<(), String> {
    if on { write(KEY, &command()?) } else { remove(KEY) }
}

fn command() -> Result<String, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    Ok(format!("\"{}\"", program.display()))
}

fn read(key: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let target = Some(buffer.as_mut_ptr().cast());
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, NAME, RRF_RT_REG_SZ, None, target, Some(&mut size)) }.ok().ok()?;
    // The size counts bytes and includes the closing zero.
    Some(String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]))
}

fn write(key: PCWSTR, value: &str) -> Result<(), String> {
    let value = HSTRING::from(value);
    let size = (value.len() as u32 + 1) * 2;
    outcome(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, NAME, REG_SZ.0, Some(value.as_ptr().cast()), size) })
}

fn remove(key: PCWSTR) -> Result<(), String> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        result => outcome(result),
    }
}

fn outcome(result: WIN32_ERROR) -> Result<(), String> {
    result.ok().map_err(|error| error.message())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteTreeW;

    #[test]
    fn a_value_is_written_read_and_removed() {
        let key = w!("Software\\MouseTwistTest");
        assert_eq!(read(key), None);
        write(key, "\"C:\\ğ ü.exe\"").unwrap();
        assert_eq!(read(key).as_deref(), Some("\"C:\\ğ ü.exe\""));
        remove(key).unwrap();
        remove(key).unwrap();
        assert_eq!(read(key), None);
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key) };
    }
}
