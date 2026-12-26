//! Create's sliding doors (`SlidingDoorBlock`, `SlidingDoorBlockEntity`, `SlidingDoorRenderer`): how far a leaf has gone, where
//! it is drawn and how a double door's leaves follow redstone together. No game types; the glue is `machines/sliding_door.rs`.
//!
//! A door is a model of its chunk only while it is shut (`visible`); its block entity draws it on the way and while it's open.
//! The andesite and copper doors fold in two instead of sliding.

use crate::{Axis, Dir};

/// How far a leaf goes a tick, 0 shut and 1 open (`animation.chase(open ? 1 : 0, .15f, Chaser.LINEAR)`).
pub const SPEED: f32 = 0.15;

/// The volume of the thud of a door that has shut (`showBlockModel`).
pub const SHUT_VOLUME: f32 = 0.5;

/// `SlidingDoorBlock.isFoldingDoor`: registered with `folds` true.
pub fn folds(name: &str) -> bool {
    matches!(name, "create:andesite_door" | "create:copper_door")
}

fn goal(open: bool) -> f32 {
    if open { 1.0 } else { 0.0 }
}

/// Where a leaf at `value` is `ticks` ticks later.
pub fn chase(value: f32, open: bool, ticks: f32) -> f32 {
    let (goal, step) = (goal(open), SPEED * ticks.max(0.0));
    if goal > value { (value + step).min(goal) } else { (value - step).max(goal) }
}

/// A tick of a door on the server (`SlidingDoorBlockEntity.tick`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    pub value: f32,
    /// What `visible` becomes, if it changes.
    pub visible: Option<bool>,
    /// It has just shut: `IRON_DOOR_CLOSE`.
    pub thud: bool,
}

/// Something else than the door's own click (redstone, a villager) opens a door without hiding its model, so that is done
/// here; a shut door that is hidden though nothing moves (one saved by an older version) is shown again without a sound.
pub fn tick(value: f32, open: bool, visible: bool) -> Tick {
    let next = chase(value, open, 1.0);
    let shut = !open && next == 0.0;
    let wanted = shut || (!open && visible);
    Tick { value: next, visible: (wanted != visible).then_some(wanted), thud: shut && !visible && value != 0.0 }
}

/// The redstone of a door and of the pair it is a leaf of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    /// The leaf's own `powered`.
    pub own: bool,
    /// Whether either leaf is powered (`isDoorPowered`).
    pub either: bool,
}

/// `neighborChanged` for a leaf of a double door: what `open` becomes when the power has changed since `last` (`None` for a
/// door just placed, which opens if it is powered). The game itself sets `open` to the leaf's own power before this.
pub fn follow(last: Option<Power>, now: Power, open: bool) -> Option<bool> {
    let changed = match last {
        None => now.either,
        Some(last) => last != now,
    };
    (changed && open != now.either).then_some(now.either)
}

/// A leaf as a client draws it, moved on by time so that it needs no ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    from: f32,
    since: f64,
    open: bool,
    seen: f64,
    moving: f64,
}

/// A door that wasn't looked at for this long is found where it goes.
const FORGOTTEN: f64 = 10.0;
/// How long a door that shut is still drawn while its chunk is built (`bridgeTicks`).
const BRIDGE: f64 = 2.0;

impl Leaf {
    /// A door first seen (`startWithValue`).
    pub fn new(open: bool, now: f64) -> Leaf {
        Leaf { from: goal(open), since: now, open, seen: now, moving: f64::MIN }
    }

    fn at(&self, now: f64) -> f32 {
        chase(self.from, self.open, (now - self.since) as f32)
    }

    /// The door is seen at the time `now` (ticks): how far it is, or `None` while its block's own model shows.
    pub fn look(&mut self, open: bool, visible: bool, now: f64) -> Option<f32> {
        if !(0.0..FORGOTTEN).contains(&(now - self.seen)) {
            *self = Leaf::new(open, now);
        } else if open != self.open {
            *self = Leaf { from: self.at(now), since: now, open, ..*self };
        }
        self.seen = now;
        let value = self.at(now);
        if open || !visible || value > 0.0 {
            self.moving = now;
        }
        (now - self.moving < BRIDGE).then_some(value)
    }

    pub fn last_seen(&self) -> f64 {
        self.seen
    }
}

/// A step of a pose, in blocks and degrees about the vertical edge at the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Move([f32; 3]),
    TurnY(f32),
}

fn along(dir: Dir, by: f32) -> [f32; 3] {
    dir.normal().map(|n| n as f32 * by)
}

/// The step out of the frame that every door takes first (`value2 * 1 / 32f`).
fn out(facing: Dir, value: f32) -> [f32; 3] {
    along(facing, (value * 10.0).clamp(0.0, 1.0) / 32.0)
}

/// Where a sliding leaf is, from its shut place.
pub fn slide(facing: Dir, hinge_right: bool, value: f32) -> [f32; 3] {
    let right = facing.clockwise_about(Axis::Y);
    let aside = along(if hinge_right { right } else { right.opposite() }, value * value * 13.0 / 16.0);
    let out = out(facing, value);
    [0, 1, 2].map(|i| aside[i] + out[i])
}

/// How much lower the upper half and a folding door are drawn, so that they don't fight the block above (`1 / 512f`).
pub const DOWN: f32 = 1.0 / 512.0;

/// The two halves of a folding door: whether the model is `fold_left` (else `fold_right`), and its pose from the lower block's
/// corner.
pub fn fold(facing: Dir, hinge_right: bool, value: f32) -> [(bool, Vec<Op>); 2] {
    let f = if hinge_right { -1.0 } else { 1.0 };
    let square = value * value;
    [true, false].map(|left| {
        let mut ops = vec![Op::Move([0.0, -DOWN, 0.0]), Op::Move(out(facing, value))];
        let angle = crate::rules::steam_engine::horizontal_angle(facing.clockwise_about(Axis::Y));
        ops.extend([Op::Move([0.5; 3]), Op::TurnY(angle), Op::Move([-0.5; 3])]);
        if hinge_right {
            ops.push(Op::Move([0.0, 0.0, 1.0]));
        }
        ops.push(Op::TurnY(91.0 * f * square));
        if !left {
            ops.extend([Op::Move([0.0, 0.0, f / 2.0]), Op::TurnY(-181.0 * f * square)]);
        }
        if hinge_right {
            ops.push(Op::Move([0.0, 0.0, -0.5]));
        }
        (left != hinge_right, ops)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_door_takes_seven_ticks_and_shuts_with_a_thud() {
        let mut value = 0.0;
        let first = tick(value, true, true);
        assert_eq!(first.visible, Some(false), "redstone opened it");
        for _ in 0..7 {
            assert!(value < 1.0);
            value = tick(value, true, false).value;
        }
        assert_eq!(value, 1.0);
        for left in (0..7).rev() {
            let step = tick(value, false, false);
            assert_eq!((step.visible, step.thud), if left == 0 { (Some(true), true) } else { (None, false) });
            value = step.value;
        }
        assert_eq!(tick(0.0, false, true), Tick { value: 0.0, visible: None, thud: false });
        assert_eq!(tick(0.0, false, false), Tick { value: 0.0, visible: Some(true), thud: false }, "an old save");
    }

    #[test]
    fn a_double_door_follows_the_power_of_either_leaf() {
        let power = |own, either| Power { own, either };
        let off = power(false, false);
        // The other leaf got power, and lost it again.
        assert_eq!(follow(Some(off), power(false, true), false), Some(true));
        assert_eq!(follow(Some(power(false, true)), off, true), Some(false));
        // This one lost its own while the other has it: the game shut it.
        assert_eq!(follow(Some(power(true, true)), power(false, true), false), Some(true));
        // Opened by hand, nothing about the power changed.
        assert_eq!(follow(Some(off), off, true), None);
        assert_eq!(follow(None, off, true), None);
        assert_eq!(follow(None, power(false, true), false), Some(true));
    }

    #[test]
    fn a_client_moves_it_from_where_it_was() {
        let mut leaf = Leaf::new(false, 100.0);
        assert_eq!(leaf.look(false, true, 101.0), None, "shut: the block's own model");
        assert_eq!(leaf.look(true, false, 102.0), Some(0.0));
        assert_eq!(leaf.look(true, false, 104.0), Some(0.3));
        assert_eq!(leaf.look(false, false, 105.0), Some(0.45000002));
        assert!(leaf.look(false, false, 107.0).is_some_and(|value| value > 0.0));
        assert_eq!(leaf.look(false, true, 108.5), Some(0.0), "until its chunk is built");
        assert_eq!(leaf.look(false, true, 109.5), None);
        // Opened while nobody looked.
        assert_eq!(leaf.look(true, false, 200.0), Some(1.0));
    }

    #[test]
    fn a_leaf_slides_away_from_the_other_and_a_fold_ends_beside_its_hinge() {
        assert_eq!(slide(Dir::South, true, 1.0), [-0.8125, 0.0, 0.03125]);
        assert_eq!(slide(Dir::South, false, 1.0), [0.8125, 0.0, 0.03125]);
        assert_eq!(slide(Dir::South, false, 0.0), [0.0; 3]);
        // Shut, the two halves of the model stand side by side in the doorway.
        for right in [false, true] {
            let halves = fold(Dir::East, right, 0.0);
            assert_eq!([halves[0].0, halves[1].0], [!right, right]);
        }
    }
}
