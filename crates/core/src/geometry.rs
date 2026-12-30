//! Wheel geometry. Lengths are in device-independent pixels, angles in degrees
//! clockwise from twelve o'clock.

pub const HUB: f32 = 70.0;
pub const INNER: f32 = 74.0;
pub const OUTER: f32 = 190.0;
/// Radius where icons and labels sit.
pub const LABEL: f32 = 133.0;
/// Leaving the ring beyond this distance opens the tab arc.
pub const EDGE: f32 = 194.0;
pub const TAB_INNER: f32 = 198.0;
/// Radius where icons and labels of the tabs sit.
pub const TAB_LABEL: f32 = 235.0;
/// Outer edge of the tab arc. The wheel keeps this much room to the screen edge.
pub const REACH: f32 = 272.0;
/// Angle that one tab takes up.
pub const TAB_STEP: f32 = 26.0;

/// Below this distance from the centre nothing is selected.
const DEAD_ZONE: f32 = INNER - 2.0;
const TAB_GAP: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Point) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Point at `radius` and `angle`, relative to the wheel centre.
pub fn polar(radius: f32, angle: f32) -> Point {
    let (sin, cos) = angle.to_radians().sin_cos();
    Point::new(radius * sin, -radius * cos)
}

#[derive(Clone, Copy, Debug)]
pub enum Segment {
    Line(Point),
    Quad { control: Point, to: Point },
    Arc { radius: f32, clockwise: bool, to: Point },
}

/// Closed outline of one slice, relative to the wheel centre.
#[derive(Clone, Debug)]
pub struct Outline {
    pub start: Point,
    pub segments: Vec<Segment>,
}

#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    pub count: usize,
    /// How far slice edges turn between the inner and outer radius.
    pub twist: f32,
    /// Empty space between slices.
    pub gap: f32,
    pub corner: f32,
}

impl Wheel {
    pub fn step(&self) -> f32 {
        360.0 / self.count as f32
    }

    /// Middle angle of a slice. Slice 0 points straight up.
    pub fn middle(&self, index: usize) -> f32 {
        index as f32 * self.step()
    }

    /// Edge rotation at `radius`. Drawing and hit testing both use it, so a
    /// curved slice is selected exactly where it is visible.
    fn bend(&self, radius: f32) -> f32 {
        self.twist * (radius.clamp(HUB, OUTER) - 132.0) / 116.0
    }

    /// Tabs bend only slightly, in the same direction as the slices.
    fn tab_bend(&self, radius: f32) -> f32 {
        self.twist * 0.2 * (radius.clamp(TAB_INNER, REACH) - TAB_LABEL) / 74.0
    }

    /// Slice under a point relative to the centre. Distance has no upper limit,
    /// so a fast flick past the ring still selects.
    pub fn pick(&self, point: Point) -> Option<usize> {
        let radius = point.x.hypot(point.y);
        if radius < DEAD_ZONE {
            return None;
        }
        let angle = angle_of(point) - self.bend(radius);
        Some((angle.rem_euclid(360.0) / self.step()).round() as usize % self.count)
    }

    /// True if the point is within the angle of the slice, widened by `slack`
    /// degrees on both sides.
    pub fn is_near(&self, slice: usize, point: Point, slack: f32) -> bool {
        let angle = angle_of(point) - self.bend(point.x.hypot(point.y)) - self.middle(slice);
        turn(angle).abs() <= self.step() / 2.0 + slack
    }

    /// Middle angle of the tab arc: where the outer edge of the slice is.
    fn arc_middle(&self, slice: usize) -> f32 {
        (self.middle(slice) + self.bend(OUTER)).rem_euclid(360.0)
    }

    /// Position of a tab along the arc, or the tab at a position. Reversed in
    /// the lower and left part, so tabs always read left to right or downwards.
    fn slot(&self, slice: usize, count: usize, tab: usize) -> usize {
        let middle = self.arc_middle(slice);
        if middle > 120.0 && middle < 300.0 { count - 1 - tab } else { tab }
    }

    /// Middle angle of one of `count` tabs.
    pub fn tab_middle(&self, slice: usize, count: usize, tab: usize) -> f32 {
        let start = self.arc_middle(slice) - count as f32 * TAB_STEP / 2.0;
        start + (self.slot(slice, count, tab) as f32 + 0.5) * TAB_STEP
    }

    /// Tab at the angle of a point. Up to `slack` degrees beside the arc still
    /// count as its first or last tab. The distance is not checked.
    pub fn pick_tab(&self, slice: usize, count: usize, point: Point, slack: f32) -> Option<usize> {
        let span = count as f32 * TAB_STEP;
        let angle = turn(angle_of(point) - self.tab_bend(point.x.hypot(point.y)) - self.arc_middle(slice));
        if count == 0 || angle.abs() > span / 2.0 + slack {
            return None;
        }
        // Negative values become 0.
        let position = ((angle + span / 2.0) / TAB_STEP) as usize;
        Some(self.slot(slice, count, position.min(count - 1)))
    }

    /// Slice outline, shrunk by `inset` on every side.
    pub fn outline(&self, index: usize, inset: f32) -> Outline {
        let (middle, half) = (self.middle(index), self.step() / 2.0);
        self.sector((INNER, OUTER), (middle - half, middle + half), inset, |radius| self.bend(radius))
    }

    /// Tab outline, shrunk by `inset` on every side.
    pub fn tab_outline(&self, slice: usize, count: usize, tab: usize, inset: f32) -> Outline {
        let (middle, half) = (self.tab_middle(slice, count, tab), TAB_STEP / 2.0);
        let wheel = Wheel { gap: TAB_GAP, ..*self };
        wheel.sector((TAB_INNER, REACH), (middle - half, middle + half), inset, |radius| self.tab_bend(radius))
    }

    fn sector(&self, radii: (f32, f32), angles: (f32, f32), inset: f32, bend: impl Fn(f32) -> f32) -> Outline {
        let (r0, r1) = (radii.0 + inset, radii.1 - inset);
        let gap = self.gap + inset * 2.0;
        // The gap is a constant width, so its angle depends on the radius.
        let trim = |radius: f32| (gap / 2.0 / radius).to_degrees();
        let left = |r: f32| angles.0 + bend(r) + trim(r);
        let right = |r: f32| angles.1 + bend(r) - trim(r);
        let mut segments = Vec::new();

        if self.twist != 0.0 {
            const STEPS: usize = 10;
            let radius = |i: usize| r0 + (r1 - r0) * i as f32 / STEPS as f32;
            for i in 1..=STEPS {
                segments.push(Segment::Line(polar(radius(i), left(radius(i)))));
            }
            segments.push(Segment::Arc { radius: r1, clockwise: true, to: polar(r1, right(r1)) });
            for i in (0..STEPS).rev() {
                segments.push(Segment::Line(polar(radius(i), right(radius(i)))));
            }
            segments.push(Segment::Arc { radius: r0, clockwise: false, to: polar(r0, left(r0)) });
            return Outline { start: polar(r0, left(r0)), segments };
        }

        let c = (self.corner - inset).max(0.0);
        let turn = |radius: f32| (c / radius).to_degrees();
        let quad = |control, to| Segment::Quad { control, to };
        segments.push(Segment::Line(polar(r1 - c, left(r1))));
        segments.push(quad(polar(r1, left(r1)), polar(r1, left(r1) + turn(r1))));
        segments.push(Segment::Arc { radius: r1, clockwise: true, to: polar(r1, right(r1) - turn(r1)) });
        segments.push(quad(polar(r1, right(r1)), polar(r1 - c, right(r1))));
        segments.push(Segment::Line(polar(r0 + c, right(r0))));
        segments.push(quad(polar(r0, right(r0)), polar(r0, right(r0) - turn(r0))));
        segments.push(Segment::Arc { radius: r0, clockwise: false, to: polar(r0, left(r0) + turn(r0)) });
        segments.push(quad(polar(r0, left(r0)), polar(r0 + c, left(r0))));
        Outline { start: polar(r0 + c, left(r0)), segments }
    }
}

/// Angle of a point as seen from the centre.
fn angle_of(point: Point) -> f32 {
    point.x.atan2(-point.y).to_degrees()
}

/// The same angle between -180 and 180 degrees.
fn turn(angle: f32) -> f32 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// Places the wheel on a screen: moves the centre inwards near an edge and
/// shrinks the wheel if the screen is too small. Returns centre and scale.
pub fn place(cursor: Point, screen: Rect, dpi_scale: f32) -> (Point, f32) {
    let reach = REACH + 6.0;
    let (width, height) = (screen.right - screen.left, screen.bottom - screen.top);
    let scale = dpi_scale.min(width.min(height) / (reach * 2.0));
    let margin = reach * scale;
    let fit = |value: f32, low: f32, high: f32| value.min(high - margin).max(low + margin);
    let centre = Point::new(fit(cursor.x, screen.left, screen.right), fit(cursor.y, screen.top, screen.bottom));
    (centre, scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLAT: Wheel = Wheel { count: 8, twist: 0.0, gap: 0.0, corner: 0.0 };
    const TWISTED: Wheel = Wheel { count: 8, twist: 30.0, gap: 0.0, corner: 0.0 };
    const SCREEN: Rect = Rect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };

    #[test]
    fn picks_slices_clockwise_from_the_top() {
        for (point, slice) in [((0.0, -130.0), 0), ((130.0, 0.0), 2), ((0.0, 130.0), 4), ((-130.0, 0.0), 6)] {
            assert_eq!(FLAT.pick(Point::new(point.0, point.1)), Some(slice));
        }
    }

    #[test]
    fn slice_boundaries_wrap_around_the_top() {
        assert_eq!(FLAT.pick(polar(130.0, 22.0)), Some(0));
        assert_eq!(FLAT.pick(polar(130.0, 23.0)), Some(1));
        assert_eq!(FLAT.pick(polar(130.0, 338.0)), Some(0));
        assert_eq!(FLAT.pick(polar(130.0, 337.0)), Some(7));
    }

    #[test]
    fn centre_selects_nothing_and_far_away_still_selects() {
        assert_eq!(FLAT.pick(Point::default()), None);
        assert_eq!(FLAT.pick(polar(71.0, 90.0)), None);
        assert_eq!(FLAT.pick(polar(2000.0, 90.0)), Some(2));
    }

    #[test]
    fn twisted_edges_are_drawn_where_they_are_picked() {
        for index in 0..TWISTED.count {
            let outline = TWISTED.outline(index, 0.0);
            // The first ten segments follow the left edge outwards.
            for segment in &outline.segments[..10] {
                let Segment::Line(p) = segment else { panic!("edge must be a line") };
                let (radius, angle) = (p.x.hypot(p.y), p.x.atan2(-p.y).to_degrees());
                assert_eq!(TWISTED.pick(polar(radius, angle + 0.5)), Some(index));
                assert_eq!(TWISTED.pick(polar(radius, angle - 0.5)), Some((index + 7) % 8));
            }
        }
    }

    #[test]
    fn wheel_stays_on_screen() {
        assert_eq!(place(Point::new(900.0, 500.0), SCREEN, 1.0), (Point::new(900.0, 500.0), 1.0));
        assert_eq!(place(Point::new(0.0, 1079.0), SCREEN, 1.0).0, Point::new(278.0, 802.0));
    }

    #[test]
    fn wheel_respects_a_monitor_left_of_the_primary() {
        let screen = Rect { left: -1920.0, top: 0.0, right: 0.0, bottom: 1080.0 };
        assert_eq!(place(Point::new(-5.0, 500.0), screen, 1.0).0, Point::new(-278.0, 500.0));
    }

    #[test]
    fn wheel_shrinks_on_a_small_screen() {
        let (centre, scale) = place(Point::new(10.0, 10.0), SCREEN, 2.5);
        assert!((scale - 1080.0 / 556.0).abs() < 1e-4);
        assert!((centre.y - 540.0).abs() < 0.01);
    }

    #[test]
    fn tabs_are_picked_where_they_are_drawn() {
        for wheel in [FLAT, TWISTED] {
            for slice in 0..wheel.count {
                for count in 1..=4 {
                    for tab in 0..count {
                        let middle = wheel.tab_middle(slice, count, tab);
                        for radius in [TAB_INNER, TAB_LABEL, REACH] {
                            for side in [-1.0, 1.0] {
                                let angle = middle + wheel.tab_bend(radius) + side * (TAB_STEP / 2.0 - 0.1);
                                assert_eq!(wheel.pick_tab(slice, count, polar(radius, angle), 0.0), Some(tab));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn tabs_read_left_to_right_and_downwards() {
        let place = |slice, tab| polar(TAB_LABEL, FLAT.tab_middle(slice, 4, tab));
        for slice in [0, 1, 3, 4, 5, 7] {
            assert!(place(slice, 0).x < place(slice, 3).x, "{slice}");
        }
        for slice in [2, 6] {
            assert!(place(slice, 0).y < place(slice, 3).y, "{slice}");
        }
    }

    #[test]
    fn slack_widens_the_arc() {
        // Two tabs above slice 0 reach 26 degrees to both sides.
        assert_eq!(FLAT.pick_tab(0, 2, polar(230.0, 30.0), 0.0), None);
        assert_eq!(FLAT.pick_tab(0, 2, polar(230.0, 30.0), 8.0), Some(1));
        assert_eq!(FLAT.pick_tab(0, 2, polar(230.0, -30.0), 8.0), Some(0));
        assert_eq!(FLAT.pick_tab(0, 0, polar(230.0, 0.0), 8.0), None);
    }
}
