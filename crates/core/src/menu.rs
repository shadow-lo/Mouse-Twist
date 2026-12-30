//! What the outer arc offers and what a choice does.

use crate::config::{Action, Config, MediaKey, Named, Slice, TabName};
use crate::edit::Setting;
use crate::icons;

/// One entry of the outer arc.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub label: String,
    /// SVG path.
    pub icon: &'static str,
    /// Shows two colours instead of the icon.
    pub swatch: Option<[u32; 2]>,
    /// Shows the logo of this program instead of the icon.
    pub logo: Option<String>,
    pub run: Run,
}

/// The result of choosing a slice or a tab.
#[derive(Clone, Debug, PartialEq)]
pub enum Run {
    Action(Action),
    Admin {
        path: String,
        args: String,
    },
    Reveal {
        path: String,
    },
    CopyPath {
        path: String,
    },
    OpenWith {
        path: String,
    },
    Terminal {
        path: String,
    },
    /// A file found on disk. Unlike paths from the configuration file, its name
    /// is used as it is.
    Found {
        path: String,
    },
    /// Shows other tabs in the arc.
    List(List),
    Set(Setting),
}

#[derive(Clone, Debug, PartialEq)]
pub enum List {
    /// Newest files of a folder. Reading them can take a while.
    Recent {
        path: String,
    },
    /// Files to open with a program.
    Files {
        app: String,
        files: Vec<String>,
    },
    /// Built-in themes and the ones of the user.
    Themes,
    Modes,
}

impl Run {
    /// These change the open wheel instead of closing it.
    pub fn stays_open(&self) -> bool {
        matches!(self, Run::List(_) | Run::Set(_))
    }

    /// Usually chosen several times in a row.
    pub fn repeats(&self) -> bool {
        matches!(self, Run::Action(Action::Media { key: MediaKey::VolumeUp | MediaKey::VolumeDown }))
    }
}

impl Tab {
    pub fn new(label: impl Into<String>, icon: &str, run: Run) -> Self {
        Self { label: label.into(), icon: icons::find(icon).unwrap_or_default(), swatch: None, logo: None, run }
    }
}

impl Slice {
    pub fn tabs(&self) -> Vec<Tab> {
        match &self.action {
            Action::Group { items } => {
                let tab = |item: &Slice| Tab {
                    label: item.label.clone(),
                    icon: item.icon(),
                    swatch: None,
                    logo: item.logo().map(str::to_string),
                    run: Run::Action(item.action.clone()),
                };
                items.iter().map(tab).collect()
            }
            Action::Settings => {
                vec![
                    Tab::new("Uygulamayı aç", "open", Run::Action(Action::Settings)),
                    Tab::new("Tema değiştir", "brush", Run::List(List::Themes)),
                    Tab::new("Açma modu", "mouse", Run::List(List::Modes)),
                ]
            }
            action => {
                let names = self.tabs.as_deref().unwrap_or(action.usual_tabs());
                names.iter().map(|&name| self.tab(name)).collect()
            }
        }
    }

    fn tab(&self, name: TabName) -> Tab {
        let (path, args, files) = match &self.action {
            Action::App { path, args, files } => (path.clone(), args.clone(), files.clone()),
            Action::File { path } | Action::Folder { path } => (path.clone(), String::new(), Vec::new()),
            _ => Default::default(),
        };
        let (icon, run) = match name {
            TabName::Open => ("open", Run::Action(self.action.clone())),
            TabName::Admin => ("shield", Run::Admin { path, args }),
            TabName::Reveal => ("folder", Run::Reveal { path }),
            TabName::Files => ("pin", Run::List(List::Files { app: path, files })),
            TabName::CopyPath => ("copy", Run::CopyPath { path }),
            TabName::OpenWith => ("apps", Run::OpenWith { path }),
            TabName::Recent => ("clock", Run::List(List::Recent { path })),
            TabName::Terminal => ("terminal", Run::Terminal { path }),
        };
        Tab::new(name.title(), icon, run)
    }

    /// Clicking opens the arc first; a second click runs the slice itself.
    pub(crate) fn opens_tabs_on_click(&self) -> bool {
        match self.action {
            Action::File { .. } | Action::Folder { .. } => self.tabs.as_ref().is_none_or(|tabs| !tabs.is_empty()),
            _ => self.has_only_tabs(),
        }
    }

    /// The slice does nothing by itself.
    pub(crate) fn has_only_tabs(&self) -> bool {
        matches!(self.action, Action::Group { .. } | Action::Settings)
    }
}

impl List {
    /// Tabs of the list, or `None` if they must be read from disk.
    pub fn tabs(&self, config: &Config) -> Option<Vec<Tab>> {
        fn choices<T: Named>(current: T, setting: impl Fn(T) -> Setting) -> Vec<Tab> {
            let icon = |value| if value == current { "check" } else { "dot" };
            T::ALL.iter().map(|&(value, _, label)| Tab::new(label, icon(value), Run::Set(setting(value)))).collect()
        }
        match self {
            List::Recent { .. } | List::Themes => None,
            List::Files { app, files } => Some(
                files
                    .iter()
                    .map(|file| {
                        let args = format!("\"{file}\"");
                        let action = Action::App { path: app.clone(), args, files: Vec::new() };
                        Tab::new(file_name(file), "file", Run::Action(action))
                    })
                    .collect(),
            ),
            List::Modes => Some(choices(config.trigger.mode, Setting::Mode)),
        }
    }
}

/// Tabs to choose a theme: its id, name and colours.
pub fn theme_tabs<'a>(current: &str, themes: impl Iterator<Item = (&'a str, &'a str, [u32; 2])>) -> Vec<Tab> {
    themes
        .map(|(id, name, swatch)| {
            let label = if id.eq_ignore_ascii_case(current) { format!("{name} ✓") } else { name.into() };
            Tab { swatch: Some(swatch), ..Tab::new(label, "brush", Run::Set(Setting::Theme(id.into()))) }
        })
        .collect()
}

/// Last part of a Windows path.
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Mode;

    fn slice(rest: &str) -> Slice {
        let filler = "[[slices]]\nlabel = \"x\"\naction = { type = \"hotkey\", keys = \"F1\" }\n".repeat(2);
        let text = format!("version = 1\n[[slices]]\nlabel = \"A\"\n{rest}\n{filler}");
        Config::parse(&text).unwrap().slices.swap_remove(0)
    }

    fn labels(tabs: &[Tab]) -> Vec<&str> {
        tabs.iter().map(|tab| tab.label.as_str()).collect()
    }

    #[test]
    fn each_type_has_its_usual_tabs() {
        let file = slice("action = { type = \"file\", path = 'C:\\a.txt' }").tabs();
        assert_eq!(labels(&file), ["Aç", "Klasörde göster", "Yolu kopyala", "Birlikte aç"]);
        let folder = slice("action = { type = \"folder\", path = 'C:\\' }").tabs();
        assert_eq!(labels(&folder), ["Aç", "Son dosyalar", "Terminalde aç", "Yolu kopyala"]);
        let app = slice("action = { type = \"app\", path = 'a.exe' }").tabs();
        assert_eq!(labels(&app), ["Aç", "Yönetici olarak aç", "Klasörde göster"]);
        assert!(slice("action = { type = \"app\", path = 'shell:AppsFolder\\A!B' }").tabs().is_empty());
        assert!(slice("action = { type = \"url\", url = \"https://a.b\" }").tabs().is_empty());
        assert!(file.iter().chain(&folder).chain(&app).all(|tab| !tab.icon.is_empty()));
    }

    #[test]
    fn programs_show_their_logo_unless_an_icon_is_chosen() {
        let app = slice("action = { type = \"app\", path = 'a.exe' }");
        assert_eq!(app.logo(), Some("a.exe"));
        assert!(app.tabs().iter().all(|tab| tab.logo.is_none()));
        assert_eq!(slice("icon = \"star\"\naction = { type = \"app\", path = 'a.exe' }").logo(), None);
        assert_eq!(slice("action = { type = \"file\", path = 'C:\\a.exe' }").logo(), None);
        let group = slice(
            "action = { type = \"group\", items = [{ label = \"B\", action = { type = \"app\", path = 'b.exe' } }] }",
        );
        assert_eq!(group.tabs()[0].logo.as_deref(), Some("b.exe"));
    }

    #[test]
    fn tabs_can_be_chosen() {
        let folder = slice("action = { type = \"folder\", path = 'C:\\' }\ntabs = [\"terminal\", \"open\"]");
        assert_eq!(labels(&folder.tabs()), ["Terminalde aç", "Aç"]);
        assert!(folder.opens_tabs_on_click());
        let folder = slice("action = { type = \"folder\", path = 'C:\\' }\ntabs = []");
        assert!(folder.tabs().is_empty() && !folder.opens_tabs_on_click());
    }

    #[test]
    fn pinned_files_open_with_the_program() {
        let app = slice("action = { type = \"app\", path = 'a.exe', files = ['D:\\b c.txt'] }");
        let Some(Run::List(list)) = app.tabs().pop().map(|tab| tab.run) else { panic!() };
        let tabs = list.tabs(&Config::default()).unwrap();
        assert_eq!(labels(&tabs), ["b c.txt"]);
        let args = "\"D:\\b c.txt\"".to_string();
        assert_eq!(tabs[0].run, Run::Action(Action::App { path: "a.exe".into(), args, files: vec![] }));
    }

    #[test]
    fn lists_mark_the_current_value() {
        let config = Config::default();
        let themes = [("twist", "Twist", [1, 2]), ("onyx", "Onyx", [3, 4])];
        let tabs = theme_tabs("ONYX", themes.into_iter());
        assert_eq!(labels(&tabs), ["Twist", "Onyx ✓"]);
        assert_eq!((tabs[1].swatch, &tabs[1].run), (Some([3, 4]), &Run::Set(Setting::Theme("onyx".into()))));
        assert_eq!(List::Themes.tabs(&config), None);
        assert_eq!(List::Modes.tabs(&config).unwrap()[1].run, Run::Set(Setting::Mode(Mode::Click)));
        assert_eq!(List::Modes.tabs(&config).unwrap()[0].icon, icons::find("check").unwrap());
        assert_eq!(List::Recent { path: String::new() }.tabs(&config), None);
    }
}
