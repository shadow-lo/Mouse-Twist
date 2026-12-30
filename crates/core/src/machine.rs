//! Turns button presses and mouse movement into menu choices.
//!
//! In hold mode the wheel closes when the button is released. In click mode, or
//! after releasing on something that only has tabs, it is *latched*: it stays
//! open until a click decides.

use crate::config::{Mode, Slice};
use crate::geometry::{EDGE, Point, REACH, Rect, Wheel, place};
use crate::menu::{Run, Tab};

/// Near a screen edge the wheel opens beside the cursor, which may then already
/// be over a slice. Nothing is selected until the cursor has moved this far.
const MOVE_THRESHOLD: f32 = 8.0;
pub const TABS_PER_PAGE: usize = 4;
/// A list of five is shown whole, so that nobody turns a page for the last one.
const LONG_PAGE: usize = 5;
/// Degrees by which a held cursor may leave the open arc or its slice.
const TAB_SLACK: f32 = 8.0;
const SLICE_SLACK: f32 = 6.0;
/// One notch of a mouse wheel. Touchpads send smaller steps.
const NOTCH: i32 = 120;

/// What the caller has to do after an event.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    None,
    /// Call `open` after the hold time.
    StartTimer,
    /// Call `open` now.
    OpenNow,
    /// It was a short press: give the click back to the system.
    Replay,
    Show {
        centre: Point,
        scale: f32,
    },
    Redraw,
    /// Run something while the wheel stays open.
    Choose(Choice),
    /// Close the wheel. `None` means cancelled.
    Close(Option<Choice>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: String,
    pub run: Run,
}

/// Everything needed to draw the open wheel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub hover: Option<usize>,
    /// Position on the visible page.
    pub tab: Option<usize>,
    pub arc: Option<SceneArc>,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneArc {
    pub slice: usize,
    /// Only the visible page.
    pub tabs: Vec<Tab>,
}

#[derive(Clone, Debug)]
struct Arc {
    slice: usize,
    tabs: Vec<Tab>,
    page: usize,
    per_page: usize,
}

impl Arc {
    fn pages(&self) -> usize {
        self.tabs.len().div_ceil(self.per_page)
    }

    fn visible(&self) -> &[Tab] {
        self.tabs.chunks(self.per_page).nth(self.page).unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
struct Open {
    origin: Point,
    cursor: Point,
    centre: Point,
    scale: f32,
    moved: bool,
    latched: bool,
    hover: Option<usize>,
    tab: Option<usize>,
    arc: Option<Arc>,
    scrolled: i32,
}

#[derive(Clone, Debug)]
enum Phase {
    Idle,
    Pressed { cursor: Point },
    Open(Open),
}

pub struct Machine {
    wheel: Wheel,
    mode: Mode,
    slices: Vec<Slice>,
    phase: Phase,
}

impl Machine {
    pub fn new(wheel: Wheel, mode: Mode, slices: Vec<Slice>) -> Self {
        Self { wheel, mode, slices, phase: Phase::Idle }
    }

    /// Takes effect at once, even while the wheel is open.
    pub fn set_wheel(&mut self, wheel: Wheel) {
        self.wheel = wheel;
    }

    /// Applies from the next opening.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    pub fn is_idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    pub fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Open(_))
    }

    /// True while the open wheel waits for a click instead of a release.
    pub fn is_latched(&self) -> bool {
        matches!(self.phase, Phase::Open(Open { latched: true, .. }))
    }

    /// Cursor position between press and opening.
    pub fn cursor(&self) -> Option<Point> {
        match self.phase {
            Phase::Pressed { cursor } => Some(cursor),
            _ => None,
        }
    }

    pub fn press(&mut self, cursor: Point) -> Action {
        // The button also closes a wheel that is waiting for a click.
        if self.is_latched() {
            return self.cancel();
        }
        self.phase = Phase::Pressed { cursor };
        match self.mode {
            Mode::Hold => Action::StartTimer,
            Mode::Click => Action::OpenNow,
        }
    }

    pub fn open(&mut self, screen: Rect, dpi_scale: f32) -> Action {
        let Phase::Pressed { cursor } = self.phase else { return Action::None };
        let (centre, scale) = place(cursor, screen, dpi_scale);
        self.phase = Phase::Open(Open {
            origin: cursor,
            cursor,
            centre,
            scale,
            moved: false,
            latched: self.mode == Mode::Click,
            hover: None,
            tab: None,
            arc: None,
            scrolled: 0,
        });
        Action::Show { centre, scale }
    }

    pub fn moved_to(&mut self, point: Point) -> Action {
        match &mut self.phase {
            Phase::Idle => Action::None,
            Phase::Pressed { cursor } => {
                *cursor = point;
                Action::None
            }
            Phase::Open(open) => {
                let before = (open.hover, open.tab, open.arc.as_ref().map(|arc| arc.slice));
                open.cursor = point;
                open.moved |= point.distance(open.origin) >= MOVE_THRESHOLD;
                open.select(&self.wheel, &self.slices);
                let after = (open.hover, open.tab, open.arc.as_ref().map(|arc| arc.slice));
                if before == after { Action::None } else { Action::Redraw }
            }
        }
    }

    /// The trigger button was released.
    pub fn release(&mut self, point: Point) -> Action {
        if self.is_latched() {
            return Action::None;
        }
        self.moved_to(point);
        match &self.phase {
            Phase::Idle => Action::None,
            Phase::Pressed { .. } => {
                self.phase = Phase::Idle;
                Action::Replay
            }
            Phase::Open(_) => self.activate(),
        }
    }

    /// Left click while latched.
    pub fn click(&mut self, point: Point) -> Action {
        let Some(selected) = self.latched_at(point) else { return Action::None };
        if let (Some(hover), None) = selected
            && self.slices[hover].opens_tabs_on_click()
            && self.arc_slice() != Some(hover)
        {
            self.open_arc(hover);
            return Action::Redraw;
        }
        self.activate()
    }

    /// Right click while latched: shows the tabs of any slice that has some.
    pub fn right_click(&mut self, point: Point) -> Action {
        match self.latched_at(point) {
            None => Action::None,
            Some((Some(hover), None)) => {
                self.open_arc(hover);
                Action::Redraw
            }
            Some((Some(_), Some(_))) => Action::Redraw,
            Some((None, _)) => self.cancel(),
        }
    }

    /// Mouse wheel; positive is away from the user.
    pub fn scroll(&mut self, delta: i32) -> Action {
        let Phase::Open(open) = &mut self.phase else { return Action::None };
        let Some(arc) = open.arc.as_mut().filter(|arc| arc.pages() > 1) else { return Action::None };
        open.scrolled += delta;
        if open.scrolled.abs() < NOTCH {
            return Action::None;
        }
        let step = if open.scrolled < 0 { 1 } else { arc.pages() - 1 };
        open.scrolled = 0;
        arc.page = (arc.page + step) % arc.pages();
        open.select(&self.wheel, &self.slices);
        Action::Redraw
    }

    pub fn cancel(&mut self) -> Action {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Open(_) => Action::Close(None),
            _ => Action::None,
        }
    }

    /// Replaces the tabs in the arc of `slice`, if that arc is still open.
    pub fn show_list(&mut self, slice: usize, tabs: Vec<Tab>) -> Action {
        let Phase::Open(open) = &mut self.phase else { return Action::None };
        if tabs.is_empty() || open.arc.as_ref().is_none_or(|arc| arc.slice != slice) {
            return Action::None;
        }
        let per_page = if tabs.len() == LONG_PAGE { LONG_PAGE } else { TABS_PER_PAGE };
        open.arc = Some(Arc { slice, tabs, page: 0, per_page });
        open.select(&self.wheel, &self.slices);
        Action::Redraw
    }

    /// Slice whose tabs are shown.
    pub fn arc_slice(&self) -> Option<usize> {
        match &self.phase {
            Phase::Open(open) => open.arc.as_ref().map(|arc| arc.slice),
            _ => None,
        }
    }

    pub fn scene(&self) -> Scene {
        let empty = Scene { title: "İptal".into(), detail: "Bir dilim seç".into(), ..Scene::default() };
        let Phase::Open(open) = &self.phase else { return empty };
        let arc = open.arc.as_ref().map(|arc| SceneArc { slice: arc.slice, tabs: arc.visible().to_vec() });
        let Some(hover) = open.hover else { return Scene { arc, ..empty } };
        let slice = &self.slices[hover];
        let current = open.arc.as_ref().filter(|arc| arc.slice == hover);
        let tab = open.tab.and_then(|tab| current?.visible().get(tab));
        let title = tab.map_or(&slice.label, |tab| &tab.label).clone();
        let detail = match current {
            Some(arc) if arc.pages() > 1 => format!("Tekerlek: sayfa {}/{}", arc.page + 1, arc.pages()),
            _ if tab.is_some() => slice.label.clone(),
            _ => slice.detail(),
        };
        Scene { hover: open.hover, tab: open.tab, arc, title, detail }
    }

    /// Slice and tab under a click, which needs no movement before it.
    fn latched_at(&mut self, point: Point) -> Option<(Option<usize>, Option<usize>)> {
        let Phase::Open(open) = &mut self.phase else { return None };
        if !open.latched {
            return None;
        }
        open.cursor = point;
        open.moved = true;
        open.select(&self.wheel, &self.slices);
        Some((open.hover, open.tab))
    }

    fn open_arc(&mut self, slice: usize) {
        let Phase::Open(open) = &mut self.phase else { return };
        open.arc = arc_of(&self.slices, slice);
        open.tab = None;
    }

    /// Runs whatever is selected.
    fn activate(&mut self) -> Action {
        let Phase::Open(open) = &mut self.phase else { return Action::None };
        let Some(hover) = open.hover else { return self.cancel() };
        let slice = &self.slices[hover];
        let tab = open.tab.and_then(|tab| open.arc.as_ref()?.visible().get(tab));
        let choice = match tab {
            Some(tab) => Choice { label: format!("{}: {}", slice.label, tab.label), run: tab.run.clone() },
            None if slice.has_only_tabs() => {
                open.latched = true;
                self.open_arc(hover);
                return Action::Redraw;
            }
            None => Choice { label: slice.label.clone(), run: Run::Action(slice.action.clone()) },
        };
        if choice.run.stays_open() || (open.latched && choice.run.repeats()) {
            open.latched = true;
            return Action::Choose(choice);
        }
        self.phase = Phase::Idle;
        Action::Close(Some(choice))
    }
}

/// The slice's own tabs, or `None` if it has none.
fn arc_of(slices: &[Slice], slice: usize) -> Option<Arc> {
    let tabs = slices[slice].tabs();
    (!tabs.is_empty()).then_some(Arc { slice, tabs, page: 0, per_page: TABS_PER_PAGE })
}

impl Open {
    /// Finds slice and tab under the cursor. In hold mode this also opens and
    /// closes the arc.
    fn select(&mut self, wheel: &Wheel, slices: &[Slice]) {
        if !self.moved {
            return;
        }
        let (dx, dy) = (self.cursor.x - self.centre.x, self.cursor.y - self.centre.y);
        let point = Point::new(dx / self.scale, dy / self.scale);
        let radius = point.distance(Point::default());
        let slice = wheel.pick(point);
        self.tab = None;

        if let (Some(arc), Some(_)) = (&self.arc, slice) {
            let (tab_slack, slice_slack) = if self.latched { (0.0, 0.0) } else { (TAB_SLACK, SLICE_SLACK) };
            if radius > EDGE {
                // While held, a fast movement may end far outside.
                let within = !self.latched || radius <= REACH + 4.0;
                let tab = wheel.pick_tab(arc.slice, arc.visible().len(), point, tab_slack);
                if within && tab.is_some() {
                    (self.hover, self.tab) = (Some(arc.slice), tab);
                    return;
                }
            } else if wheel.is_near(arc.slice, point, slice_slack) {
                self.hover = Some(arc.slice);
                return;
            }
        }
        if self.latched {
            self.hover = slice.filter(|_| radius <= EDGE);
            return;
        }
        self.hover = slice;
        match slice {
            Some(slice) if radius > EDGE => {
                // Beside the tabs of this slice they simply stay as they are.
                if self.arc.as_ref().is_none_or(|arc| arc.slice != slice) {
                    self.arc = arc_of(slices, slice);
                    let count = self.arc.as_ref().map_or(0, |arc| arc.visible().len());
                    self.tab = wheel.pick_tab(slice, count, point, TAB_SLACK);
                }
            }
            _ => self.arc = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action as Run_, Config, MediaKey};
    use crate::edit::Setting;
    use crate::geometry::{TAB_LABEL, polar};
    use crate::menu::{List, theme_tabs};

    const SCREEN: Rect = Rect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
    const WHEEL: Wheel = Wheel { count: 8, twist: 0.0, gap: 0.0, corner: 0.0 };
    const CENTRE: Point = Point::new(900.0, 500.0);
    // Slices of the default file.
    const DOWNLOADS: usize = 0;
    const BROWSER: usize = 1;
    const NOTEPAD: usize = 3;
    const MEDIA: usize = 4;
    const SETTINGS: usize = 7;

    fn themes(count: usize) -> Vec<Tab> {
        theme_tabs("a", ["a", "b", "c", "d", "e", "f"].iter().take(count).map(|id| (*id, *id, [0, 0])))
    }

    fn machine(mode: Mode) -> Machine {
        Machine::new(WHEEL, mode, Config::default().slices)
    }

    fn opened(mode: Mode) -> Machine {
        let mut m = machine(mode);
        let expected = if mode == Mode::Hold { Action::StartTimer } else { Action::OpenNow };
        assert_eq!(m.press(CENTRE), expected);
        assert_eq!(m.open(SCREEN, 1.0), Action::Show { centre: CENTRE, scale: 1.0 });
        m
    }

    fn at(radius: f32, angle: f32) -> Point {
        let p = polar(radius, angle);
        Point::new(CENTRE.x + p.x, CENTRE.y + p.y)
    }

    fn slice(index: usize) -> Point {
        at(130.0, WHEEL.middle(index))
    }

    fn tab(slice: usize, count: usize, tab: usize) -> Point {
        at(TAB_LABEL, WHEEL.tab_middle(slice, count, tab))
    }

    fn run_of(action: Action) -> Run {
        match action {
            Action::Close(Some(choice)) | Action::Choose(choice) => choice.run,
            other => panic!("nothing was chosen: {other:?}"),
        }
    }

    fn media(action: Action) -> MediaKey {
        match run_of(action) {
            Run::Action(Run_::Media { key }) => key,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn short_press_is_given_back() {
        let mut m = machine(Mode::Hold);
        m.press(CENTRE);
        assert_eq!(m.release(CENTRE), Action::Replay);
        assert_eq!(m.open(SCREEN, 1.0), Action::None);
    }

    #[test]
    fn hold_move_release_selects() {
        let mut m = opened(Mode::Hold);
        assert_eq!(m.moved_to(slice(BROWSER)), Action::Redraw);
        assert_eq!(m.moved_to(at(131.0, 45.0)), Action::None);
        assert!(matches!(run_of(m.release(slice(BROWSER))), Run::Action(Run_::Url { .. })));
        assert!(m.is_idle());
    }

    #[test]
    fn release_uses_the_final_position() {
        let mut m = opened(Mode::Hold);
        assert!(matches!(run_of(m.release(slice(DOWNLOADS))), Run::Action(Run_::Folder { .. })));
    }

    #[test]
    fn releasing_in_the_centre_cancels() {
        let mut m = opened(Mode::Hold);
        m.moved_to(slice(BROWSER));
        assert_eq!(m.release(at(5.0, 0.0)), Action::Close(None));
    }

    #[test]
    fn screen_corner_does_not_select_by_itself() {
        let mut m = machine(Mode::Hold);
        m.press(Point::new(2.0, 2.0));
        m.open(SCREEN, 1.0);
        assert_eq!(m.release(Point::new(4.0, 4.0)), Action::Close(None));
    }

    #[test]
    fn wheel_opens_where_the_cursor_is_after_the_hold() {
        let mut m = machine(Mode::Hold);
        m.press(Point::new(500.0, 500.0));
        m.moved_to(Point::new(560.0, 500.0));
        let expected = Action::Show { centre: Point::new(560.0, 500.0), scale: 1.0 };
        assert_eq!(m.open(SCREEN, 1.0), expected);
    }

    #[test]
    fn scale_applies_to_selection() {
        let mut m = machine(Mode::Hold);
        m.press(CENTRE);
        m.open(SCREEN, 1.5);
        assert_eq!(m.moved_to(at(100.0, 45.0)), Action::None);
        assert_eq!(m.moved_to(at(115.0, 45.0)), Action::Redraw);
        assert_eq!(m.scene().hover, Some(BROWSER));
    }

    #[test]
    fn escape_cancels_and_the_later_release_is_ignored() {
        let mut m = opened(Mode::Hold);
        m.moved_to(slice(BROWSER));
        assert_eq!(m.cancel(), Action::Close(None));
        assert_eq!(m.release(slice(BROWSER)), Action::None);
    }

    #[test]
    fn leaving_the_ring_opens_the_arc_and_coming_back_closes_it() {
        let mut m = opened(Mode::Hold);
        m.moved_to(slice(DOWNLOADS));
        assert_eq!(m.arc_slice(), None);
        m.moved_to(at(230.0, 0.0));
        m.moved_to(tab(DOWNLOADS, 4, 3));
        let scene = m.scene();
        assert_eq!((scene.hover, scene.tab), (Some(DOWNLOADS), Some(3)));
        assert_eq!((scene.title.as_str(), scene.detail.as_str()), ("Yolu kopyala", "İndirilenler"));
        m.moved_to(slice(BROWSER));
        assert_eq!((m.arc_slice(), m.scene().hover), (None, Some(BROWSER)));
    }

    #[test]
    fn a_held_tab_runs_on_release_even_far_outside() {
        let mut m = opened(Mode::Hold);
        m.moved_to(at(230.0, 0.0));
        let far = at(420.0, WHEEL.tab_middle(DOWNLOADS, 4, 3));
        assert!(matches!(run_of(m.release(far)), Run::CopyPath { .. }));
    }

    #[test]
    fn drifting_slightly_over_the_neighbour_keeps_the_arc() {
        let mut m = opened(Mode::Hold);
        m.moved_to(tab(DOWNLOADS, 4, 2));
        // The slice ends at 22.5 degrees.
        m.moved_to(at(180.0, 27.0));
        assert_eq!(m.scene().hover, Some(DOWNLOADS));
        m.moved_to(at(180.0, 30.0));
        assert_eq!(m.scene().hover, Some(BROWSER));
    }

    #[test]
    fn slices_without_tabs_have_no_arc() {
        let mut m = opened(Mode::Hold);
        m.moved_to(at(230.0, 45.0));
        assert_eq!((m.arc_slice(), m.scene().hover), (None, Some(BROWSER)));
    }

    #[test]
    fn releasing_on_a_group_keeps_the_wheel_open_for_a_click() {
        let mut m = opened(Mode::Hold);
        assert_eq!(m.release(slice(MEDIA)), Action::Redraw);
        assert!(m.is_latched());
        assert_eq!(m.arc_slice(), Some(MEDIA));
        assert_eq!(media(m.click(tab(MEDIA, 4, 1))), MediaKey::Play);
        assert!(m.is_idle());
    }

    #[test]
    fn scrolling_changes_the_page() {
        let mut m = opened(Mode::Click);
        assert_eq!(m.scroll(-120), Action::None);
        m.click(slice(MEDIA));
        m.moved_to(tab(MEDIA, 4, 0));
        assert_eq!(m.scene().detail, "Tekerlek: sayfa 1/2");
        assert_eq!(m.scroll(-60), Action::None);
        assert_eq!(m.scroll(-60), Action::Redraw);
        assert_eq!(m.scene().arc.unwrap().tabs.len(), 2);
        assert_eq!(m.scroll(120), Action::Redraw);
        assert_eq!(m.scene().arc.unwrap().tabs.len(), 4);
        // Volume can be changed several times without opening the wheel again.
        m.scroll(-120);
        assert_eq!(media(m.click(tab(MEDIA, 2, 1))), MediaKey::VolumeUp);
        assert!(m.is_latched());
        assert_eq!(media(m.click(tab(MEDIA, 2, 1))), MediaKey::VolumeUp);
    }

    #[test]
    fn click_mode_ignores_the_release_and_the_button_closes_again() {
        let mut m = opened(Mode::Click);
        assert_eq!(m.release(CENTRE), Action::None);
        assert!(m.is_latched());
        assert_eq!(m.press(CENTRE), Action::Close(None));
        assert_eq!(m.release(CENTRE), Action::None);
        assert!(m.is_idle());
    }

    #[test]
    fn clicking_a_folder_opens_tabs_first_and_then_the_folder() {
        let mut m = opened(Mode::Click);
        assert_eq!(m.click(slice(DOWNLOADS)), Action::Redraw);
        assert_eq!(m.arc_slice(), Some(DOWNLOADS));
        // Moving over other slices leaves the arc open.
        m.moved_to(slice(BROWSER));
        assert_eq!(m.arc_slice(), Some(DOWNLOADS));
        assert!(matches!(run_of(m.click(slice(DOWNLOADS))), Run::Action(Run_::Folder { .. })));
    }

    #[test]
    fn programs_start_with_one_click_and_show_tabs_on_the_right_button() {
        let mut m = opened(Mode::Click);
        assert_eq!(m.right_click(slice(NOTEPAD)), Action::Redraw);
        assert!(matches!(run_of(m.click(tab(NOTEPAD, 3, 1))), Run::Admin { .. }));
        let mut m = opened(Mode::Click);
        assert!(matches!(run_of(m.click(slice(NOTEPAD))), Run::Action(Run_::App { .. })));
    }

    #[test]
    fn clicking_elsewhere_cancels() {
        for point in [at(10.0, 0.0), at(230.0, 180.0), at(500.0, 0.0)] {
            let mut m = opened(Mode::Click);
            m.click(slice(DOWNLOADS));
            assert_eq!(m.click(point), Action::Close(None));
        }
        assert_eq!(opened(Mode::Click).right_click(at(500.0, 0.0)), Action::Close(None));
        assert_eq!(opened(Mode::Hold).click(slice(DOWNLOADS)), Action::None);
    }

    #[test]
    fn a_setting_is_changed_while_the_wheel_stays_open() {
        let mut m = opened(Mode::Hold);
        assert_eq!(run_of(m.release(tab(SETTINGS, 3, 1))), Run::List(List::Themes));
        assert!(m.is_latched());
        assert_eq!(m.show_list(SETTINGS, themes(6)), Action::Redraw);
        assert_eq!(m.scene().arc.unwrap().tabs.len(), 4);
        assert_eq!(m.show_list(SETTINGS, themes(5)), Action::Redraw);
        assert_eq!(m.scene().arc.unwrap().tabs.len(), 5);
        assert_eq!(run_of(m.click(tab(SETTINGS, 5, 1))), Run::Set(Setting::Theme("b".into())));
        assert!(m.is_latched());
        // Clicking the slice again goes back to its own tabs.
        assert_eq!(m.click(slice(SETTINGS)), Action::Redraw);
        assert_eq!(m.scene().arc.unwrap().tabs.len(), 3);
    }

    #[test]
    fn a_late_list_is_ignored() {
        let tabs = || themes(2);
        assert_eq!(machine(Mode::Click).show_list(DOWNLOADS, tabs()), Action::None);
        let mut m = opened(Mode::Click);
        m.click(slice(MEDIA));
        assert_eq!(m.show_list(DOWNLOADS, tabs()), Action::None);
        assert_eq!(m.show_list(MEDIA, Vec::new()), Action::None);
    }
}
