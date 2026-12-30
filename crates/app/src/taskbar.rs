//! Whether the icon is beside the clock or behind the arrow.
//!
//! Windows 11 hides the icons of new programs and has no function to change
//! that. It keeps the choice in the registry, one key per program; its own
//! settings page changes the same value.

use std::path::Path;

use windows::Win32::System::Com::{CLSIDFromString, CoTaskMemFree};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey,
    RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const ICONS: &str = r"Control Panel\NotifyIconSettings";
const SHOWN: PCWSTR = w!("IsPromoted");

/// `None` if Windows does not know the icon yet or, before Windows 11, never.
pub fn is_shown() -> Option<bool> {
    let program = std::env::current_exe().ok()?;
    Some(shown(&key(ICONS, &program)?))
}

pub fn show(on: bool) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let key = key(ICONS, &program).ok_or("Windows simgeyi henüz tanımıyor")?;
    write(&key, on)
}

/// The key of the program's icon.
fn key(icons: &str, program: &Path) -> Option<String> {
    let program = program.to_string_lossy().to_lowercase();
    let found = names(icons).into_iter().map(|name| format!(r"{icons}\{name}"));
    found.into_iter().find(|key| path(key).is_some_and(|path| path.to_lowercase() == program))
}

fn names(parent: &str) -> Vec<String> {
    let mut names = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(parent), None, KEY_READ, &mut key).is_err() {
            return names;
        }
        // Names of keys have at most 255 characters.
        let mut buffer = [0u16; 256];
        loop {
            let (index, mut length) = (names.len() as u32, buffer.len() as u32);
            let name = Some(PWSTR(buffer.as_mut_ptr()));
            if RegEnumKeyExW(key, index, name, &mut length, None, None, None, None).is_err() {
                break;
            }
            names.push(String::from_utf16_lossy(&buffer[..length as usize]));
        }
        let _ = RegCloseKey(key);
    }
    names
}

/// Path of the program. Windows writes some folders as an identifier, such as
/// `{6D809377-…}\App\app.exe`.
fn path(key: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let (key, target) = (HSTRING::from(key), Some(buffer.as_mut_ptr().cast()));
    let name = w!("ExecutablePath");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, name, RRF_RT_REG_SZ, None, target, Some(&mut size)) }.ok().ok()?;
    // The size counts bytes and includes the closing zero.
    let path = String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]);
    match path.split_once('\\') {
        Some((id, rest)) if id.starts_with('{') => Some(format!(r"{}\{rest}", folder(id)?)),
        _ => Some(path),
    }
}

fn folder(id: &str) -> Option<String> {
    unsafe {
        let id = CLSIDFromString(&HSTRING::from(id)).ok()?;
        let path = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        text
    }
}

fn shown(key: &str) -> bool {
    let (mut value, mut size, mut kind) = (0u32, size_of::<u32>() as u32, REG_VALUE_TYPE::default());
    let target = Some((&raw mut value).cast());
    let key = HSTRING::from(key);
    let kind = Some(&raw mut kind);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, SHOWN, RRF_RT_REG_DWORD, kind, target, Some(&mut size)) }.is_ok()
        && value != 0
}

fn write(key: &str, on: bool) -> Result<(), String> {
    let value = u32::from(on);
    let (key, source) = (HSTRING::from(key), Some((&raw const value).cast()));
    let result = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, SHOWN, REG_DWORD.0, source, 4) };
    result.ok().map_err(|error| error.message())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::{REG_SZ, RegDeleteTreeW};

    #[test]
    fn the_icon_of_a_program_is_found_shown_and_hidden() {
        let icons = r"Software\MouseTwistTestIcons";
        let windows = std::env::var("SystemRoot").unwrap();
        let program = format!(r"{windows}\Örnek\app.exe");
        assert_eq!(key(icons, Path::new(&program)), None);
        for (name, path) in [("1", r"C:\other\app.exe"), ("2", r"{F38BF404-1D43-42F2-9305-67DE0B28FC23}\Örnek\App.exe")]
        {
            let (key, value) = (HSTRING::from(format!(r"{icons}\{name}")), HSTRING::from(path));
            let size = (value.len() as u32 + 1) * 2;
            let source = Some(value.as_ptr().cast());
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, w!("ExecutablePath"), REG_SZ.0, source, size) }
                .ok()
                .unwrap();
        }
        let key = key(icons, Path::new(&program)).unwrap();
        assert_eq!(key, format!(r"{icons}\2"));
        assert!(!shown(&key));
        for on in [true, false] {
            write(&key, on).unwrap();
            assert_eq!(shown(&key), on);
        }
        assert!(!shown(&format!(r"{icons}\1")));
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(icons)) };
    }
}
