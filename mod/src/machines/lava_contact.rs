//! Lava beside honey or chocolate in the world turns to stone (`AllFluids.registerFluidInteractions`, NeoForge's
//! `FluidInteractionRegistry.canInteract` from `LiquidBlock.onPlace` and `neighborChanged`): a source to obsidian, flowing lava
//! to limestone or scoria. The table is `create_kinetics::rules::open_pipe`, which an open pipe end asks too.
//!
//! The part hangs on the game's own lava. Known difference from Create: lava that touches water as well as honey goes by the
//! honey, whichever side each is on.

use create_kinetics::rules::open_pipe::{self as rules, LAVA_LOOKS};
use mod_api::{BlockPart, BlockPos, BlockState, BlockUpdateFlags, LevelWriteHost, NeighborChangedV2Event, OnPlaceEvent, Registrar};

use crate::compat::Hooks;
use crate::util;

const LAVA: &str = "minecraft:lava";
/// `LevelEvent.LAVA_FIZZ`.
const FIZZ: i32 = 1501;

struct Nothing;

impl Hooks for Nothing {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Nothing)
}

struct Lava;

/// Whether the lava `state` at `pos` became stone.
fn harden(level: &mut dyn LevelWriteHost, pos: BlockPos, state: BlockState) -> bool {
    let pos = [pos.x, pos.y, pos.z];
    let source = level.state_property(state, "level") == Some("0");
    let stone = LAVA_LOOKS.into_iter().find_map(|side| {
        let beside = level.block_state(util::add(pos, side.normal()))?;
        rules::lava_hardens(level.state_block(beside)?, source)
    });
    let Some(stone) = stone.and_then(|stone| level.block_state_id(stone)) else { return false };
    level.set_block(pos, stone, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    level.level_event(FIZZ, pos, 0);
    true
}

#[mod_api::horizon_part]
impl BlockPart for Lava {
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) -> mod_api::Flow {
        if harden(level, event.pos, event.state) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }
    fn neighbor_changed_v2(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedV2Event) {
        harden(level, event.pos, event.state);
    }
}

pub fn register(r: &mut dyn Registrar) {
    let lava = r.block_key(LAVA);
    r.block_part(lava, Lava);
}
