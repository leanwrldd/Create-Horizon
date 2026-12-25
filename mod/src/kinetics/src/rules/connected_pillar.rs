//! The stone palettes' pillars (`ConnectedPillarBlock`, `LayeredBlock`): four states say which sides of a pillar join
//! the pillar beside it, and the connected texture (`ct_blocks.rs`) reads them. No game types: the glue is
//! `machines/palettes.rs`.
//!
//! Two columns join on a side only when they run exactly as far as each other: next to every block of the one is a
//! block of the other, and they end together. So a change at one end can change the whole column.
//!
//! - `updateColumn` works a block's four states out from the world ([`column`]).
//! - `updateShape` copies them from a neighbour along the axis, and one from a neighbour beside it ([`shape`]), which
//!   carries a change along both columns.
//! - `getStateForPlacement` runs `updateColumn`, and a tick after `onPlace` the column's lowest block does again
//!   ([`is_lowest`]).
//!
//! Difference from Create: `onRemove` recomputes the blocks above and below a removed pillar. The game's removal hook
//! can't write blocks here, so [`shape`] recomputes when the neighbour along the axis is no longer the pillar, which is
//! asked at the same moment. For any other block changing there it finds the same states again.

use crate::rules::ct_blocks::pillar_side;
use crate::{Axis, Dir, Pos};

/// The four states, in the order of [`Joined`].
pub const SIDES: [&str; 4] = ["north", "south", "east", "west"];
/// `updateColumn`'s reach each way.
pub const REACH: usize = 1000;

/// What each of [`SIDES`] is.
pub type Joined = [bool; 4];

/// The pillars around, as `canConnect` sees them: the same block along the same axis.
pub trait Pillars {
    /// Whether the block at `pos` connects to the pillar asked about; `None` where the level isn't loaded.
    fn connects(&self, pos: Pos) -> Option<bool>;
}

fn plus(pos: Pos, side: Dir) -> Pos {
    let n = side.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

/// The two ways along an axis, the negative one first (`Iterate.directionsInAxis` has the positive first; the answer
/// is the same).
fn along(axis: Axis) -> [Dir; 2] {
    match axis {
        Axis::X => [Dir::West, Dir::East],
        Axis::Y => [Dir::Down, Dir::Up],
        Axis::Z => [Dir::North, Dir::South],
    }
}

/// The index in [`SIDES`] of the state for the world side `side`; `None` along the axis.
fn index(axis: Axis, side: Dir) -> Option<usize> {
    let key = pillar_side(axis, side)?;
    SIDES.iter().position(|name| *name == key)
}

/// `updateColumn` for the pillar at `pos` along `axis`, which counts as there whatever the world has yet.
pub fn column(level: &dyn Pillars, pos: Pos, axis: Axis) -> Joined {
    let mut joined = [false; 4];
    for side in Dir::ALL {
        if let Some(i) = index(axis, side) {
            joined[i] = along(axis).into_iter().all(|way| ends_together(level, pos, side, way));
        }
    }
    joined
}

/// Whether the column of `pos` and the one on `side` of it go equally far towards `way`.
fn ends_together(level: &dyn Pillars, pos: Pos, side: Dir, way: Dir) -> bool {
    let mut at = pos;
    for _ in 0..REACH {
        let here = if at == pos { Some(true) } else { level.connects(at) };
        // `if (!level.isLoaded(currentPos)) break;`
        let Some(here) = here else { return true };
        let beside = level.connects(plus(at, side)).unwrap_or(false);
        if !here && !beside {
            return true;
        }
        if here != beside {
            return false;
        }
        at = plus(at, way);
    }
    true
}

/// The neighbour whose change `updateShape` is told about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neighbour {
    /// It doesn't connect.
    Other,
    /// The same pillar along the same axis, with its states.
    Pillar(Joined),
}

/// `updateShape`: the states after the neighbour towards `side` changed.
pub fn shape(level: &dyn Pillars, pos: Pos, axis: Axis, now: Joined, side: Dir, neighbour: Neighbour) -> Joined {
    match (index(axis, side), neighbour) {
        (None, Neighbour::Pillar(theirs)) => theirs,
        (None, Neighbour::Other) => column(level, pos, axis),
        (Some(i), Neighbour::Other) => with(now, i, false),
        (Some(i), Neighbour::Pillar(theirs)) => {
            let back = index(axis, side.opposite()).is_some_and(|i| theirs[i]);
            with(now, i, back)
        }
    }
}

fn with(mut joined: Joined, i: usize, on: bool) -> Joined {
    joined[i] = on;
    joined
}

/// Whether the tick after `onPlace` recomputes this block: it is the lowest of its column (the furthest towards
/// negative).
pub fn is_lowest(level: &dyn Pillars, pos: Pos, axis: Axis) -> bool {
    level.connects(plus(pos, along(axis)[0])) != Some(true)
}

/// Whether `block` is one of the pillars.
pub fn is_pillar(block: &str) -> bool {
    block.strip_prefix("create:").and_then(|name| name.strip_suffix("_pillar")).is_some_and(|stone| !stone.contains("quartz"))
}

/// `LayeredBlock.getStateForPlacement`: the axis of the face clicked, or of the same pillar clicked while not
/// sneaking.
pub fn placed_axis(face: Dir, clicked: Option<Axis>, sneaking: bool) -> Axis {
    clicked.filter(|_| !sneaking).unwrap_or(face.axis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    struct World(HashSet<Pos>);

    impl Pillars for World {
        fn connects(&self, pos: Pos) -> Option<bool> {
            Some(self.0.contains(&pos))
        }
    }

    fn world(columns: &[(i32, std::ops::Range<i32>)]) -> World {
        World(columns.iter().flat_map(|(x, ys)| ys.clone().map(|y| [*x, y, 0])).collect())
    }

    const EAST: Joined = [false, false, true, false];
    const NONE: Joined = [false; 4];

    #[test]
    fn columns_join_only_when_equally_long() {
        let level = world(&[(0, 0..4), (1, 0..4)]);
        for y in 0..4 {
            assert_eq!(column(&level, [0, y, 0], Axis::Y), EAST);
            assert_eq!(column(&level, [1, y, 0], Axis::Y), [false, false, false, true]);
        }
        let level = world(&[(0, 0..4), (1, 0..3)]);
        assert_eq!(column(&level, [0, 0, 0], Axis::Y), NONE);
        assert_eq!(column(&level, [1, 0, 0], Axis::Y), NONE);
        // Lower at the bottom counts as well.
        assert_eq!(column(&world(&[(0, 0..4), (1, 1..4)]), [0, 3, 0], Axis::Y), NONE);
    }

    #[test]
    fn a_pillar_being_placed_counts_as_there() {
        let level = world(&[(0, 0..3), (1, 0..4)]);
        assert_eq!(column(&level, [0, 3, 0], Axis::Y), EAST);
    }

    #[test]
    fn it_stops_where_the_world_is_not_loaded() {
        struct Edge;
        impl Pillars for Edge {
            fn connects(&self, pos: Pos) -> Option<bool> {
                (pos[1] < 5).then_some(pos[1] >= 0 && (0..2).contains(&pos[0]) && pos[2] == 0)
            }
        }
        assert_eq!(column(&Edge, [0, 2, 0], Axis::Y), EAST);
    }

    #[test]
    fn a_change_travels_along_the_column_and_across() {
        let level = world(&[(0, 0..4), (1, 0..4)]);
        // From the block above: everything it says.
        assert_eq!(shape(&level, [0, 1, 0], Axis::Y, NONE, Dir::Up, Neighbour::Pillar(EAST)), EAST);
        // From the block beside: what it says of this side.
        let west = [false, false, false, true];
        assert_eq!(shape(&level, [0, 1, 0], Axis::Y, NONE, Dir::East, Neighbour::Pillar(west)), EAST);
        assert_eq!(shape(&level, [0, 1, 0], Axis::Y, EAST, Dir::East, Neighbour::Pillar(NONE)), NONE);
        assert_eq!(shape(&level, [0, 1, 0], Axis::Y, EAST, Dir::East, Neighbour::Other), NONE);
        // Nothing beside it on the other sides leaves the rest alone.
        assert_eq!(shape(&level, [0, 1, 0], Axis::Y, EAST, Dir::North, Neighbour::Other), EAST);
    }

    #[test]
    fn taking_the_top_off_one_column_parts_them() {
        let level = world(&[(0, 0..3), (1, 0..4)]);
        assert_eq!(shape(&level, [0, 2, 0], Axis::Y, EAST, Dir::Up, Neighbour::Other), NONE);
    }

    #[test]
    fn only_the_lowest_is_recomputed() {
        let level = world(&[(0, 0..3)]);
        assert!(is_lowest(&level, [0, 0, 0], Axis::Y));
        assert!(!is_lowest(&level, [0, 1, 0], Axis::Y));
        assert!(is_lowest(&level, [0, 1, 0], Axis::X));
    }

    #[test]
    fn a_pillar_goes_on_along_the_one_clicked() {
        assert_eq!(placed_axis(Dir::East, None, false), Axis::X);
        assert_eq!(placed_axis(Dir::East, Some(Axis::Y), false), Axis::Y);
        assert_eq!(placed_axis(Dir::East, Some(Axis::Y), true), Axis::X);
    }

    #[test]
    fn the_pillars_are_the_stones_ones() {
        assert!(is_pillar("create:limestone_pillar"));
        assert!(!is_pillar("minecraft:quartz_pillar"));
        assert!(!is_pillar("create:limestone"));
    }
}
