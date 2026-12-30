//! Finds, creates, reads and watches the configuration file.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use mousetwist_core::config::{Config, DEFAULT};
use mousetwist_core::edit::{Edit, Setting, apply};
use windows::Win32::Foundation::{HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindFirstChangeNotificationW,
    FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, Result as WindowsResult};

pub fn default_path() -> Result<PathBuf, String> {
    let folder = std::env::var_os("APPDATA").ok_or("APPDATA klasörü bulunamadı")?;
    Ok(Path::new(&folder).join("MouseTwist").join("config.toml"))
}

pub fn create_if_missing(path: &Path) -> Result<(), String> {
    let create = || {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::File::create_new(path)?.write_all(DEFAULT.as_bytes())
    };
    match create() {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(format!("{}: {error}", path.display())),
        _ => Ok(()),
    }
}

pub fn load(path: &Path) -> Result<Config, String> {
    Config::parse(&read(path)?)
}

pub fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Replaces the file in one step, so that a crash or a full disk never leaves
/// half of it behind.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let replace = || {
        // The file may be a link to another place.
        let path = fs::canonicalize(path)?;
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(format!(".{}.tmp", std::process::id()));
        let new = path.with_file_name(name);
        let written = fs::File::create(&new).and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        });
        let result = written.and_then(|()| fs::rename(&new, &path));
        if result.is_err() {
            let _ = fs::remove_file(&new);
        }
        result
    };
    replace().map_err(|error: std::io::Error| format!("{}: {error}", path.display()))
}

/// Writes one changed setting into the file.
pub fn save(path: &Path, setting: Setting) -> Result<(), String> {
    write(path, &apply(&read(path)?, &Edit::Set(setting))?)
}

/// Posts `message` to `target` whenever something in the folder changes.
/// Editors often replace a file, so the whole folder is watched.
pub fn watch(folder: &Path, target: HWND, message: u32) -> WindowsResult<()> {
    let folder = HSTRING::from(folder.as_os_str());
    let events = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME;
    let changes = unsafe { FindFirstChangeNotificationW(&folder, false, events)? }.0 as isize;
    let target = target.0 as isize;
    std::thread::spawn(move || {
        let (changes, target) = (windows::Win32::Foundation::HANDLE(changes as _), HWND(target as _));
        unsafe {
            while WaitForSingleObject(changes, INFINITE) == WAIT_OBJECT_0 {
                let _ = PostMessageW(Some(target), message, WPARAM(0), LPARAM(0));
                if FindNextChangeNotification(changes).is_err() {
                    break;
                }
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_as_a_whole() {
        let folder = std::env::temp_dir().join(format!("mousetwist-write-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("ayar ğ.toml");
        assert!(write(&path, "a").is_err());
        fs::write(&path, "a longer text").unwrap();
        write(&path, "ş").unwrap();
        assert_eq!(read(&path).unwrap(), "ş");
        // Nothing else stays in the folder.
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }
}
