//! Controls of the settings window that egui does not have in this form.

use eframe::egui::{
    self, Color32, CursorIcon, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Vec2, WidgetInfo, pos2,
};
use mousetwist_core::config::Button as MouseButton;

use super::look;

/// Fades a colour in while the mouse is over something.
fn blend(ui: &egui::Ui, response: &Response, from: Color32, to: Color32) -> Color32 {
    let over = response.hovered() || response.has_focus();
    from.lerp_to_gamma(to, ui.ctx().animate_bool_with_time(response.id, over, 0.12))
}

/// A row that can be clicked. Returns it with its area and fill already drawn.
pub fn row(ui: &mut egui::Ui, height: f32, fill: Color32, enabled: bool) -> (Rect, Response) {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), sense);
    let fill = if enabled { blend(ui, &response, fill, look::HOVER) } else { fill };
    ui.painter().rect_filled(rect, look::CORNER, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, look::CORNER, Stroke::new(1.0, look::ACCENT), StrokeKind::Inside);
    }
    let response = if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response };
    (rect, response)
}

/// Text that starts at `left` and is centred on `y`. Too long text is cut.
pub fn text(ui: &egui::Ui, left: f32, y: f32, right: f32, text: &str, font: egui::FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(right - left);
    let text = ui.painter().layout_job(job);
    ui.painter().galley(pos2(left, y - text.size().y / 2.0), text, color);
}

/// One of several choices, with an explanation below its name.
pub fn option(ui: &mut egui::Ui, chosen: bool, title: &str, about: &str) -> Response {
    const LEFT: f32 = 40.0;
    let width = ui.available_width() - LEFT - 12.0;
    let small = egui::FontId::proportional(12.5);
    let about = (!about.is_empty()).then(|| ui.painter().layout(about.into(), small, look::FAINT, width));
    let height = 40.0 + about.as_ref().map_or(0.0, |about| about.size().y + 4.0);
    let (rect, response) = row(ui, height, if chosen { look::FIELD } else { Color32::TRANSPARENT }, true);
    let dot = pos2(rect.left() + 20.0, rect.top() + 20.0);
    if chosen {
        ui.painter().circle_filled(dot, 8.0, look::ACCENT);
        ui.painter().circle_filled(dot, 3.0, look::PANEL);
    } else {
        ui.painter().circle_stroke(dot, 7.5, Stroke::new(1.5, look::EDGE));
    }
    let left = rect.left() + LEFT;
    text(ui, left, dot.y, rect.right() - 12.0, title, look::bold(14.0), look::INK);
    if let Some(about) = about {
        ui.painter().galley(pos2(left, rect.top() + 32.0), about, look::FAINT);
    }
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, title));
    response
}

/// A setting that is on or off, with a switch at the right.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, title: &str) -> Response {
    toggle_if(ui, true, on, title)
}

pub fn toggle_if(ui: &mut egui::Ui, enabled: bool, on: &mut bool, title: &str) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), sense);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let part = ui.ctx().animate_bool_with_time(response.id.with("on"), *on, 0.12);
    let track = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), Vec2::new(36.0, 20.0));
    let off = blend(ui, &response, look::HOVER, look::EDGE);
    let (track_fill, ink) =
        if enabled { (off.lerp_to_gamma(look::ACCENT, part), look::INK) } else { (look::FIELD, look::EDGE) };
    ui.painter().rect_filled(track, 10.0, track_fill);
    let knob = pos2(egui::lerp(track.left() + 10.0..=track.right() - 10.0, part), track.center().y);
    ui.painter().circle_filled(knob, 7.0, ink);
    if response.has_focus() {
        ui.painter().rect_stroke(track.expand(2.0), 12.0, Stroke::new(1.0, look::INK), StrokeKind::Outside);
    }
    let font = egui::FontId::proportional(14.0);
    text(
        ui,
        rect.left(),
        rect.center().y,
        track.left() - 8.0,
        title,
        font,
        if enabled { look::INK } else { look::EDGE },
    );
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, *on, title));
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// A mouse seen from above. The button that opens the wheel is lit.
pub fn mouse(ui: &mut egui::Ui, chosen: MouseButton) {
    let (area, _) = ui.allocate_exact_size(Vec2::new(104.0, 148.0), Sense::hover());
    let body = Rect::from_center_size(area.center() + Vec2::new(4.0, 0.0), Vec2::new(84.0, 140.0));
    let painter = ui.painter();
    let line = Stroke::new(1.5, look::EDGE);
    let light = |button| if button == chosen { look::ACCENT } else { look::EDGE };
    // Behind the body, so that only their outer half shows.
    for (button, top) in [(MouseButton::X2, 50.0), (MouseButton::X1, 80.0)] {
        let side = Rect::from_min_size(body.left_top() + Vec2::new(-5.0, top), Vec2::new(12.0, 26.0));
        painter.rect_filled(side, 4.0, light(button));
    }
    painter.rect(body, 40.0, look::FIELD, line, StrokeKind::Inside);
    let middle = body.center().x;
    let split = body.top() + 60.0;
    painter.line_segment([Pos2::new(middle, body.top() + 1.0), Pos2::new(middle, split)], line);
    painter.line_segment([Pos2::new(body.left() + 1.0, split), Pos2::new(body.right() - 1.0, split)], line);
    let wheel = Rect::from_center_size(Pos2::new(middle, body.top() + 32.0), Vec2::new(12.0, 28.0));
    painter.rect_filled(wheel.expand(4.0), 10.0, look::FIELD);
    painter.rect_filled(wheel, 6.0, light(MouseButton::Middle));
}
