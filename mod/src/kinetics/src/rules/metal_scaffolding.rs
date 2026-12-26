//! Metal scaffolding (`MetalScaffoldingBlock`, `MetalScaffoldingBlockItem`). No game types: the glue is
//! `machines/palettes.rs`.
//!
//! Unlike vanilla's it never falls and stands anywhere; only its `bottom` state is kept: the low layer of a scaffold with
//! nothing solid under it draws as a half-high platform, which joins the ones beside it.

use crate::{Dir, Pos};

/// `MetalScaffoldingBlockItem.updatePlacementContext`: how many blocks a sideways walk passes.
pub const REACH: i32 = 7;

/// `MetalScaffoldingBlock.updateShape` (and `ScaffoldingBlock.isBottom` on placing): neither its own kind nor a full top
/// below.
pub fn bottom(same_below: bool, sturdy_below: bool) -> bool {
    !same_below && !sturdy_below
}

/// Whether `block` is metal scaffolding.
pub fn is_scaffolding(block: &str) -> bool {
    matches!(block, "create:andesite_scaffolding" | "create:brass_scaffolding" | "create:copper_scaffolding")
}

/// What a walk finds in a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Same,
    Replaceable,
    Other,
}

/// `updatePlacementContext` for scaffolding clicked with its own item: where the new one goes. Up the column, or from its
/// top the way the player looks; sneaking, out of the face clicked. `None` where something is in the way or the world
/// ends.
pub fn next(clicked: Pos, face: Dir, inside: bool, looking: Dir, sneaking: bool, at: impl Fn(Pos) -> Option<Found>) -> Option<Pos> {
    let way = match (sneaking, face) {
        (true, face) if inside => face.opposite(),
        (true, face) => face,
        (false, Dir::Up) => looking,
        (false, _) => Dir::Up,
    };
    let n = way.normal();
    let mut pos = clicked;
    let mut sideways = 0;
    while sideways < REACH {
        pos = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
        match at(pos)? {
            Found::Same => {}
            Found::Replaceable => return Some(pos),
            Found::Other => return None,
        }
        if n[1] == 0 {
            sideways += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(same: &'static [Pos], other: &'static [Pos]) -> impl Fn(Pos) -> Option<Found> {
        move |pos| {
            (pos[1] < 10).then(|| {
                if same.contains(&pos) {
                    Found::Same
                } else if other.contains(&pos) {
                    Found::Other
                } else {
                    Found::Replaceable
                }
            })
        }
    }

    #[test]
    fn it_is_a_bottom_only_over_nothing_solid() {
        assert!(bottom(false, false));
        assert!(!bottom(true, false));
        assert!(!bottom(false, true));
    }

    #[test]
    fn a_click_on_its_side_stacks_it() {
        let at = world(&[[0, 0, 0], [0, 1, 0]], &[]);
        assert_eq!(next([0, 0, 0], Dir::North, false, Dir::East, false, &at), Some([0, 2, 0]));
        assert_eq!(next([0, 0, 0], Dir::North, false, Dir::East, false, world(&[], &[[0, 1, 0]])), None);
        // The top of the world.
        assert_eq!(next([0, 9, 0], Dir::North, false, Dir::East, false, &at), None);
    }

    #[test]
    fn a_click_on_its_top_goes_the_way_the_player_looks() {
        let at = world(&[[0, 0, 0], [1, 0, 0]], &[]);
        assert_eq!(next([0, 0, 0], Dir::Up, false, Dir::East, false, &at), Some([2, 0, 0]));
    }

    #[test]
    fn it_walks_seven_blocks_sideways_at_most() {
        let all = |pos: Pos| Some(if pos[0] < 7 { Found::Same } else { Found::Replaceable });
        assert_eq!(next([0, 0, 0], Dir::Up, false, Dir::East, false, all), Some([7, 0, 0]));
        assert_eq!(next([-1, 0, 0], Dir::Up, false, Dir::East, false, all), None);
    }

    #[test]
    fn sneaking_goes_out_of_the_face() {
        let at = world(&[[0, 0, 0]], &[]);
        assert_eq!(next([0, 0, 0], Dir::North, false, Dir::East, true, &at), Some([0, 0, -1]));
        assert_eq!(next([0, 0, 0], Dir::North, true, Dir::East, true, &at), Some([0, 0, 1]));
    }
}
