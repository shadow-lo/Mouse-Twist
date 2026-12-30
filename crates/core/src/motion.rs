//! Animation of the wheel. Only the picture moves; what is selected never
//! waits for it.

use crate::machine::Scene;
use crate::theme::{Animation, Opening};

/// How far each movement has come, from 0 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pose {
    pub open: f32,
    /// How far each slice is raised.
    pub slices: Vec<f32>,
    pub arc: f32,
    pub tabs: Vec<f32>,
    arc_slice: Option<usize>,
}

impl Pose {
    /// The end of all movements.
    pub fn settled(scene: &Scene, slices: usize) -> Self {
        let mut pose = Self::default();
        pose.settle(scene, slices);
        pose
    }

    pub fn settle(&mut self, scene: &Scene, slices: usize) {
        self.advance(scene, slices, 1.0, &Animation { open: Opening::None, open_ms: 0, hover_ms: 0 });
    }

    /// Moves on by some milliseconds. Returns true while there is more to come.
    pub fn advance(&mut self, scene: &Scene, slices: usize, ms: f32, animation: &Animation) -> bool {
        let slice = scene.arc.as_ref().map(|arc| arc.slice);
        let tabs = scene.arc.as_ref().map_or(0, |arc| arc.tabs.len());
        if self.arc_slice != slice {
            (self.arc_slice, self.arc) = (slice, 0.0);
            self.tabs.clear();
        }
        self.slices.resize(slices, 0.0);
        self.tabs.resize(tabs, 0.0);

        let open_ms = if animation.open == Opening::None { 0 } else { animation.open_ms };
        let mut moving = approach(&mut self.open, 1.0, ms, open_ms);
        // The arc follows the hand, so it is a little faster than the wheel.
        moving |= approach(&mut self.arc, if slice.is_some() { 1.0 } else { 0.0 }, ms, open_ms * 3 / 4);
        for (raised, selected) in [(&mut self.slices, scene.hover), (&mut self.tabs, scene.tab)] {
            for (index, value) in raised.iter_mut().enumerate() {
                moving |= approach(value, if Some(index) == selected { 1.0 } else { 0.0 }, ms, animation.hover_ms);
            }
        }
        moving
    }
}

fn approach(value: &mut f32, target: f32, ms: f32, duration: u32) -> bool {
    let step = if duration == 0 { 1.0 } else { ms / duration as f32 };
    *value = if *value < target { (*value + step).min(target) } else { (*value - step).max(target) };
    *value != target
}

/// Fast at first, then slowing down.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::SceneArc;
    use crate::menu::{Run, Tab};

    const TIMES: Animation = Animation { open: Opening::Pop, open_ms: 100, hover_ms: 50 };

    fn scene(hover: Option<usize>, arc: Option<usize>) -> Scene {
        let tab = Tab::new("A", "file", Run::CopyPath { path: String::new() });
        let arc = arc.map(|slice| SceneArc { slice, tabs: vec![tab.clone(), tab] });
        Scene { hover, arc, ..Scene::default() }
    }

    #[test]
    fn everything_arrives_in_time() {
        let mut pose = Pose::default();
        let target = scene(Some(1), None);
        assert!(pose.advance(&target, 3, 25.0, &TIMES));
        assert_eq!((pose.open, pose.slices.as_slice()), (0.25, [0.0, 0.5, 0.0].as_slice()));
        assert!(pose.advance(&target, 3, 25.0, &TIMES));
        assert!(!pose.advance(&target, 3, 60.0, &TIMES));
        assert_eq!(pose, Pose::settled(&target, 3));
    }

    #[test]
    fn the_old_slice_sinks_while_the_new_one_rises() {
        let mut pose = Pose::settled(&scene(Some(0), None), 2);
        assert!(pose.advance(&scene(Some(1), None), 2, 10.0, &TIMES));
        assert!((pose.slices[0] - 0.8).abs() < 1e-5 && (pose.slices[1] - 0.2).abs() < 1e-5);
    }

    #[test]
    fn another_arc_starts_from_the_beginning() {
        let mut pose = Pose::settled(&scene(Some(0), Some(0)), 2);
        assert_eq!((pose.arc, pose.tabs.len()), (1.0, 2));
        assert!(pose.advance(&scene(Some(1), Some(1)), 2, 15.0, &TIMES));
        assert!((pose.arc - 0.2).abs() < 1e-5);
        pose.settle(&scene(None, None), 2);
        assert_eq!((pose.arc, pose.tabs.len()), (0.0, 0));
    }

    #[test]
    fn without_animation_the_first_picture_is_the_last() {
        let still = Animation { open: Opening::None, open_ms: 300, hover_ms: 0 };
        let mut pose = Pose::default();
        assert!(!pose.advance(&scene(Some(0), Some(0)), 2, 1.0, &still));
        assert_eq!((ease(0.0), ease(1.0)), (0.0, 1.0));
    }
}
