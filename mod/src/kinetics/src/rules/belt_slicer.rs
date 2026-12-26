//! Changing a belt that lies already: the Wrench takes a block off an end or cuts the belt in two, a Belt Connector adds a block
//! to an end or joins two belts, a Shaft goes through a middle block and the Wrench takes it out again.
//!
//! Ported from Create 6.0.10 (`mc1.21.1/dev`, MIT): `BeltSlicer` and `BeltBlock.useItemOn` / `onWrenched`. What changes in the
//! world is decided here; `belt.rs` sets the blocks, and each belt finds its length again on its next tick.
//!
//! Create lets a cut without the shafts or the connector in the inventory put back what it took and do nothing; here it is
//! counted first.

use crate::belt::{Inventory, Item, MAX_LENGTH, Part, Slope};
use crate::rules::belt_slope;
use crate::{Axis, Dir};

/// One block of a belt as it is clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clicked {
    pub facing: Dir,
    pub slope: Slope,
    pub part: Part,
    pub casing: bool,
    /// Its place from the start, and how many blocks the belt has.
    pub index: i32,
    pub length: i32,
}

/// What a click does; the block beside the clicked one is `forward` of it (towards the end) or before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// The click goes on to what else the item does.
    Pass,
    /// Nothing, and nothing else either.
    Fail,
    /// The clicked end goes, and the block beside it is the end.
    Shorten { forward: bool },
    /// The belt is cut between the clicked block and the one beside it.
    Split { forward: bool },
    /// The block beside the clicked end is to belong to the belt too.
    Grow { forward: bool },
}

impl Clicked {
    /// Which half of the block a point is in, from the middle of the block: the one towards the end.
    fn towards_end(self, from_middle: [f64; 3]) -> bool {
        let step = belt_slope::step(self.facing, self.slope);
        (0..3).map(|i| from_middle[i] * f64::from(step[i])).sum::<f64>() > 0.0
    }

    /// `BeltSlicer.hoveringEnd`: the outer half of an end.
    pub fn on_end(self, from_middle: [f64; 3]) -> bool {
        matches!(self.part, Part::Start | Part::End) && self.towards_end(from_middle) == (self.part == Part::End)
    }

    /// `BeltSlicer.useWrench`, for a click on the side `face`, at `from_middle` from the middle of the block.
    pub fn wrench(self, face: Dir, from_middle: [f64; 3]) -> Cut {
        if self.casing && face != Dir::Up || self.part == Part::Pulley && face.axis() != Axis::Y {
            return Cut::Pass;
        }
        if self.length <= 2 {
            return Cut::Fail;
        }
        if self.on_end(from_middle) {
            return Cut::Shorten { forward: self.part == Part::Start };
        }
        let forward = self.towards_end(from_middle);
        let last = self.length - 1;
        if self.index == 0 || self.index == 1 && !forward || self.index == last || self.index == last - 1 && forward {
            return Cut::Fail;
        }
        Cut::Split { forward }
    }

    /// `BeltSlicer.useConnector` up to what lies past the end: whether the click asks for one block more.
    pub fn connector(self, from_middle: [f64; 3]) -> Cut {
        if self.length >= MAX_LENGTH {
            Cut::Fail
        } else if self.on_end(from_middle) {
            Cut::Grow { forward: self.part == Part::End }
        } else {
            Cut::Pass
        }
    }
}

/// The shafts a cut needs: one for each side that had none.
pub fn shafts_for_cut(clicked: Part, beside: Part) -> u32 {
    u32::from(!clicked.has_pulley()) + u32::from(!beside.has_pulley())
}

/// `beltStatesCompatible`: whether two belts end to end can be one. Some(true) when the second has to be turned round.
pub fn joins(first: (Dir, Slope), second: (Dir, Slope)) -> Option<bool> {
    let turned = first.0 != second.0;
    let fits = match (first.1, second.1) {
        (Slope::Upward, Slope::Downward) | (Slope::Downward, Slope::Upward) => first.0 == second.0.opposite(),
        (Slope::Upward, Slope::Upward) | (Slope::Downward, Slope::Downward) => !turned,
        (a, b) => a == b && first.0.axis() == second.0.axis(),
    };
    fits.then_some(turned)
}

/// `flipBelt`: the same block of a belt that runs the other way.
pub fn flipped(facing: Dir, slope: Slope, part: Part) -> (Dir, Slope, Part) {
    let slope = match slope {
        Slope::Upward => Slope::Downward,
        Slope::Downward => Slope::Upward,
        other => other,
    };
    let part = match part {
        Part::Start => Part::End,
        Part::End => Part::Start,
        other => other,
    };
    (facing.opposite(), slope, part)
}

fn sorted<S>(positive: bool, items: impl IntoIterator<Item = Item<S>>) -> Inventory<S> {
    let mut inventory = Inventory { items: Vec::new(), positive };
    items.into_iter().for_each(|item| inventory.insert(item));
    inventory
}

fn moved<S>(mut item: Item<S>, by: f32) -> Item<S> {
    item.pos += by;
    item
}

/// The items after the end block went: what stays, and what comes off (flung past the new end, or left lying where the old start
/// was).
pub fn shorten_items<S>(inventory: Inventory<S>, length: i32, start_went: bool) -> (Inventory<S>, Vec<Item<S>>) {
    let positive = inventory.positive;
    let (stay, off): (Vec<_>, Vec<_>) = if start_went {
        inventory.items.into_iter().map(|item| moved(item, -1.0)).partition(|item| item.pos > 0.0)
    } else {
        inventory.items.into_iter().partition(|item| item.pos <= (length - 1) as f32)
    };
    (sorted(positive, stay), off)
}

/// The items of the two belts a cut leaves, the second one starting at block `second_start` of the old belt.
pub fn split_items<S>(inventory: Inventory<S>, second_start: i32) -> (Inventory<S>, Inventory<S>) {
    let positive = inventory.positive;
    let (second, first): (Vec<_>, Vec<_>) = inventory.items.into_iter().partition(|item| item.pos > second_start as f32);
    (sorted(positive, first), sorted(positive, second.into_iter().map(|item| moved(item, -(second_start as f32)))))
}

/// The items of a belt turned round (`Reverse items`).
pub fn flip_items<S>(inventory: Inventory<S>, length: i32) -> Inventory<S> {
    let turned = inventory.items.into_iter().map(|mut item| {
        item.pos = length as f32 - item.pos;
        item
    });
    sorted(!inventory.positive, turned)
}

/// The items of two belts that are one now, `first` with `first_length` blocks before `second`. A block added in front of a belt is
/// a `first` with one block and nothing on it.
pub fn join_items<S>(first: Inventory<S>, first_length: i32, second: Inventory<S>) -> Inventory<S> {
    let positive = if first.items.is_empty() { second.positive } else { first.positive };
    let second = second.items.into_iter().map(|item| moved(item, first_length as f32));
    sorted(positive, first.items.into_iter().chain(second))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EAST: [f64; 3] = [0.3, 0.2, 0.1];
    const WEST: [f64; 3] = [-0.3, 0.2, 0.1];

    fn belt(part: Part, index: i32, length: i32) -> Clicked {
        Clicked { facing: Dir::East, slope: Slope::Horizontal, part, casing: false, index, length }
    }

    fn items(at: &[f32]) -> Inventory<u8> {
        sorted(true, at.iter().enumerate().map(|(i, pos)| Item { pos: *pos, ..Item::dropped(i as u8, 0, 0, true) }))
    }

    fn places(inventory: &Inventory<u8>) -> Vec<f32> {
        inventory.items.iter().map(|item| item.pos).collect()
    }

    #[test]
    fn the_outer_half_of_an_end_comes_off() {
        assert_eq!(belt(Part::End, 4, 5).wrench(Dir::Up, EAST), Cut::Shorten { forward: false });
        assert_eq!(belt(Part::Start, 0, 5).wrench(Dir::Up, WEST), Cut::Shorten { forward: true });
        assert_eq!(belt(Part::End, 4, 5).wrench(Dir::Up, WEST), Cut::Fail, "one block can't be a belt");
        assert_eq!(belt(Part::End, 1, 2).wrench(Dir::Up, EAST), Cut::Fail);
    }

    #[test]
    fn a_cut_leaves_two_blocks_on_each_side() {
        assert_eq!(belt(Part::Middle, 1, 5).wrench(Dir::Up, WEST), Cut::Fail);
        assert_eq!(belt(Part::Middle, 1, 5).wrench(Dir::Up, EAST), Cut::Split { forward: true });
        assert_eq!(belt(Part::Middle, 3, 5).wrench(Dir::Up, WEST), Cut::Split { forward: false });
        assert_eq!(belt(Part::Middle, 3, 5).wrench(Dir::Up, EAST), Cut::Fail);
    }

    #[test]
    fn a_casing_and_a_pulley_are_wrenched_from_the_side_instead() {
        let cased = Clicked { casing: true, ..belt(Part::Middle, 2, 5) };
        assert_eq!(cased.wrench(Dir::North, EAST), Cut::Pass);
        assert_eq!(cased.wrench(Dir::Up, EAST), Cut::Split { forward: true });
        assert_eq!(belt(Part::Pulley, 2, 5).wrench(Dir::North, EAST), Cut::Pass);
        assert_eq!(belt(Part::Pulley, 2, 5).wrench(Dir::Down, EAST), Cut::Split { forward: true });
    }

    #[test]
    fn a_connector_grows_an_end_up_to_the_longest_belt() {
        assert_eq!(belt(Part::End, 4, 5).connector(EAST), Cut::Grow { forward: true });
        assert_eq!(belt(Part::Start, 0, 5).connector(WEST), Cut::Grow { forward: false });
        assert_eq!(belt(Part::Middle, 2, 5).connector(WEST), Cut::Pass);
        assert_eq!(belt(Part::End, 19, 20).connector(EAST), Cut::Fail);
    }

    #[test]
    fn a_cut_wants_a_shaft_where_there_was_none() {
        assert_eq!(shafts_for_cut(Part::Middle, Part::Middle), 2);
        assert_eq!(shafts_for_cut(Part::Pulley, Part::Middle), 1);
        assert_eq!(shafts_for_cut(Part::Pulley, Part::Pulley), 0);
    }

    #[test]
    fn belts_join_in_one_line_on_one_slope() {
        use Slope::{Downward, Horizontal, Upward, Vertical};
        assert_eq!(joins((Dir::East, Horizontal), (Dir::East, Horizontal)), Some(false));
        assert_eq!(joins((Dir::East, Horizontal), (Dir::West, Horizontal)), Some(true));
        assert_eq!(joins((Dir::East, Horizontal), (Dir::North, Horizontal)), None);
        assert_eq!(joins((Dir::East, Upward), (Dir::West, Downward)), Some(true));
        assert_eq!(joins((Dir::East, Upward), (Dir::West, Upward)), None);
        assert_eq!(joins((Dir::East, Upward), (Dir::East, Horizontal)), None);
        assert_eq!(joins((Dir::East, Vertical), (Dir::West, Vertical)), Some(true));
        assert_eq!(flipped(Dir::East, Upward, Part::Start), (Dir::West, Downward, Part::End));
    }

    #[test]
    fn a_turned_belt_still_goes_through_the_same_blocks() {
        for slope in [Slope::Horizontal, Slope::Upward, Slope::Downward, Slope::Vertical, Slope::Sideways] {
            let (facing, other, _) = flipped(Dir::South, slope, Part::Middle);
            let (a, b) = (belt_slope::step(Dir::South, slope), belt_slope::step(facing, other));
            assert_eq!(a, b.map(|v| -v), "{slope:?}");
        }
    }

    #[test]
    fn items_keep_their_place_in_the_world() {
        let (left, off) = shorten_items(items(&[0.5, 2.5, 4.2]), 5, false);
        assert_eq!((places(&left), off.len()), (vec![2.5, 0.5], 1));
        let (left, off) = shorten_items(items(&[0.5, 2.5]), 5, true);
        assert_eq!((places(&left), off.len()), (vec![1.5], 1));

        let (first, second) = split_items(items(&[0.5, 1.5, 2.5, 4.5]), 2);
        assert_eq!((places(&first), places(&second)), (vec![1.5, 0.5], vec![2.5, 0.5]));

        assert_eq!(places(&flip_items(items(&[0.5, 2.0]), 3)), vec![1.0, 2.5], "the list runs the other way too");
        let one = join_items(items(&[0.5]), 2, items(&[0.5, 1.5]));
        assert_eq!(places(&one), vec![3.5, 2.5, 0.5]);
    }
}
