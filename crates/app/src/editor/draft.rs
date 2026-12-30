//! Asks for the one thing that a new slice needs before it is added.

use eframe::egui::{self, Key, Margin, TextEdit};
use mousetwist_core::config::{MAX_TEXT, Slice};
use mousetwist_core::edit::Place;

use super::form::{Form, Kind};
use super::look;

pub struct Draft {
    pub place: Place,
    form: Form,
    opened: bool,
}

pub enum Outcome {
    Add(Slice),
    Closed,
}

impl Draft {
    /// `None` for kinds that are chosen instead of written.
    pub fn new(kind: Kind, place: Place) -> Option<Self> {
        let form = Form { window: true, ..Form::empty(kind) };
        matches!(kind, Kind::Url | Kind::Text | Kind::Command).then_some(Self { place, form, opened: false })
    }

    pub fn show(&mut self, context: &egui::Context) -> Option<Outcome> {
        let mut outcome = None;
        let one_line = self.form.kind == Kind::Url;
        let enter = one_line && context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Enter));
        let modal = look::modal("draft").show(context, |ui| {
            ui.set_width(380.0);
            let (title, question, hint, note) = match self.form.kind {
                Kind::Url => ("Web sitesi ekle", "Sitenin adresi", "youtube.com", "Varsayılan tarayıcında açılır."),
                Kind::Text => (
                    "Hazır metin ekle",
                    "Yazılacak metin",
                    "Merhaba,",
                    "Dilimi seçince kullandığın pencereye yazılır. Ayar dosyasında açık durur, şifre yazma.",
                ),
                _ => ("Komut ekle", "PowerShell komutu", "ipconfig", "Sonucu bir pencerede gösterilir."),
            };
            super::heading(ui, title);
            super::faint(ui, question);
            let text = match self.form.kind {
                Kind::Url => &mut self.form.url,
                Kind::Text => &mut self.form.text,
                _ => &mut self.form.command,
            };
            let edit = if one_line { TextEdit::singleline(text) } else { TextEdit::multiline(text).desired_rows(4) };
            let edit = edit.hint_text(hint).char_limit(MAX_TEXT).margin(Margin::symmetric(8, 6));
            let edit = ui.add(edit.desired_width(f32::INFINITY));
            if !std::mem::replace(&mut self.opened, true) {
                edit.request_focus();
            }
            super::faint(ui, note);
            ui.add_space(6.0);
            self.form.label = self.form.suggested_label();
            let slice = self.form.slice(self.place.item.is_some());
            ui.horizontal(|ui| {
                let add = ui.add_enabled(slice.is_ok(), look::primary("Ekle")).clicked();
                if let (true, Ok(slice)) = (add || enter, slice) {
                    outcome = Some(Outcome::Add(slice));
                }
                if ui.button("Vazgeç").clicked() {
                    outcome = Some(Outcome::Closed);
                }
            });
        });
        outcome.or_else(|| modal.should_close().then_some(Outcome::Closed))
    }
}
