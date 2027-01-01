//! The Schematic And Quill in hand on the client (`SchematicAndQuillHandler`): the two corners, what Ctrl and the wheel do to
//! them, and the box shown. No game types.

use crate::rules::schematic_structure::Pos;
use crate::rules::schematic_tools::{LOOK_RANGE, ahead, trace_until};
use crate::Dir;

/// A box round the blocks chosen.
pub type Span = ([f64; 3], [f64; 3]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Sneaking: the corners are forgotten (`abort`).
    Discarded,
    /// Both corners are set: the name screen.
    Prompt,
    NoTarget,
    First,
    Second,
}

impl Click {
    /// The line over the hotbar.
    pub const fn line(self) -> Option<(&'static str, &'static str)> {
        match self {
            Click::Discarded => Some(("schematicAndQuill.abort", "Selection removed")),
            Click::Prompt => None,
            Click::NoTarget => Some(("schematicAndQuill.noTarget", "Hold Ctrl to choose blocks in the air")),
            Click::First => Some(("schematicAndQuill.firstPos", "First corner set")),
            Click::Second => Some(("schematicAndQuill.secondPos", "Second corner set")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quill {
    pub first: Option<Pos>,
    pub second: Option<Pos>,
    /// The block the next click takes.
    target: Option<Pos>,
    /// The side of the box looked at.
    face: Option<Dir>,
    /// How far ahead Ctrl chooses.
    pub range: i32,
}

impl Quill {
    pub const NEW: Quill = Quill { first: None, second: None, target: None, face: None, range: 10 };

    /// The corners in order.
    fn corners(&self) -> Option<(Pos, Pos)> {
        let (a, b) = (self.first?, self.second?);
        Some(([0, 1, 2].map(|i| a[i].min(b[i])), [0, 1, 2].map(|i| a[i].max(b[i]))))
    }

    /// `tick`: what is looked at. `target` is the block under the crosshair, or the one in the air.
    pub fn look(&mut self, eye: [f64; 3], yaw: f32, pitch: f32, target: Option<Pos>) {
        self.target = target;
        self.face = self.corners().and_then(|(low, high)| {
            // `expandTowards(1, 1, 1).inflate(.45f)`.
            let within = |p: [f64; 3]| {
                (0..3).all(|i| p[i] >= f64::from(low[i]) - 0.45 && p[i] < f64::from(high[i]) + 1.45)
            };
            let inside = within(eye);
            let (_, face) =
                trace_until(eye, ahead(eye, yaw, pitch, LOOK_RANGE), |pos| inside ^ within(pos.map(|n| f64::from(n) + 0.5)))?;
            Some(if inside { face.opposite() } else { face })
        });
    }

    /// `onMouseInput`.
    pub fn click(&mut self, sneaking: bool) -> Click {
        if sneaking {
            self.discard();
            return Click::Discarded;
        }
        if self.second.is_some() {
            return Click::Prompt;
        }
        let Some(target) = self.target else { return Click::NoTarget };
        if self.first.is_some() {
            self.second = Some(target);
            return Click::Second;
        }
        self.first = Some(target);
        Click::First
    }

    pub fn discard(&mut self) {
        (self.first, self.second, self.face) = (None, None, None);
    }

    /// `mouseScrolled` with Ctrl, from a camera at `eye`: the box's size when a side of it moved.
    pub fn wheel(&mut self, delta: f64, eye: [f64; 3]) -> Option<Pos> {
        let Some((mut low, mut high)) = self.corners() else {
            self.range = (f64::from(self.range) + delta).clamp(1.0, 100.0) as i32;
            return None;
        };
        let face = self.face?;
        let inside = (0..3).all(|i| eye[i] >= f64::from(low[i]) && eye[i] < f64::from(high[i]));
        let delta = if inside { -delta } else { delta };
        // Away from zero: a touchpad's 0.9 is a step.
        let step = (if delta > 0.0 { delta.ceil() } else { delta.floor() }).clamp(-1000.0, 1000.0) as i32;
        let axis = face.axis().index();
        if face.sign() > 0 {
            high[axis] = (high[axis] - step).max(low[axis]);
        } else {
            low[axis] += step;
            high[axis] = high[axis].max(low[axis]);
        }
        (self.first, self.second) = (Some(low), Some(high));
        Some([0, 1, 2].map(|i| high[i] - low[i] + 1))
    }

    /// `getCurrentSelectionBox`, and the side that stands out.
    pub fn shown(&self) -> Option<(Span, Option<Dir>)> {
        let (a, b) = match (self.first, self.second) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => (a, self.target.unwrap_or(a)),
            _ => self.target.map(|at| (at, at))?,
        };
        let low = [0, 1, 2].map(|i| f64::from(a[i].min(b[i])));
        let high = [0, 1, 2].map(|i| f64::from(a[i].max(b[i]) + 1));
        Some(((low, high), self.face))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed() -> Quill {
        Quill { first: Some([4, 64, 0]), second: Some([1, 66, 3]), ..Quill::NEW }
    }

    #[test]
    fn two_clicks_make_a_box_and_a_third_asks_for_its_name() {
        let mut quill = Quill::NEW;
        assert_eq!(quill.click(false), Click::NoTarget);
        assert_eq!(quill.shown(), None);
        quill.look([0.0; 3], 0.0, 0.0, Some([4, 64, 0]));
        assert_eq!(quill.shown(), Some((([4.0, 64.0, 0.0], [5.0, 65.0, 1.0]), None)));
        assert_eq!(quill.click(false), Click::First);
        quill.look([0.0; 3], 0.0, 0.0, Some([1, 66, 3]));
        assert_eq!(quill.shown(), Some((([1.0, 64.0, 0.0], [5.0, 67.0, 4.0]), None)));
        assert_eq!(quill.click(false), Click::Second);
        quill.look([0.0; 3], 0.0, 0.0, None);
        assert_eq!(quill.click(false), Click::Prompt);
        assert_eq!(quill.click(true), Click::Discarded);
        assert_eq!((quill.first, quill.second), (None, None));
    }

    #[test]
    fn the_wheel_moves_the_side_looked_at() {
        let mut quill = boxed();
        let eye = [20.0, 65.5, 1.5];
        // Nothing looked at: nothing moves.
        quill.look(eye, -90.0, 0.0, None);
        assert_eq!(quill.wheel(1.0, eye), None);
        // The east side, looked at from the east: up pushes it away, down pulls it nearer.
        quill.look(eye, 90.0, 0.0, None);
        assert_eq!(quill.shown().unwrap().1, Some(Dir::East));
        assert_eq!(quill.wheel(1.0, eye), Some([3, 3, 4]));
        assert_eq!(quill.wheel(-3.0, eye), Some([6, 3, 4]));
        assert_eq!((quill.first, quill.second), (Some([1, 64, 0]), Some([6, 66, 3])));
        // Never thinner than a block.
        assert_eq!(quill.wheel(50.0, eye), Some([1, 3, 4]));
    }

    #[test]
    fn the_west_side_moves_the_other_corner() {
        let mut quill = boxed();
        let eye = [-20.0, 65.5, 1.5];
        quill.look(eye, -90.0, 0.0, None);
        assert_eq!(quill.shown().unwrap().1, Some(Dir::West));
        assert_eq!(quill.wheel(-0.2, eye), Some([5, 3, 4]));
        assert_eq!(quill.first, Some([0, 64, 0]));
        assert_eq!(quill.wheel(9.0, eye), Some([1, 3, 4]));
    }

    #[test]
    fn from_inside_it_is_the_side_ahead_and_the_wheel_turns_round() {
        let mut quill = boxed();
        let eye = [3.5, 65.5, 1.5];
        quill.look(eye, -90.0, 0.0, None);
        assert_eq!(quill.shown().unwrap().1, Some(Dir::East));
        assert_eq!(quill.wheel(1.0, eye), Some([5, 3, 4]));
    }

    #[test]
    fn before_the_box_the_wheel_is_the_distance() {
        let mut quill = Quill::NEW;
        quill.wheel(3.0, [0.0; 3]);
        assert_eq!(quill.range, 13);
        quill.wheel(-400.0, [0.0; 3]);
        assert_eq!(quill.range, 1);
    }
}
