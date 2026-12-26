//! Where Create's blocks may stand (`canSurvive`), how the ones fixed to a floor, a wall or a ceiling are placed, and
//! the ones that break when what holds them goes. The rules are `create_kinetics::rules::standing`; this reads the level
//! for them and is called from `parts.rs`, on both sides: a refused placement isn't shown first and taken back.
//!
//! Known differences from Create:
//! - A tool or a hand crank whose own module checks its support breaks when that module looks, not in the same tick.
//! - A block next to a chunk that isn't loaded stays, and can be placed.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::deployer::horizontal_direction;
use create_kinetics::rules::placement_helpers::is_metal_ladder;
use create_kinetics::rules::standing::{self as rules, Around};
use create_kinetics::{Dir, Pos};
use mod_api::{BlockFace, BlockState, LevelHost, SupportType};

use crate::compat::{Hooks, Host};

use super::diodes_signal::replaceable;

/// The module list wants a `Hooks` of every file; the new API's hooks are called from `parts.rs`.
struct Shared;
impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

const FULL_BLOCK: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

fn at(pos: mod_api::BlockPos) -> Pos {
    [pos.x, pos.y, pos.z]
}

pub(super) fn face_of(side: Dir) -> BlockFace {
    match side {
        Dir::Down => BlockFace::Down,
        Dir::Up => BlockFace::Up,
        Dir::North => BlockFace::North,
        Dir::South => BlockFace::South,
        Dir::West => BlockFace::West,
        Dir::East => BlockFace::East,
    }
}

/// The level a hook is lent. What a view can't answer is worked out from what it can.
struct Reader<'a>(&'a dyn LevelHost);

impl Reader<'_> {
    fn state(&self, pos: Pos) -> Option<BlockState> {
        self.0.is_loaded(pos).then(|| self.0.block_state(pos)).flatten()
    }
}

impl Around for Reader<'_> {
    fn block(&self, pos: Pos) -> Option<String> {
        self.0.state_block(self.state(pos)?).map(str::to_owned)
    }
    fn property(&self, pos: Pos, key: &str) -> Option<String> {
        self.0.state_property(self.state(pos)?, key).map(str::to_owned)
    }
    fn replaceable(&self, pos: Pos) -> bool {
        self.state(pos).is_some_and(|state| {
            self.0
                .block_states()
                .replaceable(state)
                .unwrap_or_else(|| self.0.state_block(state).is_some_and(replaceable))
        })
    }
    fn collision(&self, pos: Pos) -> Vec<[f64; 6]> {
        self.0
            .collision_shape(pos)
            .unwrap_or_else(|| if Around::replaceable(self, pos) { Vec::new() } else { vec![FULL_BLOCK] })
    }
    fn sturdy(&self, pos: Pos, face: Dir) -> bool {
        self.0
            .face_sturdy(pos, face_of(face), SupportType::Full)
            .unwrap_or_else(|| rules::is_face_full(&self.collision(pos), face))
    }
    fn leaves(&self, pos: Pos) -> bool {
        self.state(pos).and_then(|state| self.0.block_in_tag(state.block(), "minecraft:leaves")).unwrap_or(false)
    }
}

/// The same through the server's `Host`, for a block the Wrench turns.
struct Server<'a>(&'a dyn Host);

impl Around for Server<'_> {
    fn block(&self, pos: Pos) -> Option<String> {
        self.0.chunk_is_loaded(self.0.dimension(), [pos[0] >> 4, pos[2] >> 4]).then(|| self.0.block(pos))
    }
    fn property(&self, pos: Pos, key: &str) -> Option<String> {
        self.0.block_property(pos, key)
    }
    fn replaceable(&self, pos: Pos) -> bool {
        self.block(pos).is_some_and(|block| replaceable(&block))
    }
    fn collision(&self, pos: Pos) -> Vec<[f64; 6]> {
        self.0.block_collision(pos)
    }
    fn sturdy(&self, pos: Pos, face: Dir) -> bool {
        rules::is_face_full(&self.collision(pos), face)
    }
    fn leaves(&self, pos: Pos) -> bool {
        self.block(pos).is_some_and(|block| self.0.block_name_in_tag(&block, "minecraft:leaves").unwrap_or(false))
    }
}

/// `IWrenchable.onWrenched`: whether the block at `pos` could stay with these properties changed; a turn it couldn't
/// stay with isn't made.
pub(crate) fn survives_turned(host: &dyn Host, pos: Pos, turned: &[(&str, &str)]) -> bool {
    let own = |key: &str| {
        let new = turned.iter().find(|(name, _)| *name == key).map(|(_, value)| (*value).to_owned());
        new.or_else(|| host.block_property(pos, key))
    };
    rules::survives(&host.block(pos), &own, pos, &Server(host)) != Some(false)
}

/// `canSurvive`; `None` for a block without a rule.
pub(crate) fn can_survive(level: &dyn LevelHost, event: &mod_api::CanSurviveEvent) -> Option<bool> {
    let block = level.state_block(event.state)?;
    let own = |key: &str| level.state_property(event.state, key).map(str::to_owned);
    rules::survives(block, &own, at(event.pos), &Reader(level))
}

/// `MetalLadderBlock.updateShape`: air as soon as nothing holds it, whichever neighbour changed.
fn ladder_shape(level: &dyn LevelHost, event: &mod_api::UpdateShapeEvent) -> Option<BlockState> {
    let block = level.state_block(event.state).filter(|block| is_metal_ladder(block))?;
    let own = |key: &str| level.state_property(event.state, key).map(str::to_owned);
    (rules::survives(block, &own, at(event.pos), &Reader(level)) == Some(false)).then(|| level.block_state_id("minecraft:air")).flatten()
}

/// `FaceAttachedHorizontalDirectionalBlock.updateShape`: air, which breaks the block with its drops, once what it is
/// fixed to no longer holds it.
pub(crate) fn update_shape(level: &dyn LevelHost, event: &mod_api::UpdateShapeEvent) -> Option<BlockState> {
    if let Some(gone) = ladder_shape(level, event) {
        return Some(gone);
    }
    let block = level.state_block(event.state).filter(|block| rules::falls(block))?;
    let own = |key: &str| level.state_property(event.state, key).map(str::to_owned);
    let connected = rules::connected(&own("face")?, Dir::from_name(&own("facing")?)?);
    if crate::dir(event.direction) != connected.opposite()
        || rules::survives(block, &own, at(event.pos), &Reader(level)) != Some(false)
    {
        return None;
    }
    level.block_state_id("minecraft:air")
}

// --- placement ------------------------------------------------------------------------------------------------

/// `getNearestLookingDirections` of the last placement at each spot, for the blocks that look for a neighbour once they
/// are placed (their `place_block` isn't told which face was clicked).
static ORDERS: Mutex<Option<HashMap<Pos, [Dir; 6]>>> = Mutex::new(None);
/// Placements that came to nothing leave their order behind: past this many, all are forgotten.
const MOST_ORDERS: usize = 64;

fn orders() -> MutexGuard<'static, Option<HashMap<Pos, [Dir; 6]>>> {
    ORDERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The blocks whose module asks [`looking_order`].
fn asks_later(block: &str) -> bool {
    matches!(
        block,
        "create:packager" | "create:repackager" | "create:smart_fluid_pipe" | "create:content_observer" | "create:stockpile_switch"
    )
}

/// `getNearestLookingDirections` for the block just placed at `pos` by a player looking this way.
pub(super) fn looking_order(pos: Pos, yaw: f32, pitch: f32) -> [Dir; 6] {
    // Never in place of what was clicked, as far as this can tell: the look alone.
    let noted = orders().as_mut().and_then(|orders| orders.remove(&pos));
    noted.unwrap_or_else(|| rules::looking_order(yaw, pitch, Dir::Up, true))
}

/// `getStateForPlacement` of the blocks fixed to a side, the funnels and the tools; `None` for every other block.
pub(crate) fn state_for_placement(
    level: &dyn LevelHost,
    event: &mut mod_api::StateForPlacementEvent<'_>,
) -> Option<Option<BlockState>> {
    let block = level.state_block(event.state)?;
    let context = event.context;
    let (attached, later) = (rules::is_face_attached(block), asks_later(block));
    let funnel = matches!(block, "create:andesite_funnel" | "create:brass_funnel");
    if !attached && !later && !funnel && !rules::is_tool(block) {
        return None;
    }
    let pos = at(context.pos);
    if rules::is_tool(block) {
        let facing = rules::tool_placement(crate::dir(context.face), horizontal_direction(context.yaw), pos, &Reader(level));
        return level.state_with_property(event.state, "facing", facing.name()).map(Some);
    }
    let order = rules::looking_order(context.yaw, context.pitch, crate::dir(context.face), context.replace_clicked);
    if later {
        let mut orders = orders();
        let orders = orders.get_or_insert_default();
        if orders.len() >= MOST_ORDERS {
            orders.clear();
        }
        orders.insert(pos, order);
    }
    if funnel {
        let Some(facing) = rules::funnel_placement(order, pos, &Reader(level)) else {
            return Some(None);
        };
        let state = level.state_with_property(event.state, "facing", facing.name())?;
        return level.state_with_property(state, "extracting", if context.sneaking { "false" } else { "true" }).map(Some);
    }
    if !attached {
        return None;
    }
    let found = rules::attached_placement(block, order, horizontal_direction(context.yaw), pos, &Reader(level));
    let Some((face, facing)) = found else {
        return Some(None);
    };
    let state = level.state_with_property(event.state, "face", face)?;
    level.state_with_property(state, "facing", facing.name()).map(Some)
}
