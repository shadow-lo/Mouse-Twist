//! The theme page: choosing, copying and changing themes.

use std::collections::HashMap;
use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use eframe::egui::{
    self, Button, Color32, ComboBox, Rect, RichText, Sense, Slider, Stroke, TextEdit, TextureHandle, TextureId, Vec2,
};
use mousetwist_core::config::{Action, Slice};
use mousetwist_core::geometry::EDGE;
use mousetwist_core::machine::Scene;
use mousetwist_core::motion::Pose;
use mousetwist_core::theme::{
    CORNER, Color, FONT_SIZE, GAP, HOVER_MS, HOVER_SCALE, HUB, MAX_COLORS, MAX_NAME, OPEN_MS, Shadow, TWIST, Theme,
    WEIGHT,
};

use super::{choice, faint, field, heading, look, widgets};
use crate::painter::{self, Painter};
use crate::themes::{self, Library};

/// What the window has to do after a click on this page.
pub enum Request {
    Choose(String),
    /// Shows the opening of the wheel once more.
    Play,
    Import,
    OpenFolder,
    Animations(bool),
    Delete(PathBuf),
    Failed(String),
}

pub struct Gallery {
    folder: PathBuf,
    library: Library,
    id: String,
    /// File of the chosen theme if it can be changed.
    path: Option<PathBuf>,
    text: String,
    theme: Theme,
    /// The theme as it is in the file.
    written: Theme,
    undo: Vec<String>,
    samples: Samples,
    /// Why the chosen theme cannot be shown.
    error: Option<String>,
    /// Read when the list of fonts is first opened.
    fonts: Option<Vec<String>>,
}

impl Gallery {
    pub fn open(folder: PathBuf, id: &str) -> Self {
        let mut gallery = Self {
            folder,
            library: Library::default(),
            id: String::new(),
            path: None,
            text: String::new(),
            theme: Theme::default(),
            written: Theme::default(),
            undo: Vec::new(),
            samples: Samples::default(),
            error: None,
            fonts: None,
        };
        gallery.choose(id);
        gallery
    }

    pub fn folder(&self) -> &PathBuf {
        &self.folder
    }

    /// The chosen theme with all changes, also those that are not written yet.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Shows another theme. True if it was not shown already.
    pub fn choose(&mut self, id: &str) -> bool {
        if self.id == id {
            return false;
        }
        self.commit();
        self.id = id.into();
        self.undo.clear();
        self.read();
        true
    }

    /// Reads all files again, because other programs may have changed them.
    pub fn refresh(&mut self) {
        let same = themes::text(&self.folder, &self.id).is_ok_and(|text| text == self.text);
        if !same && self.theme == self.written {
            self.undo.clear();
            self.read();
        } else {
            self.library = Library::read(&self.folder);
        }
    }

    fn read(&mut self) {
        self.library = Library::read(&self.folder);
        self.path = self.library.find(&self.id).and_then(|entry| entry.path.clone());
        self.text = themes::text(&self.folder, &self.id).unwrap_or_default();
        match themes::load(&self.folder, &self.id) {
            Ok(theme) => (self.theme, self.error) = (theme, None),
            Err(error) => self.error = Some(error),
        }
        self.written = self.theme.clone();
    }

    /// Writes the changes if they are valid.
    pub fn commit(&mut self) -> Option<Request> {
        if self.theme == self.written || self.theme.check().is_err() {
            return None;
        }
        let path = self.path.clone()?;
        let result = self.theme.write_into(&self.text).and_then(|text| {
            fs::write(&path, &text).map_err(|error| error.to_string())?;
            Ok(text)
        });
        match result {
            Ok(text) => {
                self.undo.push(std::mem::replace(&mut self.text, text));
                self.written = self.theme.clone();
                self.library = Library::read(&self.folder);
                None
            }
            Err(error) => {
                self.theme = self.written.clone();
                Some(Request::Failed(format!("Tema kaydedilemedi: {error}")))
            }
        }
    }

    pub fn undo(&mut self) -> Result<(), String> {
        self.commit();
        if let (Some(path), Some(text)) = (&self.path, self.undo.last()) {
            fs::write(path, text).map_err(|error| error.to_string())?;
            self.undo.pop();
            self.read();
        }
        Ok(())
    }

    pub fn show(&mut self, ui: &mut egui::Ui, animations: bool) -> Option<Request> {
        let mut request = None;
        heading(ui, "Tema");
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.columns(3, |columns| {
            for (index, entry) in self.library.entries.iter().enumerate() {
                let chosen = entry.id.eq_ignore_ascii_case(&self.id);
                let theme = if chosen { &self.theme } else { &entry.theme };
                let picture = self.samples.picture(columns[0].ctx(), &entry.id, theme);
                if card(&mut columns[index % 3], &theme.name, picture, chosen) && !chosen {
                    request = Some(Request::Choose(entry.id.clone()));
                }
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(look::DANGER, format!("Seçili tema kullanılamıyor. {error}"));
        }
        for (file, error) in &self.library.broken {
            ui.label(RichText::new(format!("{file}: {error}")).small().color(look::DANGER));
        }
        ui.horizontal(|ui| {
            if ui.button("Kopyasını çıkar").clicked() {
                request = Some(match themes::duplicate(&self.folder, &self.id) {
                    Ok(id) => Request::Choose(id),
                    Err(error) => Request::Failed(format!("Kopyalanamadı: {error}")),
                });
            }
            if ui.button("İçe aktar…").clicked() {
                request = Some(Request::Import);
            }
            if ui.button("Klasör").on_hover_text("Tema dosyalarının klasörünü açar").clicked() {
                request = Some(Request::OpenFolder);
            }
        });
        ui.add_space(4.0);
        let mut on = animations;
        if widgets::toggle(ui, &mut on, "Animasyonlar").changed() {
            request = Some(Request::Animations(on));
        }
        if ui.add_enabled(animations, Button::new("Açılışı oynat")).clicked() {
            request = Some(Request::Play);
        }
        ui.add_space(12.0);
        let Some(path) = self.path.clone() else {
            faint(ui, "Hazır temalar değişmez. Renkleri ve biçimi değiştirmek için kopyasını çıkar.");
            return request;
        };
        self.form(ui);
        ui.add_space(8.0);
        let delete = Button::new(RichText::new("Temayı sil").color(look::DANGER));
        if ui.add(delete).on_hover_text("Dosyayı geri dönüşüm kutusuna taşır").clicked() {
            request = Some(Request::Delete(path));
        }
        // A slider or colour that is still being moved is not written yet.
        let busy = ui.input(|input| input.pointer.any_down()) || ui.ctx().text_edit_focused();
        if !busy && let Some(failed) = self.commit() {
            request = Some(failed);
        }
        request
    }

    fn form(&mut self, ui: &mut egui::Ui) {
        let Theme { name, shape, font, colors, effects, animation } = &mut self.theme;
        field(ui, "Temanın adı", |ui| {
            let edit = TextEdit::singleline(name).char_limit(MAX_NAME).margin(egui::Margin::symmetric(8, 6));
            ui.add(edit.desired_width(f32::INFINITY));
        });

        heading(ui, "Renkler");
        faint(ui, "Dilimler (çark boyunca gidip geri döner)");
        ui.horizontal(|ui| {
            for (index, color) in colors.slices.iter_mut().enumerate() {
                picker(ui, color, &format!("Dilim rengi {}", index + 1));
            }
            let count = colors.slices.len();
            if ui.add_enabled(count < MAX_COLORS, Button::new("+")).on_hover_text("Renk ekle").clicked() {
                colors.slices.push(colors.slices[count - 1]);
            }
            if ui.add_enabled(count > 1, Button::new("−")).on_hover_text("Son rengi çıkar").clicked() {
                colors.slices.pop();
            }
        });
        for (color, title) in [
            (&mut colors.text, "Yazı"),
            (&mut colors.hub, "Merkez"),
            (&mut colors.hub_text, "Merkez yazısı"),
            (&mut colors.hover, "Seçilen dilim"),
            (&mut colors.hover_text, "Seçilen yazı"),
        ] {
            ui.horizontal(|ui| {
                picker(ui, color, title);
                ui.label(title);
            });
        }
        // If switched off, these follow the colour behind them or disappear.
        for (color, title, usual) in [
            (&mut colors.icon, "Simge", colors.text),
            (&mut colors.hub_detail, "Merkez alt yazısı", colors.hub_text),
            (&mut colors.hover_icon, "Seçilen simge", colors.hover_text),
            (&mut colors.hover_frame, "Seçilenin çerçevesi", colors.hover_text),
            (&mut colors.line, "Kenar çizgisi", colors.text),
            (&mut colors.shade, "Gölgede kalan kenar", Color::solid(0)),
            (&mut colors.glow, "Işık alan kenar", Color::solid(0xFFFFFF)),
        ] {
            optional(ui, color, title, usual);
        }

        ui.add_space(8.0);
        heading(ui, "Biçim");
        slider(ui, "Kıvrım", &mut shape.twist, TWIST, 1.0, "°");
        slider(ui, "Dilim arası", &mut shape.gap, GAP, 0.5, "");
        if shape.twist == 0.0 {
            slider(ui, "Köşe yuvarlaklığı", &mut shape.corner, CORNER, 0.5, "");
        }
        slider(ui, "Merkez", &mut shape.hub, HUB, 0.5, "");

        ui.add_space(8.0);
        heading(ui, "Yazı tipi");
        let width = ui.available_width();
        ComboBox::from_id_salt("font").width(width).height(320.0).selected_text(font.family.as_str()).show_ui(
            ui,
            |ui| {
                let fonts = self.fonts.get_or_insert_with(|| painter::font_families().unwrap_or_default());
                for family in fonts {
                    if ui.selectable_label(*family == font.family, family.as_str()).clicked() {
                        font.family.clone_from(family);
                    }
                }
            },
        );
        slider(ui, "Boyut", &mut font.size, FONT_SIZE, 0.5, "");
        slider(ui, "Kalınlık", &mut font.weight, WEIGHT, 100.0, "");

        ui.add_space(8.0);
        heading(ui, "Efektler");
        field(ui, "Gölge", |ui| {
            if let Some(shadow) = choice(ui, "shadow", effects.shadow) {
                effects.shadow = shadow;
                colors.shadow = colors.shadow.or(Some(Color { rgb: 0, alpha: 0x80 }));
            }
        });
        if let (true, Some(shadow)) = (effects.shadow != Shadow::None, &mut colors.shadow) {
            ui.horizontal(|ui| {
                picker(ui, shadow, "Gölge rengi");
                ui.label("Gölge rengi");
            });
        }
        field(ui, "Kenar süsü", |ui| {
            if let Some(rim) = choice(ui, "rim", effects.rim) {
                effects.rim = rim;
            }
        });
        widgets::toggle(ui, &mut effects.blur, "Buzlu cam")
            .on_hover_text("Yarı saydam dilimlerin arkasını bulanık gösterir. Dilim rengini saydam yap.");
        slider(ui, "Seçilenin büyümesi", &mut effects.hover_scale, HOVER_SCALE, 0.01, "");

        ui.add_space(8.0);
        heading(ui, "Animasyon");
        field(ui, "Açılış", |ui| {
            if let Some(open) = choice(ui, "opening", animation.open) {
                animation.open = open;
            }
        });
        slider(ui, "Açılış süresi", &mut animation.open_ms, OPEN_MS, 10.0, " ms");
        slider(ui, "Seçim süresi", &mut animation.hover_ms, HOVER_MS, 10.0, " ms");
        if let Err(error) = self.theme.check() {
            ui.colored_label(look::DANGER, error);
        }
    }
}

/// Small pictures of the themes, drawn like the wheel itself.
#[derive(Default)]
struct Samples {
    painter: Option<Painter>,
    pictures: HashMap<String, (Theme, u32, TextureHandle)>,
}

const SAMPLE: f32 = 88.0;

impl Samples {
    fn picture(&mut self, context: &egui::Context, id: &str, theme: &Theme) -> Option<TextureId> {
        // The ring without the room for the outer arc.
        let scale = SAMPLE * context.pixels_per_point() / (2.0 * EDGE + 16.0);
        let side = painter::side(scale);
        if let Some((_, _, picture)) = self.pictures.get(id).filter(|(old, size, _)| old == theme && *size == side) {
            return Some(picture.id());
        }
        let slices = ["folder", "play", "app", "browser", "text", "camera"]
            .map(|icon| Slice { icon: Some(icon.into()), ..Slice::new("", Action::Group { items: Vec::new() }) });
        let scene = Scene::default();
        match &mut self.painter {
            Some(painter) => painter.load(theme, &slices).ok()?,
            None => self.painter = Some(Painter::new(None, theme, &slices).ok()?),
        }
        let pose = Pose::settled(&scene, slices.len());
        let picture = self.painter.as_mut()?.picture(&scene, &pose, scale).ok()?;
        let picture = look::texture(context, "theme", &picture);
        let shown = picture.id();
        self.pictures.insert(id.into(), (theme.clone(), side, picture));
        Some(shown)
    }
}

/// A theme in the list: a small wheel and the name.
fn card(ui: &mut egui::Ui, name: &str, picture: Option<TextureId>, chosen: bool) -> bool {
    let (area, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 124.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, name));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let over = response.hovered() || response.has_focus();
    let line = match (chosen, over) {
        (true, _) => Stroke::new(2.0, look::ACCENT),
        (_, true) => Stroke::new(1.0, look::EDGE),
        _ => Stroke::new(1.0, look::LINE),
    };
    ui.painter().rect(area, look::CORNER, look::STAGE, line, egui::StrokeKind::Inside);
    if let Some(picture) = picture {
        let place = Rect::from_center_size(area.center_top() + Vec2::new(0.0, 50.0), Vec2::splat(SAMPLE));
        let part = (2.0 * EDGE + 16.0) / painter::side(1.0) as f32;
        let part = Rect::from_center_size(egui::pos2(0.5, 0.5), Vec2::splat(part));
        ui.painter().image(picture, place, part, Color32::WHITE);
    }
    let font = if chosen { look::bold(13.0) } else { egui::FontId::proportional(13.0) };
    let mut job = egui::text::LayoutJob::simple_singleline(name.into(), font, look::INK);
    job.wrap = egui::text::TextWrapping::truncate_at_width(area.width() - 12.0);
    let name = ui.painter().layout_job(job);
    let corner = egui::pos2(area.center().x - name.size().x / 2.0, area.bottom() - 26.0);
    ui.painter().galley(corner, name, look::INK);
    response.clicked()
}

fn picker(ui: &mut egui::Ui, color: &mut Color, title: &str) {
    let mut channels = [(color.rgb >> 16) as u8, (color.rgb >> 8) as u8, color.rgb as u8, color.alpha];
    let button = ui.color_edit_button_srgba_unmultiplied(&mut channels);
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    // Dark colours would be lost on the dark page.
    let line = Stroke::new(1.0, if button.hovered() { look::INK } else { look::EDGE });
    ui.painter().rect_stroke(button.rect, 6.0, line, egui::StrokeKind::Outside);
    let [red, green, blue, alpha] = channels;
    let new = Color { rgb: u32::from_be_bytes([0, red, green, blue]), alpha };
    // Going through the picker may round, so only real changes are taken over.
    if button.changed() && new != *color {
        *color = new;
    }
}

fn optional(ui: &mut egui::Ui, color: &mut Option<Color>, title: &str, usual: Color) {
    ui.horizontal(|ui| {
        let mut on = color.is_some();
        if let Some(color) = color {
            picker(ui, color, title);
        }
        if widgets::toggle(ui, &mut on, title).changed() {
            *color = on.then_some(usual);
        }
    });
}

fn slider<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    title: &str,
    value: &mut T,
    range: RangeInclusive<T>,
    step: f64,
    unit: &str,
) {
    faint(ui, title);
    ui.spacing_mut().slider_width = 200.0;
    let slider = ui.add(Slider::new(value, range).step_by(step).max_decimals(2).suffix(unit));
    slider.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, title));
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_copy_can_be_changed_and_undone() {
        let folder = Temp(std::env::temp_dir().join(format!("mousetwist-gallery-{}", std::process::id())));
        let mut gallery = Gallery::open(folder.0.clone(), "twist");
        // Built-in themes stay as they are.
        gallery.theme.shape.gap = 9.0;
        assert!(gallery.commit().is_none() && !gallery.can_undo());

        let id = themes::duplicate(&folder.0, "twist").unwrap();
        assert!(gallery.choose(&id));
        assert_eq!(gallery.theme().shape.gap, 0.0);
        let before = gallery.text.clone();
        gallery.theme.shape.gap = 5.0;
        assert!(gallery.commit().is_none() && gallery.can_undo());
        assert_eq!(themes::load(&folder.0, &id).unwrap().shape.gap, 5.0);
        gallery.theme.name.clear();
        gallery.commit();
        assert_eq!(themes::load(&folder.0, &id).unwrap().name, "Twist kopyası");
        gallery.theme.name = "Benim".into();
        gallery.commit();
        gallery.undo().unwrap();
        gallery.undo().unwrap();
        assert_eq!(themes::text(&folder.0, &id).unwrap(), before);
        assert!(!gallery.can_undo() && gallery.theme().shape.gap == 0.0);

        // Changes from outside are taken over.
        fs::write(folder.0.join(format!("{id}.toml")), before.replace("gap = 0", "gap = 7")).unwrap();
        gallery.refresh();
        assert_eq!(gallery.theme().shape.gap, 7.0);
        fs::remove_file(folder.0.join(format!("{id}.toml"))).unwrap();
        gallery.refresh();
        assert!(gallery.error.is_some() && gallery.path.is_none());
    }
}
