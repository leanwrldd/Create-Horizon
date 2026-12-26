//! Changing a belt that lies already, by hand (`BeltSlicer`, `BeltBlock.useItemOn` and `onWrenched`): the Wrench on the outer half
//! of an end takes that block off, and anywhere further in cuts the belt in two (two shafts at most and a Belt Connector from the
//! inventory); a Belt Connector on the outer half of an end adds a block, or joins the belt that is there; a Shaft goes through a
//! middle block, and the Wrench on its side takes it out. The rules are `rules/belt_slicer.rs`.
//!
//! The clicks come from `belts_ii.rs` (Wrench, Shaft, package) and `lib.rs` (Belt Connector).

use create_kinetics::belt::{Inventory, Part};
use create_kinetics::rules::belt_slicer::{self as rules, Clicked, Cut};
use create_kinetics::rules::belt_slope::{self, Chain};
use create_kinetics::{Dir, Pos};

use crate::belt::{self, Seg};
use crate::compat::{Flow, Hooks, Host, ItemStack, NativeServerPlayer, ParticleOptions, ParticleType};
use crate::util;

use super::value_box;

pub(crate) const SHAFT: &str = "create:shaft";
const AIR: &str = "minecraft:air";
/// `Block.UPDATE_ALL`.
const UPDATE_ALL: i32 = 3;
/// `SoundSource`'s ordinals.
const BLOCKS: usize = 4;
const PLAYERS: usize = 7;

struct BeltSlicer;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(BeltSlicer)
}

impl Hooks for BeltSlicer {}

/// The clicked block, its belt and where the click is from the block's middle.
struct Click {
    seg: Seg,
    chain: Chain,
    clicked: Clicked,
    side: Dir,
    from_middle: [f64; 3],
}

fn click(host: &dyn Host, player: &NativeServerPlayer, pos: Pos, face: Pos) -> Option<Click> {
    let seg = belt::seg(host, pos)?;
    let chain = belt::chain_of(host, pos).filter(|chain| chain.length > 0)?;
    let index = (0..chain.length).find(|index| chain.at(*index) == pos)?;
    let (eye, look) = value_box::eye_of(player);
    let hit = value_box::hit_of(host, eye, look, pos, face)?;
    let casing = host.block_property(pos, "casing").as_deref() == Some("true");
    let clicked = Clicked { facing: seg.facing, slope: seg.slope, part: seg.part, casing, index, length: chain.length };
    Some(Click { seg, chain, clicked, side: hit.side, from_middle: hit.local.map(|v| v - 0.5) })
}

fn blocks(chain: Chain) -> Vec<Pos> {
    (0..chain.length).map(|index| chain.at(index)).collect()
}

fn beside(pos: Pos, seg: Seg, forward: bool) -> Pos {
    let step = belt_slope::step(seg.facing, seg.slope);
    util::add(pos, if forward { step } else { step.map(|v| -v) })
}

fn set_part(host: &mut dyn Host, pos: Pos, part: Part) {
    host.set_block_property(pos, "part", part.name());
}

/// `Inventory.placeItemBackInInventory`.
fn give(host: &mut dyn Host, player: &NativeServerPlayer, item: &str, count: u32) {
    if count > 0
        && player.game_mode != util::CREATIVE
        && let Some(rest) = host.give_stack(player.uuid, ItemStack::new(item, count))
    {
        belt::spawn_item(host, player.position, &rest, [0.0; 3]);
    }
}

fn has(host: &dyn Host, uuid: u128, item: &str) -> u32 {
    let stacks = host.player_stacks(uuid).unwrap_or_default();
    stacks.iter().flatten().filter(|stack| &*stack.item == item).map(|stack| stack.count).sum()
}

/// The Wrench on a belt: `BeltSlicer.useWrench`, then `BeltBlock.onWrenched`.
pub(crate) fn wrench(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos, face: Pos) -> Flow {
    if let Some(click) = click(host, player, pos, face) {
        match click.clicked.wrench(click.side, click.from_middle) {
            Cut::Shorten { forward } => shorten(host, player, pos, &click, forward),
            Cut::Split { forward } => split(host, player, pos, &click, forward),
            Cut::Fail | Cut::Grow { .. } => {}
            Cut::Pass => return unwrap(host, player, pos, click.seg),
        }
        return Flow::Cancel;
    }
    Flow::Continue
}

/// `BeltBlock.onWrenched`: a casing comes off, or else a shaft.
fn unwrap(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos, seg: Seg) -> Flow {
    if belt::casing(host, pos) != 0 {
        belt::set_casing(host, pos, 0);
    } else if seg.part == Part::Pulley {
        set_part(host, pos, Part::Middle);
        give(host, player, SHAFT, 1);
    } else {
        return Flow::Continue;
    }
    Flow::Cancel
}

/// A Shaft on a middle block goes through it.
pub(crate) fn shaft(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos) -> Flow {
    if belt::seg(host, pos).is_none_or(|seg| seg.part != Part::Middle) {
        return Flow::Continue;
    }
    if player.game_mode != util::CREATIVE {
        host.take_items(SHAFT, 1);
    }
    set_part(host, pos, Part::Pulley);
    Flow::Cancel
}

/// "Shorten from End".
fn shorten(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos, click: &Click, forward: bool) {
    let next = beside(pos, click.seg, forward);
    let Some(old) = belt::seg(host, next) else { return };
    let (stay, off) = rules::shorten_items(belt::contents(host, click.chain.controller), click.chain.length, forward);
    if !forward {
        for item in &off {
            belt::throw_off(host, click.chain, item);
        }
    }

    // `LevelEvent.PARTICLES_DESTROY_BLOCK`: the belt's break particles and sound.
    let centre = util::centre(pos);
    let state = host.default_state(belt::ID);
    host.send_particles(&ParticleOptions::simple(ParticleType::Block), state, centre, [0.25; 3], 0.05, 40);
    host.play_sound("minecraft:block.wool.break", centre, BLOCKS, 1.0, 0.8);

    set_part(host, next, click.seg.part);
    let left: Vec<Pos> = blocks(click.chain).into_iter().filter(|at| *at != pos).collect();
    belt::lay_again(host, &left, &[(if forward { next } else { click.chain.controller }, stay)]);
    if let Some(air) = host.default_state(AIR) {
        host.set_block(host.dimension(), pos, air, UPDATE_ALL);
    }
    if forward {
        // The old start's items stay lying where it was.
        let at = [centre[0], f64::from(pos[1]) + 11.0 / 16.0, centre[2]];
        for item in &off {
            belt::spawn_item(host, at, &item.stack, [0.0; 3]);
        }
    }
    if old.part == Part::Pulley {
        give(host, player, SHAFT, 1);
    }
}

/// "Split in half".
fn split(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos, click: &Click, forward: bool) {
    let next = beside(pos, click.seg, forward);
    let Some(other) = belt::seg(host, next) else { return };
    if player.game_mode != util::CREATIVE {
        let shafts = rules::shafts_for_cut(click.seg.part, other.part);
        if has(host, player.uuid, SHAFT) < shafts || has(host, player.uuid, belt::CONNECTOR) < 1 {
            return;
        }
        if shafts > 0 {
            host.take_items(SHAFT, shafts);
        }
        host.take_items(belt::CONNECTOR, 1);
    }
    let second = click.clicked.index + i32::from(forward);
    let (first, rest) = rules::split_items(belt::contents(host, click.chain.controller), second);
    let (end, start) = if forward { (pos, next) } else { (next, pos) };
    set_part(host, end, Part::End);
    set_part(host, start, Part::Start);
    belt::lay_again(host, &blocks(click.chain), &[(click.chain.controller, first), (start, rest)]);
    host.play_sound("minecraft:block.wool.hit", util::centre(pos), PLAYERS, 0.5, 2.3);
}

/// `BeltSlicer.useConnector`; [`Flow::Continue`] where the Belt Connector does what else it does.
pub(crate) fn connector(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos, face: Pos) -> Flow {
    let Some(click) = click(host, player, pos, face) else { return Flow::Continue };
    match click.clicked.connector(click.from_middle) {
        Cut::Grow { forward } => {
            let next = beside(pos, click.seg, forward);
            if belt::replaceable(host, &host.block(next)) {
                extend(host, pos, next, &click, forward);
            } else {
                join(host, player, pos, next, &click, forward);
            }
        }
        Cut::Pass => return Flow::Continue,
        _ => {}
    }
    Flow::Cancel
}

/// "Attach at end".
fn extend(host: &mut dyn Host, pos: Pos, next: Pos, click: &Click, forward: bool) {
    let Some(state) = host.default_state(belt::ID) else { return };
    let items = belt::contents(host, click.chain.controller);
    let dye = belt::dye(host, click.chain.controller);
    // The new block first: a belt without its end takes itself down.
    host.set_block(host.dimension(), next, state, UPDATE_ALL);
    host.set_block_property(next, "facing", click.seg.facing.name());
    host.set_block_property(next, "slope", click.seg.slope.name());
    set_part(host, next, click.seg.part);
    set_part(host, pos, Part::Middle);
    belt::set_dye(host, next, dye.as_deref());
    host.play_sound("minecraft:block.wool.place", util::centre(pos), PLAYERS, 0.5, 1.0);

    let mut all = blocks(click.chain);
    all.push(next);
    let carrying = if forward { (click.chain.controller, items) } else { (next, rules::join_items(Inventory::default(), 1, items)) };
    belt::lay_again(host, &all, &[carrying]);
}

/// "Merge with other".
fn join(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos, next: Pos, click: &Click, forward: bool) {
    let Some(other) = belt::seg(host, next) else { return };
    let Some(turn) = rules::joins((click.seg.facing, click.seg.slope), (other.facing, other.slope)) else { return };
    let Some(theirs) = belt::chain_of(host, next).filter(|chain| chain.length > 0) else { return };
    if theirs.length + click.chain.length > create_kinetics::belt::MAX_LENGTH {
        return;
    }
    let dye = belt::dye(host, click.chain.controller);
    let mine = belt::contents(host, click.chain.controller);
    let mut added = belt::contents(host, theirs.controller);
    let others = blocks(theirs);
    if turn {
        added = rules::flip_items(added, theirs.length);
    }
    for &at in &others {
        if turn && let Some(seg) = belt::seg(host, at) {
            let (facing, slope, part) = rules::flipped(seg.facing, seg.slope, seg.part);
            host.set_block_property(at, "facing", facing.name());
            host.set_block_property(at, "slope", slope.name());
            set_part(host, at, part);
        }
        belt::set_dye(host, at, dye.as_deref());
    }
    set_part(host, pos, Part::Middle);
    set_part(host, next, Part::Middle);

    let their_start = if turn { theirs.at(theirs.length - 1) } else { theirs.controller };
    let carrying = if forward {
        (click.chain.controller, rules::join_items(mine, click.chain.length, added))
    } else {
        (their_start, rules::join_items(added, theirs.length, mine))
    };
    let mut all = blocks(click.chain);
    all.extend(others);
    belt::lay_again(host, &all, &[carrying]);
    host.play_sound("minecraft:block.wool.hit", util::centre(pos), PLAYERS, 0.5, 1.3);
    give(host, player, SHAFT, 2);
    give(host, player, belt::CONNECTOR, 1);
}
