//! Theme files: the built-in ones and those in the folder of the user.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use mousetwist_core::theme::{BUILT_IN, MAX_NAME, Theme, is_id};
use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW,
};
use windows::core::PCWSTR;

/// No real theme comes close; keeps a wrong file from filling the memory.
const MAX_SIZE: u64 = 64 * 1024;

/// The folder next to the configuration file.
pub fn folder(config: &Path) -> PathBuf {
    config.with_file_name("themes")
}

pub struct Entry {
    pub id: String,
    pub theme: Theme,
    /// Missing for built-in themes, which cannot be changed.
    pub path: Option<PathBuf>,
}

#[derive(Default)]
pub struct Library {
    pub entries: Vec<Entry>,
    /// Files that cannot be used, and why.
    pub broken: Vec<(String, String)>,
}

impl Library {
    pub fn read(folder: &Path) -> Self {
        let built_in =
            |(id, _): &(&str, &str)| Theme::built_in(id).map(|theme| Entry { id: (*id).into(), theme, path: None });
        let mut library = Self { entries: BUILT_IN.iter().filter_map(built_in).collect(), broken: Vec::new() };
        let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let mut files: Vec<_> = files.filter(|path| is_theme_file(path)).collect();
        files.sort_by_key(|path| stem(path).to_lowercase());
        for path in files {
            let id = stem(&path);
            let theme = match is_built_in(&id) {
                true => Err("bu ad hazır bir temanın, dosyaya başka ad ver".into()),
                false => read_text(&path).and_then(|text| Theme::parse(&text)),
            };
            match theme {
                Ok(theme) => library.entries.push(Entry { id, theme, path: Some(path) }),
                Err(error) => library.broken.push((format!("{id}.toml"), error)),
            }
        }
        library
    }

    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id.eq_ignore_ascii_case(id))
    }
}

fn is_theme_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("toml")) && is_id(&stem(path))
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn is_built_in(id: &str) -> bool {
    BUILT_IN.iter().any(|(name, _)| name.eq_ignore_ascii_case(id))
}

/// Text of one theme.
pub fn text(folder: &Path, id: &str) -> Result<String, String> {
    match BUILT_IN.iter().find(|(name, _)| name.eq_ignore_ascii_case(id)) {
        Some((_, text)) => Ok((*text).into()),
        None if is_id(id) => read_text(&folder.join(format!("{id}.toml"))),
        None => Err(format!("\"{id}\" bir tema adı olamaz")),
    }
}

/// Reads one theme.
pub fn load(folder: &Path, id: &str) -> Result<Theme, String> {
    text(folder, id).and_then(|text| Theme::parse(&text)).map_err(|error| format!("{id}: {error}"))
}

pub fn read_text(path: &Path) -> Result<String, String> {
    let mut text = String::new();
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    file.take(MAX_SIZE + 1).read_to_string(&mut text).map_err(|error| error.to_string())?;
    if text.len() as u64 > MAX_SIZE { Err("dosya bir tema için çok büyük".into()) } else { Ok(text) }
}

/// Writes a new theme file under a free name and returns its id.
pub fn create(folder: &Path, wish: &str, text: &str) -> Result<String, String> {
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let wish = if is_id(wish) { wish } else { "tema" };
    for number in 1..1000 {
        let id = if number == 1 { wish.to_string() } else { format!("{wish} {number}") };
        if is_built_in(&id) {
            continue;
        }
        // Never replaces a file that is already there.
        match fs::File::create_new(folder.join(format!("{id}.toml"))) {
            Ok(mut file) => {
                return file.write_all(text.as_bytes()).map(|()| id).map_err(|error| error.to_string());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("boş dosya adı bulunamadı".into())
}

/// Makes a copy that can be changed.
pub fn duplicate(folder: &Path, id: &str) -> Result<String, String> {
    const ENDING: &str = " kopyası";
    let text = text(folder, id)?;
    let mut theme = Theme::parse(&text)?;
    let kept: String = theme.name.chars().take(MAX_NAME - ENDING.chars().count()).collect();
    theme.name = format!("{}{ENDING}", kept.trim_end());
    create(folder, &theme.name, &theme.write_into(&text)?)
}

/// Copies a theme file from elsewhere into the folder.
pub fn import(folder: &Path, path: &Path) -> Result<String, String> {
    let text = read_text(path)?;
    Theme::parse(&text)?;
    create(folder, &stem(path), &text)
}

/// Moves a theme file to the recycle bin.
pub fn recycle(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    // The function takes a list, which ends with an empty entry.
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let flags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT;
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: flags.0 as u16,
        ..Default::default()
    };
    match unsafe { SHFileOperationW(&mut operation) } {
        0 if !path.exists() => Ok(()),
        code => Err(format!("{} silinemedi ({code})", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("mousetwist-themes-{}-{name}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn own_themes_follow_the_built_in_ones() {
        let folder = Temp::new("list");
        assert_eq!(duplicate(&folder.0, "onyx").unwrap(), "Onyx kopyası");
        assert_eq!(duplicate(&folder.0, "Onyx").unwrap(), "Onyx kopyası 2");
        fs::write(folder.0.join("bozuk.toml"), "name = 1").unwrap();
        fs::write(folder.0.join("twist.toml"), BUILT_IN[0].1).unwrap();
        fs::write(folder.0.join("notlar.txt"), "x").unwrap();
        let library = Library::read(&folder.0);
        let ids: Vec<_> = library.entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["twist", "onyx", "glass", "Onyx kopyası", "Onyx kopyası 2"]);
        let broken: Vec<_> = library.broken.iter().map(|(file, _)| file.as_str()).collect();
        assert_eq!(broken, ["bozuk.toml", "twist.toml"]);
        assert_eq!(library.find("ONYX kopyası").unwrap().theme.name, "Onyx kopyası");
        assert!(library.find("twist").unwrap().path.is_none());
    }

    #[test]
    fn only_themes_from_the_folder_are_loaded() {
        let folder = Temp::new("load");
        fs::write(folder.0.join("gizli.toml"), BUILT_IN[1].1).unwrap();
        let inner = folder.0.join("themes");
        assert!(load(&inner, "../gizli").is_err() && load(&inner, "yok").is_err());
        assert_eq!(load(&folder.0, "gizli").unwrap().name, "Onyx");
        fs::write(folder.0.join("dev.toml"), "#".repeat(70_000)).unwrap();
        assert!(load(&folder.0, "dev").unwrap_err().contains("büyük"));
    }

    #[test]
    fn imported_files_never_replace_others() {
        let (folder, other) = (Temp::new("import"), Temp::new("source"));
        let source = other.0.join("twist.toml");
        fs::write(&source, BUILT_IN[2].1).unwrap();
        assert_eq!(import(&folder.0, &source).unwrap(), "twist 2");
        assert_eq!(import(&folder.0, &source).unwrap(), "twist 3");
        fs::write(&source, "x").unwrap();
        assert!(import(&folder.0, &source).is_err());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2);
    }
}
