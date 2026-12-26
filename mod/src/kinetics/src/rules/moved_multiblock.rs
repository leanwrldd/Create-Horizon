//! What becomes of a tank or a vault, a block made of many, that a structure set down (`Contraption.captureMultiblock`,
//! `translateMultiblockControllers`). No game types.
//!
//! Its controller is always the corner with the smallest coordinates. Turned about Y it is still one tank, but another
//! block may be that corner now, and takes over the controller's data. Turned over it is another shape, so its blocks
//! stand alone and find each other again on their next tick.
//!
//! Known differences from Create:
//! - A tank that was turned over keeps its fluid spread over its blocks ([`share`]). Create leaves all of it in the old
//!   controller, which spills what is more than the new tank it ends up in holds.

use std::collections::BTreeMap;

use crate::rules::contraption::Transform;
use crate::{Axis, Pos};

/// Whether a block of this name is one of a multi-block that is kept by its controller's position.
pub fn is_multiblock(name: &str) -> bool {
    matches!(name, "create:fluid_tank" | "create:creative_fluid_tank" | "create:item_vault")
}

/// Whether the structure was turned over: about X or Z, by less than a whole turn.
pub fn turned_over(transform: &Transform) -> bool {
    transform.axis != Axis::Y && transform.quarters.rem_euclid(4) != 0
}

/// One multi-block of the structure, by positions in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub controller: Pos,
    /// Its blocks, the controller among them, in order of position.
    pub members: Vec<Pos>,
}

/// The multi-blocks of a structure, from each block's position and its controller's.
pub fn group(blocks: impl IntoIterator<Item = (Pos, Pos)>) -> Vec<Moved> {
    let mut groups: BTreeMap<Pos, Vec<Pos>> = BTreeMap::new();
    for (block, controller) in blocks {
        groups.entry(controller).or_default().push(block);
    }
    groups
        .into_iter()
        .map(|(controller, mut members)| {
            members.sort_unstable();
            Moved { controller, members }
        })
        .collect()
}

/// The block of the structure that is the controller where it lands: the one that comes to the corner with the smallest
/// coordinates. The old one if none does (a multi-block that is not whole).
pub fn new_controller(moved: &Moved, transform: &Transform) -> Pos {
    let landed: Vec<(Pos, Pos)> = moved.members.iter().map(|&p| (transform.apply(p), p)).collect();
    let corner = landed
        .iter()
        .map(|(at, _)| *at)
        .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]);
    landed.iter().find(|(at, _)| Some(*at) == corner).map_or(moved.controller, |(_, local)| *local)
}

/// `amount` of a fluid over `blocks` blocks that hold `each`: full ones first.
pub fn share(amount: i32, blocks: usize, each: i32) -> Vec<i32> {
    let mut left = amount;
    (0..blocks)
        .map(|_| {
            let here = left.clamp(0, each);
            left -= here;
            here
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tank() -> Moved {
        let blocks = (0..2).flat_map(|x| (0..3).flat_map(move |y| (0..2).map(move |z| [x + 1, y, z])));
        group(blocks.map(|p| (p, [1, 0, 0]))).remove(0)
    }

    #[test]
    fn blocks_are_grouped_by_their_controller() {
        let groups = group([([1, 0, 0], [0, 0, 0]), ([5, 0, 0], [5, 0, 0]), ([0, 0, 0], [0, 0, 0])]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].members, [[0, 0, 0], [1, 0, 0]]);
    }

    #[test]
    fn the_smallest_corner_is_the_controller_after_each_turn() {
        let tank = tank();
        for quarters in 0..4 {
            let transform = Transform { offset: [10, 64, -3], axis: Axis::Y, quarters };
            let at = transform.apply(new_controller(&tank, &transform));
            for member in &tank.members {
                let landed = transform.apply(*member);
                assert!((0..3).all(|i| landed[i] >= at[i] && landed[i] < at[i] + [2, 3, 2][i]), "{quarters}");
            }
        }
        let still = Transform { offset: [0, 5, 0], axis: Axis::Y, quarters: 0 };
        assert_eq!(new_controller(&tank, &still), [1, 0, 0]);
        let half = Transform { quarters: 2, ..still };
        assert_eq!(new_controller(&tank, &half), [2, 0, 1]);
    }

    #[test]
    fn only_a_turn_about_a_flat_axis_turns_it_over() {
        let turned = |axis, quarters| turned_over(&Transform { offset: [0; 3], axis, quarters });
        assert!(turned(Axis::X, 1) && turned(Axis::Z, 2) && !turned(Axis::Y, 1) && !turned(Axis::X, 4));
    }

    #[test]
    fn no_fluid_is_lost_when_it_is_shared() {
        assert_eq!(share(20_000, 4, 8000), [8000, 8000, 4000, 0]);
        assert_eq!(share(32_000, 4, 8000).iter().sum::<i32>(), 32_000);
        assert_eq!(share(0, 2, 8000), [0, 0]);
    }
}
