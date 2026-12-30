//! Colours, fonts and icons of the settings window.

use std::cell::RefCell;
use std::collections::HashMap;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Image, Margin, Pos2, Rect, Stroke,
    TextStyle, TextureHandle, TextureOptions, Vec2, load::SizedTexture,
};
use mousetwist_core::config::Slice;
use mousetwist_core::icons;

use crate::logos;
use crate::painter::{Painter, Picture};

/// Behind everything.
pub const BASE: Color32 = Color32::from_rgb(0x0E, 0x0E, 0x10);
pub const PANEL: Color32 = Color32::from_rgb(0x16, 0x16, 0x18);
pub const FIELD: Color32 = Color32::from_rgb(0x20, 0x20, 0x23);
pub const HOVER: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2F);
/// Behind the wheel. Light enough for a wheel that is completely black.
pub const STAGE: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2E);
pub const LINE: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x30);
/// Lines that must be seen, such as those of an empty switch.
pub const EDGE: Color32 = Color32::from_rgb(0x55, 0x55, 0x5C);
pub const INK: Color32 = Color32::from_rgb(0xED, 0xED, 0xEF);
pub const SOFT: Color32 = Color32::from_rgb(0xB9, 0xB9, 0xC0);
pub const FAINT: Color32 = Color32::from_rgb(0x92, 0x92, 0x9B);
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x45);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x7B, 0x72);

pub const CORNER: f32 = 8.0;
pub const STAGE_CORNER: f32 = 14.0;

pub const BOLD: &str = "bold";

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// The button for the most important thing on a page.
pub fn primary(title: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(title).font(bold(14.0)).color(BASE)).fill(INK)
}

/// A small window in front of everything else.
pub fn modal(name: &str) -> egui::Modal {
    let frame = egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, HOVER)).corner_radius(14).inner_margin(20);
    egui::Modal::new(egui::Id::unique(name)).frame(frame)
}

pub fn apply(context: &egui::Context) {
    context.set_fonts(fonts());
    context.set_theme(egui::Theme::Dark);
    context.all_styles_mut(|style| {
        for (text, size) in
            [(TextStyle::Body, 14.0), (TextStyle::Button, 14.0), (TextStyle::Small, 12.5), (TextStyle::Heading, 20.0)]
        {
            style.text_styles.insert(text, FontId::proportional(size));
        }
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.menu_margin = Margin::same(6);
        // Otherwise the scroll bar covers the edge of the fields.
        style.spacing.scroll.floating_allocated_width = 10.0;
        let visuals = &mut style.visuals;
        visuals.panel_fill = PANEL;
        visuals.window_fill = FIELD;
        visuals.window_stroke = Stroke::new(1.0, HOVER);
        visuals.menu_corner_radius = CornerRadius::same(10);
        visuals.extreme_bg_color = FIELD;
        visuals.text_edit_bg_color = Some(FIELD);
        visuals.weak_text_color = Some(FAINT);
        visuals.error_fg_color = DANGER;
        visuals.hyperlink_color = SOFT;
        visuals.selection.bg_fill = Color32::from_rgb(0x45, 0x45, 0x4C);
        visuals.selection.stroke = Stroke::new(1.0, INK);
        visuals.text_cursor.stroke = Stroke::new(1.5, ACCENT);
        visuals.slider_trailing_fill = true;
        let widgets = &mut visuals.widgets;
        for (widget, fill, line) in [
            (&mut widgets.noninteractive, PANEL, LINE),
            (&mut widgets.inactive, FIELD, LINE),
            (&mut widgets.hovered, HOVER, EDGE),
            (&mut widgets.active, LINE, EDGE),
            (&mut widgets.open, HOVER, EDGE),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, line);
            widget.fg_stroke = Stroke::new(1.5, INK);
            widget.corner_radius = CornerRadius::same(CORNER as u8);
            widget.expansion = 0.0;
        }
    });
}

/// Segoe UI as in the wheel. The built-in fonts fill in if it is missing.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let usual = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(FontFamily::Name(BOLD.into()), usual);
    let folder = std::env::var_os("windir").unwrap_or_else(|| "C:\\Windows".into());
    for (family, file) in [(FontFamily::Proportional, "segoeui.ttf"), (FontFamily::Name(BOLD.into()), "seguisb.ttf")] {
        if let Ok(data) = std::fs::read(std::path::Path::new(&folder).join("Fonts").join(file)) {
            fonts.font_data.insert(file.into(), FontData::from_owned(data).into());
            fonts.families.entry(family).or_default().insert(0, file.into());
        }
    }
    // Has the symbols that the others lack.
    if let Ok(data) = std::fs::read(std::path::Path::new(&folder).join("Fonts\\seguisym.ttf")) {
        fonts.font_data.insert("symbols".into(), FontData::from_owned(data).into());
        fonts.families.entry(FontFamily::Proportional).or_default().push("symbols".into());
    }
    fonts
}

pub fn texture(context: &egui::Context, name: &str, picture: &Picture) -> TextureHandle {
    let image = egui::ColorImage::from_rgba_premultiplied([picture.side; 2], &picture.pixels);
    context.load_texture(name, image, TextureOptions::LINEAR)
}

const COLUMNS: usize = 6;
const ICON: f32 = 20.0;

/// All icons in one texture, drawn white so that they can be tinted.
#[derive(Default)]
pub struct Icons {
    sheet: Option<(u32, TextureHandle)>,
    /// By the path of the program.
    logos: RefCell<HashMap<String, TextureHandle>>,
}

impl Icons {
    /// Draws the icons again if the screen scale has changed.
    pub fn update(&mut self, context: &egui::Context, painter: &Painter) {
        let cell = (ICON * context.pixels_per_point()).round() as u32;
        if self.sheet.as_ref().is_some_and(|(size, _)| *size == cell) {
            return;
        }
        let paths: Vec<_> = icons::all().iter().map(|(_, path)| *path).collect();
        if let Ok(picture) = painter.icon_sheet(&paths, COLUMNS, cell, 0xFFFFFF) {
            self.sheet = Some((cell, texture(context, "icons", &picture)));
        }
    }

    /// What the slice shows in the wheel.
    pub fn of(&self, context: &egui::Context, slice: &Slice) -> Image<'static> {
        slice.logo().and_then(|path| self.logo(context, path)).unwrap_or_else(|| self.image(slice.icon()))
    }

    fn logo(&self, context: &egui::Context, path: &str) -> Option<Image<'static>> {
        let mut logos = self.logos.borrow_mut();
        if !logos.contains_key(path) {
            let logo = logos::get(path)?;
            let mut pixels = logo.pixels.clone();
            pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
            logos.insert(path.into(), texture(context, "logo", &Picture { side: logo.side, pixels }));
        }
        Some(Image::from_texture(SizedTexture::new(logos[path].id(), Vec2::splat(ICON))))
    }

    /// The icon with this SVG path.
    pub fn image(&self, path: &str) -> Image<'static> {
        let Some((_, sheet)) = &self.sheet else {
            return Image::from_texture(SizedTexture::new(egui::TextureId::default(), Vec2::splat(ICON)))
                .tint(Color32::TRANSPARENT);
        };
        let index = icons::all().iter().position(|(_, known)| *known == path).unwrap_or_default();
        let side = 1.0 / COLUMNS as f32;
        let corner = Pos2::new((index % COLUMNS) as f32 * side, (index / COLUMNS) as f32 * side);
        Image::from_texture(SizedTexture::new(sheet.id(), Vec2::splat(ICON)))
            .uv(Rect::from_min_size(corner, Vec2::splat(side)))
            .tint(INK)
    }
}
