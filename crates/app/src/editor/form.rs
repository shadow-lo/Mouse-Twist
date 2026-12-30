//! Fields of the slice that is being edited. Unlike a [`Slice`], they may be
//! incomplete while the user is typing.

use mousetwist_core::config::{Action, MediaKey, Named, Slice, SystemCommand, TabName, is_shell_name};
use mousetwist_core::hotkey::Hotkey;

use super::files;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    App,
    File,
    Folder,
    Url,
    Hotkey,
    Media,
    System,
    Text,
    Command,
    Group,
}

impl Kind {
    /// The most wanted ones first.
    pub const ALL: [(Self, &str); 10] = [
        (Self::App, "Uygulama"),
        (Self::Url, "Web sitesi"),
        (Self::Folder, "Klasör"),
        (Self::File, "Dosya"),
        (Self::Text, "Hazır metin"),
        (Self::Hotkey, "Klavye kısayolu"),
        (Self::Media, "Müzik ve ses"),
        (Self::System, "Ekran ve sistem"),
        (Self::Group, "Grup"),
        (Self::Command, "PowerShell komutu"),
    ];

    /// Name of its icon, and what it is for.
    pub fn about(self) -> (&'static str, &'static str) {
        match self {
            Self::App => ("app", "Yüklü programlardan seç"),
            Self::Url => ("browser", "Adresini yaz, tarayıcında açılsın"),
            Self::Folder => ("folder", "Bir klasörü aç"),
            Self::File => ("file", "Belge, resim, video veya başka bir dosya"),
            Self::Text => ("text", "Sık kullandığın yazıyı senin yerine yazar"),
            Self::Hotkey => ("keyboard", "Ctrl+C gibi tuşlara basar"),
            Self::Media => ("play", "Çal, duraklat, sesi aç veya kıs"),
            Self::System => ("camera", "Ekran alıntısı, kilitleme ve benzerleri"),
            Self::Group => ("apps", "Birden çok öğeyi tek dilimde topla"),
            Self::Command => ("terminal", "İleri düzey: komut çalıştır"),
        }
    }

    pub fn title(self) -> &'static str {
        Self::ALL.iter().find(|(kind, _)| *kind == self).map_or("", |(_, title)| title)
    }

    /// Something that works at once and can then be changed. The user is asked
    /// about the other kinds first.
    pub fn example(self) -> Option<Slice> {
        let media = |key: MediaKey| Slice::new(key.title(), Action::Media { key });
        Some(match self {
            Self::App | Self::File | Self::Folder | Self::Url | Self::Text | Self::Command => return None,
            Self::Hotkey => {
                Slice::new("Kopyala", Action::Hotkey { keys: Hotkey::try_from("Ctrl+C".to_string()).ok()? })
            }
            Self::Media => media(MediaKey::Play),
            Self::System => {
                let command = SystemCommand::Screenshot;
                Slice::new(command.title(), Action::System { command })
            }
            Self::Group => {
                let items = [MediaKey::VolumeDown, MediaKey::Mute, MediaKey::VolumeUp].map(media).to_vec();
                Slice::new("Ses", Action::Group { items })
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub label: String,
    pub icon: Option<String>,
    pub kind: Kind,
    pub path: String,
    pub args: String,
    pub files: Vec<String>,
    pub url: String,
    pub keys: String,
    pub media: MediaKey,
    pub system: SystemCommand,
    pub text: String,
    pub command: String,
    /// Whether the command gets a window.
    pub window: bool,
    pub items: Vec<Slice>,
    pub tabs: Option<Vec<TabName>>,
}

impl Form {
    pub fn empty(kind: Kind) -> Self {
        Self {
            label: String::new(),
            icon: None,
            kind,
            path: String::new(),
            args: String::new(),
            files: Vec::new(),
            url: String::new(),
            keys: String::new(),
            media: MediaKey::Play,
            system: SystemCommand::Screenshot,
            text: String::new(),
            command: String::new(),
            window: false,
            items: Vec::new(),
            tabs: None,
        }
    }

    /// `None` for the settings slice, which cannot be changed.
    pub fn new(slice: &Slice) -> Option<Self> {
        let mut form = Self {
            label: slice.label.clone(),
            icon: slice.icon.clone(),
            tabs: slice.tabs.clone(),
            ..Self::empty(Kind::App)
        };
        form.kind = match slice.action.clone() {
            Action::App { path, args, files } => {
                (form.path, form.args, form.files) = (path, args, files);
                Kind::App
            }
            Action::File { path } => {
                form.path = path;
                Kind::File
            }
            Action::Folder { path } => {
                form.path = path;
                Kind::Folder
            }
            Action::Url { url } => {
                form.url = url;
                Kind::Url
            }
            Action::Hotkey { keys } => {
                form.keys = keys.text;
                Kind::Hotkey
            }
            Action::Media { key } => {
                form.media = key;
                Kind::Media
            }
            Action::System { command } => {
                form.system = command;
                Kind::System
            }
            Action::Text { text } => {
                form.text = text;
                Kind::Text
            }
            Action::Command { command, window } => {
                (form.command, form.window) = (command, window);
                Kind::Command
            }
            Action::Group { items } => {
                form.items = items;
                Kind::Group
            }
            Action::Settings => return None,
        };
        Some(form)
    }

    /// The slice described by the fields, or what is wrong with them.
    pub fn slice(&self, in_group: bool) -> Result<Slice, String> {
        let path = self.path.trim().to_string();
        let action = match self.kind {
            Kind::App | Kind::File | Kind::Folder if path.is_empty() => return Err("Bir yol seç.".into()),
            // Not used by store apps.
            Kind::App if is_shell_name(&path) => Action::App { path, args: String::new(), files: Vec::new() },
            Kind::App => Action::App { path, args: self.args.trim().into(), files: self.files.clone() },
            Kind::File => Action::File { path },
            Kind::Folder => Action::Folder { path },
            Kind::Url => {
                let url = self.url.trim();
                if matches!(url, "" | "https://" | "http://") {
                    return Err("Bir web adresi yaz.".into());
                }
                Action::Url { url: if url.contains("://") { url.into() } else { format!("https://{url}") } }
            }
            Kind::Hotkey if self.keys.trim().is_empty() => return Err("Bir kısayol yaz veya yakala.".into()),
            Kind::Hotkey => Action::Hotkey { keys: self.keys.trim().to_string().try_into()? },
            Kind::Media => Action::Media { key: self.media },
            Kind::System => Action::System { command: self.system },
            Kind::Text if self.text.trim().is_empty() => return Err("Yazılacak metni yaz.".into()),
            Kind::Text => Action::Text { text: visible(&self.text) },
            Kind::Command if self.command.trim().is_empty() => return Err("Bir komut yaz.".into()),
            Kind::Command => Action::Command { command: visible(&self.command), window: self.window },
            Kind::Group => Action::Group { items: self.items.clone() },
        };
        let tabs = self.tabs.clone().filter(|_| !action.possible_tabs().is_empty());
        let slice = Slice { label: self.label.clone(), icon: self.icon.clone(), action, tabs };
        slice.validate(in_group)?;
        Ok(slice)
    }

    /// A name for a new slice, made from what was written.
    pub fn suggested_label(&self) -> String {
        match self.kind {
            Kind::Url => files::label(&site_name(&self.url)),
            Kind::Text => files::label(self.text.trim().lines().next().unwrap_or_default()),
            kind => kind.title().into(),
        }
    }

    /// Switches to another kind of action. The other fields stay, so switching
    /// back loses nothing.
    pub fn set_kind(&mut self, kind: Kind, in_group: bool) {
        if kind == self.kind {
            return;
        }
        // A new group starts with what the slice did before.
        if kind == Kind::Group && self.items.is_empty() {
            let before = self.slice(in_group).map(|slice| Slice { tabs: None, ..slice }).ok();
            self.items = before.into_iter().collect();
        }
        self.kind = kind;
        self.tabs = None;
    }

    /// Another program from the list. The own name of the slice stays.
    pub fn set_program(&mut self, program: Slice) {
        if let Action::App { path, args, .. } = program.action {
            (self.path, self.args) = (path, args);
        }
    }

    /// The label follows the choice until the user writes an own one.
    pub fn set_media(&mut self, key: MediaKey) {
        if self.label == self.media.title() {
            self.label = key.title().into();
        }
        self.media = key;
    }

    pub fn set_system(&mut self, command: SystemCommand) {
        if self.label == self.system.title() {
            self.label = command.title().into();
        }
        self.system = command;
    }

    pub fn toggle_tab(&mut self, tab: TabName, usual: &[TabName]) {
        let mut tabs = self.tabs.take().unwrap_or_else(|| usual.to_vec());
        if tabs.contains(&tab) {
            tabs.retain(|other| *other != tab);
        } else {
            tabs.push(tab);
        }
        // Not writing the usual ones keeps the file short.
        self.tabs = (tabs != usual).then_some(tabs);
    }

    pub fn remove_file(&mut self, index: usize) {
        self.files.remove(index);
        if self.files.is_empty()
            && let Some(tabs) = &mut self.tabs
        {
            tabs.retain(|tab| *tab != TabName::Files);
        }
    }
}

/// "Youtube" for "https://www.youtube.com/feed".
fn site_name(url: &str) -> String {
    let address = url.trim().split_once("://").map_or(url.trim(), |(_, rest)| rest);
    let host = address.split(['/', '?', '#', ':']).next().unwrap_or_default().to_lowercase();
    let mut parts: Vec<&str> = host.split('.').filter(|part| !part.is_empty()).collect();
    let is_number = parts.iter().all(|part| part.parse::<u8>().is_ok());
    if is_number {
        return host;
    }
    // The country or kind of the address says nothing about the site.
    if parts.len() > 1 {
        parts.pop();
    }
    while parts.len() > 1 && ["com", "co", "org", "net", "gov", "edu", "gen", "ac"].contains(&parts[parts.len() - 1]) {
        parts.pop();
    }
    let name = parts.last().copied().unwrap_or_default();
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// Pasted text can carry control characters, which the file does not allow.
fn visible(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mousetwist_core::config::Config;

    fn written(kind: Kind) -> Slice {
        let form = Form { url: "github.com".into(), text: "Merhaba,\nnasılsın?".into(), ..Form::empty(kind) };
        Form { label: form.suggested_label(), ..form }.slice(false).unwrap()
    }

    #[test]
    fn new_slices_are_named_after_their_content() {
        assert_eq!(written(Kind::Url).label, "Github");
        assert_eq!(written(Kind::Text).label, "Merhaba,");
        for (url, name) in [
            ("https://www.youtube.com/feed?x=1", "Youtube"),
            ("trendyol.com.tr", "Trendyol"),
            ("mail.google.com", "Google"),
            ("news.bbc.co.uk/a", "Bbc"),
            ("http://localhost:3000", "Localhost"),
            ("192.168.1.1", "192.168.1.1"),
            ("www.com", "Www"),
        ] {
            assert_eq!(site_name(url), name, "{url}");
        }
    }

    #[test]
    fn every_kind_has_an_icon() {
        for (kind, _) in Kind::ALL {
            assert!(mousetwist_core::icons::find(kind.about().0).is_some(), "{kind:?}");
        }
    }

    #[test]
    fn every_slice_survives_the_form() {
        let slices = Config::default().slices;
        let (settings, others) = slices.split_last().unwrap();
        assert!(Form::new(settings).is_none());
        for slice in others
            .iter()
            .cloned()
            .chain(Kind::ALL.iter().filter_map(|(kind, _)| kind.example()))
            .chain([written(Kind::Url), written(Kind::Text)])
        {
            assert_eq!(Form::new(&slice).unwrap().slice(false), Ok(slice));
        }
    }

    #[test]
    fn incomplete_fields_are_reported() {
        let mut form = Form::new(&Kind::Media.example().unwrap()).unwrap();
        for kind in [Kind::App, Kind::File, Kind::Folder, Kind::Url, Kind::Hotkey, Kind::Text, Kind::Command] {
            form.set_kind(kind, false);
            assert!(form.slice(false).is_err(), "{kind:?}");
        }
        form.url = " github.com ".into();
        form.set_kind(Kind::Url, false);
        assert_eq!(form.slice(false).unwrap().action, Action::Url { url: "https://github.com".into() });
        form.text = "a\r\nb\u{1b}\tc".into();
        form.set_kind(Kind::Text, false);
        assert_eq!(form.slice(false).unwrap().action, Action::Text { text: "a\nb\tc".into() });
        form.label = " ".into();
        assert!(form.slice(false).is_err());
    }

    #[test]
    fn a_store_app_has_no_tabs_or_parameters() {
        let app = |path: &str, args: &str, files| Action::App { path: path.into(), args: args.into(), files };
        let old = app("a.exe", "-x", vec!["b.txt".into()]);
        let slice = Slice { tabs: Some(vec![TabName::Files]), ..Slice::new("Ad", old) };
        let mut form = Form::new(&slice).unwrap();
        let store = app(r"shell:AppsFolder\A!B", "", vec![]);
        form.set_program(Slice::new("B", store.clone()));
        assert_eq!(form.slice(false), Ok(Slice::new("Ad", store)));
    }

    #[test]
    fn a_slice_becomes_the_first_item_of_a_new_group() {
        let slice = written(Kind::Url);
        let mut form = Form::new(&slice).unwrap();
        form.set_kind(Kind::Group, false);
        assert_eq!(form.slice(false).unwrap().action, Action::Group { items: vec![slice] });
        assert!(form.slice(true).is_err());
    }

    #[test]
    fn labels_follow_the_choice_until_changed() {
        let mut form = Form::new(&Kind::Media.example().unwrap()).unwrap();
        form.set_media(MediaKey::Next);
        assert_eq!(form.label, "Sonraki parça");
        form.label = "İleri".into();
        form.set_media(MediaKey::Mute);
        assert_eq!(form.label, "İleri");
    }

    #[test]
    fn usual_tabs_are_not_written() {
        let slice = Slice::new("A", Action::Folder { path: "C:\\".into() });
        let usual = slice.action.usual_tabs();
        let mut form = Form::new(&slice).unwrap();
        form.toggle_tab(TabName::Terminal, usual);
        assert_eq!(form.tabs, Some(vec![TabName::Open, TabName::Recent, TabName::CopyPath]));
        form.toggle_tab(TabName::Terminal, usual);
        assert_eq!(form.tabs.as_ref().map(Vec::len), Some(4));
        form.tabs = None;
        form.toggle_tab(TabName::CopyPath, usual);
        form.toggle_tab(TabName::CopyPath, usual);
        assert_eq!(form.tabs, None);
    }
}
