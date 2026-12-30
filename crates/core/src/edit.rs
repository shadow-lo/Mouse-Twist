//! Changes the text of the configuration file and keeps everything else,
//! including comments.

use toml_edit::{Array, ArrayOfTables, Decor, DocumentMut, InlineTable, Item, Table, TableLike, Value, table};

use crate::config::{Action, Button, Config, MediaKey, Mode, Named, Slice, SystemCommand};

#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Theme(String),
    Animations(bool),
    Mode(Mode),
    Button(Button),
    HoldMs(u32),
    ExcludedApps(Vec<String>),
}

/// A slice, or an item of a group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub slice: usize,
    pub item: Option<usize>,
}

impl Place {
    pub const fn slice(slice: usize) -> Self {
        Self { slice, item: None }
    }

    pub const fn item(slice: usize, item: usize) -> Self {
        Self { slice, item: Some(item) }
    }

    /// Position in its own list.
    pub fn index(self) -> usize {
        self.item.unwrap_or(self.slice)
    }

    /// The same list at another position.
    pub fn with_index(self, index: usize) -> Self {
        if self.item.is_some() { Self::item(self.slice, index) } else { Self::slice(index) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Set(Setting),
    /// New slices, in front of the one that is there now.
    Insert(Place, Vec<Slice>),
    /// The items of a group stay as they are.
    Replace(Place, Slice),
    Remove(Place),
    /// To its position after the move, in the same list.
    Move(Place, usize),
}

/// Returns the new text. A change that would make the file invalid is an error.
pub fn apply(text: &str, edit: &Edit) -> Result<String, String> {
    let windows_lines = text.contains("\r\n");
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut document: DocumentMut = text.parse().map_err(|error: toml_edit::TomlError| error.message().to_string())?;
    change(&mut document, edit)?;
    let text = document.to_string();
    Config::parse(&text)?;
    Ok(if windows_lines { text.replace('\n', "\r\n") } else { text })
}

fn change(document: &mut DocumentMut, edit: &Edit) -> Result<(), String> {
    match edit {
        Edit::Set(Setting::Theme(theme)) => replace(document.as_table_mut(), "theme", theme.as_str().into()),
        Edit::Set(Setting::Animations(on)) => replace(document.as_table_mut(), "animations", (*on).into()),
        Edit::Set(Setting::Mode(mode)) => replace(trigger(document)?, "mode", mode.name().into()),
        Edit::Set(Setting::Button(button)) => replace(trigger(document)?, "button", button.name().into()),
        Edit::Set(Setting::HoldMs(time)) => replace(trigger(document)?, "hold_ms", i64::from(*time).into()),
        Edit::Set(Setting::ExcludedApps(names)) => {
            replace(trigger(document)?, "excluded_apps", names.iter().collect::<Array>().into());
        }
        Edit::Insert(place, slices) => {
            let mut list = List::find(document, *place)?;
            let at = place.index().min(list.len());
            list.rearrange(|entries| {
                entries.splice(at..at, slices.iter().map(|slice| Entry::new(slice_table(slice))));
            });
        }
        Edit::Remove(place) => {
            let mut list = List::find(document, *place)?;
            list.check(place.index())?;
            list.rearrange(|entries| {
                entries.remove(place.index());
            });
        }
        Edit::Move(place, to) => {
            let mut list = List::find(document, *place)?;
            list.check(place.index())?;
            list.check(*to)?;
            list.rearrange(|entries| {
                let entry = entries.remove(place.index());
                entries.insert(*to, entry);
            });
        }
        Edit::Replace(place, slice) => {
            let list = List::find(document, *place)?;
            list.check(place.index())?;
            update(list.table(place.index()).ok_or("dilim bir tablo olmalı")?, slice);
        }
    }
    Ok(())
}

fn trigger(document: &mut DocumentMut) -> Result<&mut dyn TableLike, String> {
    let trigger = document.entry("trigger").or_insert_with(table);
    trigger.as_table_like_mut().ok_or("trigger bir tablo olmalı".into())
}

pub(crate) fn replace(table: &mut dyn TableLike, key: &str, mut value: Value) {
    match table.get_mut(key).and_then(Item::as_value_mut) {
        // An equal value keeps the way it was written.
        Some(old) if plain(old) == plain(&value) => {}
        Some(old) => {
            // Keeps the spaces and the comment around the old value.
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        None => {
            table.insert(key, value.into());
        }
    }
}

/// The value alone, in the same form no matter how it was written.
fn plain(value: &Value) -> String {
    fn clean(value: &Value) -> Value {
        match value {
            Value::String(text) => text.value().as_str().into(),
            Value::Integer(number) => (*number.value()).into(),
            Value::Float(number) => (*number.value()).into(),
            Value::Boolean(on) => (*on.value()).into(),
            Value::Array(array) => array.iter().map(clean).collect::<Array>().into(),
            Value::InlineTable(table) => {
                table.iter().map(|(key, value)| (key, clean(value))).collect::<InlineTable>().into()
            }
            other => other.clone(),
        }
    }
    clean(value).to_string()
}

fn update(table: &mut dyn TableLike, slice: &Slice) {
    replace(table, "label", slice.label.as_str().into());
    match &slice.icon {
        Some(icon) => replace(table, "icon", icon.as_str().into()),
        None => {
            table.remove("icon");
        }
    }
    let kind = table.get("action").and_then(|action| action.get("type")).and_then(Item::as_str);
    if !(matches!(slice.action, Action::Group { .. }) && kind == Some("group")) {
        let action = action_table(&slice.action);
        // Written as a table of its own, it cannot be replaced by a value.
        if table.get("action").is_some_and(|old| !old.is_value()) {
            table.remove("action");
        }
        replace(table, "action", action.into());
    }
    match &slice.tabs {
        Some(tabs) => replace(table, "tabs", tabs.iter().map(|tab| tab.name()).collect::<Array>().into()),
        None => {
            table.remove("tabs");
        }
    }
}

fn slice_table(slice: &Slice) -> InlineTable {
    let mut table = InlineTable::new();
    table.insert("label", slice.label.as_str().into());
    if let Some(icon) = &slice.icon {
        table.insert("icon", icon.as_str().into());
    }
    table.insert("action", action_table(&slice.action).into());
    if let Some(tabs) = &slice.tabs {
        table.insert("tabs", tabs.iter().map(|tab| tab.name()).collect::<Array>().into());
    }
    table
}

fn action_table(action: &Action) -> InlineTable {
    let (kind, rest): (&str, Vec<(&str, Value)>) = match action {
        Action::App { path, args, files } => {
            let mut rest = vec![("path", path.into())];
            if !args.is_empty() {
                rest.push(("args", args.into()));
            }
            if !files.is_empty() {
                rest.push(("files", files.iter().collect::<Array>().into()));
            }
            ("app", rest)
        }
        Action::File { path } => ("file", vec![("path", path.into())]),
        Action::Folder { path } => ("folder", vec![("path", path.into())]),
        Action::Url { url } => ("url", vec![("url", url.into())]),
        Action::Hotkey { keys } => ("hotkey", vec![("keys", keys.text.as_str().into())]),
        Action::Media { key } => ("media", vec![("key", MediaKey::name(*key).into())]),
        Action::System { command } => ("system", vec![("command", SystemCommand::name(*command).into())]),
        Action::Text { text } => ("text", vec![("text", text.into())]),
        Action::Command { command, window } => {
            let mut rest = vec![("command", command.into())];
            if *window {
                rest.push(("window", true.into()));
            }
            ("command", rest)
        }
        Action::Group { items } => {
            let mut list = Array::new();
            for item in items {
                let mut item = Value::from(slice_table(item));
                item.decor_mut().set_prefix(NEW_LINE);
                list.push_formatted(item);
            }
            list.set_trailing("\n");
            list.set_trailing_comma(true);
            ("group", vec![("items", list.into())])
        }
        // Rejected when the result is read.
        Action::Settings => ("settings", vec![]),
    };
    [("type", Value::from(kind))].into_iter().chain(rest).collect()
}

const NEW_LINE: &str = "\n    ";

/// `[[slices]]` tables or `slices = [...]`; the same for the items of a group.
enum List<'a> {
    Tables(&'a mut ArrayOfTables),
    Values(&'a mut Array),
}

enum Entry {
    Table(Table),
    Value(Value),
}

impl Entry {
    fn new(table: InlineTable) -> Self {
        Self::Value(table.into())
    }

    fn into_table(self) -> Table {
        match self {
            Self::Table(table) => table,
            Self::Value(value) => {
                let Value::InlineTable(table) = value else { return Table::new() };
                let mut table = table.into_table();
                table.decor_mut().set_prefix("\n");
                table
            }
        }
    }

    fn into_value(self) -> Value {
        match self {
            Self::Table(table) => table.into_inline_table().into(),
            Self::Value(value) => value,
        }
    }
}

impl<'a> List<'a> {
    fn find(document: &'a mut DocumentMut, place: Place) -> Result<Self, String> {
        let slices = Self::of(document.get_mut("slices"))?;
        if place.item.is_none() {
            return Ok(slices);
        }
        let slice = match slices {
            Self::Tables(tables) => tables.get_mut(place.slice).map(|table| table as &mut dyn TableLike),
            Self::Values(values) => values.get_mut(place.slice).and_then(as_table),
        };
        let action = slice.and_then(|slice| slice.get_mut("action")).and_then(Item::as_table_like_mut);
        Self::of(action.and_then(|action| action.get_mut("items")))
    }

    fn of(item: Option<&'a mut Item>) -> Result<Self, String> {
        match item {
            Some(Item::ArrayOfTables(tables)) => Ok(Self::Tables(tables)),
            Some(Item::Value(Value::Array(values))) => Ok(Self::Values(values)),
            _ => Err("dilim listesi bulunamadı".into()),
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Tables(tables) => tables.len(),
            Self::Values(values) => values.len(),
        }
    }

    fn check(&self, index: usize) -> Result<(), String> {
        if index < self.len() { Ok(()) } else { Err(format!("{}. dilim yok", index + 1)) }
    }

    fn table(self, index: usize) -> Option<&'a mut dyn TableLike> {
        match self {
            Self::Tables(tables) => tables.get_mut(index).map(|table| table as &mut dyn TableLike),
            Self::Values(values) => values.get_mut(index).and_then(as_table),
        }
    }

    fn rearrange(&mut self, change: impl FnOnce(&mut Vec<Entry>)) {
        match self {
            Self::Tables(tables) => {
                let mut entries: Vec<_> = tables.iter().cloned().map(Entry::Table).collect();
                // What is written above the whole list stays there.
                let heading = entries.first_mut().map(take_heading).unwrap_or_default();
                change(&mut entries);
                tables.clear();
                for (index, entry) in entries.into_iter().enumerate() {
                    let mut table = entry.into_table();
                    if index == 0 {
                        let own = prefix(table.decor());
                        table.decor_mut().set_prefix(format!("{heading}{}", own.trim_start_matches('\n')));
                    }
                    // Otherwise the tables would be written in the old order.
                    forget_position(&mut table);
                    tables.push(table);
                }
            }
            Self::Values(values) => {
                let old: Vec<Value> = values.iter().cloned().collect();
                let layout = Layout::of(&old);
                let mut entries: Vec<_> = old.into_iter().map(Entry::Value).collect();
                change(&mut entries);
                values.clear();
                let last = entries.len().saturating_sub(1);
                for (index, entry) in entries.into_iter().enumerate() {
                    let mut value = entry.into_value();
                    layout.apply(&mut value, index, index == last);
                    values.push_formatted(value);
                }
            }
        }
    }
}

fn as_table(value: &mut Value) -> Option<&mut dyn TableLike> {
    value.as_inline_table_mut().map(|table| table as &mut dyn TableLike)
}

fn prefix(decor: &Decor) -> String {
    decor.prefix().and_then(|prefix| prefix.as_str()).unwrap_or_default().to_string()
}

/// Splits off the text above the last empty line in front of a table.
fn take_heading(entry: &mut Entry) -> String {
    let Entry::Table(table) = entry else { return String::new() };
    let text = prefix(table.decor());
    let end = text.rfind("\n\n").map_or(text.len() - text.trim_start_matches('\n').len(), |at| at + 2);
    let (heading, own) = text.split_at(end);
    table.decor_mut().set_prefix(format!("\n{own}"));
    heading.to_string()
}

fn forget_position(table: &mut Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(table) => forget_position(table),
            Item::ArrayOfTables(tables) => tables.iter_mut().for_each(forget_position),
            _ => {}
        }
    }
}

/// Spaces and line breaks between the values of an array.
struct Layout {
    first: String,
    next: String,
    end: String,
}

impl Layout {
    fn of(values: &[Value]) -> Self {
        let blank = |text: String| if text.contains('#') { NEW_LINE.to_string() } else { text };
        let before = |index: usize| values.get(index).map(|value| blank(prefix(value.decor())));
        let first = before(0).unwrap_or_default();
        let next = before(1).unwrap_or(if first.contains('\n') { first.clone() } else { " ".into() });
        let end = values.last().and_then(|value| value.decor().suffix()?.as_str()).unwrap_or_default();
        Self { first, next, end: if end.contains('#') { String::new() } else { end.to_string() } }
    }

    fn apply(&self, value: &mut Value, index: usize, last: bool) {
        // A comment belongs to its value and moves with it.
        if !prefix(value.decor()).contains('#') {
            value.decor_mut().set_prefix(if index == 0 { &self.first } else { &self.next });
        }
        if !value.decor().suffix().and_then(|suffix| suffix.as_str()).is_some_and(|suffix| suffix.contains('#')) {
            value.decor_mut().set_suffix(if last { &self.end } else { "" });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT;

    /// The built-in file, in both ways that line ends are written.
    fn defaults() -> [String; 2] {
        let text = DEFAULT.replace("\r\n", "\n");
        [text.clone(), text.replace('\n', "\r\n")]
    }

    fn file(label: &str) -> Slice {
        Slice::new(label, Action::File { path: format!(r"C:\{label}.txt") })
    }

    fn labels(text: &str) -> Vec<String> {
        let mut slices = Config::parse(text).unwrap().slices;
        slices.pop();
        slices.into_iter().map(|slice| slice.label).collect()
    }

    fn items(text: &str, slice: usize) -> Vec<String> {
        let slices = Config::parse(text).unwrap().slices;
        let Action::Group { items } = &slices[slice].action else { panic!("no group") };
        items.iter().map(|item| item.label.clone()).collect()
    }

    fn slices(count: usize, extra: &str) -> String {
        let slice =
            |i| format!("[[slices]] # n{i}\nlabel = \"S{i}\"\naction = {{ type = \"file\", path = 'C:\\{i}' }}\n");
        format!("version = 1\n{extra}\n{}", (0..count).map(slice).collect::<String>())
    }

    #[test]
    fn settings_keep_the_rest_of_the_file() {
        for text in defaults() {
            for (setting, old, new) in [
                (Setting::Theme("onyx".into()), "\ntheme = \"twist\"", "\ntheme = \"onyx\""),
                (Setting::Animations(false), "\nanimations = true", "\nanimations = false"),
                (Setting::Mode(Mode::Click), "\nmode = \"hold\"", "\nmode = \"click\""),
                (Setting::Button(Button::Middle), "\nbutton = \"x2\"", "\nbutton = \"middle\""),
                (Setting::HoldMs(300), "\nhold_ms = 150", "\nhold_ms = 300"),
                (
                    Setting::ExcludedApps(vec!["a.exe".into(), "b c.exe".into()]),
                    "\nexcluded_apps = []",
                    "\nexcluded_apps = [\"a.exe\", \"b c.exe\"]",
                ),
            ] {
                let changed = apply(&text, &Edit::Set(setting)).unwrap();
                assert_eq!(changed, text.replace(old, new));
                assert_ne!(changed, text);
            }
        }
    }

    #[test]
    fn missing_settings_are_added() {
        let text = slices(3, "");
        let changed = apply(&text, &Edit::Set(Setting::Theme("onyx".into()))).unwrap();
        assert_eq!(Config::parse(&changed).unwrap().theme, "onyx");
        assert!(apply(&text, &Edit::Set(Setting::Theme("..\\x".into()))).is_err());
        let changed = apply(&text, &Edit::Set(Setting::Animations(false))).unwrap();
        assert!(!Config::parse(&changed).unwrap().animations);
        let changed = apply(&text, &Edit::Set(Setting::HoldMs(200))).unwrap();
        assert_eq!(Config::parse(&changed).unwrap().trigger.hold_ms, 200);
        assert_eq!(labels(&changed), ["S0", "S1", "S2"]);
        let inline = slices(3, "trigger = { button = \"x1\", mode = \"click\" } # note");
        let changed = apply(&inline, &Edit::Set(Setting::Mode(Mode::Hold))).unwrap();
        assert_eq!(changed, inline.replace("click", "hold"));
        assert!(apply("theme = ", &Edit::Set(Setting::Mode(Mode::Hold))).is_err());
        assert!(apply(&text, &Edit::Set(Setting::HoldMs(1))).is_err());
    }

    #[test]
    fn the_heading_stays_above_the_slices() {
        for text in defaults() {
            let start = text.find("[[slices]]").unwrap();
            let old = labels(&text);
            for (edit, expected) in [
                (Edit::Move(Place::slice(0), 2), [1, 2, 0, 3, 4, 5, 6].map(|i: usize| old[i].clone()).to_vec()),
                (Edit::Move(Place::slice(6), 0), [6, 0, 1, 2, 3, 4, 5].map(|i: usize| old[i].clone()).to_vec()),
                (Edit::Remove(Place::slice(0)), old[1..].to_vec()),
                (
                    Edit::Insert(Place::slice(0), vec![file("Yeni"), file("Diğer")]),
                    [vec!["Yeni".to_string(), "Diğer".into()], old.clone()].concat(),
                ),
            ] {
                let changed = apply(&text, &edit).unwrap();
                assert_eq!(changed[..start], text[..start], "{edit:?}");
                assert_eq!(labels(&changed), expected);
                assert_eq!(changed.contains("\r\n"), text.contains("\r\n"));
                assert!(!changed.replace("\r\n", "\n").contains("\n\n\n"), "{changed}");
            }
        }
    }

    #[test]
    fn moving_there_and_back_changes_nothing() {
        for text in defaults() {
            for (from, to) in [(0, 6), (6, 0), (2, 3), (4, 1)] {
                let moved = apply(&text, &Edit::Move(Place::slice(from), to)).unwrap();
                assert_eq!(apply(&moved, &Edit::Move(Place::slice(to), from)).unwrap(), text);
                let moved = apply(&text, &Edit::Move(Place::item(4, from.min(5)), to.min(5))).unwrap();
                assert_eq!(apply(&moved, &Edit::Move(Place::item(4, to.min(5)), from.min(5))).unwrap(), text);
            }
        }
    }

    #[test]
    fn a_comment_moves_with_its_slice() {
        let text = slices(3, "").replace("[[slices]] # n1", "\n# about S1\n[[slices]] # n1");
        let changed = apply(&text, &Edit::Move(Place::slice(1), 0)).unwrap();
        assert!(changed.contains("# about S1\n[[slices]] # n1\nlabel = \"S1\""), "{changed}");
        assert_eq!(labels(&changed), ["S1", "S0", "S2"]);
    }

    #[test]
    fn new_slices_are_written_like_the_others() {
        let changed = apply(&defaults()[0], &Edit::Insert(Place::slice(7), vec![file("Rapor")])).unwrap();
        let end = "\n\n[[slices]]\nlabel = \"Rapor\"\naction = { type = \"file\", path = 'C:\\Rapor.txt' }\n";
        assert!(changed.ends_with(end), "{changed}");
    }

    #[test]
    fn every_action_survives_writing() {
        let group = |items| Action::Group { items };
        let actions = [
            Action::App { path: r"C:\Program Files\a b.exe".into(), args: "\"x y\" 'z'".into(), files: vec![] },
            Action::App { path: "a".into(), args: String::new(), files: vec![r"D:\ğ.txt".into(), "it's".into()] },
            Action::Folder { path: "shell:Downloads".into() },
            Action::Url { url: "https://a.b/?q=1#x".into() },
            Action::Hotkey { keys: "Ctrl+Shift+S".to_string().try_into().unwrap() },
            Action::Media { key: MediaKey::VolumeUp },
            Action::System { command: SystemCommand::Lock },
            Action::Text { text: "Sayın \"X\",\n\n\tiyi 'günler' \\ 😀\n".into() },
            Action::Command { command: "Get-Date | Out-File \"$HOME\\a b.txt\"\nexit 0".into(), window: true },
            group(vec![file("bir"), Slice { icon: Some("star".into()), ..file("iki \"3\"") }]),
        ];
        for action in actions {
            let slice = Slice { icon: Some("star".into()), ..Slice::new("Ş", action) };
            for text in [apply(&slices(3, ""), &Edit::Insert(Place::slice(1), vec![slice.clone()])), {
                apply(&slices(3, ""), &Edit::Replace(Place::slice(1), slice.clone()))
            }] {
                let text = text.unwrap();
                assert_eq!(Config::parse(&text).unwrap().slices[1], slice, "{text}");
                assert_eq!(Config::parse(&text.replace('\n', "\r\n")).unwrap().slices[1], slice, "{text}");
            }
        }
    }

    #[test]
    fn replacing_changes_only_what_differs() {
        let text = slices(3, "").replace("label = \"S1\"", "label = \"S1\" # name\ntabs = [ \"open\" ] # mine");
        let mut slice = Config::parse(&text).unwrap().slices[1].clone();
        assert_eq!(apply(&text, &Edit::Replace(Place::slice(1), slice.clone())).unwrap(), text);
        slice.label = "Yeni".into();
        assert_eq!(apply(&text, &Edit::Replace(Place::slice(1), slice.clone())).unwrap(), text.replace("S1", "Yeni"));
        slice.tabs = None;
        assert!(!apply(&text, &Edit::Replace(Place::slice(1), slice)).unwrap().contains("tabs"));
    }

    #[test]
    fn a_group_keeps_its_items_when_renamed() {
        let text = &defaults()[0];
        let mut slice = Config::parse(text).unwrap().slices[4].clone();
        slice.label = "Müzik".into();
        slice.icon = None;
        let expected = text.replace("label = \"Medya\"\nicon = \"play\"", "label = \"Müzik\"");
        assert_eq!(apply(text, &Edit::Replace(Place::slice(4), slice)).unwrap(), expected);
    }

    #[test]
    fn group_items_can_be_changed() {
        let text = &defaults()[0];
        let changed = apply(text, &Edit::Insert(Place::item(4, 6), vec![file("Son")])).unwrap();
        let line = "\n    { label = \"Son\", action = { type = \"file\", path = 'C:\\Son.txt' } },\n] }";
        assert!(changed.contains(line), "{changed}");
        let changed = apply(&changed, &Edit::Remove(Place::item(4, 0))).unwrap();
        assert_eq!(items(&changed, 4), ["Oynat", "Sonraki", "Sessiz", "Sesi kıs", "Sesi aç", "Son"]);
        assert!(changed.contains("items = [\n    { label = \"Oynat\""), "{changed}");
        let changed = apply(&changed, &Edit::Replace(Place::item(4, 1), file("X"))).unwrap();
        assert_eq!(items(&changed, 4)[1], "X");
    }

    #[test]
    fn other_ways_to_write_lists_work_too() {
        let one = |i| format!("{{ label = \"S{i}\", action = {{ type = \"file\", path = \"a\" }} }}");
        let text = format!("version = 1\nslices = [{}, {}, {}]\n", one(0), one(1), one(2));
        let changed = apply(&text, &Edit::Move(Place::slice(2), 0)).unwrap();
        assert_eq!(changed, format!("version = 1\nslices = [{}, {}, {}]\n", one(2), one(0), one(1)));

        let action = |i| format!("[slices.action]\ntype = \"file\"\npath = \"{i}\"\n");
        let slice = |i| format!("[[slices]]\nlabel = \"S{i}\"\n{}", action(i));
        let text = format!("version = 1\n{}{}{}", slice(0), slice(1), slice(2));
        let changed = apply(&text, &Edit::Move(Place::slice(0), 2)).unwrap();
        let config = Config::parse(&changed).unwrap();
        assert_eq!(config.slices[2].action, Action::File { path: "0".into() }, "{changed}");
        let changed = apply(&changed, &Edit::Replace(Place::slice(2), file("Y"))).unwrap();
        assert_eq!(Config::parse(&changed).unwrap().slices[2], file("Y"));
    }

    #[test]
    fn invalid_results_are_refused() {
        let text = slices(3, "");
        for edit in [
            Edit::Remove(Place::slice(0)),
            Edit::Remove(Place::slice(9)),
            Edit::Move(Place::slice(0), 3),
            Edit::Remove(Place::item(0, 0)),
            Edit::Insert(Place::slice(0), vec![file("a"); 9]),
            Edit::Replace(Place::slice(0), file("")),
        ] {
            assert!(apply(&text, &edit).is_err(), "{edit:?}");
        }
    }
}
