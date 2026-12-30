//! The settings window. Every change is written to the configuration file at
//! once; the running wheel notices that and follows.

mod desktop;
mod draft;
mod files;
mod form;
mod gallery;
mod look;
mod picker;
mod store;
mod wheel;
mod widgets;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use desktop::Desktop;
use draft::Draft;
use eframe::egui::text::CCursorRange;
use eframe::egui::{
    self, Align, Button, ComboBox, CursorIcon, Frame, Key, Layout, Margin, Modifiers, Panel, Popup, Pos2, RichText,
    ScrollArea, Sense, Slider, TextEdit, TextureHandle, UiBuilder, Vec2, ViewportBuilder,
};
use form::{Form, Kind};
use gallery::{Gallery, Request};
use look::Icons;
use mousetwist_core::config::{
    Button as MouseButton, HOLD_RANGE, MAX_EXCLUDED, MAX_ITEMS, MAX_LABEL, MAX_TABS, MAX_TEXT, Mode, Named,
    SLICE_COUNT, Slice, TabName, is_shell_name,
};
use mousetwist_core::edit::{Edit, Place, Setting};
use mousetwist_core::hotkey::Hotkey;
use mousetwist_core::icons;
use mousetwist_core::menu::file_name;
use mousetwist_core::theme::DEFAULT as DEFAULT_THEME;
use picker::{Goal, Outcome, Picker};
use store::Store;
use wheel::{Change, WheelView};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, POINT};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetCursorPos, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use windows::core::{BOOL, HSTRING, w};

use crate::mark::{self, Ground};
use crate::{apps, autostart, launch, taskbar, themes};

const TITLE: &str = "MouseTwist Ayarları";
/// How long typing must pause before it is written.
const TYPING_PAUSE: Duration = Duration::from_millis(600);
const FILE_CHECK: Duration = Duration::from_secs(1);
const NOTICE_TIME: Duration = Duration::from_secs(8);

pub fn run(path: PathBuf) -> Result<(), String> {
    unsafe {
        // Held until the process ends.
        let _single = CreateMutexW(None, false, w!("Local\\MouseTwistSettings"));
        if GetLastError() == ERROR_ALREADY_EXISTS
            && let Ok(window) = FindWindowW(None, &HSTRING::from(TITLE))
        {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
            return Ok(());
        }
    }
    let side = 64;
    let icon = egui::IconData { rgba: mark::pixels(side, Ground::Tile), width: side as u32, height: side as u32 };
    let viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_icon(Arc::new(icon))
        .with_inner_size([1120.0, 720.0])
        .with_min_inner_size([960.0, 600.0]);
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let create = |context: &eframe::CreationContext| {
        look::apply(&context.egui_ctx);
        Ok(Box::new(Editor::new(path, &context.egui_ctx)) as Box<dyn eframe::App>)
    };
    eframe::run_native("MouseTwist", options, Box::new(create))
        .map_err(|error| format!("Ayarlar penceresi açılamadı: {error}"))
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Slices,
    Trigger,
    Theme,
    General,
}

/// Something to choose in a file dialog. The dialog blocks, so it is opened
/// only after everything has been drawn.
#[derive(Clone, Copy)]
enum Ask {
    /// New slices of this kind.
    New(Kind, Place),
    /// The path of the edited slice.
    Path,
    /// Pinned files of the edited program.
    Files,
    /// A theme file from elsewhere.
    Theme,
    /// A program in which the wheel stays closed.
    Excluded,
}

/// Recording a key combination.
#[derive(Clone, Copy, PartialEq)]
enum Capture {
    Off,
    /// Until the key that pressed the button is up again.
    Release,
    Listen,
}

struct Notice {
    text: String,
    undo: bool,
    at: Instant,
}

/// Files that are held over the window.
struct Incoming {
    paths: Vec<PathBuf>,
    slices: Vec<Slice>,
}

struct Editor {
    store: Store,
    checked: Instant,
    wheel: WheelView,
    desktop: Desktop,
    logo: TextureHandle,
    /// The title bar has been given the colour of the window.
    title_bar: bool,
    gallery: Gallery,
    icons: Icons,
    page: Page,
    selected: Option<Place>,
    /// Fields of the selected slice, and how they were when last written.
    form: Option<Form>,
    written: Option<Form>,
    typed: Instant,
    focus_label: bool,
    capture: Capture,
    hold_ms: u32,
    autostart: bool,
    /// Whether the icon is beside the clock, if Windows lets it be changed.
    tray_icon: Option<bool>,
    notice: Option<Notice>,
    incoming: Option<Incoming>,
    ask: Option<Ask>,
    picker: Option<Picker>,
    draft: Option<Draft>,
    /// Group for which the kind of a new item is being chosen.
    adding_to: Option<usize>,
    /// Group item that is dragged in the list, and its new position.
    dragged_row: Option<(usize, usize)>,
    /// Running programs, read when their menu is opened.
    running: Vec<(String, String)>,
}

impl Editor {
    fn new(path: PathBuf, context: &egui::Context) -> Self {
        let store = Store::open(path);
        Self {
            checked: Instant::now(),
            wheel: WheelView::default(),
            desktop: Desktop::open(context),
            logo: logo(context),
            title_bar: false,
            gallery: Gallery::open(themes::folder(store.path()), &store.config().theme),
            icons: Icons::default(),
            page: Page::Slices,
            selected: None,
            form: None,
            written: None,
            typed: Instant::now(),
            focus_label: false,
            capture: Capture::Off,
            hold_ms: store.config().trigger.hold_ms,
            autostart: autostart::is_on(),
            tray_icon: taskbar::is_shown(),
            notice: None,
            incoming: None,
            ask: None,
            picker: None,
            draft: None,
            adding_to: None,
            dragged_row: None,
            running: Vec::new(),
            store,
        }
    }

    /// The user's slices, without the settings slice at the end.
    fn own(&self) -> &[Slice] {
        self.store.config().slices.split_last().map_or(&[], |(_, own)| own)
    }

    fn slice_at(&self, place: Place) -> Option<&Slice> {
        let slice = self.store.config().slices.get(place.slice)?;
        match place.item {
            None => Some(slice),
            Some(item) => items(slice)?.get(item),
        }
    }

    fn group_label(&self, index: usize) -> Option<&str> {
        let slice = self.store.config().slices.get(index)?;
        items(slice).map(|_| slice.label.as_str())
    }

    /// True while the kinds of new slices are listed.
    fn is_choosing(&self) -> bool {
        self.page == Page::Slices && (self.selected.is_none() || self.adding_to.is_some())
    }

    fn notify(&mut self, text: impl Into<String>, undo: bool) {
        self.notice = Some(Notice { text: text.into(), undo, at: Instant::now() });
    }

    /// Fills the fields from the file.
    fn reload(&mut self) {
        self.selected = self.selected.filter(|place| self.slice_at(*place).is_some());
        self.form = self.selected.and_then(|place| self.slice_at(place)).and_then(Form::new);
        self.written = self.form.clone();
        self.hold_ms = self.store.config().trigger.hold_ms;
        self.capture = Capture::Off;
        self.dragged_row = None;
        self.adding_to = self.adding_to.filter(|group| self.group_label(*group).is_some());
        if self.gallery.choose(&self.store.config().theme) {
            self.wheel.play();
        }
    }

    fn select(&mut self, place: Option<Place>) {
        self.commit(true);
        self.selected = place;
        self.adding_to = None;
        self.reload();
        if place.is_some() {
            self.page = Page::Slices;
        }
    }

    /// Writes the fields if they are complete, unless the user is still typing.
    fn commit(&mut self, typing_is_over: bool) {
        let (Some(place), Some(form)) = (self.selected, &self.form) else { return };
        if self.form == self.written || !(typing_is_over || self.typed.elapsed() > TYPING_PAUSE) {
            return;
        }
        let Ok(slice) = form.slice(place.item.is_some()) else { return };
        match self.store.apply(&Edit::Replace(place, slice)) {
            Ok(()) => self.written = self.form.clone(),
            Err(error) => {
                self.reload();
                self.notify(error, false);
            }
        }
    }

    fn edit(&mut self, edit: &Edit) -> bool {
        self.commit(true);
        let result = self.store.apply(edit);
        self.reload();
        if let Err(error) = &result {
            self.notify(error.clone(), false);
        }
        result.is_ok()
    }

    fn undo(&mut self) {
        self.commit(true);
        // Changes of a theme are in its own file.
        let result = if self.undoes_theme() { self.gallery.undo() } else { self.store.undo() };
        if let Err(error) = result {
            self.notify(error, false);
        } else {
            self.notice = None;
        }
        self.reload();
    }

    fn undoes_theme(&self) -> bool {
        self.page == Page::Theme && self.gallery.can_undo()
    }

    fn can_undo(&self) -> bool {
        self.undoes_theme() || self.store.can_undo()
    }

    fn add(&mut self, place: Place, slices: Vec<Slice>) {
        if !slices.is_empty() && self.edit(&Edit::Insert(place, slices)) {
            self.selected = Some(place);
            self.adding_to = None;
            self.reload();
            self.page = Page::Slices;
            self.focus_label = true;
        }
    }

    fn remove(&mut self, place: Place) {
        let label = self.slice_at(place).map(|slice| slice.label.clone()).unwrap_or_default();
        if self.edit(&Edit::Remove(place)) {
            // The place now holds the next slice; editing that by mistake is easy.
            self.selected = place.item.map(|_| Place::slice(place.slice));
            self.reload();
            self.notify(format!("\"{label}\" silindi."), true);
        }
    }

    /// How many more slices fit into the list of this place.
    fn room(&self, place: Place) -> usize {
        match place.item {
            None => SLICE_COUNT.end().saturating_sub(self.own().len()),
            Some(_) => {
                let slice = self.store.config().slices.get(place.slice);
                MAX_ITEMS.saturating_sub(slice.and_then(items).map_or(MAX_ITEMS, <[Slice]>::len))
            }
        }
    }

    fn can_remove(&self, place: Place) -> bool {
        match place.item {
            None => self.own().len() > *SLICE_COUNT.start(),
            Some(_) => self.store.config().slices.get(place.slice).and_then(items).is_some_and(|items| items.len() > 1),
        }
    }

    fn shortcuts(&mut self, context: &egui::Context) {
        if self.capture != Capture::Off
            || self.picker.is_some()
            || self.draft.is_some()
            || context.egui_wants_keyboard_input()
            || Popup::is_any_open(context)
        {
            return;
        }
        let pressed = |modifiers, key| context.input_mut(|input| input.consume_key(modifiers, key));
        if self.can_undo() && pressed(Modifiers::COMMAND, Key::Z) {
            self.undo();
        }
        if let Some(place) = self.selected.filter(|place| self.form.is_some() && self.can_remove(*place))
            && pressed(Modifiers::NONE, Key::Delete)
        {
            self.remove(place);
        }
    }

    fn check_file(&mut self) {
        if self.checked.elapsed() > FILE_CHECK {
            self.checked = Instant::now();
            if self.store.refresh() {
                self.reload();
            }
            self.gallery.refresh();
        }
    }

    /// Takes note of files over the window and returns those that were dropped.
    fn incoming_files(&mut self, context: &egui::Context) -> bool {
        let (hovered, dropped) = context.input(|input| {
            let hovered: Vec<PathBuf> = input.raw.hovered_files.iter().filter_map(|file| file.path.clone()).collect();
            let dropped: Vec<PathBuf> = input.raw.dropped_files.iter().map(|file| file.path().to_path_buf()).collect();
            (hovered, dropped)
        });
        let is_drop = !dropped.is_empty();
        let paths = if is_drop { dropped } else { hovered };
        if paths.is_empty() {
            self.incoming = None;
        } else if self.incoming.as_ref().is_none_or(|incoming| incoming.paths != paths) {
            let slices = paths.iter().map(|path| files::slice_for(path)).collect();
            self.incoming = Some(Incoming { paths, slices });
        }
        if self.incoming.is_some() {
            // Windows reports no mouse movement meanwhile.
            context.request_repaint();
        }
        is_drop && self.incoming.is_some()
    }

    fn preview(&mut self, ui: &mut egui::Ui, dropped: bool) {
        self.desktop.show(ui, ui.max_rect());
        let mut slices = self.store.config().slices.clone();
        // Shows what is typed before it is written.
        if let (Some(place), Some(form)) = (self.selected, &self.form)
            && let Ok(slice) = form.slice(place.item.is_some())
            && let Some(old) = slice_mut(&mut slices, place)
        {
            *old = slice;
        }
        if let (Some(place), Some((from, to))) = (self.selected, self.dragged_row)
            && let Some(items) = slices.get_mut(place.slice).and_then(items_mut)
        {
            let item = items.remove(from);
            items.insert(to, item);
        }
        let incoming = self.incoming.take();
        let with_tabs = || slices.iter().position(|slice| !slice.tabs().is_empty()).map(Place::slice);
        let input = wheel::Input {
            theme: self.gallery.theme(),
            animations: self.store.config().animations,
            slices: &slices,
            // A theme is judged best with all its parts.
            selected: self.selected.or_else(|| if self.page == Page::Theme { with_tabs() } else { None }),
            incoming: incoming.as_ref().map(|files| (cursor(ui.ctx()), files.slices.as_slice())),
        };
        let output = self.wheel.show(ui, &input);
        if let Some(painter) = self.wheel.painter() {
            self.icons.update(ui.ctx(), painter);
        }
        for change in output.changes {
            match change {
                Change::Select(place) => self.select(place),
                Change::Move(place, to) => {
                    if self.edit(&Edit::Move(place, to)) {
                        self.select(Some(place.with_index(to)));
                    }
                }
            }
        }
        match (incoming, output.target) {
            (Some(files), Some(place)) if dropped => {
                self.add(place, files.slices);
                self.focus_label = false;
            }
            (Some(files), None) if dropped => {
                let count = files.slices.len();
                self.notify(format!("{count} öğe için yer yok. Çark {} dilim alır.", SLICE_COUNT.end()), false);
            }
            (incoming, _) => self.incoming = if dropped { None } else { incoming },
        }
    }

    fn status(&mut self, ui: &mut egui::Ui) {
        if self.notice.as_ref().is_some_and(|notice| notice.at.elapsed() > NOTICE_TIME) {
            self.notice = None;
        }
        ui.horizontal(|ui| {
            let hint = "Dosya ve klasörleri çarka sürükleyebilirsin";
            let (text, undo) = match &self.notice {
                Some(notice) => (RichText::new(&notice.text), notice.undo),
                None => (RichText::new(hint).color(look::FAINT), false),
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // On every page, so that it is never far away.
                let shown = !self.is_choosing() && self.store.error().is_none();
                if shown && ui.add(look::primary("Çarka ekle")).clicked() {
                    self.select(None);
                    self.page = Page::Slices;
                }
                let button = ui.add_enabled(self.can_undo(), Button::new("Geri al"));
                if button.on_hover_text("Ctrl+Z").clicked() {
                    self.undo();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let text = if undo { text.strong() } else { text };
                    ui.add(egui::Label::new(text).truncate());
                });
            });
        });
    }

    /// The pages, at the left.
    fn navigation(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.add(egui::Image::from_texture((self.logo.id(), Vec2::splat(22.0))));
            ui.label(RichText::new("MouseTwist").font(look::bold(15.0)));
        });
        ui.add_space(20.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        for (page, title, icon) in [
            (Page::Slices, "Çark", "apps"),
            (Page::Trigger, "Mouse tuşu", "mouse"),
            (Page::Theme, "Tema", "brush"),
            (Page::General, "Genel", "settings"),
        ] {
            let chosen = self.page == page;
            let fill = if chosen { look::FIELD } else { look::BASE };
            let (rect, row) = widgets::row(ui, 36.0, fill, true);
            let (ink, tint) = if chosen { (look::INK, look::ACCENT) } else { (look::SOFT, look::FAINT) };
            self.paint_icon(ui, icon, Pos2::new(rect.left() + 20.0, rect.center().y), 18.0, tint);
            let font = look::bold(14.0);
            widgets::text(ui, rect.left() + 40.0, rect.center().y, rect.right() - 8.0, title, font, ink);
            row.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, title));
            if row.clicked() {
                // A second click leads back from a slice to the list.
                if chosen && page == Page::Slices {
                    self.select(None);
                }
                self.page = page;
            }
        }
    }

    fn paint_icon(&self, ui: &egui::Ui, name: &str, centre: Pos2, side: f32, tint: egui::Color32) {
        let place = egui::Rect::from_center_size(centre, Vec2::splat(side));
        self.icons.image(icons::find(name).unwrap_or_default()).tint(tint).paint_at(ui, place);
    }

    fn panel(&mut self, ui: &mut egui::Ui) {
        if let Some(error) = self.store.error().map(str::to_string) {
            return self.broken_file(ui, &error);
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.page {
            Page::Slices if self.is_choosing() => self.chooser(ui),
            Page::Slices => match self.selected {
                Some(place) if self.form.is_some() => {
                    ui.push_id((place.slice, place.item), |ui| self.slice_form(ui, place));
                }
                _ => self.settings_slice(ui),
            },
            Page::Trigger => self.trigger(ui),
            Page::Theme => self.themes(ui),
            Page::General => self.general(ui),
        });
    }

    fn broken_file(&mut self, ui: &mut egui::Ui, error: &str) {
        heading(ui, "Ayar dosyası okunamıyor");
        ui.label(
            "Çark son geçerli ayarlarla çalışmaya devam ediyor. Dosya düzelince bu pencere kendiliğinden devam eder.",
        );
        ui.colored_label(look::DANGER, error);
        self.file_button(ui);
    }

    fn file_button(&mut self, ui: &mut egui::Ui) {
        if ui.button("Dosyayı Not Defteri'nde aç").clicked()
            && let Err(error) = launch::edit_file(self.store.path())
        {
            self.notify(error, false);
        }
    }

    /// Every kind of slice that can be added, one below the other.
    fn chooser(&mut self, ui: &mut egui::Ui) {
        let group = self.adding_to.and_then(|index| Some((index, self.group_label(index)?.to_string())));
        let (place, title) = match &group {
            Some((index, label)) => {
                if ui.link(format!("‹ {label}")).clicked() {
                    self.adding_to = None;
                }
                let count = MAX_ITEMS - self.room(Place::item(*index, 0));
                (Place::item(*index, count), format!("\"{label}\" grubuna ekle"))
            }
            None => (Place::slice(self.own().len()), "Çarka ne eklemek istersin?".to_string()),
        };
        heading(ui, &title);
        let room = self.room(place) > 0;
        if !room {
            let help =
                if group.is_some() { "Önce bir öğe sil." } else { "Bir dilim sil ya da birkaçını grupta topla." };
            ui.colored_label(look::DANGER, format!("Yer kalmadı. {help}"));
        }
        ui.add_space(4.0);
        let mut chosen = None;
        // What most people want, larger than the rest.
        let (first, others) = Kind::ALL.split_at(4);
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        for pair in first.chunks(2) {
            ui.columns(2, |columns| {
                for (ui, (kind, title)) in columns.iter_mut().zip(pair) {
                    if self.kind_tile(ui, *kind, title, room).clicked() {
                        chosen = Some(*kind);
                    }
                }
            });
        }
        ui.add_space(8.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (kind, title) in others {
                // A group cannot hold another one.
                if !(*kind == Kind::Group && group.is_some()) && self.kind_row(ui, *kind, title, room).clicked() {
                    chosen = Some(*kind);
                }
            }
        });
        if let Some(kind) = chosen {
            self.begin(ui.ctx(), kind, place);
        }
        if group.is_none() {
            ui.add_space(4.0);
            faint(
                ui,
                format!(
                    "Çarkta {} / {} dilim var. Değiştirmek istediğine çarkta tıkla.",
                    self.own().len(),
                    SLICE_COUNT.end()
                ),
            );
        }
    }

    fn kind_tile(&self, ui: &mut egui::Ui, kind: Kind, title: &str, enabled: bool) -> egui::Response {
        let (rect, tile) = widgets::row(ui, 84.0, look::FIELD, enabled);
        let (ink, tint) = if enabled { (look::INK, look::SOFT) } else { (look::EDGE, look::EDGE) };
        let tint = if enabled && tile.hovered() { look::ACCENT } else { tint };
        self.paint_icon(ui, kind.about().0, rect.left_top() + Vec2::new(24.0, 28.0), 24.0, tint);
        let left = rect.left() + 14.0;
        widgets::text(ui, left, rect.bottom() - 22.0, rect.right() - 8.0, title, look::bold(14.0), ink);
        tile.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, title));
        tile.on_hover_text(kind.about().1)
    }

    fn kind_row(&self, ui: &mut egui::Ui, kind: Kind, title: &str, enabled: bool) -> egui::Response {
        let (icon, about) = kind.about();
        let (rect, row) = widgets::row(ui, 48.0, look::PANEL, enabled);
        let (ink, faint, tint) =
            if enabled { (look::INK, look::FAINT, look::SOFT) } else { (look::EDGE, look::EDGE, look::EDGE) };
        let tint = if enabled && row.hovered() { look::ACCENT } else { tint };
        self.paint_icon(ui, icon, Pos2::new(rect.left() + 24.0, rect.center().y), 20.0, tint);
        let (left, right) = (rect.left() + 48.0, rect.right() - 8.0);
        widgets::text(ui, left, rect.top() + 16.0, right, title, look::bold(14.0), ink);
        widgets::text(ui, left, rect.top() + 33.0, right, about, egui::FontId::proportional(12.5), faint);
        row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, title));
        row
    }

    /// Asks for what a new slice of this kind needs, or adds it at once.
    fn begin(&mut self, context: &egui::Context, kind: Kind, place: Place) {
        if let Some(slice) = kind.example() {
            self.add(place, vec![slice]);
        } else if kind == Kind::App {
            self.picker = Some(Picker::open(context, Goal::New(place)));
        } else {
            self.draft = Draft::new(kind, place);
            if self.draft.is_none() {
                self.ask = Some(Ask::New(kind, place));
            }
        }
    }

    fn settings_slice(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Ayarlar");
        ui.label("Bu dilim hep en sonda durur ve silinemez. Bu pencereyi açar, temayı ve açma modunu değiştirir.");
    }

    fn slice_form(&mut self, ui: &mut egui::Ui, place: Place) {
        let Some(mut form) = self.form.take() else { return };
        let before = form.clone();
        let in_group = place.item.is_some();
        let mut back = false;
        if in_group {
            let group = self.store.config().slices[place.slice].label.clone();
            back = ui.link(format!("‹ {group}")).clicked();
        }
        let result = form.slice(in_group);

        field(ui, "Ad ve simge", |ui| {
            ui.horizontal(|ui| {
                self.icon_button(ui, &mut form, result.as_ref().ok());
                let label = TextEdit::singleline(&mut form.label).char_limit(MAX_LABEL).margin(Margin::symmetric(8, 6));
                let mut label = label.desired_width(f32::INFINITY).show(ui);
                if std::mem::take(&mut self.focus_label) {
                    // Selected, so that typing replaces the suggested name.
                    let all = CCursorRange::select_all_str(&form.label);
                    label.state.cursor.set_char_range(Some(all));
                    label.state.store(ui.ctx(), label.response.id);
                    label.response.request_focus();
                }
            });
        });
        field(ui, "Ne yapsın?", |ui| {
            let width = ui.available_width();
            ComboBox::from_id_salt("kind").width(width).height(320.0).selected_text(form.kind.title()).show_ui(
                ui,
                |ui| {
                    for (kind, title) in Kind::ALL {
                        let allowed = kind != Kind::Group || !in_group;
                        if allowed && ui.selectable_label(form.kind == kind, title).clicked() {
                            form.set_kind(kind, in_group);
                        }
                    }
                },
            );
        });
        match form.kind {
            Kind::App => {
                self.path_field(ui, "Program", &mut form.path, true);
                // Store apps take neither.
                if !is_shell_name(&form.path) {
                    field(ui, "Parametreler (isteğe bağlı)", |ui| line(ui, &mut form.args, ""));
                    self.pinned_files(ui, &mut form);
                }
            }
            Kind::File => self.path_field(ui, "Dosya", &mut form.path, false),
            Kind::Folder => self.path_field(ui, "Klasör", &mut form.path, false),
            Kind::Url => field(ui, "Adres", |ui| line(ui, &mut form.url, "https://")),
            Kind::Hotkey => self.hotkey_field(ui, &mut form.keys),
            Kind::Media => field(ui, "Komut", |ui| {
                if let Some(key) = choice(ui, "media", form.media) {
                    form.set_media(key);
                }
            }),
            Kind::System => field(ui, "Komut", |ui| {
                if let Some(command) = choice(ui, "system", form.system) {
                    form.set_system(command);
                }
            }),
            Kind::Text => field(ui, "Yazılacak metin", |ui| {
                lines(ui, &mut form.text, 6, false);
                faint(ui, "Kullandığın pencereye yazılır. Ayar dosyasında açık durur, şifre yazma.");
            }),
            Kind::Command => field(ui, "PowerShell komutu", |ui| {
                lines(ui, &mut form.command, 4, true);
                widgets::toggle(ui, &mut form.window, "Pencerede göster");
                faint(
                    ui,
                    if form.window {
                        "Pencere açık kalır, sonucu okuyabilirsin."
                    } else {
                        "Görünmeden çalışır, hata olursa bildirim çıkar."
                    },
                );
            }),
            Kind::Group => {}
        }
        if form.kind == Kind::Group && form == before {
            self.group_items(ui, place);
        }
        if let (false, Ok(slice)) = (in_group, &result) {
            tabs_field(ui, &mut form, slice);
        }
        if let (true, Err(error)) = (Some(&form) != self.written.as_ref(), &result) {
            ui.colored_label(look::DANGER, error);
        }
        ui.add_space(10.0);
        let mut remove = false;
        ui.horizontal(|ui| {
            remove = ui
                .add_enabled(
                    self.can_remove(place),
                    Button::new(
                        RichText::new(if in_group { "Bu öğeyi sil" } else { "Bu dilimi sil" }).color(look::DANGER),
                    ),
                )
                .on_hover_text("Delete")
                .on_disabled_hover_text(if in_group { "Grup boş kalamaz." } else { "Çarkta en az 3 dilim kalmalı." })
                .clicked();
        });

        // A click above may have selected something else meanwhile.
        if self.selected != Some(place) || self.form.is_some() {
            return;
        }
        if form != before {
            self.typed = Instant::now();
        }
        self.form = Some(form);
        if remove {
            self.remove(place);
        } else if back {
            self.select(Some(Place::slice(place.slice)));
        }
    }

    fn icon_button(&self, ui: &mut egui::Ui, form: &mut Form, slice: Option<&Slice>) {
        let chosen = form.icon.as_deref().and_then(icons::find).unwrap_or_default();
        let current = slice.map_or_else(|| self.icons.image(chosen), |slice| self.icons.of(ui.ctx(), slice));
        let button = ui.add(Button::image(current).min_size(Vec2::splat(32.0)));
        Popup::menu(&button.on_hover_text("Simgeyi değiştir")).show(|ui| {
            let usual = if form.kind == Kind::App { "Programın logosu" } else { "Otomatik" };
            if ui.selectable_label(form.icon.is_none(), usual).clicked() {
                form.icon = None;
            }
            egui::Grid::new("icons").spacing(Vec2::splat(4.0)).show(ui, |ui| {
                for (index, (name, path)) in icons::all().iter().enumerate() {
                    let chosen = form.icon.as_deref() == Some(name);
                    if ui.add(Button::image(self.icons.image(path)).selected(chosen)).clicked() {
                        form.icon = Some(name.to_string());
                    }
                    if index % 7 == 6 {
                        ui.end_row();
                    }
                }
            });
        });
    }

    fn path_field(&mut self, ui: &mut egui::Ui, title: &str, path: &mut String, program: bool) {
        field(ui, title, |ui| {
            from_right(ui, |ui| {
                if ui.button("Seç…").clicked() {
                    if program {
                        self.picker = Some(Picker::open(ui.ctx(), Goal::Path));
                    } else {
                        self.ask = Some(Ask::Path);
                    }
                }
                line(ui, path, "");
            });
        });
    }

    fn pinned_files(&mut self, ui: &mut egui::Ui, form: &mut Form) {
        field(ui, "Bu programla açılacak sabitli dosyalar", |ui| {
            let mut remove = None;
            for (index, file) in form.files.iter().enumerate() {
                from_right(ui, |ui| {
                    if ui.small_button("Kaldır").clicked() {
                        remove = Some(index);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(file_name(file)).truncate()).on_hover_text(file);
                    });
                });
            }
            if let Some(index) = remove {
                form.remove_file(index);
            }
            if ui.button("Dosya ekle…").clicked() {
                self.ask = Some(Ask::Files);
            }
        });
    }

    fn hotkey_field(&mut self, ui: &mut egui::Ui, keys: &mut String) {
        let is_down = |code: u16| unsafe { GetAsyncKeyState(code.into()) } < 0;
        let pressed = Hotkey::from_pressed(is_down);
        match self.capture {
            Capture::Off => {}
            _ if !ui.input(|input| input.focused) => self.capture = Capture::Off,
            Capture::Release if pressed.is_none() => self.capture = Capture::Listen,
            Capture::Release => {}
            Capture::Listen => {
                if let Some(hotkey) = pressed {
                    self.capture = Capture::Off;
                    if hotkey.text != "Esc" {
                        *keys = hotkey.text;
                    }
                }
            }
        }
        field(ui, "Kısayol", |ui| {
            from_right(ui, |ui| {
                if self.capture == Capture::Off {
                    if ui.button("Yakala").on_hover_text("Tuşlara basarak gir").clicked() {
                        self.capture = Capture::Release;
                        ui.memory_mut(|memory| memory.stop_text_input());
                    }
                    line(ui, keys, "Ctrl+Shift+S");
                } else {
                    ui.ctx().request_repaint_after(Duration::from_millis(15));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.colored_label(look::DANGER, "Tuşlara bas… (Esc: vazgeç)");
                    });
                }
            });
        });
    }

    /// The items of a group. They can be dragged into another order.
    fn group_items(&mut self, ui: &mut egui::Ui, place: Place) {
        let Some(list) = self.store.config().slices.get(place.slice).and_then(items) else { return };
        let rows: Vec<_> = list.iter().map(|item| (item.label.clone(), self.icons.of(ui.ctx(), item))).collect();
        let mut order: Vec<usize> = (0..rows.len()).collect();
        if let Some((from, to)) = self.dragged_row {
            let row = order.remove(from);
            order.insert(to, row);
        }
        field(ui, &format!("Öğeler ({} / {MAX_ITEMS})", rows.len()), |ui| {
            const HEIGHT: f32 = 32.0;
            ui.spacing_mut().item_spacing.y = 2.0;
            let top = ui.cursor().top();
            for index in order {
                let (label, icon) = &rows[index];
                let size = Vec2::new(ui.available_width(), HEIGHT);
                let rect = egui::Rect::from_min_size(ui.cursor().min, size);
                ui.advance_cursor_after_rect(rect);
                let row = ui.interact(rect, ui.scope_id().with(("row", index)), Sense::click_and_drag());
                let dragged = self.dragged_row.is_some_and(|(from, _)| from == index);
                let fill = if dragged || row.hovered() { look::HOVER } else { look::FIELD };
                ui.painter().rect_filled(rect, 6.0, fill);
                ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 0.0))), |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.add(icon.clone());
                        ui.add(egui::Label::new(label).selectable(false).truncate());
                    });
                });
                row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                if row.clicked() {
                    self.select(Some(Place::item(place.slice, index)));
                }
                if row.dragged()
                    && let Some(pointer) = row.interact_pointer_pos()
                {
                    let target = ((pointer.y - top) / (HEIGHT + 2.0)).max(0.0) as usize;
                    self.dragged_row = Some((index, target.min(rows.len() - 1)));
                }
                if row.dragged() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                } else if row.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if row.drag_stopped()
                    && let Some((from, to)) = self.dragged_row.take()
                    && from != to
                {
                    self.edit(&Edit::Move(Place::item(place.slice, from), to));
                }
            }
            ui.add_space(6.0);
            let room = self.room(Place::item(place.slice, 0)) > 0;
            let button = ui.add_enabled(room, Button::new("+  Bu gruba ekle"));
            if button.on_disabled_hover_text("Yer kalmadı. Önce bir öğe sil.").clicked() {
                self.adding_to = Some(place.slice);
            }
        });
    }

    fn set(&mut self, setting: Setting) {
        self.edit(&Edit::Set(setting));
    }

    fn trigger(&mut self, ui: &mut egui::Ui) {
        let trigger = self.store.config().trigger.clone();
        heading(ui, "Çarkı açan tuş");
        ui.horizontal(|ui| {
            widgets::mouse(ui, trigger.button);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(8.0);
                for (button, _, title) in MouseButton::ALL {
                    if widgets::option(ui, trigger.button == *button, title, "").clicked() {
                        self.set(Setting::Button(*button));
                    }
                }
            });
        });
        ui.add_space(16.0);
        heading(ui, "Açma modu");
        for (mode, _, title) in Mode::ALL {
            let about = match mode {
                Mode::Hold => "Tuşu basılı tut, dilime git, bırak. Kısa basış tuşun normal işini yapar.",
                Mode::Click => "Tuşa bas, çark açık kalır, dilime tıkla. Tuş normal işini yapmaz.",
            };
            if widgets::option(ui, trigger.mode == *mode, title, about).clicked() {
                self.set(Setting::Mode(*mode));
            }
        }
        if trigger.mode == Mode::Hold {
            ui.add_space(16.0);
            heading(ui, "Bekleme süresi");
            ui.spacing_mut().slider_width = 200.0;
            let slider = ui.add(Slider::new(&mut self.hold_ms, HOLD_RANGE).step_by(10.0).suffix(" ms"));
            faint(ui, "Çark, tuş bu kadar basılı tutulunca açılır.");
            let busy = slider.dragged() || slider.has_focus() || ui.ctx().text_edit_focused();
            if self.hold_ms != trigger.hold_ms && !busy {
                self.set(Setting::HoldMs(self.hold_ms));
            }
        }
        ui.add_space(16.0);
        self.excluded_apps(ui, trigger.excluded_apps);
    }

    fn excluded_apps(&mut self, ui: &mut egui::Ui, mut names: Vec<String>) {
        heading(ui, "Çarkın kapalı kalacağı uygulamalar");
        faint(ui, "Bunlardan biri öndeyken çark açılmaz, tuş normal işini yapar. Oyunlar için kullanışlı.");
        let mut remove = None;
        for (index, name) in names.iter().enumerate() {
            from_right(ui, |ui| {
                let button = ui.small_button("Kaldır");
                button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Kaldır: {name}")));
                if button.clicked() {
                    remove = Some(index);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(name).truncate());
                });
            });
        }
        if let Some(index) = remove {
            names.remove(index);
            return self.set(Setting::ExcludedApps(names));
        }
        let button = ui.add_enabled(names.len() < MAX_EXCLUDED, Button::new("Uygulama ekle"));
        if button.clicked() {
            self.running = apps::running();
        }
        let mut chosen = None;
        Popup::menu(&button).show(|ui| {
            ui.set_width(300.0);
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (name, title) in self.running.iter().filter(|(name, _)| !contains(&names, name)) {
                    let row = ui.add(Button::new(name).truncate()).on_hover_text(title);
                    if row.clicked() {
                        chosen = Some(name.clone());
                    }
                }
            });
            ui.separator();
            if ui.button("Dosyadan seç…").clicked() {
                self.ask = Some(Ask::Excluded);
            }
        });
        if let Some(name) = chosen {
            self.exclude(name);
        }
    }

    fn exclude(&mut self, name: String) {
        let mut names = self.store.config().trigger.excluded_apps.clone();
        if !contains(&names, &name) {
            names.push(name);
            self.set(Setting::ExcludedApps(names));
        }
    }

    fn themes(&mut self, ui: &mut egui::Ui) {
        let Some(request) = self.gallery.show(ui, self.store.config().animations) else { return };
        match request {
            Request::Choose(id) => self.set(Setting::Theme(id)),
            Request::Play => self.wheel.play(),
            Request::Import => self.ask = Some(Ask::Theme),
            Request::Animations(on) => self.set(Setting::Animations(on)),
            Request::Failed(error) => self.notify(error, false),
            Request::OpenFolder => {
                let folder = self.gallery.folder();
                let made = std::fs::create_dir_all(folder).map_err(|error| error.to_string());
                if let Err(error) = made.and_then(|()| launch::open_folder(&text(folder))) {
                    self.notify(error, false);
                }
            }
            Request::Delete(path) => {
                // The wheel must not look for a file that is gone.
                self.set(Setting::Theme(DEFAULT_THEME.into()));
                match themes::recycle(&path) {
                    Ok(()) => self.notify("Tema geri dönüşüm kutusuna taşındı.", false),
                    Err(error) => self.notify(error, false),
                }
                self.gallery.refresh();
            }
        }
    }

    fn general(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Başlangıç");
        if widgets::toggle(ui, &mut self.autostart, "Windows ile başlat").changed()
            && let Err(error) = autostart::set(self.autostart)
        {
            self.autostart = autostart::is_on();
            self.notify(format!("Başlangıç ayarı değiştirilemedi: {error}"), false);
        }
        if let Some(mut shown) = self.tray_icon {
            ui.add_space(16.0);
            heading(ui, "Görev çubuğu");
            if widgets::toggle(ui, &mut shown, "Simgeyi saatin yanında göster").changed() {
                if let Err(error) = taskbar::show(shown) {
                    self.notify(format!("Simge ayarı değiştirilemedi: {error}"), false);
                }
                self.tray_icon = taskbar::is_shown();
            }
            faint(ui, "Kapalıyken simge, saatin yanındaki ^ okunun içinde durur.");
        }
        ui.add_space(16.0);
        heading(ui, "Ayar dosyası");
        faint(ui, self.store.path().display().to_string());
        self.file_button(ui);
        ui.add_space(16.0);
        faint(ui, concat!("MouseTwist ", env!("CARGO_PKG_VERSION"), " beta"));
    }

    fn pick_program(&mut self, context: &egui::Context) {
        let Some(picker) = &mut self.picker else { return };
        let Some(outcome) = picker.show(context) else { return };
        let goal = picker.goal;
        self.picker = None;
        match (outcome, goal) {
            (Outcome::Closed, _) => {}
            (Outcome::File, Goal::New(place)) => self.ask = Some(Ask::New(Kind::App, place)),
            (Outcome::File, Goal::Path) => self.ask = Some(Ask::Path),
            (Outcome::Chosen(slice), Goal::New(place)) => self.add(place, vec![slice]),
            (Outcome::Chosen(slice), Goal::Path) => {
                if let Some(form) = &mut self.form {
                    form.set_program(slice);
                }
            }
        }
    }

    fn finish_draft(&mut self, context: &egui::Context) {
        let Some(draft) = &mut self.draft else { return };
        let Some(outcome) = draft.show(context) else { return };
        let place = draft.place;
        self.draft = None;
        if let draft::Outcome::Add(slice) = outcome {
            self.add(place, vec![slice]);
        }
    }

    fn open_dialog(&mut self, ask: Ask, frame: &eframe::Frame) {
        let dialog = |kind: Kind| {
            let dialog = rfd::FileDialog::new().set_parent(frame);
            match kind {
                Kind::App => dialog.add_filter("Uygulama", &["exe", "lnk", "bat", "cmd"]),
                _ => dialog,
            }
        };
        match ask {
            Ask::New(kind, place) => {
                let picked = match kind {
                    Kind::Folder => dialog(kind).pick_folders(),
                    _ => dialog(kind).pick_files(),
                };
                let mut slices: Vec<_> = picked.unwrap_or_default().iter().map(|path| files::slice_for(path)).collect();
                let room = self.room(place);
                if slices.len() > room {
                    self.notify(format!("Yalnızca {room} öğe eklendi, yer kalmadı."), false);
                    slices.truncate(room);
                }
                self.add(place, slices);
            }
            Ask::Path => {
                let Some(form) = &mut self.form else { return };
                let picked = match form.kind {
                    Kind::Folder => dialog(form.kind).pick_folder(),
                    kind => dialog(kind).pick_file(),
                };
                if let Some(path) = picked {
                    form.path = text(&path);
                }
            }
            Ask::Files => {
                let Some(form) = &mut self.form else { return };
                let picked = dialog(Kind::File).pick_files().unwrap_or_default();
                form.files.extend(picked.iter().map(|path| text(path)));
            }
            Ask::Excluded => {
                let dialog = rfd::FileDialog::new().set_parent(frame).add_filter("Uygulama", &["exe"]);
                if let Some(path) = dialog.pick_file() {
                    self.exclude(file_name(&text(&path)).to_string());
                }
            }
            Ask::Theme => {
                let dialog = dialog(Kind::File).add_filter("MouseTwist teması", &["toml"]);
                let Some(path) = dialog.pick_file() else { return };
                match themes::import(self.gallery.folder(), &path) {
                    Ok(id) => self.set(Setting::Theme(id)),
                    Err(error) => self.notify(format!("Bu dosya tema olarak kullanılamıyor: {error}"), false),
                }
            }
        }
    }
}

impl eframe::App for Editor {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        self.check_file();
        self.shortcuts(&context);
        let dropped = self.incoming_files(&context);
        if !self.title_bar {
            self.title_bar = true;
            dark_title_bar();
        }
        let left = Frame::new().fill(look::BASE).inner_margin(Margin { top: 20, ..Margin::same(12) });
        let left = Panel::left("pages").exact_size(184.0).resizable(false).show_separator_line(false).frame(left);
        left.show(ui, |ui| self.navigation(ui));
        let right = Frame::new().fill(look::PANEL).inner_margin(Margin { top: 20, bottom: 12, ..Margin::same(24) });
        let right = Panel::right("panel").exact_size(352.0).resizable(false).show_separator_line(false).frame(right);
        right.show(ui, |ui| {
            // Otherwise the panel is as wide as what is on the page.
            ui.set_width(ui.available_width());
            self.panel(ui);
        });
        let bar = Frame::new().fill(look::BASE).inner_margin(Margin { left: 4, right: 12, top: 12, bottom: 12 });
        let bottom = Panel::bottom("status").show_separator_line(false).resizable(false).frame(bar);
        bottom.show(ui, |ui| self.status(ui));
        let middle = Frame::new().fill(look::BASE).inner_margin(Margin { left: 0, right: 12, top: 12, bottom: 0 });
        egui::CentralPanel::no_frame().frame(middle).show(ui, |ui| self.preview(ui, dropped));
        self.pick_program(&context);
        self.finish_draft(&context);
        if let Some(ask) = self.ask.take() {
            self.open_dialog(ask, frame);
        }
        self.commit(!context.text_edit_focused());
        let wait = if self.form == self.written { FILE_CHECK } else { TYPING_PAUSE };
        context.request_repaint_after(wait);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.commit(true);
        self.gallery.commit();
    }
}

fn items(slice: &Slice) -> Option<&[Slice]> {
    match &slice.action {
        mousetwist_core::config::Action::Group { items } => Some(items),
        _ => None,
    }
}

fn items_mut(slice: &mut Slice) -> Option<&mut Vec<Slice>> {
    match &mut slice.action {
        mousetwist_core::config::Action::Group { items } => Some(items),
        _ => None,
    }
}

fn slice_mut(slices: &mut [Slice], place: Place) -> Option<&mut Slice> {
    let slice = slices.get_mut(place.slice)?;
    match place.item {
        None => Some(slice),
        Some(item) => items_mut(slice)?.get_mut(item),
    }
}

fn logo(context: &egui::Context) -> TextureHandle {
    let side = 64;
    let image = egui::ColorImage::from_rgba_unmultiplied([side; 2], &mark::pixels(side, Ground::Dark));
    context.load_texture("logo", image, egui::TextureOptions::LINEAR)
}

/// Windows 10 only knows the first of the two and ignores the other.
fn dark_title_bar() {
    let [red, green, blue, _] = look::BASE.to_array().map(u32::from);
    let color = red | green << 8 | blue << 16;
    let dark = BOOL::from(true);
    unsafe {
        let Ok(window) = FindWindowW(None, &HSTRING::from(TITLE)) else { return };
        let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, (&raw const color).cast(), 4);
    }
}

/// Position of the mouse, also while another program drags files.
fn cursor(context: &egui::Context) -> Pos2 {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    let corner = context.input(|input| input.viewport().inner_rect).map_or(Pos2::ZERO, |rect| rect.min);
    let scale = context.pixels_per_point();
    Pos2::new(point.x as f32 / scale - corner.x, point.y as f32 / scale - corner.y)
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn heading(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).font(look::bold(16.0)));
}

fn faint(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).small().color(look::FAINT));
}

fn field<R>(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        faint(ui, title);
        let result = content(ui);
        ui.add_space(8.0);
        result
    })
    .inner
}

/// One row that is filled from the right, so that a button keeps its place.
fn from_right(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let size = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), content);
}

fn line(ui: &mut egui::Ui, text: &mut String, hint: &'static str) {
    let edit = TextEdit::singleline(text).hint_text(hint).margin(Margin::symmetric(8, 6));
    ui.add(edit.desired_width(f32::INFINITY));
}

/// A field for several lines.
fn lines(ui: &mut egui::Ui, text: &mut String, rows: usize, code: bool) {
    let edit = TextEdit::multiline(text).desired_rows(rows).char_limit(MAX_TEXT).margin(Margin::symmetric(8, 6));
    let edit = if code { edit.code_editor() } else { edit };
    ScrollArea::vertical().max_height(180.0).show(ui, |ui| ui.add(edit.desired_width(f32::INFINITY)));
}

fn contains(names: &[String], name: &str) -> bool {
    names.iter().any(|other| other.to_lowercase() == name.to_lowercase())
}

/// A list of fixed choices. Returns a new choice.
fn choice<T: Named>(ui: &mut egui::Ui, id: &str, current: T) -> Option<T> {
    let mut chosen = None;
    let width = ui.available_width();
    ComboBox::from_id_salt(id).width(width).height(320.0).selected_text(current.title()).show_ui(ui, |ui| {
        for (value, _, title) in T::ALL {
            if ui.selectable_label(*value == current, *title).clicked() {
                chosen = Some(*value);
            }
        }
    });
    chosen
}

/// Which tabs the outer arc shows.
fn tabs_field(ui: &mut egui::Ui, form: &mut Form, slice: &Slice) {
    let (possible, usual) = (slice.action.possible_tabs(), slice.action.usual_tabs());
    if possible.is_empty() {
        return;
    }
    field(ui, &format!("Dış yaydaki sekmeler (en fazla {MAX_TABS})"), |ui| {
        let current = form.tabs.clone().unwrap_or_else(|| usual.to_vec());
        for tab in possible {
            let mut on = current.contains(tab);
            let missing = *tab == TabName::Files && form.files.is_empty();
            let enabled = on || (current.len() < MAX_TABS && !missing);
            if widgets::toggle_if(ui, enabled, &mut on, tab.title()).changed() {
                form.toggle_tab(*tab, usual);
            }
        }
    });
}
