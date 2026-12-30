//! Installed programs, as the Start menu lists them.

use std::path::Path;

use windows::Win32::Foundation::{PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory,
    KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHGetKnownFolderItem, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING, SIIGBF_ICONONLY,
};
use windows::core::{GUID, HSTRING, Interface, PWSTR, Result};

/// Program that a Start menu shortcut opens, and its parameters.
const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
const ARGUMENTS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674), pid: 100 };

/// The Start menu also has manuals and web pages.
const DOCUMENTS: [&str; 9] = ["url", "htm", "html", "chm", "txt", "pdf", "rtf", "md", "xml"];

pub struct Program {
    pub name: String,
    /// The program file, or `shell:AppsFolder\…` for store apps and others
    /// that cannot be started by their file.
    pub path: String,
    pub args: String,
    item: IShellItem,
}

/// Sorted by name. Needs COM on the calling thread.
pub fn programs() -> Result<Vec<Program>> {
    let mut programs = Vec::new();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            items.Next(&mut next, None)?;
            let [Some(item)] = next else { break };
            programs.extend(program(item));
        }
    }
    programs.sort_by_cached_key(|program| simple(&program.name));
    Ok(programs)
}

fn program(item: IShellItem) -> Option<Program> {
    let (name, id, target, args) = unsafe {
        let details = item.cast::<IShellItem2>().ok()?;
        let property = |key| details.GetString(key).map(text).unwrap_or_default();
        let name = text(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?);
        let id = text(item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok()?);
        (name, id, property(&TARGET), property(&ARGUMENTS))
    };
    let (path, args) = start(&id, &target, &args)?;
    Some(Program { name, path, args, item })
}

/// How to start an entry of the Start menu, or `None` if it is no program.
fn start(id: &str, target: &str, args: &str) -> Option<(String, String)> {
    let extension = |path: &str| Path::new(path).extension().map(|end| end.to_string_lossy().to_lowercase());
    let is_document = |path: &str| extension(path).is_some_and(|end| DOCUMENTS.contains(&end.as_str()));
    if id.is_empty() || id.contains("://") || is_document(id) || is_document(target) {
        return None;
    }
    let file = Path::new(target);
    let stem = file.file_stem().map(|stem| stem.to_string_lossy().to_lowercase()).unwrap_or_default();
    if stem.starts_with("unins") {
        return None;
    }
    if file.is_absolute() && extension(target).as_deref() == Some("exe") && file.exists() {
        Some((target.into(), args.into()))
    } else {
        Some((format!(r"shell:AppsFolder\{id}"), String::new()))
    }
}

/// Takes over a text that Windows allocated.
fn text(source: PWSTR) -> String {
    unsafe {
        let text = source.to_string().unwrap_or_default();
        CoTaskMemFree(Some(source.0 as _));
        text
    }
}

impl Program {
    /// Icon as rows of red, green, blue and alpha, multiplied by alpha.
    pub fn icon(&self, side: usize) -> Result<Vec<u8>> {
        let mut pixels = icon(&self.item, side)?;
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        Ok(pixels)
    }
}

/// Icon of a file or of an entry of the Start menu, as rows of blue, green, red
/// and alpha, multiplied by alpha. Needs COM on the calling thread.
pub fn image(name: &str, side: usize) -> Result<Vec<u8>> {
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(name), None)? };
    icon(&item, side)
}

fn icon(item: &IShellItem, side: usize) -> Result<Vec<u8>> {
    let mut pixels = vec![0u8; side * side * 4];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side as i32,
            // Negative: the first row is the upper one.
            biHeight: -(side as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let size = SIZE { cx: side as i32, cy: side as i32 };
        let bitmap = item.cast::<IShellItemImageFactory>()?.GetImage(size, SIIGBF_ICONONLY)?;
        let screen = CreateCompatibleDC(None);
        let target = pixels.as_mut_ptr().cast();
        GetDIBits(screen, bitmap, 0, side as u32, Some(target), &mut info, DIB_RGB_COLORS);
        let _ = DeleteDC(screen);
        let _ = DeleteObject(bitmap.into());
    }
    Ok(pixels)
}

/// Lower case without marks, so that "isik" finds "Işık".
pub fn simple(text: &str) -> String {
    let plain = |c: char| match c {
        'ı' | 'İ' | 'î' => 'i',
        'ğ' => 'g',
        'ü' | 'û' => 'u',
        'ş' => 's',
        'ö' => 'o',
        'ç' => 'c',
        'â' => 'a',
        other => other,
    };
    text.chars().map(plain).flat_map(char::to_lowercase).map(plain).collect()
}

/// True if the text has every word of the search, in any order.
pub fn matches(text: &str, search: &str) -> bool {
    let text = simple(text);
    simple(search).split_whitespace().all(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch::with_com;
    use mousetwist_core::config::{Action, Slice};

    #[test]
    fn search_ignores_case_marks_and_order() {
        for (text, search, expected) in [
            ("Hesap Makinesi", "HESAP", true),
            ("Işık İstasyonu", "isik IST", true),
            ("Ağ Bağlantısı", "baglantisi ag", true),
            ("Visual Studio Code", "code vis", true),
            ("Visual Studio Code", "coda", false),
            ("Paint", "", true),
        ] {
            assert_eq!(matches(text, search), expected, "{text} / {search}");
        }
    }

    #[test]
    fn documents_and_uninstallers_are_left_out() {
        let notepad = format!(r"{}\System32\notepad.exe", std::env::var("SystemRoot").unwrap());
        assert_eq!(start("x", &notepad, "-a"), Some((notepad.clone(), "-a".into())));
        let store = "Microsoft.Paint_8wekyb3d8bbwe!App";
        assert_eq!(start(store, "", ""), Some((format!(r"shell:AppsFolder\{store}"), String::new())));
        assert_eq!(start("x", r"C:\gone.exe", "-a"), Some((r"shell:AppsFolder\x".into(), String::new())));
        for (id, target) in
            [("https://a.b", ""), ("x", r"C:\a\Manual.PDF"), (r"C:\a\b.url", ""), ("x", r"C:\unins000.exe")]
        {
            assert_eq!(start(id, target, ""), None, "{id} {target}");
        }
    }

    #[test]
    fn installed_programs_can_become_slices() {
        with_com(|| {
            let programs = programs().unwrap();
            assert!(programs.len() > 5);
            for program in &programs {
                let action = Action::App { path: program.path.clone(), args: program.args.clone(), files: vec![] };
                // What starting it does first. Fails if Windows does not know the name.
                let path = HSTRING::from(&program.path);
                let known: Result<IShellItem> = unsafe { SHCreateItemFromParsingName(&path, None) };
                assert!(known.is_ok(), "{}: {}", program.name, program.path);
                assert!(Slice::new("A", action).validate(false).is_ok(), "{}", program.path);
            }
            let icon = programs[0].icon(32).unwrap();
            assert_eq!(icon.len(), 32 * 32 * 4);
            assert!(icon.iter().any(|&value| value != 0));
        });
    }
}
