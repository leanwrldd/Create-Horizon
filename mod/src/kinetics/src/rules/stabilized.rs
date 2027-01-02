//! What hangs from a Mechanical Bearing on a structure that turns about the same axis: it goes where the bearing goes and
//! keeps its orientation, as the cabins of a big wheel do. Ported from Create (MIT, the Creators of Create), 6.0.10:
//! `Contraption.moveBearing`, `onEntityCreated`, `canBeStabilized` of `BearingContraption`, `ClockworkContraption` and
//! `MountedContraption`, `StabilizedContraption` and `AbstractContraptionEntity.disassemble`.
//!
//! Create makes a contraption entity of its own of it, riding the other. Here it stays a part of the structure it hangs on:
//! its blocks are in the same list, in the same frame, and [`Hung`] says which they are.
//!
//! Known differences from Create:
//! - What hangs shares the storage of the structure it hangs on (Create keeps an inventory for each).
//! - On a cart only what hangs from a bearing that faces up or down keeps its orientation. From one on its side it is a
//!   rigid part of the structure, so over two coupled carts on a slope it is not level.

use crate::rules::collider::StructurePose;
use std::collections::HashSet;

use crate::rules::contraption::{self, Config, Fail, Found, Transform, World, add, sub};
use crate::rules::solid::Snap;
use crate::rules::super_glue::GlueBox;
use crate::{Axis, Dir, Pos};

/// One bearing of a structure and what hangs from it, all relative to the structure's anchor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hung {
    pub bearing: Pos,
    /// The bearing's facing: what hangs begins on that side of it.
    pub facing: Dir,
    pub cells: Vec<Pos>,
    /// The Super Glue that holds it.
    pub glue: Vec<GlueBox>,
}

/// `BearingContraption.canBeStabilized`: a bearing that faces `facing` at `local`, on a structure a bearing facing `own`
/// turns. One right in front of it that faces back isn't.
pub fn on_bearing(own: Dir, facing: Dir, local: Pos) -> bool {
    !(facing.opposite() == own && local == [0; 3]) && facing.axis() == own.axis()
}

/// `ClockworkContraption.canBeStabilized`, on a hand of a clock that faces `own`.
pub fn on_clock(own: Dir, facing: Dir, local: Pos) -> bool {
    local != [0; 3] && add(local, facing.normal()) != [0; 3] && facing.axis() == own.axis()
}

/// `MountedContraption.canBeStabilized`, for the ones that differ from a rigid part (see the header).
pub fn on_cart(facing: Dir) -> bool {
    facing.axis() == Axis::Y
}

/// `StabilizedContraption.assemble`: what the bearing at `pos` holds, once the structure it is on has left the world. A
/// bearing on it holds its own rigidly.
pub fn search(world: &dyn World, pos: Pos, facing: Dir) -> Result<Found, Fail> {
    let start = add(pos, facing.normal());
    let frontier = match world.state(start) {
        Some(state) if contraption::is_brittle(world, &state) => Vec::new(),
        _ => vec![start],
    };
    let config =
        Config { forced: None, anchoring: &|_| false, frontier, preexisting: 0, known: HashSet::new(), stabilized: None };
    contraption::search(world, &config)
}

/// Which of `hung` the block at `local` belongs to.
pub fn index_of(hung: &[Hung], local: Pos) -> Option<usize> {
    hung.iter().position(|part| part.cells.contains(&local))
}

/// The transform `hung` is set down with when its structure is with `parent`: the bearing goes where the structure's turn
/// takes it, what hangs from it keeps its place beside it.
pub fn transform(parent: &Transform, bearing: Pos) -> Transform {
    Transform::translation(sub(parent.apply(bearing), bearing))
}

/// The cell the block at `local` of a structure lands in as `parent` sets it down with what hangs on it.
pub fn landed(hung: &[Hung], parent: &Transform, local: Pos) -> Pos {
    match index_of(hung, local) {
        Some(part) => transform(parent, hung[part].bearing).apply(local),
        None => parent.apply(local),
    }
}

/// [`transform`] for who stands on it.
pub fn snap(parent: &Snap, bearing: Pos) -> Snap {
    let cell = parent.apply(centre(bearing)).map(|c| c.floor() as i32);
    Snap { offset: sub(cell, bearing), axis: None, angle: 0 }
}

/// Where the anchor cell's corner would be for what hangs from `bearing`, which only slides, now and a tick ago.
pub fn slide(pose: &StructurePose, bearing: Pos) -> ([f64; 3], [f64; 3]) {
    let middle = centre(bearing);
    let corner = |at: [f64; 3]| [0, 1, 2].map(|i| at[i] - middle[i]);
    (corner(pose.to_global_vector(middle, 1.0, false)), corner(pose.to_global_vector(middle, 0.0, true)))
}

fn centre(pos: Pos) -> [f64; 3] {
    pos.map(|c| f64::from(c) + 0.5)
}

/// How far from the anchor along any axis a block of `hung` can get as the structure turns, in blocks.
pub fn reach(hung: &[Hung]) -> i32 {
    let far = |part: &Hung| {
        let out = part.bearing.iter().map(|c| f64::from(c * c)).sum::<f64>().sqrt().ceil() as i32;
        let beside = part.cells.iter().flat_map(|cell| sub(*cell, part.bearing)).map(i32::abs).max().unwrap_or(0);
        out + beside
    };
    hung.iter().map(far).max().unwrap_or(0)
}

/// The key the part `index` of the structure known by `key` has in tables of structures: a place no block has.
pub fn part_key(key: Pos, index: usize) -> Pos {
    [key[0], key[1].wrapping_add(PART_STEP.wrapping_mul(index as i32 + 1)), key[2]]
}

/// More than the height of any world.
const PART_STEP: i32 = 10_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seat_lands_with_the_part_it_is_in() {
        let hung = [cabin([6, 0, 0])];
        let quarter = Transform::from_angle([10, 20, 30], Axis::Z, 90.0);
        let seat = hung[0].cells[0];
        let bearing = quarter.apply([6, 0, 0]);
        // The cabin's as far from its bearing as it was; the arm's turned with the arm.
        assert_eq!(landed(&hung, &quarter, seat), add(bearing, sub(seat, [6, 0, 0])));
        assert_eq!(landed(&hung, &quarter, [-3, 1, 0]), quarter.apply([-3, 1, 0]));
    }

    fn cabin(bearing: Pos) -> Hung {
        let cell = |by: Pos| add(bearing, by);
        Hung { bearing, facing: Dir::North, cells: vec![cell([0, 0, -1]), cell([0, -1, -1]), cell([0, -2, -1])], glue: Vec::new() }
    }

    #[test]
    fn a_bearing_on_the_same_axis_lets_hang() {
        assert!(on_bearing(Dir::North, Dir::North, [0; 3]));
        assert!(on_bearing(Dir::North, Dir::South, [3, 0, 0]));
        assert!(!on_bearing(Dir::North, Dir::South, [0; 3]), "right in front, facing back");
        assert!(!on_bearing(Dir::North, Dir::Up, [3, 0, 0]));
        assert!(on_clock(Dir::North, Dir::North, [3, 0, 0]));
        assert!(!on_clock(Dir::North, Dir::North, [0; 3]) && !on_clock(Dir::North, Dir::South, [0, 0, -1]));
        assert!(on_cart(Dir::Up) && on_cart(Dir::Down) && !on_cart(Dir::East));
    }

    #[test]
    fn a_block_is_found_in_its_cabin() {
        let hung = [cabin([5, 0, 0]), cabin([0, 5, 0])];
        assert_eq!(index_of(&hung, [0, 4, -1]), Some(1));
        assert_eq!(index_of(&hung, [5, 0, 0]), None, "the bearing is the wheel's");
    }

    #[test]
    fn a_cabin_hangs_below_its_bearing_wherever_the_wheel_stops() {
        for quarters in 0..4 {
            let wheel = Transform { offset: [10, 64, 10], axis: Axis::Z, quarters };
            let down = transform(&wheel, [5, 0, 0]);
            let bearing = wheel.apply([5, 0, 0]);
            assert_eq!(down.apply([5, -2, -1]), add(bearing, [0, -2, -1]), "{quarters}");
        }
    }

    #[test]
    fn who_stands_in_it_goes_where_its_blocks_go() {
        for (angle, quarters) in [(0.0, 0), (80.0, 1), (178.0, 2), (-91.0, 3)] {
            let wheel = Transform { offset: [10, 64, 10], axis: Axis::Z, quarters };
            let parent = Snap::new([10.0, 64.0, 10.0], Some(Axis::Z), angle);
            assert_eq!(snap(&parent, [5, 1, 0]).offset, transform(&wheel, [5, 1, 0]).offset, "{angle}");
        }
    }

    #[test]
    fn it_slides_round_as_the_wheel_turns() {
        let pose = StructurePose::turning([0.0; 3], Axis::Z, 90.0, 0.0);
        let (now, before) = slide(&pose, [5, 0, 0]);
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
        assert!(near(before, [0.0; 3]), "{before:?}");
        // The bearing went from (5, 0) to (0, 5).
        assert!(near(now, [-5.0, 5.0, 0.0]), "{now:?}");
    }

    #[test]
    fn the_reach_takes_in_the_cabin_at_its_farthest() {
        assert_eq!(reach(&[]), 0);
        assert_eq!(reach(&[cabin([5, 0, 0]), cabin([3, 4, 0])]), 7);
        assert_eq!(reach(&[cabin([3, 3, 0])]), 7);
    }

    #[test]
    fn parts_have_keys_of_their_own() {
        let keys = [part_key([1, 64, 2], 0), part_key([1, 64, 2], 1), part_key([1, 65, 2], 0), [1, 64, 2]];
        assert!(keys.iter().enumerate().all(|(i, key)| !keys[i + 1..].contains(key)));
        assert!(keys[..3].iter().all(|key| key[1] > 4096));
    }
}
