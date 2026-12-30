//! A list of the installed programs to choose from.

use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{
    self, ColorImage, Key, Pos2, Rect, ScrollArea, Sense, TextEdit, TextStyle, TextWrapMode, TextureHandle,
    TextureOptions, Vec2, WidgetText,
};
use mousetwist_core::config::{Action, Slice};
use mousetwist_core::edit::Place;

use super::{files, look};
use crate::installed::{self, Program};
use crate::launch::with_com;

const ROW: f32 = 36.0;
const ICON: f32 = 24.0;

/// Where the chosen program goes.
#[derive(Clone, Copy)]
pub enum Goal {
    /// A new slice.
    New(Place),
    /// The slice that is being edited.
    Path,
}

pub enum Outcome {
    Chosen(Slice),
    /// Choose a file in a dialog instead.
    File,
    Closed,
}

struct Entry {
    name: String,
    action: Action,
    icon: Option<TextureHandle>,
}

enum News {
    Programs(Vec<(String, Action)>),
    Icon(usize, ColorImage),
    Failed(String),
}

pub struct Picker {
    pub goal: Goal,
    news: Receiver<News>,
    entries: Option<Vec<Entry>>,
    error: Option<String>,
    search: String,
    /// Row that Enter chooses, among those that match.
    current: usize,
    opened: bool,
}

impl Picker {
    /// Reads the programs in the background; that takes a moment.
    pub fn open(context: &egui::Context, goal: Goal) -> Self {
        let (sender, news) = channel();
        let context = context.clone();
        let side = (ICON * context.pixels_per_point()).round() as usize;
        std::thread::spawn(move || {
            // Sending fails once the list is closed; the rest is not needed then.
            let send = |news| {
                let sent = sender.send(news).is_ok();
                context.request_repaint();
                sent
            };
            with_com(|| match installed::programs() {
                Ok(programs) => {
                    let action = |program: &Program| Action::App {
                        path: program.path.clone(),
                        args: program.args.clone(),
                        files: Vec::new(),
                    };
                    let list = programs.iter().map(|program| (program.name.clone(), action(program))).collect();
                    let mut open = send(News::Programs(list));
                    for (index, program) in programs.iter().enumerate() {
                        if !open {
                            break;
                        }
                        if let Ok(pixels) = program.icon(side) {
                            open = send(News::Icon(index, ColorImage::from_rgba_premultiplied([side; 2], &pixels)));
                        }
                    }
                }
                Err(error) => {
                    send(News::Failed(error.message()));
                }
            });
        });
        Self { goal, news, entries: None, error: None, search: String::new(), current: 0, opened: false }
    }

    fn read(&mut self, context: &egui::Context) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Programs(list) => {
                    let entry = |(name, action)| Entry { name, action, icon: None };
                    self.entries = Some(list.into_iter().map(entry).collect());
                }
                News::Icon(index, image) => {
                    if let Some(entry) = self.entries.as_mut().and_then(|entries| entries.get_mut(index)) {
                        entry.icon = Some(context.load_texture("program", image, TextureOptions::LINEAR));
                    }
                }
                News::Failed(error) => self.error = Some(error),
            }
        }
    }

    pub fn show(&mut self, context: &egui::Context) -> Option<Outcome> {
        self.read(context);
        let mut outcome = None;
        // Taken before the search field sees them.
        let pressed = |key| context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
        let (up, down, enter) = (pressed(Key::ArrowUp), pressed(Key::ArrowDown), pressed(Key::Enter));
        let modal = look::modal("programs").show(context, |ui| {
            ui.set_width(420.0);
            super::heading(ui, "Uygulama seç");
            let search = TextEdit::singleline(&mut self.search).hint_text("Ara").margin(egui::Margin::symmetric(8, 6));
            let search = ui.add(search.desired_width(f32::INFINITY));
            if !std::mem::replace(&mut self.opened, true) {
                search.request_focus();
            }
            if search.changed() {
                self.current = 0;
            }
            let entries = self.entries.as_deref().unwrap_or_default();
            let found: Vec<&Entry> =
                entries.iter().filter(|entry| installed::matches(&entry.name, &self.search)).collect();
            let last = found.len().saturating_sub(1);
            if up {
                self.current = self.current.saturating_sub(1);
            }
            if down {
                self.current += 1;
            }
            self.current = self.current.min(last);
            // The rest of the window is for the title, the search field and the buttons.
            let height = (ui.ctx().content_rect().height() - 180.0).clamp(3.0 * ROW, 10.0 * ROW);
            ui.allocate_ui(Vec2::new(ui.available_width(), height), |ui| {
                ui.set_min_height(height);
                if let Some(error) = &self.error {
                    ui.colored_label(look::DANGER, format!("Uygulamalar okunamadı: {error}"));
                } else if self.entries.is_none() {
                    super::faint(ui, "Uygulamalar okunuyor…");
                } else if found.is_empty() {
                    super::faint(ui, "Bulunamadı. Başka bir kelime dene ya da dosyadan seç.");
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut list = ScrollArea::vertical().auto_shrink(false).id_salt("programs");
                if up || down {
                    // Keeps the row in the middle while the keys move it.
                    list = list.vertical_scroll_offset((self.current as f32 - 4.0).max(0.0) * ROW);
                } else if search.changed() {
                    list = list.vertical_scroll_offset(0.0);
                }
                list.show_rows(ui, ROW, found.len(), |ui, rows| {
                    for index in rows {
                        if row(ui, found[index], index == self.current).clicked() {
                            outcome = Some(choose(found[index]));
                        }
                    }
                });
            });
            if enter && let Some(entry) = found.get(self.current) {
                outcome = Some(choose(entry));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Dosyadan seç…").clicked() {
                    outcome = Some(Outcome::File);
                }
                if ui.button("Vazgeç").clicked() {
                    outcome = Some(Outcome::Closed);
                }
            });
        });
        outcome.or_else(|| modal.should_close().then_some(Outcome::Closed))
    }
}

fn choose(entry: &Entry) -> Outcome {
    Outcome::Chosen(Slice::new(files::label(&entry.name), entry.action.clone()))
}

fn row(ui: &mut egui::Ui, entry: &Entry, current: bool) -> egui::Response {
    let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
    if current || row.hovered() {
        let fill = if current { ui.visuals().selection.bg_fill } else { look::HOVER };
        ui.painter().rect_filled(rect, 6.0, fill);
    }
    // Painted, because a label would be a second element for screen readers.
    let inner = rect.shrink2(Vec2::new(8.0, 0.0));
    let icon = Rect::from_center_size(inner.left_center() + Vec2::new(ICON / 2.0, 0.0), Vec2::splat(ICON));
    if let Some(texture) = &entry.icon {
        egui::Image::from_texture((texture.id(), icon.size())).paint_at(ui, icon);
    }
    let left = icon.right() + 8.0;
    let name = WidgetText::from(&entry.name).into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        inner.right() - left,
        TextStyle::Body,
    );
    let corner = Pos2::new(left, inner.center().y - name.size().y / 2.0);
    ui.painter().galley(corner, name, look::INK);
    row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &entry.name));
    row
}
