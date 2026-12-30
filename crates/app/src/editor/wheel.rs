//! The live wheel in the settings window: selecting, moving and dropping.
//!
//! While something is dragged, the wheel is already shown as it will be.

use eframe::egui::{self, CursorIcon, Event, Key, Pos2, Rect, Sense, TextureHandle, Vec2};
use mousetwist_core::config::{Action, MAX_ITEMS, SLICE_COUNT, Slice};
use mousetwist_core::edit::Place;
use mousetwist_core::geometry::{EDGE, HUB, INNER, Point, REACH, Wheel};
use mousetwist_core::machine::{Scene, SceneArc, TABS_PER_PAGE};
use mousetwist_core::motion::Pose;
use mousetwist_core::theme::Theme;

use super::look;
use crate::logos;
use crate::painter::{self, Painter};

/// Room around the wheel for the shadow and the tab arc.
const MARGIN: f32 = REACH + 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Slice(usize),
    /// Number of the tab, counted over all pages.
    Tab(usize, usize),
    Nothing,
}

#[derive(Debug, PartialEq)]
pub enum Change {
    Select(Option<Place>),
    Move(Place, usize),
}

/// What to show. The last slice is the settings slice, which stays last.
pub struct Input<'a> {
    pub theme: &'a Theme,
    pub animations: bool,
    pub slices: &'a [Slice],
    pub selected: Option<Place>,
    /// Files held over the window and where.
    pub incoming: Option<(Pos2, &'a [Slice])>,
}

pub struct Output {
    pub changes: Vec<Change>,
    /// Where the incoming files would go. `None` if there is no room.
    pub target: Option<Place>,
}

#[derive(Default)]
pub struct WheelView {
    painter: Option<Painter>,
    /// Theme, slices and number of program logos that the painter has.
    loaded: Option<(Theme, Vec<Slice>, usize)>,
    pose: Pose,
    drawn: Option<(Scene, Pose, f32)>,
    texture: Option<TextureHandle>,
    dragged: Option<Place>,
    /// Group that takes the incoming files.
    open_group: Option<usize>,
    page: usize,
    last_selected: Option<Place>,
}

/// The slices in the order they are shown, and which one is raised.
struct Arrangement {
    slices: Vec<Slice>,
    active: Option<Place>,
}

impl WheelView {
    pub fn painter(&self) -> Option<&Painter> {
        self.painter.as_ref()
    }

    /// Shows the opening once more.
    pub fn play(&mut self) {
        self.pose = Pose::default();
    }

    pub fn show(&mut self, ui: &mut egui::Ui, input: &Input) -> Output {
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let zoom = (area.width().min(area.height()) / (2.0 * MARGIN)).min(1.1);
        let centre = area.center();
        let local = |point: Pos2| Point::new((point.x - centre.x) / zoom, (point.y - centre.y) / zoom);
        let wheel = input.theme.wheel(input.slices.len());

        if input.selected != self.last_selected {
            self.last_selected = input.selected;
            self.page = input.selected.and_then(|place| place.item).unwrap_or_default() / TABS_PER_PAGE;
        }
        let mut output = Output { changes: Vec::new(), target: None };
        let mut shown = Arrangement { slices: input.slices.to_vec(), active: input.selected };
        let mut pointed = None;

        if let Some((point, files)) = input.incoming {
            output.target = self.landing(&wheel, input, files.len(), local(point));
            if let Some(place) = output.target {
                insert(&mut shown.slices, place, files);
                shown.active = Some(place);
                self.page = place.item.unwrap_or_default() / TABS_PER_PAGE;
            }
        } else {
            self.open_group = None;
            let page = self.page;
            let hit = |point: Option<Pos2>| {
                point.map_or(Hit::Nothing, |point| hit(&wheel, input.slices, input.selected, page, local(point)))
            };
            let place = |hit: Hit| match hit {
                Hit::Slice(index) => Some(Place::slice(index)),
                Hit::Tab(slice, tab) if is_group(&input.slices[slice]) => Some(Place::item(slice, tab)),
                _ => None,
            };
            if response.drag_started() {
                let settings = input.slices.len() - 1;
                self.dragged = place(hit(ui.input(|input| input.pointer.press_origin())))
                    .filter(|place| *place != Place::slice(settings));
            }
            if ui.input(|input| input.key_pressed(Key::Escape)) {
                self.dragged = None;
            }
            let pointer = response.interact_pointer_pos().or(response.hover_pos());
            if let Some(from) = self.dragged {
                let to = pointer.map_or(from.index(), |point| self.target(&wheel, input.slices, from, local(point)));
                reorder(&mut shown.slices, from, to);
                shown.active = Some(from.with_index(to));
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if response.drag_stopped() {
                    self.dragged = None;
                    if to != from.index() {
                        output.changes.push(Change::Move(from, to));
                    }
                }
            } else if let Some(over) = place(hit(response.hover_pos())) {
                pointed = Some(over);
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                let over = hit(response.interact_pointer_pos());
                // The tabs of other slices are only shown, not changed here.
                if !matches!(over, Hit::Tab(..)) || place(over).is_some() {
                    output.changes.push(Change::Select(place(over)));
                }
            }
            if response.hovered() {
                self.scroll(ui, input);
            }
        }

        let incoming = input.incoming.is_some();
        let scene = self.scene(&shown, pointed, incoming, incoming && output.target.is_none());
        // Slices on the move have other numbers than before.
        if input.animations && !incoming && self.dragged.is_none() {
            let passed = ui.input(|input| input.stable_dt).min(0.05) * 1000.0;
            if self.pose.advance(&scene, shown.slices.len(), passed, &input.theme.animation) {
                ui.ctx().request_repaint();
            }
        } else {
            self.pose.settle(&scene, shown.slices.len());
        }
        if let Err(error) = self.draw(ui, area, zoom, input.theme, shown.slices, scene) {
            // Created again next time.
            (self.painter, self.loaded, self.drawn) = (None, None, None);
            ui.put(area, egui::Label::new(format!("Çark çizilemedi: {}", error.message())));
        }
        output
    }

    /// New position of a dragged slice or item.
    fn target(&self, wheel: &Wheel, slices: &[Slice], from: Place, point: Point) -> usize {
        match from.item {
            None => wheel.pick(point).map_or(from.slice, |slot| slot.min(slices.len() - 2)),
            Some(item) => {
                let (first, count) = visible(self.page, slices[from.slice].tabs().len());
                wheel.pick_tab(from.slice, count, point, 30.0).map_or(item, |tab| first + tab)
            }
        }
    }

    /// Where files are inserted: inside the ring as new slices, at the arc of a
    /// group as its items, and anywhere else at the end.
    fn landing(&mut self, wheel: &Wheel, input: &Input, files: usize, point: Point) -> Option<Place> {
        let (slices, radius) = (input.slices, point.x.hypot(point.y));
        let items = |slice: usize| match slices.get(slice).map(|slice| &slice.action) {
            Some(Action::Group { items }) => Some(items.len()),
            _ => None,
        };
        self.open_group = if (EDGE..=REACH + 20.0).contains(&radius) {
            let selected = input.selected.map(|place| place.slice);
            let near = |slice: &usize| wheel.pick_tab(*slice, TABS_PER_PAGE, point, 8.0).is_some();
            let candidates = [self.open_group.filter(near), selected.filter(near), wheel.pick(point)];
            candidates.into_iter().flatten().find(|slice| items(*slice).is_some())
        } else {
            None
        };
        if let Some(group) = self.open_group {
            let count = items(group)?;
            let shown = (count + files).min(TABS_PER_PAGE);
            let tab = if count < TABS_PER_PAGE { wheel.pick_tab(group, shown, point, 180.0) } else { None };
            return (count + files <= MAX_ITEMS).then(|| Place::item(group, tab.unwrap_or(count).min(count)));
        }
        let own = slices.len() - 1;
        if own + files > *SLICE_COUNT.end() {
            return None;
        }
        let ring = (HUB..EDGE).contains(&radius);
        let after = Wheel { count: slices.len() + files, ..*wheel };
        Some(Place::slice(after.pick(point).filter(|_| ring).map_or(own, |slot| slot.min(own))))
    }

    fn scroll(&mut self, ui: &egui::Ui, input: &Input) {
        let Some(slice) = input.selected.and_then(|place| input.slices.get(place.slice)) else { return };
        let last = slice.tabs().len().saturating_sub(1) / TABS_PER_PAGE;
        let turns = ui.input(|input| {
            input
                .events
                .iter()
                .map(|event| if let Event::MouseWheel { delta, .. } = event { delta.y } else { 0.0 })
                .sum::<f32>()
        });
        if turns < 0.0 {
            self.page = (self.page + 1).min(last);
        } else if turns > 0.0 {
            self.page = self.page.saturating_sub(1);
        }
    }

    fn scene(&mut self, shown: &Arrangement, pointed: Option<Place>, incoming: bool, full: bool) -> Scene {
        let slice_of = |place: Place| {
            let slice = shown.slices.get(place.slice)?;
            match (&slice.action, place.item) {
                (Action::Group { items }, Some(item)) => items.get(item),
                _ => Some(slice),
            }
        };
        let named = if full { None } else { pointed.or(shown.active).and_then(slice_of) };
        let (title, detail) = match named {
            Some(slice) if incoming => (slice.label.clone(), "Buraya bırak".into()),
            Some(slice) => (slice.label.clone(), slice.detail()),
            None if incoming => ("Yer yok".into(), "Önce bir dilim sil".into()),
            None => ("MouseTwist".into(), "Bir dilim seç".into()),
        };
        let mut scene = Scene { title, detail, ..Scene::default() };
        let Some(active) = shown.active.filter(|place| place.slice < shown.slices.len()) else { return scene };
        scene.hover = Some(active.slice);
        // A slice on the move has no arc, it would only be in the way.
        let moving = active.item.is_none() && (incoming || self.dragged.is_some());
        let tabs = shown.slices[active.slice].tabs();
        self.page = self.page.min(tabs.len().saturating_sub(1) / TABS_PER_PAGE);
        if !tabs.is_empty() && !moving {
            let (first, count) = visible(self.page, tabs.len());
            scene.tab = active.item.and_then(|item| item.checked_sub(first)).filter(|tab| *tab < count);
            scene.arc = Some(SceneArc { slice: active.slice, tabs: tabs[first..first + count].to_vec() });
        }
        scene
    }

    fn draw(
        &mut self,
        ui: &egui::Ui,
        area: Rect,
        zoom: f32,
        theme: &Theme,
        slices: Vec<Slice>,
        scene: Scene,
    ) -> windows::core::Result<()> {
        let logos = logos::loaded();
        if self.loaded.as_ref().is_none_or(|(old, shown, count)| old != theme || *shown != slices || *count != logos) {
            let context = ui.ctx().clone();
            logos::request(&slices, move || context.request_repaint());
            match &mut self.painter {
                Some(painter) => painter.load(theme, &slices)?,
                None => self.painter = Some(Painter::new(None, theme, &slices)?),
            }
            self.loaded = Some((theme.clone(), slices, logos));
            self.drawn = None;
        }
        let pixels = ui.ctx().pixels_per_point();
        let request = (scene, self.pose.clone(), zoom * pixels);
        if self.drawn.as_ref() != Some(&request)
            && let Some(painter) = &mut self.painter
        {
            let picture = painter.picture(&request.0, &request.1, request.2)?;
            self.texture = Some(look::texture(ui.ctx(), "wheel", &picture));
            self.drawn = Some(request);
        }
        if let Some(texture) = &self.texture {
            let side = painter::side(zoom * pixels) as f32 / pixels;
            // Whole pixels, otherwise the picture would be blurred.
            let corner = area.center() - Vec2::splat(side / 2.0);
            let corner = Pos2::new((corner.x * pixels).round() / pixels, (corner.y * pixels).round() / pixels);
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let target = Rect::from_min_size(corner, Vec2::splat(side));
            ui.painter().with_clip_rect(area).image(texture.id(), target, whole, egui::Color32::WHITE);
        }
        Ok(())
    }
}

fn hit(wheel: &Wheel, slices: &[Slice], selected: Option<Place>, page: usize, point: Point) -> Hit {
    let radius = point.x.hypot(point.y);
    if radius > EDGE {
        let Some(slice) = selected.map(|place| place.slice).filter(|slice| *slice < slices.len()) else {
            return Hit::Nothing;
        };
        let (first, count) = visible(page, slices[slice].tabs().len());
        let tab = wheel.pick_tab(slice, count, point, 0.0).filter(|_| radius <= REACH);
        return tab.map_or(Hit::Nothing, |tab| Hit::Tab(slice, first + tab));
    }
    if radius < INNER { Hit::Nothing } else { wheel.pick(point).map_or(Hit::Nothing, Hit::Slice) }
}

/// First tab and number of tabs on a page.
fn visible(page: usize, tabs: usize) -> (usize, usize) {
    let first = page * TABS_PER_PAGE;
    (first, tabs.saturating_sub(first).min(TABS_PER_PAGE))
}

fn is_group(slice: &Slice) -> bool {
    matches!(slice.action, Action::Group { .. })
}

fn list(slices: &mut Vec<Slice>, place: Place) -> Option<&mut Vec<Slice>> {
    if place.item.is_none() {
        return Some(slices);
    }
    match &mut slices.get_mut(place.slice)?.action {
        Action::Group { items } => Some(items),
        _ => None,
    }
}

fn insert(slices: &mut Vec<Slice>, place: Place, new: &[Slice]) {
    if let Some(list) = list(slices, place) {
        list.splice(place.index()..place.index(), new.iter().cloned());
    }
}

fn reorder(slices: &mut Vec<Slice>, from: Place, to: usize) {
    if let Some(list) = list(slices, from).filter(|list| from.index() < list.len() && to < list.len()) {
        let slice = list.remove(from.index());
        list.insert(to, slice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mousetwist_core::config::Config;
    use mousetwist_core::geometry::{LABEL, TAB_LABEL, polar};

    const GROUP: usize = 4;

    fn flat() -> Theme {
        Theme::built_in("onyx").unwrap()
    }

    fn landing(selected: Option<Place>, files: usize, point: Point) -> Option<Place> {
        let slices = Config::default().slices;
        let theme = flat();
        let input = Input { theme: &theme, animations: false, slices: &slices, selected, incoming: None };
        let wheel = theme.wheel(slices.len());
        WheelView::default().landing(&wheel, &input, files, point)
    }

    #[test]
    fn files_land_under_the_cursor() {
        // With one more slice, a step is 40 degrees.
        for slot in 0..8 {
            assert_eq!(landing(None, 1, polar(LABEL, slot as f32 * 40.0)), Some(Place::slice(slot)));
        }
        // Behind the settings slice there is no place.
        assert_eq!(landing(None, 1, polar(LABEL, 320.0)), Some(Place::slice(7)));
        assert_eq!(landing(None, 1, Point::default()), Some(Place::slice(7)));
        assert_eq!(landing(None, 1, polar(500.0, 0.0)), Some(Place::slice(7)));
        assert_eq!(landing(None, 4, polar(LABEL, 0.0)), Some(Place::slice(0)));
        assert_eq!(landing(None, 5, polar(LABEL, 0.0)), None);
    }

    #[test]
    fn files_land_in_a_group_at_its_arc() {
        let at = polar(TAB_LABEL, GROUP as f32 * 45.0);
        assert_eq!(landing(None, 1, at), Some(Place::item(GROUP, 6)));
        assert_eq!(landing(None, 6, at), Some(Place::item(GROUP, 6)));
        assert_eq!(landing(None, 7, at), None);
        // The arc is wider than its slice.
        let beside = polar(TAB_LABEL, GROUP as f32 * 45.0 + 45.0);
        assert_eq!(landing(Some(Place::slice(GROUP)), 1, beside), Some(Place::item(GROUP, 6)));
        assert_eq!(landing(None, 1, beside), Some(Place::slice(7)));
    }

    #[test]
    fn dragging_never_passes_the_settings_slice() {
        let slices = Config::default().slices;
        let wheel = flat().wheel(slices.len());
        let view = WheelView::default();
        let target = |point| view.target(&wheel, &slices, Place::slice(2), point);
        assert_eq!(target(polar(LABEL, 0.0)), 0);
        assert_eq!(target(polar(LABEL, 315.0)), 6);
        assert_eq!(target(Point::default()), 2);
        let target = |point| view.target(&wheel, &slices, Place::item(GROUP, 1), point);
        assert_eq!(target(polar(TAB_LABEL, 180.0 + 39.0)), 0);
        assert_eq!(target(polar(TAB_LABEL, 180.0 - 39.0)), 3);
        assert_eq!(target(polar(TAB_LABEL, 0.0)), 1);
    }

    /// The black theme must not turn grey anywhere, and nothing may leave the
    /// window in any theme.
    #[test]
    fn every_theme_is_drawn() {
        let slices = Config::default().slices;
        let arc = Some(SceneArc { slice: 2, tabs: slices[2].tabs() });
        let scene = Scene { hover: Some(2), arc, ..Scene::default() };
        let mut pose = Pose::settled(&scene, slices.len());
        for (id, _) in mousetwist_core::theme::BUILT_IN {
            let theme = Theme::built_in(id).unwrap();
            let mut painter = Painter::new(None, &theme, &slices).unwrap();
            for open in [0.5, 1.0] {
                pose.open = open;
                let picture = painter.picture(&scene, &pose, 1.0).unwrap();
                let pixels = picture.pixels.as_chunks::<4>().0;
                let covered = pixels.iter().filter(|pixel| pixel[3] > 100).count();
                assert!(covered > 80_000, "{id}: {covered}");
                let edge = pixels.iter().enumerate().filter(|(at, _)| {
                    let (x, y) = (at % picture.side, at / picture.side);
                    x == 0 || y == 0 || x == picture.side - 1 || y == picture.side - 1
                });
                assert!(edge.into_iter().all(|(_, pixel)| pixel[3] == 0), "{id}");
            }
        }
    }

    #[test]
    fn a_picture_of_the_wheel_can_be_drawn() {
        let slices = Config::default().slices;
        let mut painter = Painter::new(None, &flat(), &slices).unwrap();
        let (scene, closed) = (Scene::default(), Pose::default());
        let settled = Pose::settled(&scene, slices.len());
        // At the start of the opening there is nothing to see.
        assert!(painter.picture(&scene, &closed, 1.0).unwrap().pixels.iter().all(|value| *value == 0));
        let picture = painter.picture(&scene, &settled, 1.0).unwrap();
        let pixel = |x: usize, y: usize| &picture.pixels[(y * picture.side + x) * 4..][..4];
        assert_eq!(picture.pixels.len(), picture.side * picture.side * 4);
        assert_eq!(pixel(0, 0), [0; 4]);
        assert_eq!(pixel(320, 320), [0, 0, 0, 255]);
        let sheet = painter.icon_sheet(&["M0 11h24M0 12h24M0 13h24"], 1, 24, 0xFF8000).unwrap();
        let middle = &sheet.pixels[(12 * 24 + 12) * 4..][..4];
        assert!(middle.iter().zip([0xFF, 0x80, 0, 255]).all(|(a, b)| a.abs_diff(b) < 8), "{middle:?}");
    }
}
