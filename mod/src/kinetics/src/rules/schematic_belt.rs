//! How a Schematicannon prints a belt (`SchematicannonBlockEntity.stripBeltIfNotLast`, `launchBlockOrBelt`,
//! `LaunchedItem.ForBelt`): the shafts of its pulleys are printed as they come, and the last of them to be reached carries the belt
//! itself, which is laid across the others when it lands. No game types.
//!
//! Known differences from Create, for the README:
//! - A belt is laid from its own start to its own end, so it faces as it did in the schematic (Create lays it from the last shaft).
//! - Only a whole belt is laid: of one the schematic cuts through, the shafts are printed (Create lays its old length).
//! - It waits for its shafts to land (in Create a shaft that lands late breaks the belt).

use crate::belt::{Part, Slope};
use crate::rules::belt_slope::{self, Connection};
use crate::rules::block_data::belt_casing;
use crate::rules::contraption::State;
use crate::rules::schematic_nbt::Nbt;
use crate::rules::schematic_printer::Layout;
use crate::rules::schematic_structure::Pos;
use crate::{Axis, Dir};

pub const BELT: &str = "create:belt";

const LENGTH: &str = "Length";
const CASING: &str = "Casing";

fn part(state: &State) -> Option<Part> {
    Part::from_name(state.get("part")?)
}

/// The shaft in a belt's pulley.
fn shaft(facing: Dir, slope: Slope) -> State {
    let axis = match (slope, facing.axis()) {
        (Slope::Sideways, _) => "y",
        (_, Axis::X) => "z",
        _ => "x",
    };
    let mut state = State::new("create:shaft");
    state.set("axis", axis);
    state
}

/// `isLastSegment`: whether this is the end of the belt the printer reaches last.
fn is_last(facing: Dir, slope: Slope, part: Part) -> bool {
    match slope {
        Slope::Downward => part == Part::Start,
        Slope::Upward => part == Part::End,
        _ => part == if facing.sign() > 0 { Part::End } else { Part::Start },
    }
}

/// The belt's blocks from the one at `rel`, one of its ends, to the other, with their casings; `None` where the schematic holds only
/// some of them.
fn walk(layout: &Layout, rel: Pos, facing: Dir, slope: Slope, from: Part) -> Option<Vec<(Pos, i32)>> {
    let mut out = Vec::new();
    let mut at = rel;
    loop {
        let state = layout.state(at);
        if state.name != BELT || belt_slope::shape(&state) != Some((facing, slope)) || out.len() as i32 >= crate::belt::MAX_LENGTH {
            return None;
        }
        out.push((at, layout.nbt(at).map_or(0, belt_casing)));
        match belt_slope::next_segment(at, facing, slope, part(&state)?, from == Part::Start) {
            Some(next) => at = next,
            None => return (out.len() > 1).then_some(out),
        }
    }
}

/// What is fired for the belt block at `rel`: nothing for one between the pulleys, a shaft, or the belt with its length and casings.
pub fn fired(layout: &Layout, rel: Pos, state: &State) -> Option<(State, Option<Nbt>)> {
    let part = part(state).filter(|part| *part != Part::Middle)?;
    let (facing, slope) = belt_slope::shape(state)?;
    if is_last(facing, slope, part)
        && let Some(blocks) = walk(layout, rel, facing, slope, part)
    {
        let mut data = Nbt::compound();
        data.put(LENGTH, Nbt::Int(blocks.len() as i32));
        data.put(CASING, Nbt::IntArray(blocks.iter().map(|(_, casing)| *casing).collect()));
        return Some((state.clone(), Some(data)));
    }
    Some((shaft(facing, slope), None))
}

/// A belt to lay.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    pub connection: Connection,
    /// The shaft put where the belt landed before it is laid.
    pub shaft: State,
    /// The blocks with a casing, and which.
    pub casings: Vec<(Pos, i32)>,
}

/// `LaunchedItem.ForBelt.place`: the belt [`fired`] made, landing at `target`. `None` for anything else.
pub fn laid(target: Pos, state: &State, data: Option<&Nbt>) -> Option<Laid> {
    if state.name != BELT {
        return None;
    }
    let length = data?.get(LENGTH)?.as_int().filter(|length| (2..=crate::belt::MAX_LENGTH).contains(length))?;
    let (facing, slope) = belt_slope::shape(state)?;
    let forward = part(state)? == Part::Start;
    let mut chain = vec![target];
    for _ in 1..length {
        chain.push(belt_slope::next_segment(*chain.last()?, facing, slope, Part::Middle, forward)?);
    }
    let casings = match data?.get(CASING) {
        Some(Nbt::IntArray(casings)) => {
            chain.iter().copied().zip(casings.iter().copied()).filter(|(_, casing)| *casing != 0).collect()
        }
        _ => Vec::new(),
    };
    if !forward {
        chain.reverse();
    }
    Some(Laid { connection: Connection { facing, slope, chain }, shaft: shaft(facing, slope), casings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::schematic_structure::{Block, Template};
    use crate::rules::schematic_transform::{Mirror, Rotation};

    fn template(blocks: &[(Pos, &str, i32)]) -> Template {
        let mut template = Template { size: [4, 4, 4], ..Template::default() };
        for (pos, state, casing) in blocks {
            template.palette.push(State::parse(state));
            let mut data = Nbt::compound();
            data.put(CASING, Nbt::Int(*casing));
            template.blocks.push(Block { pos: *pos, state: template.palette.len() - 1, nbt: Some(data) });
        }
        template
    }

    fn climbing() -> Template {
        template(&[
            ([0, 0, 0], "create:belt[facing=east,slope=upward,part=start]", 0),
            ([1, 1, 0], "create:belt[facing=east,slope=upward,part=middle]", 2),
            ([2, 2, 0], "create:belt[facing=east,slope=upward,part=pulley]", 1),
            ([3, 3, 0], "create:belt[facing=east,slope=upward,part=end]", 0),
        ])
    }

    fn layout(template: &Template) -> Layout {
        Layout::new(template, Rotation::None, Mirror::None)
    }

    #[test]
    fn the_last_pulley_carries_the_belt_and_the_others_are_shafts() {
        let layout = layout(&climbing());
        let fire = |pos: Pos| fired(&layout, pos, &layout.state(pos));
        assert_eq!(fire([1, 1, 0]), None);
        for pos in [[0, 0, 0], [2, 2, 0]] {
            assert_eq!(fire(pos), Some((State::parse("create:shaft[axis=z]"), None)));
        }
        let (state, data) = fire([3, 3, 0]).unwrap();
        let laid = laid([13, 13, 10], &state, data.as_ref()).unwrap();
        assert_eq!(laid.connection.chain, [[10, 10, 10], [11, 11, 10], [12, 12, 10], [13, 13, 10]]);
        assert_eq!((laid.connection.facing, laid.connection.slope), (Dir::East, Slope::Upward));
        assert_eq!(laid.casings, [[12, 12, 10], [11, 11, 10]].into_iter().zip([1, 2]).collect::<Vec<_>>());
    }

    #[test]
    fn a_turned_belt_is_laid_from_its_start() {
        // Half round it faces west and climbs that way; the printer goes up, so its end is still the last.
        let turned = Layout::new(&climbing(), Rotation::Clockwise180, Mirror::None);
        let (state, data) = fired(&turned, [-3, 3, 0], &turned.state([-3, 3, 0])).unwrap();
        let laid = laid([-3, 3, 0], &state, data.as_ref()).unwrap();
        assert_eq!(laid.connection.chain[0], [0, 0, 0]);
        assert_eq!(laid.connection.facing, Dir::West);
        // A flat belt facing west is printed from its end to its start.
        let flat = layout(&template(&[
            ([0, 0, 0], "create:belt[facing=west,slope=horizontal,part=end]", 0),
            ([1, 0, 0], "create:belt[facing=west,slope=horizontal,part=start]", 0),
        ]));
        assert_eq!(fired(&flat, [0, 0, 0], &flat.state([0, 0, 0])).unwrap().0.name, "create:shaft");
        assert_eq!(fired(&flat, [1, 0, 0], &flat.state([1, 0, 0])).unwrap().0.name, BELT);
    }

    #[test]
    fn a_belt_cut_by_the_schematic_leaves_its_shafts() {
        let mut cut = climbing();
        cut.blocks.remove(1);
        let layout = layout(&cut);
        assert_eq!(fired(&layout, [3, 3, 0], &layout.state([3, 3, 0])), Some((State::parse("create:shaft[axis=z]"), None)));
        assert!(laid([0, 0, 0], &State::parse("create:belt[facing=east,slope=upward,part=end]"), None).is_none());
    }
}
