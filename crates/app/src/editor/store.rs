//! The configuration file as the settings window sees it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mousetwist_core::config::Config;
use mousetwist_core::edit::{Edit, Place, apply};

use crate::settings;

/// Typing in one field within this time is undone in one step.
const SAME_CHANGE: Duration = Duration::from_secs(5);

pub struct Store {
    path: PathBuf,
    text: String,
    config: Config,
    /// Why the file cannot be used. `config` then holds the last valid one.
    error: Option<String>,
    /// Older versions of the text.
    undo: Vec<String>,
    last: Option<(Place, Instant)>,
}

impl Store {
    pub fn open(path: PathBuf) -> Self {
        let mut store =
            Self { path, text: String::new(), config: Config::default(), error: None, undo: Vec::new(), last: None };
        store.refresh();
        store
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Reads the file again. True if something else has changed it.
    pub fn refresh(&mut self) -> bool {
        match settings::read(&self.path) {
            Ok(text) if text == self.text => false,
            Ok(text) => {
                self.accept(text);
                self.undo.clear();
                true
            }
            Err(error) => {
                self.text.clear();
                self.error.replace(error) != self.error
            }
        }
    }

    pub fn apply(&mut self, edit: &Edit) -> Result<(), String> {
        // The wheel can change the theme while this window is open.
        if self.refresh() && !matches!(edit, Edit::Set(_)) {
            return Err("Ayar dosyası başka yerden değişti, yeniden yüklendi.".into());
        }
        let text = apply(&self.text, edit)?;
        if text == self.text {
            return Ok(());
        }
        settings::write(&self.path, &text)?;
        let place = match edit {
            Edit::Replace(place, _) => Some((*place, Instant::now())),
            _ => None,
        };
        let same =
            matches!((self.last, place), (Some((old, at)), Some((new, _))) if old == new && at.elapsed() < SAME_CHANGE);
        if !same || self.undo.is_empty() {
            self.undo.push(std::mem::take(&mut self.text));
        }
        self.last = place;
        self.accept(text);
        Ok(())
    }

    pub fn undo(&mut self) -> Result<(), String> {
        if self.refresh() {
            return Err("Ayar dosyası başka yerden değişti, geri alınamıyor.".into());
        }
        if let Some(text) = self.undo.last() {
            settings::write(&self.path, text)?;
            let text = text.clone();
            self.undo.pop();
            self.last = None;
            self.accept(text);
        }
        Ok(())
    }

    fn accept(&mut self, text: String) {
        match Config::parse(&text) {
            Ok(config) => (self.config, self.error) = (config, None),
            Err(error) => self.error = Some(error),
        }
        self.text = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mousetwist_core::config::{DEFAULT, Slice};
    use mousetwist_core::edit::Setting;

    /// A file that is deleted at the end.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("mousetwist-{}-{name}.toml", std::process::id()));
            std::fs::write(&path, DEFAULT).unwrap();
            Self(path)
        }

        fn text(&self) -> String {
            std::fs::read_to_string(&self.0).unwrap()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn named(store: &Store, label: &str) -> Edit {
        Edit::Replace(Place::slice(1), Slice { label: label.into(), ..store.config().slices[1].clone() })
    }

    #[test]
    fn changes_are_written_and_undone() {
        let file = Temp::new("undo");
        let mut store = Store::open(file.0.clone());
        store.apply(&named(&store, "A")).unwrap();
        store.apply(&named(&store, "AB")).unwrap();
        assert!(file.text().contains("label = \"AB\""));
        store.apply(&Edit::Remove(Place::slice(1))).unwrap();
        assert_eq!(store.config().slices.len(), 7);
        store.undo().unwrap();
        assert_eq!(store.config().slices[1].label, "AB");
        // Typing counts as one change.
        store.undo().unwrap();
        assert_eq!(file.text(), DEFAULT);
        assert!(!store.can_undo());
    }

    #[test]
    fn a_change_from_outside_is_not_overwritten() {
        let file = Temp::new("outside");
        let mut store = Store::open(file.0.clone());
        store.apply(&Edit::Remove(Place::slice(0))).unwrap();
        std::fs::write(&file.0, DEFAULT.replace("Belgeler", "Evrak")).unwrap();
        assert!(store.apply(&Edit::Remove(Place::slice(0))).is_err());
        assert!(!store.can_undo());
        assert_eq!(store.config().slices[2].label, "Evrak");
        store.apply(&Edit::Set(Setting::Theme("onyx".into()))).unwrap();
        assert!(file.text().contains("Evrak") && file.text().contains("theme = \"onyx\""));
    }

    #[test]
    fn a_broken_file_is_reported_and_left_alone() {
        let file = Temp::new("broken");
        std::fs::write(&file.0, "version = ").unwrap();
        let mut store = Store::open(file.0.clone());
        assert!(store.error().is_some());
        assert!(store.apply(&Edit::Remove(Place::slice(0))).is_err());
        assert_eq!(file.text(), "version = ");
        std::fs::write(&file.0, DEFAULT).unwrap();
        assert!(store.refresh() && store.error().is_none());
    }
}
