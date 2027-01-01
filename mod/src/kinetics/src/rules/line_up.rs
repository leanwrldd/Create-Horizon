//! How a placed block lines up with the shafts and pipes beside it. Ported from Create's `getStateForPlacement` of
//! `DirectionalKineticBlock`, `HorizontalKineticBlock`, `HorizontalAxisKineticBlock`, `DirectionalAxisKineticBlock`,
//! `CreativeMotorBlock`, `HandCrankBlock`, `MechanicalPressBlock`, `CuckooClockBlock`,
//! `HosePulleyBlock` and `PumpBlock` (MIT, the Creators of Create).
//!
//! No game types here: the glue (`machines/line_up.rs`) says on which sides a shaft end points in, or a pipe would join.
//! `RotatedPillarKineticBlock`'s rule is `encased::placement_axis`, the Encased Fan's `fan::placement`.

use crate::{Axis, Dir};

/// `Iterate.horizontalDirections`.
const HORIZONTAL: [Dir; 4] = [Dir::South, Dir::West, Dir::North, Dir::East];

/// How the player stood when they placed the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stance {
    /// `getNearestLookingDirection`.
    pub look: Dir,
    /// `getHorizontalDirection`.
    pub horizontal: Dir,
    pub sneaking: bool,
}

/// The last of `sides` that `joins`, unless two of them lie on different axes.
fn preferred(sides: impl IntoIterator<Item = Dir>, joins: impl Fn(Dir) -> bool) -> Option<Dir> {
    let mut found: Option<Dir> = None;
    for side in sides.into_iter().filter(|side| joins(*side)) {
        if found.is_some_and(|before| before.axis() != side.axis()) {
            return None;
        }
        found = Some(side);
    }
    found
}

/// `getPreferredFacing`, and with `.axis()` `getPreferredAxis`.
pub fn preferred_facing(shaft: impl Fn(Dir) -> bool) -> Option<Dir> {
    preferred(Dir::ALL, shaft)
}

/// `getPreferredHorizontalFacing`, and with `.axis()` `getPreferredHorizontalAxis`.
pub fn preferred_horizontal(shaft: impl Fn(Dir) -> bool) -> Option<Dir> {
    preferred(HORIZONTAL, shaft)
}

/// `DirectionalKineticBlock`: its back to the shaft, else to where the player looks; for a sneaking player the other way
/// round and never by the shaft.
pub fn directional(stance: Stance, shaft: impl Fn(Dir) -> bool) -> Dir {
    if stance.sneaking {
        return stance.look;
    }
    preferred_facing(shaft).unwrap_or(stance.look).opposite()
}

/// `CreativeMotorBlock`: its shaft end to the shaft.
pub fn motor(stance: Stance, shaft: impl Fn(Dir) -> bool) -> Dir {
    preferred_facing(shaft).filter(|_| !stance.sneaking).unwrap_or_else(|| directional(stance, |_| false))
}

/// `HandCrankBlock`, and the valve handles: out of the face clicked, else its back to the shaft.
pub fn crank(clicked: Dir, sneaking: bool, shaft: impl Fn(Dir) -> bool) -> Dir {
    preferred_facing(shaft).filter(|_| !sneaking).map_or(clicked, Dir::opposite)
}

/// `MechanicalPressBlock`.
pub fn press(stance: Stance, shaft: impl Fn(Dir) -> bool) -> Dir {
    preferred_horizontal(shaft).unwrap_or(stance.horizontal.opposite())
}

/// `CuckooClockBlock`.
pub fn clock(stance: Stance, shaft: impl Fn(Dir) -> bool) -> Dir {
    preferred_horizontal(shaft).unwrap_or(stance.horizontal).opposite()
}

/// `HorizontalAxisKineticBlock`.
pub fn horizontal_axis(stance: Stance, shaft: impl Fn(Dir) -> bool) -> Axis {
    preferred_horizontal(shaft).unwrap_or(stance.horizontal.clockwise_about(Axis::Y)).axis()
}

/// `HosePulleyBlock`: the shaft's side first, else a pipe's.
pub fn hose(stance: Stance, shaft: impl Fn(Dir) -> bool, pipe: impl Fn(Dir) -> bool) -> Dir {
    preferred_horizontal(shaft)
        .or_else(|| preferred_horizontal(pipe).map(Dir::opposite))
        .map_or(stance.horizontal.opposite(), |side| side.clockwise_about(Axis::Y).opposite())
}

/// `PumpBlock`: as any directional block, but towards the pipe beside it where that lies on another axis than the player's
/// look; of several the one nearest to facing the player, the last of equals.
pub fn pump(stance: Stance, shaft: impl Fn(Dir) -> bool, pipe: impl Fn(Dir) -> bool) -> Dir {
    let placed = directional(stance, shaft);
    if stance.sneaking {
        return placed;
    }
    let target = stance.look.opposite();
    // The distance between the two sides' unit vectors, in order.
    let far = |side: Dir| match side {
        _ if side == target => 0,
        _ if side.axis() == target.axis() => 2,
        _ => 1,
    };
    let best = Dir::ALL.into_iter().filter(|side| pipe(*side)).fold(None, |best: Option<Dir>, side| match best {
        Some(before) if far(side) > far(before) => best,
        _ => Some(side),
    });
    best.filter(|side| side.axis() != target.axis()).unwrap_or(placed)
}

/// `DirectionalAxisKineticBlock`: `(facing, axis_along_first)`. It faces the player whatever is beside it.
pub fn across(stance: Stance, shaft: impl Fn(Dir) -> bool) -> (Dir, bool) {
    let facing = directional(stance, |_| false);
    (facing, along_first(facing, stance, shaft, |_| false))
}

/// `DirectionalAxisKineticBlock`'s `axis_along_first` for a block that faces `facing`. `shaft` and `pipe` are
/// `prefersConnectionTo` with and without `shaftAxis`.
pub fn along_first(facing: Dir, stance: Stance, shaft: impl Fn(Dir) -> bool, pipe: impl Fn(Dir) -> bool) -> bool {
    if facing.axis() == Axis::Y {
        return preferred(HORIZONTAL, |side| shaft(side) || pipe(side.clockwise_about(Axis::Y)))
            .map_or(stance.horizontal.axis(), Dir::axis)
            == Axis::X;
    }
    let across = if facing.axis() == Axis::X { Dir::South } else { Dir::East };
    let joined = shaft(Dir::Up) || shaft(Dir::Down) || pipe(across) || pipe(across.opposite());
    (facing.axis() == Axis::X) == joined
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORTH: Stance = Stance { look: Dir::North, horizontal: Dir::North, sneaking: false };
    const SNEAKING: Stance = Stance { sneaking: true, ..NORTH };

    fn none(_: Dir) -> bool {
        false
    }
    fn at(sides: &[Dir]) -> impl Fn(Dir) -> bool + '_ {
        |side| sides.contains(&side)
    }

    #[test]
    fn shafts_on_two_axes_are_no_preference() {
        assert_eq!(preferred_facing(at(&[Dir::West, Dir::East])), Some(Dir::East));
        assert_eq!(preferred_facing(at(&[Dir::West, Dir::Up])), None);
        assert_eq!(preferred_horizontal(at(&[Dir::West, Dir::Up])), Some(Dir::West));
        assert_eq!(preferred_horizontal(at(&[Dir::North, Dir::South])), Some(Dir::North));
    }

    #[test]
    fn a_drill_turns_its_back_to_the_shaft_and_a_motor_its_front() {
        assert_eq!(directional(NORTH, none), Dir::South);
        assert_eq!(directional(NORTH, at(&[Dir::West])), Dir::East);
        assert_eq!(motor(NORTH, none), Dir::South);
        assert_eq!(motor(NORTH, at(&[Dir::West])), Dir::West);
        // Sneaking, the shaft doesn't count.
        assert_eq!(directional(SNEAKING, at(&[Dir::West])), Dir::North);
        assert_eq!(motor(SNEAKING, at(&[Dir::West])), Dir::North);
    }

    #[test]
    fn a_crank_goes_on_the_shaft_or_the_face_clicked() {
        assert_eq!(crank(Dir::Up, false, none), Dir::Up);
        assert_eq!(crank(Dir::Up, false, at(&[Dir::West])), Dir::East);
        assert_eq!(crank(Dir::Up, true, at(&[Dir::West])), Dir::Up);
    }

    #[test]
    fn horizontal_blocks_meet_the_shaft_sneaking_or_not() {
        for stance in [NORTH, SNEAKING] {
            assert_eq!(press(stance, none), Dir::South);
            assert_eq!(press(stance, at(&[Dir::West])), Dir::West);
            assert_eq!(clock(stance, none), Dir::South);
            assert_eq!(clock(stance, at(&[Dir::West])), Dir::East);
            assert_eq!(horizontal_axis(stance, none), Axis::X);
            assert_eq!(horizontal_axis(stance, at(&[Dir::North])), Axis::Z);
        }
    }

    #[test]
    fn a_hose_pulley_has_its_shaft_to_one_side_and_its_pipe_to_the_other() {
        assert_eq!(hose(NORTH, none, none), Dir::South);
        // `getCounterClockWise` of east is north.
        assert_eq!(hose(NORTH, at(&[Dir::East]), none), Dir::North);
        assert_eq!(hose(NORTH, none, at(&[Dir::West])), Dir::North);
        assert_eq!(hose(NORTH, at(&[Dir::East]), at(&[Dir::North])), Dir::North);
    }

    #[test]
    fn a_pump_faces_the_pipe_off_the_players_line() {
        assert_eq!(pump(NORTH, none, none), Dir::South);
        // A pipe in line with the look changes nothing.
        assert_eq!(pump(NORTH, none, at(&[Dir::North])), Dir::South);
        assert_eq!(pump(NORTH, none, at(&[Dir::West])), Dir::West);
        // One towards the player is nearer than one beside.
        assert_eq!(pump(NORTH, none, at(&[Dir::South, Dir::West])), Dir::South);
        // One behind is further off, and of two beside the last counts.
        assert_eq!(pump(NORTH, none, at(&[Dir::North, Dir::West, Dir::East])), Dir::East);
        assert_eq!(pump(SNEAKING, none, at(&[Dir::West])), Dir::North);
    }

    #[test]
    fn the_second_axis_follows_shafts_above_and_pipes_beside() {
        // Facing along x the shaft runs along z unless there is one above or below (the first of y and z).
        assert!(!along_first(Dir::East, NORTH, none, none));
        assert!(along_first(Dir::East, NORTH, at(&[Dir::Up]), none));
        assert!(!along_first(Dir::East, NORTH, at(&[Dir::South]), none));
        assert!(along_first(Dir::East, NORTH, none, at(&[Dir::South])));
        // Facing along z it runs along x unless so.
        assert!(along_first(Dir::North, NORTH, none, none));
        assert!(!along_first(Dir::North, NORTH, at(&[Dir::Down]), none));
        // Facing up or down it runs along x for a shaft there or a pipe across from it.
        assert!(!along_first(Dir::Down, NORTH, none, none));
        assert!(along_first(Dir::Down, NORTH, at(&[Dir::West]), none));
        assert!(along_first(Dir::Down, NORTH, none, at(&[Dir::South])));
        assert!(!along_first(Dir::Down, NORTH, at(&[Dir::West, Dir::North]), none));
        // With nothing there, for a player who faces east or west.
        let down = Stance { look: Dir::Down, horizontal: Dir::East, sneaking: false };
        assert_eq!(across(down, none), (Dir::Up, true));
        assert_eq!(across(NORTH, at(&[Dir::Up])), (Dir::South, false));
        assert_eq!(across(SNEAKING, none), (Dir::North, true));
    }
}
