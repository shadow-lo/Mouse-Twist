//! Turns files that are dropped or chosen into slices.

use std::path::Path;

use mousetwist_core::config::{Action, MAX_LABEL, Slice};
use mousetwist_core::menu::file_name;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface, Result};

pub fn slice_for(path: &Path) -> Slice {
    let text = path.to_string_lossy().into_owned();
    if path.is_dir() {
        return Slice::new(label(file_name(&text)), Action::Folder { path: text });
    }
    let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
    let action = match extension.as_deref() {
        Some("lnk") => shortcut(path).map_or(app(text, String::new()), |(target, args)| of_target(target, args)),
        Some("url") => web_address(path).map_or(Action::File { path: text }, |url| Action::Url { url }),
        _ => of_target(text, String::new()),
    };
    Slice::new(label(&name), action)
}

fn app(path: String, args: String) -> Action {
    Action::App { path, args, files: Vec::new() }
}

fn of_target(path: String, args: String) -> Action {
    if Path::new(&path).is_dir() {
        Action::Folder { path }
    } else if path.to_lowercase().ends_with(".exe") {
        app(path, args)
    } else {
        Action::File { path }
    }
}

pub fn label(name: &str) -> String {
    let label: String = name.trim().chars().take(MAX_LABEL).collect();
    if label.is_empty() { "Yeni dilim".into() } else { label }
}

/// Target and arguments of a shortcut. Shortcuts to store apps have no target
/// file and are opened themselves.
fn shortcut(path: &Path) -> Option<(String, String)> {
    let read = || -> Result<(String, String)> {
        let mut target = [0u16; 1024];
        let mut args = [0u16; 1024];
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
            link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
            link.GetArguments(&mut args)?;
        }
        Ok((text(&target), text(&args)))
    };
    read().ok().filter(|(target, _)| Path::new(target).exists())
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// Other addresses, such as "steam://", are left to Windows.
fn web_address(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let url = text.lines().find_map(|line| line.trim().strip_prefix("URL="))?;
    (url.starts_with("https://") || url.starts_with("http://")).then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn files_become_fitting_slices() {
        let folder = std::env::temp_dir().join(format!("mousetwist-drop-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // Shortcuts give long names back, even if this one has a part like "RUNNER~1".
        let folder = std::fs::canonicalize(&folder).unwrap();
        let folder = Path::new(folder.to_str().unwrap().trim_start_matches(r"\\?\")).to_path_buf();
        let file = |name: &str, content: &str| {
            let path = folder.join(name);
            std::fs::write(&path, content).unwrap();
            path
        };
        let program = file("Araç.EXE", "");
        let link = folder.join("Kısayol adı.lnk");
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let new: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            new.SetPath(&HSTRING::from(program.as_os_str())).unwrap();
            new.SetArguments(&HSTRING::from("--ğ 1")).unwrap();
            let target = HSTRING::from(link.as_os_str());
            new.cast::<IPersistFile>().unwrap().Save(&target, true).unwrap();
        }
        let path = |path: &Path| path.to_string_lossy().into_owned();
        let report = file("Rapor.docx", "");
        let site = file("Site.url", "[InternetShortcut]\r\nURL=https://a.b/c\r\n");
        let game = file("Oyun.url", "[InternetShortcut]\r\nURL=steam://run/1\r\n");
        let broken = file("Bozuk.lnk", "x");
        let long = file(&format!("{}.txt", "ş".repeat(40)), "");
        for (from, name, action) in [
            (&program, "Araç", app(path(&program), String::new())),
            (&link, "Kısayol adı", app(path(&program), "--ğ 1".into())),
            (&report, "Rapor", Action::File { path: path(&report) }),
            (&site, "Site", Action::Url { url: "https://a.b/c".into() }),
            (&game, "Oyun", Action::File { path: path(&game) }),
            (&broken, "Bozuk", app(path(&broken), String::new())),
            (&long, &"ş".repeat(30), Action::File { path: path(&long) }),
        ] {
            let slice = slice_for(from);
            assert_eq!(slice, Slice::new(name, action));
            assert!(slice.validate(true).is_ok());
        }
        assert!(matches!(slice_for(&folder).action, Action::Folder { .. }));
        assert_eq!(slice_for(Path::new("C:\\")).label, "C:");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
