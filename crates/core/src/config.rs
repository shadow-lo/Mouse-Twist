//! The configuration file.

use std::ops::RangeInclusive;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::hotkey::Hotkey;
use crate::{icons, theme};

/// Written on the first start.
pub const DEFAULT: &str = include_str!("default.toml");

const VERSION: u32 = 1;
/// The settings slice comes on top, so the wheel has 4 to 12 slices.
pub const SLICE_COUNT: RangeInclusive<usize> = 3..=11;
pub const HOLD_RANGE: RangeInclusive<u32> = 50..=1000;
pub const MAX_LABEL: usize = 30;
/// Three pages of four tabs.
pub const MAX_ITEMS: usize = 12;
pub const MAX_TABS: usize = 4;
/// Characters of a text or a command.
pub const MAX_TEXT: usize = 4000;
pub const MAX_EXCLUDED: usize = 50;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    /// Name of a built-in theme or of a file in the theme folder. Whether it
    /// exists is not checked here.
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_animations")]
    pub animations: bool,
    #[serde(default)]
    pub trigger: Trigger,
    /// After parsing, the settings slice is always the last one.
    pub slices: Vec<Slice>,
}

/// Fixed choices, as they are written in the file and shown to the user.
pub trait Named: Copy + PartialEq + 'static {
    /// Value, name in the file and name on screen.
    const ALL: &[(Self, &'static str, &'static str)];

    fn entry(self) -> &'static (Self, &'static str, &'static str) {
        Self::ALL.iter().find(|(value, ..)| *value == self).expect("every value has a name")
    }

    fn name(self) -> &'static str {
        self.entry().1
    }

    fn title(self) -> &'static str {
        self.entry().2
    }
}

fn default_theme() -> String {
    theme::DEFAULT.into()
}

fn default_animations() -> bool {
    true
}

/// How the wheel is opened and a slice is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Hold the button, move to a slice, release.
    #[default]
    Hold,
    /// Press once, the wheel stays open, click a slice.
    Click,
}

impl Named for Mode {
    const ALL: &[(Self, &str, &str)] = &[(Self::Hold, "hold", "Basılı tut"), (Self::Click, "click", "Tıkla")];
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Trigger {
    pub button: Button,
    pub mode: Mode,
    /// Shorter presses keep the normal function of the button.
    pub hold_ms: u32,
    /// Programs, such as "game.exe", in which the button keeps its normal
    /// function.
    pub excluded_apps: Vec<String>,
}

impl Default for Trigger {
    fn default() -> Self {
        Self { button: Button::X2, mode: Mode::Hold, hold_ms: 150, excluded_apps: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Middle,
    X1,
    X2,
}

impl Named for Button {
    const ALL: &[(Self, &str, &str)] =
        &[(Self::X2, "x2", "Yan tuş: İleri"), (Self::X1, "x1", "Yan tuş: Geri"), (Self::Middle, "middle", "Orta tuş")];
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slice {
    pub label: String,
    /// Name of a built-in icon, if not the one that fits the action.
    pub icon: Option<String>,
    pub action: Action,
    /// Tabs of the outer arc, if not the usual ones.
    pub tabs: Option<Vec<TabName>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabName {
    Open,
    Admin,
    Reveal,
    Files,
    CopyPath,
    OpenWith,
    Recent,
    Terminal,
}

impl Named for TabName {
    const ALL: &[(Self, &str, &str)] = &[
        (Self::Open, "open", "Aç"),
        (Self::Admin, "admin", "Yönetici olarak aç"),
        (Self::Reveal, "reveal", "Klasörde göster"),
        (Self::Recent, "recent", "Son dosyalar"),
        (Self::Terminal, "terminal", "Terminalde aç"),
        (Self::CopyPath, "copy_path", "Yolu kopyala"),
        (Self::OpenWith, "open_with", "Birlikte aç"),
        (Self::Files, "files", "Sabitli dosyalar"),
    ];
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    App {
        path: String,
        #[serde(default)]
        args: String,
        /// Files for the "files" tab, opened with this program.
        #[serde(default)]
        files: Vec<String>,
    },
    File {
        path: String,
    },
    Folder {
        path: String,
    },
    Url {
        url: String,
    },
    Hotkey {
        keys: Hotkey,
    },
    Media {
        key: MediaKey,
    },
    System {
        command: SystemCommand,
    },
    /// Typed into the window that is being used.
    Text {
        text: String,
    },
    /// Run by PowerShell.
    Command {
        command: String,
        /// Shows a window that stays open, instead of running unseen.
        #[serde(default)]
        window: bool,
    },
    /// Its items are the tabs of the outer arc.
    Group {
        items: Vec<Slice>,
    },
    /// Opens the configuration file. Added by the program, not by the file.
    #[serde(skip)]
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKey {
    Previous,
    Play,
    Next,
    Mute,
    VolumeUp,
    VolumeDown,
}

impl Named for MediaKey {
    const ALL: &[(Self, &str, &str)] = &[
        (Self::Play, "play", "Oynat / duraklat"),
        (Self::Previous, "previous", "Önceki parça"),
        (Self::Next, "next", "Sonraki parça"),
        (Self::Mute, "mute", "Sesi kapat / aç"),
        (Self::VolumeDown, "volume_down", "Sesi kıs"),
        (Self::VolumeUp, "volume_up", "Sesi aç"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemCommand {
    Screenshot,
    Lock,
    Desktop,
    Minimize,
}

impl Named for SystemCommand {
    const ALL: &[(Self, &str, &str)] = &[
        (Self::Screenshot, "screenshot", "Ekran alıntısı"),
        (Self::Lock, "lock", "Bilgisayarı kilitle"),
        (Self::Desktop, "desktop", "Masaüstünü göster"),
        (Self::Minimize, "minimize", "Pencereyi küçült"),
    ];
}

impl Action {
    /// Tabs that the outer arc can offer. Empty if the action has no tabs or,
    /// like a group, fixed ones.
    pub fn possible_tabs(&self) -> &'static [TabName] {
        use TabName::*;
        match self {
            // Store apps have no file that could be shown or given another one.
            Action::App { path, .. } if is_shell_name(path) => &[],
            Action::App { .. } => &[Open, Admin, Reveal, CopyPath, Files],
            Action::File { .. } => &[Open, Reveal, CopyPath, OpenWith],
            Action::Folder { .. } => &[Open, Recent, Terminal, CopyPath],
            _ => &[],
        }
    }

    /// Tabs shown if the file does not choose any.
    pub fn usual_tabs(&self) -> &'static [TabName] {
        use TabName::*;
        match self {
            Action::App { path, .. } if is_shell_name(path) => &[],
            Action::App { files, .. } if files.is_empty() => &[Open, Admin, Reveal],
            Action::App { .. } => &[Open, Admin, Reveal, Files],
            other => other.possible_tabs(),
        }
    }
}

impl Slice {
    pub fn new(label: impl Into<String>, action: Action) -> Self {
        Self { label: label.into(), icon: None, action, tabs: None }
    }

    /// Finds mistakes. Inside a group fewer things are allowed.
    pub fn validate(&self, in_group: bool) -> Result<(), String> {
        if in_group { self.check_item() } else { self.check() }
    }

    fn settings() -> Self {
        Self { label: "Ayarlar".into(), icon: Some("settings".into()), action: Action::Settings, tabs: None }
    }

    /// Short description shown under the label in the wheel centre.
    pub fn detail(&self) -> String {
        let text = match &self.action {
            Action::App { .. } => "Uygulama",
            Action::File { .. } => "Dosya",
            Action::Folder { .. } => "Klasör",
            Action::Url { .. } => "Web sitesi",
            Action::Hotkey { keys } => &keys.text,
            Action::Media { .. } => "Medya",
            Action::System { .. } => "Sistem",
            Action::Text { .. } => "Metin",
            Action::Command { .. } => "PowerShell",
            Action::Group { items } => return format!("Grup, {} öğe", items.len()),
            Action::Settings => "MouseTwist",
        };
        text.into()
    }

    /// SVG path of the chosen icon, or of the one that fits the action.
    pub fn icon(&self) -> &'static str {
        let fallback = match self.action {
            Action::App { .. } => "app",
            Action::File { .. } => "file",
            Action::Folder { .. } => "folder",
            Action::Url { .. } => "browser",
            Action::Hotkey { .. } => "keyboard",
            Action::Media { key } => match key {
                MediaKey::Previous => "previous",
                MediaKey::Play => "play",
                MediaKey::Next => "next",
                MediaKey::Mute => "mute",
                MediaKey::VolumeUp => "volume_up",
                MediaKey::VolumeDown => "volume_down",
            },
            Action::System { command } => match command {
                SystemCommand::Screenshot => "camera",
                SystemCommand::Lock => "lock",
                SystemCommand::Desktop => "desktop",
                SystemCommand::Minimize => "minimize",
            },
            Action::Text { .. } => "text",
            Action::Command { .. } => "terminal",
            Action::Group { .. } => "apps",
            Action::Settings => "settings",
        };
        self.icon.as_deref().and_then(icons::find).or_else(|| icons::find(fallback)).unwrap_or_default()
    }

    /// Program whose own logo is shown. Without a chosen icon only.
    pub fn logo(&self) -> Option<&str> {
        match &self.action {
            Action::App { path, .. } if self.icon.is_none() => Some(path),
            _ => None,
        }
    }

    fn check(&self) -> Result<(), String> {
        let label = self.label.trim();
        if label.is_empty() || label.chars().count() > MAX_LABEL {
            return Err(format!("label 1-{MAX_LABEL} karakter olmalı"));
        }
        if let Some(icon) = &self.icon
            && icons::find(icon).is_none()
        {
            return Err(format!("\"{icon}\" ikonu yok. Seçenekler: {}", icons::names()));
        }
        self.check_tabs()?;
        match &self.action {
            Action::App { path, .. } | Action::File { path } | Action::Folder { path } if path.trim().is_empty() => {
                Err("path boş olamaz".into())
            }
            // Other schemes could start programs, which is what "app" is for.
            Action::Url { url } if !url.starts_with("https://") && !url.starts_with("http://") => {
                Err("url https:// veya http:// ile başlamalı".into())
            }
            Action::Text { text } => check_text("text", text),
            Action::Command { command, .. } => check_text("command", command),
            Action::Group { items } => {
                if items.is_empty() || items.len() > MAX_ITEMS {
                    return Err(format!("grupta 1-{MAX_ITEMS} öğe olmalı, {} var", items.len()));
                }
                items.iter().enumerate().try_for_each(|(index, item)| {
                    item.check_item().map_err(|error| format!("{}. öğe ({}): {error}", index + 1, item.label))
                })
            }
            _ => Ok(()),
        }
    }

    fn check_item(&self) -> Result<(), String> {
        if self.tabs.is_some() {
            return Err("grup öğesinde tabs kullanılamaz".into());
        }
        if matches!(self.action, Action::Group { .. }) {
            return Err("grup içinde grup olamaz".into());
        }
        self.check()
    }

    fn check_tabs(&self) -> Result<(), String> {
        let Some(tabs) = &self.tabs else { return Ok(()) };
        if tabs.len() > MAX_TABS {
            return Err(format!("en fazla {MAX_TABS} sekme olabilir"));
        }
        let allowed = self.action.possible_tabs();
        if allowed.is_empty() {
            return Err("tabs yalnızca app, file ve folder için kullanılır".into());
        }
        if !tabs.iter().all(|tab| allowed.contains(tab)) {
            let names: Vec<_> = allowed.iter().map(|tab| tab.name()).collect();
            return Err(format!("bu tür için sekmeler: {}", names.join(", ")));
        }
        if tabs.contains(&TabName::Files) && matches!(&self.action, Action::App { files, .. } if files.is_empty()) {
            return Err("\"files\" sekmesi için action içine files listesi ekle".into());
        }
        Ok(())
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut config: Self = read_toml(text)?;
        config.check()?;
        config.slices.push(Slice::settings());
        Ok(config)
    }

    fn check(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!("version {VERSION} olmalı"));
        }
        if !theme::is_id(&self.theme) {
            return Err(format!("theme \"{}\" bir tema adı olamaz", self.theme));
        }
        if !HOLD_RANGE.contains(&self.trigger.hold_ms) {
            return Err(format!("hold_ms {}-{} arasında olmalı", HOLD_RANGE.start(), HOLD_RANGE.end()));
        }
        let excluded = &self.trigger.excluded_apps;
        if excluded.len() > MAX_EXCLUDED {
            return Err(format!("excluded_apps en fazla {MAX_EXCLUDED} program alır"));
        }
        if let Some(name) = excluded.iter().find(|name| !is_program_name(name)) {
            return Err(format!("excluded_apps: \"{name}\" yerine yalnızca program adı yaz, örneğin \"oyun.exe\""));
        }
        if !SLICE_COUNT.contains(&self.slices.len()) {
            let (low, high) = (SLICE_COUNT.start(), SLICE_COUNT.end());
            return Err(format!("{low}-{high} dilim olmalı, dosyada {} var", self.slices.len()));
        }
        for (index, slice) in self.slices.iter().enumerate() {
            slice.check().map_err(|error| format!("{}. dilim ({}): {error}", index + 1, slice.label))?;
        }
        Ok(())
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::parse(DEFAULT).expect("the built-in configuration is valid")
    }
}

fn check_text(key: &str, text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("{key} boş olamaz"));
    }
    if text.chars().count() > MAX_TEXT {
        return Err(format!("{key} en fazla {MAX_TEXT} karakter olabilir"));
    }
    // Escape sequences and the like would act as keys nobody expects.
    if text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
        return Err(format!("{key} içinde görünmeyen bir denetim karakteri var"));
    }
    Ok(())
}

/// A name that Windows resolves, such as "shell:AppsFolder\\…" of a store app.
pub fn is_shell_name(path: &str) -> bool {
    path.get(..6).is_some_and(|start| start.eq_ignore_ascii_case("shell:"))
}

/// A file name like "game.exe", without a folder.
pub fn is_program_name(name: &str) -> bool {
    let stem = name.len().checked_sub(4).and_then(|end| name.split_at_checked(end));
    stem.is_some_and(|(stem, end)| !stem.trim().is_empty() && end.eq_ignore_ascii_case(".exe"))
        && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
}

/// Reads a file and says in which line a mistake is.
pub(crate) fn read_toml<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    // Some editors put a byte order mark in front.
    // Texts of several lines always end them with "\n".
    let text = &text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    toml_edit::de::from_str(text).map_err(|error| {
        let message = error.message().trim();
        match error.span() {
            Some(span) => format!("Satır {}: {message}", line_of(text, span.start)),
            None => message.to_string(),
        }
    })
}

fn line_of(text: &str, offset: usize) -> usize {
    text.bytes().take(offset).filter(|&byte| byte == b'\n').count() + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_slices(count: usize, extra: &str) -> String {
        let slice = "[[slices]]\nlabel = \"A\"\naction = { type = \"file\", path = 'C:\\a.txt' }\n";
        format!("version = 1\n{extra}\n{}", slice.repeat(count))
    }

    fn with_action(action: &str) -> Result<Action, String> {
        let text = format!("{}[[slices]]\nlabel = \"B\"\naction = {action}\n", with_slices(2, ""));
        Config::parse(&text).map(|config| config.slices[2].action.clone())
    }

    #[test]
    fn default_file_is_valid_and_ends_with_settings() {
        let config = Config::default();
        assert_eq!(config.slices.len(), 8);
        assert_eq!(config.slices[7].action, Action::Settings);
        assert_eq!(config.theme, "twist");
        assert!(config.animations);
        assert_eq!(config.trigger, Trigger::default());
    }

    #[test]
    fn default_file_lists_every_icon() {
        let listed = DEFAULT.replace("\n#", "");
        assert!(icons::names().split(", ").all(|name| listed.contains(name)));
    }

    #[test]
    fn every_action_type_is_read() {
        assert_eq!(
            with_action(r#"{ type = "app", path = 'C:\b.exe', args = "-x" }"#),
            Ok(Action::App { path: r"C:\b.exe".into(), args: "-x".into(), files: vec![] })
        );
        assert_eq!(with_action(r#"{ type = "folder", path = 'D:\P' }"#), Ok(Action::Folder { path: r"D:\P".into() }));
        assert!(matches!(with_action(r#"{ type = "hotkey", keys = "Ctrl+S" }"#), Ok(Action::Hotkey { .. })));
        assert!(matches!(with_action(r#"{ type = "url", url = "https://a.b" }"#), Ok(Action::Url { .. })));
        let text = with_action("{ type = \"text\", text = \"\"\"\r\nbir\r\niki\"\"\" }");
        assert_eq!(text, Ok(Action::Text { text: "bir\niki".into() }));
        let command = with_action(r#"{ type = "command", command = "ipconfig" }"#);
        assert_eq!(command, Ok(Action::Command { command: "ipconfig".into(), window: false }));
    }

    #[test]
    fn bad_actions_are_rejected() {
        for action in [
            r#"{ type = "settings" }"#,
            r#"{ type = "app" }"#,
            r#"{ type = "app", path = "" }"#,
            r#"{ type = "app", path = "a", arg = "typo" }"#,
            r#"{ type = "url", url = "file:///C:/a.exe" }"#,
            r#"{ type = "hotkey", keys = "Ctrl+Nope" }"#,
            r#"{ type = "media", key = "louder" }"#,
            r#"{ type = "system", command = "format" }"#,
            r#"{ type = "text", text = " " }"#,
            r#"{ type = "text", text = "a\u001b" }"#,
            r#"{ type = "command" }"#,
            r#"{ type = "command", command = "" }"#,
            r#"{ type = "group", items = [] }"#,
            r#"{ type = "group", items = [{ label = "A", action = { type = "group", items = [] } }] }"#,
            r#"{ type = "group", items = [{ label = "", action = { type = "media", key = "play" } }] }"#,
            r#"{ type = "group", items = [{ label = "A", action = { type = "file", path = "a" }, tabs = [] }] }"#,
        ] {
            assert!(with_action(action).is_err(), "{action}");
        }
    }

    #[test]
    fn slice_count_is_limited() {
        for (count, valid) in [(0, false), (2, false), (3, true), (11, true), (12, false)] {
            assert_eq!(Config::parse(&with_slices(count, "")).is_ok(), valid, "{count}");
        }
    }

    #[test]
    fn wrong_values_are_rejected() {
        for extra in ["theme = \"../dot\"", "them = \"onyx\"", "[trigger]\nhold_ms = 5", "[trigger]\nbutton = \"left\""]
        {
            assert!(Config::parse(&with_slices(3, extra)).is_err(), "{extra}");
        }
        assert!(Config::parse(&with_slices(3, "").replace("version = 1", "version = 2")).is_err());
        assert!(Config::parse(&with_slices(3, "").replace("label = \"A\"", "label = \"A\"\nicon = \"x\"")).is_err());
    }

    #[test]
    fn excluded_programs_are_names() {
        let parse = |names: &str| Config::parse(&with_slices(3, &format!("[trigger]\nexcluded_apps = {names}")));
        assert_eq!(parse(r#"["Oyun 2.EXE", "ş.exe"]"#).unwrap().trigger.excluded_apps, ["Oyun 2.EXE", "ş.exe"]);
        for names in [r#"["oyun"]"#, r#"[".exe"]"#, r#"['C:\a.exe']"#, r#"["*.exe"]"#, r#"[""]"#, r#"["ğş"]"#, "5"] {
            assert!(parse(names).is_err(), "{names}");
        }
        assert!(parse(&format!("[{}]", "\"a.exe\",".repeat(MAX_EXCLUDED + 1))).is_err());
    }

    #[test]
    fn errors_name_the_line() {
        let error = Config::parse("version = 1\n\ntheme = 5\nslices = []").unwrap_err();
        assert!(error.starts_with("Satır 3: "), "{error}");
        let error = with_action(r#"{ type = "hotkey", keys = "Ctrl+Nope" }"#).unwrap_err();
        assert!(error.starts_with("Satır ") && error.contains("nope"), "{error}");
    }

    #[test]
    fn byte_order_mark_and_windows_line_ends_are_accepted() {
        let text = format!("\u{feff}{}", DEFAULT.replace("\r\n", "\n").replace('\n', "\r\n"));
        assert_eq!(Config::parse(&text), Ok(Config::default()));
    }

    #[test]
    fn media_system_and_groups_are_read() {
        let action = with_action(
            r#"{ type = "group", items = [
                { label = "Ses", action = { type = "media", key = "volume_up" } },
                { label = "Kilit", action = { type = "system", command = "lock" } },
            ] }"#,
        );
        let Ok(Action::Group { items }) = action else { panic!("{action:?}") };
        assert_eq!(items[0].action, Action::Media { key: MediaKey::VolumeUp });
        assert_eq!(items[1].action, Action::System { command: SystemCommand::Lock });
    }

    #[test]
    fn tabs_must_fit_the_action() {
        for (action, tabs, valid) in [
            (r#"{ type = "folder", path = "a" }"#, r#"["terminal", "open"]"#, true),
            (r#"{ type = "folder", path = "a" }"#, "[]", true),
            (r#"{ type = "folder", path = "a" }"#, r#"["admin"]"#, false),
            (r#"{ type = "file", path = "a" }"#, r#"["open", "open", "open", "open", "open"]"#, false),
            (r#"{ type = "app", path = "a" }"#, r#"["files"]"#, false),
            (r#"{ type = "app", path = "a", files = ["b"] }"#, r#"["files"]"#, true),
            (r#"{ type = "hotkey", keys = "F1" }"#, r#"["open"]"#, false),
            (r#"{ type = "app", path = 'shell:AppsFolder\A!B' }"#, "[]", false),
        ] {
            assert_eq!(with_action(&format!("{action}\ntabs = {tabs}")).is_ok(), valid, "{action} {tabs}");
        }
    }
}
