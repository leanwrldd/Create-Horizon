//! The moving half of `SchematicTransformation`: a Schematic's hologram glides to where it is moved, turned and mirrored,
//! and the tools look for it where it is seen. [`Motion`] is the eased state, [`Pose`] one moment of it: from the
//! template's own space (its lower corner at the origin, unturned) to the world and back. No game types.
//!
//! Known difference from Create, for the README: `toLocalSpace` puts a structure mirrored both ways half a block off when its
//! sides are odd and even; here it is the exact inverse of what is drawn.

use crate::rules::schematic_transform::Transformation;

/// The chase speed of all three (`0.45f`, `Chaser.EXP`).
const SPEED: f64 = 0.45;
/// Where `Chaser.EXP` ends the chase.
const CLOSE: f64 = 0.01;

/// Where the structure stands at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Where the unturned lower corner is.
    pub pos: [f64; 3],
    /// Half the sides (x and z): the middle.
    pub origin: [f64; 2],
    /// `getRotationOffset(true)`: from the middle to what it turns about.
    pub offset: [f64; 2],
    /// Degrees about y.
    pub turn: f64,
    /// The sizes along x and z, negative when mirrored (`scaleFrontBack`, `scaleLeftRight`).
    pub scale: [f64; 2],
}

/// Sine and cosine, exact for a quarter turn.
fn sin_cos(degrees: f64) -> (f64, f64) {
    let quarters = degrees.rem_euclid(360.0) / 90.0;
    match quarters {
        0.0 => (0.0, 1.0),
        1.0 => (1.0, 0.0),
        2.0 => (0.0, -1.0),
        3.0 => (-1.0, 0.0),
        _ => degrees.to_radians().sin_cos(),
    }
}

/// `VecHelper.rotate(.., Axis.Y)` of x and z.
pub fn turned([x, z]: [f64; 2], degrees: f64) -> [f64; 2] {
    let (s, c) = sin_cos(degrees);
    [x * c + z * s, z * c - x * s]
}

impl Pose {
    /// What leaves everything where it is.
    pub const AT_REST: Pose = Pose { pos: [0.0; 3], origin: [0.0; 2], offset: [0.0; 2], turn: 0.0, scale: [1.0; 2] };

    /// Mirrored both ways is a half turn, and is drawn as one.
    fn half_turned(&self) -> bool {
        self.scale[0] < 0.0 && self.scale[1] < 0.0
    }

    /// `applyTransformations` with the mirrored renderers' own mirror.
    pub fn to_world(&self, p: [f64; 3]) -> [f64; 3] {
        let sign = if self.half_turned() { 1.0 } else { -1.0 };
        let v = [p[0], p[2]];
        let v: [f64; 2] = std::array::from_fn(|i| sign * self.offset[i] + self.scale[i] * (v[i] - self.origin[i]));
        let v = turned(v, self.turn);
        [
            self.pos[0] + self.origin[0] + self.offset[0] + v[0],
            self.pos[1] + p[1],
            self.pos[2] + self.origin[1] + self.offset[1] + v[1],
        ]
    }

    /// `toLocalSpace`.
    pub fn to_local(&self, w: [f64; 3]) -> [f64; 3] {
        let sign = if self.half_turned() { 1.0 } else { -1.0 };
        let v = [w[0] - self.pos[0], w[2] - self.pos[2]];
        let v = turned(std::array::from_fn(|i| v[i] - self.origin[i] - self.offset[i]), -self.turn);
        let p: [f64; 2] = std::array::from_fn(|i| {
            // Halfway through a flip the structure has no depth.
            let scale = if self.scale[i].abs() < 1e-3 { 1e-3_f64.copysign(self.scale[i]) } else { self.scale[i] };
            (v[i] - sign * self.offset[i]) / scale + self.origin[i]
        });
        [p[0], w[1] - self.pos[1], p[1]]
    }

    /// The same place with its mirrors taken out, for what looks the same mirrored: a box round the structure.
    pub fn unmirrored(&self) -> Pose {
        let turn = self.turn + if self.half_turned() { 180.0 } else { 0.0 };
        Pose { turn, scale: self.scale.map(f64::abs), ..*self }
    }

    /// The turning and sizing alone, by rows.
    pub fn linear(&self) -> [[f64; 3]; 3] {
        let (s, c) = sin_cos(self.turn);
        let [fb, lr] = self.scale;
        [[c * fb, 0.0, s * lr], [0.0, 1.0, 0.0], [-s * fb, 0.0, c * lr]]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Still {
    pos: [f64; 3],
    turn: f64,
    scale: [f64; 2],
}

impl Still {
    fn wanted(t: &Transformation) -> Still {
        Still { pos: t.target.map(f64::from), turn: f64::from(t.rotation), scale: [f64::from(t.scale_fb), f64::from(t.scale_lr)] }
    }
}

/// The eased values, this tick's and the last one's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    now: Still,
    before: Still,
}

/// `Chaser.EXP`.
fn chase(value: f64, target: f64) -> f64 {
    let left = target - value;
    if left.abs() < CLOSE { target } else { value + left * SPEED }
}

fn lerp(partial: f64, from: f64, to: f64) -> f64 {
    from + (to - from) * partial
}

impl Motion {
    /// `init`: everything where it is wanted.
    pub fn at(t: &Transformation) -> Motion {
        let still = Still::wanted(t);
        Motion { now: still, before: still }
    }

    /// `startAt`: at the new place at once; a turn goes on.
    pub fn start_at(&mut self, t: &Transformation) {
        self.now.pos = Still::wanted(t).pos;
        self.before.pos = self.now.pos;
    }

    /// `SchematicTransformation.tick`.
    pub fn tick(&mut self, t: &Transformation) {
        let wanted = Still::wanted(t);
        self.before = self.now;
        // The short way round, as an angular `LerpedFloat` goes.
        let left = (wanted.turn - self.now.turn + 180.0).rem_euclid(360.0) - 180.0;
        let turn = chase(self.now.turn, self.now.turn + left);
        self.now = Still {
            pos: std::array::from_fn(|i| chase(self.now.pos[i], wanted.pos[i])),
            turn: if left.abs() < CLOSE { wanted.turn } else { turn },
            scale: std::array::from_fn(|i| chase(self.now.scale[i], wanted.scale[i])),
        };
        if self.now.turn == wanted.turn && left.abs() < CLOSE {
            // The same turn by another number: no spinning round between the two.
            self.before.turn = wanted.turn - left;
        }
    }

    /// Where it is seen `partial` of the way from the last tick to this one.
    pub fn pose(&self, t: &Transformation, partial: f64) -> Pose {
        let (a, b) = (&self.before, &self.now);
        Pose {
            pos: std::array::from_fn(|i| lerp(partial, a.pos[i], b.pos[i])),
            turn: lerp(partial, a.turn, b.turn),
            scale: std::array::from_fn(|i| lerp(partial, a.scale[i], b.scale[i])),
            origin: t.middle(),
            offset: t.rotation_offset(true),
        }
    }

    /// Whether it stands still where it is wanted.
    pub fn settled(&self, t: &Transformation) -> bool {
        let wanted = Still::wanted(t);
        self.now == wanted && self.before == wanted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::schematic_transform::{Mirror, Rotation};

    const ROTATIONS: [Rotation; 4] =
        [Rotation::None, Rotation::Clockwise90, Rotation::Clockwise180, Rotation::Counterclockwise90];

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn at_rest_a_block_is_shown_where_the_printer_puts_it() {
        for size in [[3, 2, 3], [3, 2, 4], [4, 1, 3], [2, 2, 6]] {
            for rotation in ROTATIONS {
                for (fb, lr) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                    let mut t = Transformation::new([7, 64, -3], rotation, Mirror::None, size);
                    (t.scale_fb, t.scale_lr) = (fb, lr);
                    let pose = Motion::at(&t).pose(&t, 0.5);
                    for p in [[0, 0, 0], [1, 1, 2], [size[0] - 1, 0, size[2] - 1]] {
                        let world = pose.to_world(p.map(|n| f64::from(n) + 0.5));
                        assert!(close(world, t.shown_centre(p, size)), "{size:?} {rotation:?} {fb} {lr} {p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn what_goes_out_comes_back_at_any_moment() {
        let mut t = Transformation::new([7, 64, -3], Rotation::Clockwise90, Mirror::LeftRight, [3, 2, 4]);
        let mut motion = Motion::at(&t);
        t.rotate90(true);
        t.flip_z();
        t.shift([5, 1, 0]);
        for _ in 0..30 {
            motion.tick(&t);
            for partial in [0.0, 0.3, 1.0] {
                let pose = motion.pose(&t, partial);
                if pose.scale.iter().any(|s| s.abs() < 1e-3) {
                    continue;
                }
                let p = [0.25, 1.5, 3.75];
                assert!(close(pose.to_local(pose.to_world(p)), p));
            }
        }
        assert!(motion.settled(&t));
    }

    #[test]
    fn the_box_round_it_is_the_same_box_without_the_mirrors() {
        let size = [3.0, 2.0, 4.0];
        for (fb, lr) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            let mut t = Transformation::new([0, 0, 0], Rotation::Clockwise90, Mirror::None, [3, 2, 4]);
            (t.scale_fb, t.scale_lr) = (fb, lr);
            let pose = Motion::at(&t).pose(&t, 1.0);
            let span = |pose: &Pose| {
                let (a, b) = (pose.to_world([0.0; 3]), pose.to_world(size));
                [0, 1, 2].map(|i| (a[i].min(b[i]), a[i].max(b[i])))
            };
            assert_eq!(span(&pose), span(&pose.unmirrored()));
        }
    }

    #[test]
    fn three_quick_turns_go_the_short_way() {
        let mut t = Transformation::new([0, 0, 0], Rotation::None, Mirror::None, [3, 3, 3]);
        let mut motion = Motion::at(&t);
        for _ in 0..3 {
            t.rotate90(false);
        }
        motion.tick(&t);
        assert_eq!(motion.pose(&t, 1.0).turn, -40.5);
        for _ in 0..30 {
            motion.tick(&t);
        }
        // Settled by the number the tools use, without a spin.
        assert!(motion.settled(&t));
        assert_eq!(motion.pose(&t, 0.5).turn, 270.0);
    }

    #[test]
    fn a_move_glides_and_a_new_place_is_taken_at_once() {
        let mut t = Transformation::new([0, 0, 0], Rotation::None, Mirror::None, [3, 3, 3]);
        let mut motion = Motion::at(&t);
        t.shift([10, 0, 0]);
        motion.tick(&t);
        assert!((motion.pose(&t, 1.0).pos[0] - 4.5).abs() < 1e-9);
        assert!((motion.pose(&t, 0.5).pos[0] - 2.25).abs() < 1e-9);
        motion.start_at(&t);
        assert_eq!(motion.pose(&t, 0.0).pos, [10.0, 0.0, 0.0]);
    }
}
