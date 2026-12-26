//! The palette blocks that look at their neighbours: the stones' pillars (`ConnectedPillarBlock`) and metal scaffolding
//! (`MetalScaffoldingBlock`, `MetalScaffoldingBlockItem`). The rules are `create_kinetics::rules::connected_pillar` and
//! `rules::metal_scaffolding`; this reads the level for them and is called from `parts.rs` and `lib.rs`.
//!
//! Known differences from Create, for scaffolding:
//! - Horizon's `scaffolding_collision` is one rule for the whole block: a `bottom` layer lets a player climb or sneak
//!   through it as the others do. Create's is always solid.
//! - The outline is a full block (half of one for `bottom`) whatever is held; Create's shows the legs while something
//!   else is.
//! - No "build limit" message when stacking past the top of the world.

use create_kinetics::rules::connected_pillar::{self as pillar, Joined, Neighbour, Pillars, SIDES};
use create_kinetics::rules::metal_scaffolding::{self as scaffolding, Found};
use create_kinetics::{Axis, Dir, Pos};
use mod_api::{BlockFace, BlockMetadata, BlockState, BlockUpdateFlags, HostBlockStates, LevelHost, SupportType};

use crate::compat::Hooks;

/// The module list wants a `Hooks` of every file; the new API's hooks are called from `parts.rs` and `lib.rs`.
struct Shared;
impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

fn at(pos: mod_api::BlockPos) -> Pos {
    [pos.x, pos.y, pos.z]
}

fn beside(pos: Pos, side: Dir) -> Pos {
    let n = side.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

// --- pillars -----------------------------------------------------------------------------------------------

fn axis_of(level: &dyn LevelHost, state: BlockState) -> Option<Axis> {
    level.state_property(state, "axis").and_then(Axis::from_name)
}

struct Reader<'a> {
    level: &'a dyn LevelHost,
    block: mod_api::BlockKey,
    axis: Axis,
}

impl Pillars for Reader<'_> {
    fn connects(&self, pos: Pos) -> Option<bool> {
        let state = self.level.block_state(pos)?;
        Some(state.block() == self.block && axis_of(self.level, state) == Some(self.axis))
    }
}

fn joined_of(level: &dyn LevelHost, state: BlockState) -> Joined {
    SIDES.map(|side| level.state_property(state, side) == Some("true"))
}

fn with_joined(level: &dyn LevelHost, state: BlockState, joined: Joined) -> Option<BlockState> {
    SIDES.iter().zip(joined).try_fold(state, |state, (side, on)| {
        level.state_with_property(state, side, if on { "true" } else { "false" })
    })
}

/// The pillar `state` and its axis, if it is one.
fn pillar_axis(level: &dyn LevelHost, state: BlockState) -> Option<Axis> {
    level.state_block(state).filter(|block| pillar::is_pillar(block))?;
    axis_of(level, state)
}

// --- the block hooks ---------------------------------------------------------------------------------------

fn is_scaffolding(level: &dyn LevelHost, state: BlockState) -> bool {
    level.state_block(state).is_some_and(scaffolding::is_scaffolding)
}

/// Scaffolding's state at `pos`, with `bottom` as the block below makes it.
fn scaffolding_state(level: &dyn LevelHost, state: BlockState, pos: Pos) -> Option<BlockState> {
    let below = beside(pos, Dir::Down);
    let same = level.block_state(below)?.block() == state.block();
    let sturdy = level.face_sturdy(below, BlockFace::Up, SupportType::Full)?;
    level.state_with_property(state, "bottom", if scaffolding::bottom(same, sturdy) { "true" } else { "false" })
}

/// `getStateForPlacement`; `None` for every other block.
pub(crate) fn state_for_placement(
    level: &dyn LevelHost,
    event: &mut mod_api::StateForPlacementEvent<'_>,
) -> Option<Option<BlockState>> {
    let state = event.state;
    let context = event.context;
    let pos = at(context.pos);
    if is_scaffolding(level, state) {
        return scaffolding_state(level, state, pos).map(Some);
    }
    pillar_axis(level, state)?;
    let face = crate::dir(context.face);
    let clicked = level.block_state(beside(pos, face.opposite())).filter(|clicked| clicked.block() == state.block());
    let axis = pillar::placed_axis(face, clicked.and_then(|clicked| axis_of(level, clicked)), context.sneaking);
    let state = level.state_with_property(state, "axis", axis.name())?;
    let reader = Reader { level, block: state.block(), axis };
    with_joined(level, state, pillar::column(&reader, pos, axis)).map(Some)
}

/// `updateShape`; `None` for every other block and where nothing changes.
pub(crate) fn update_shape(level: &dyn LevelHost, event: &mod_api::UpdateShapeEvent) -> Option<BlockState> {
    let state = event.state;
    let pos = at(event.pos);
    let side = crate::dir(event.direction);
    if is_scaffolding(level, state) {
        return (side == Dir::Down).then(|| scaffolding_state(level, state, pos)).flatten();
    }
    let axis = pillar_axis(level, state)?;
    let reader = Reader { level, block: state.block(), axis };
    let other = event.neighbour;
    let neighbour = if other.block() == state.block() && axis_of(level, other) == Some(axis) {
        Neighbour::Pillar(joined_of(level, other))
    } else {
        Neighbour::Other
    };
    with_joined(level, state, pillar::shape(&reader, pos, axis, joined_of(level, state), side, neighbour))
}

/// `onPlace`: a pillar looks at its column again a tick later.
pub(crate) fn on_place(level: &mut dyn mod_api::LevelWriteHost, event: &mod_api::OnPlaceEvent) {
    if event.old.block() == event.state.block() || pillar_axis(&*level, event.state).is_none() {
        return;
    }
    level.schedule_block_tick(at(event.pos), event.state.block(), 1);
}

/// `tick`. True for a pillar, whose tick this is.
pub(crate) fn tick_block(level: &mut dyn mod_api::LevelWriteHost, event: &mod_api::TickBlockEvent) -> bool {
    let state = event.state;
    let Some(axis) = pillar_axis(&*level, state) else { return false };
    let pos = at(event.pos);
    let new = {
        let level: &dyn LevelHost = &*level;
        let reader = Reader { level, block: state.block(), axis };
        pillar::is_lowest(&reader, pos, axis)
            .then(|| with_joined(level, state, pillar::column(&reader, pos, axis)))
            .flatten()
    };
    if let Some(new) = new.filter(|new| *new != state) {
        level.set_block(pos, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    true
}

// --- scaffolding clicked with its own item -----------------------------------------------------------------

/// `Direction.fromYRot`.
fn looking(yaw: f32) -> Dir {
    match (yaw / 90.0 + 0.5).floor().rem_euclid(4.0) as i32 {
        0 => Dir::South,
        1 => Dir::West,
        2 => Dir::North,
        _ => Dir::East,
    }
}

/// Whether the click is scaffolding on the same scaffolding, and where the new block goes. The outer `None` leaves the
/// click to the game; an inner one is a click that places nothing (`updatePlacementContext` returned null).
fn stacked(
    host: &dyn mod_api::Host,
    click: &mod_api::BlockClick<'_>,
    entity: mod_api::EntityRef,
    sneaking: bool,
) -> Option<Option<(Pos, BlockState)>> {
    let item = click.stack?.item().id(host);
    if !scaffolding::is_scaffolding(&item) {
        return None;
    }
    let level = host.level(host.dimension())?;
    let state = host.block_state_id(&item)?;
    if level.block_state(host, click.pos)?.block() != state.block() {
        return None;
    }
    let looking = looking(entity.rotation(host)?[0]);
    let find = |pos: Pos| {
        let found = level.block_state(host, pos)?;
        Some(if found.block() == state.block() {
            Found::Same
        } else if host.block_states().replaceable(found).unwrap_or(false) {
            Found::Replaceable
        } else {
            Found::Other
        })
    };
    let face = Dir::from_normal(click.hit.face)?;
    let pos = scaffolding::next(click.pos, face, click.hit.inside, looking, sneaking, find);
    Some(pos.map(|pos| {
        let below = beside(pos, Dir::Down);
        let same = level.block_state(host, below).is_some_and(|below| below.block() == state.block());
        let sturdy = level.block_face_sturdy(host, below, BlockFace::Up, SupportType::Full).unwrap_or(false);
        let bottom = if scaffolding::bottom(same, sturdy) { "true" } else { "false" };
        let record = host.block_states().with(mod_api::BlockStateRecord::from(&state), "bottom", bottom);
        (pos, record.map_or(state, Into::into))
    }))
}

/// `right_click_block` on either side: the server places the block, and a client only leaves its own guess out.
pub(crate) fn right_click_block(
    host: &mut mod_api::HostSide<'_>,
    event: &mut mod_api::RightClickBlockEvent<'_>,
) -> mod_api::Flow {
    let click = event.click;
    let taken = match host {
        mod_api::HostSide::Server(host) => {
            let Some(player) = host.player(click.player) else { return mod_api::Flow::Continue };
            // Adventure and spectator players stay with the game's own answer.
            if matches!(player.game_mode(&**host), Some(mod_api::GameMode::Adventure | mod_api::GameMode::Spectator)) {
                return mod_api::Flow::Continue;
            }
            let sneaking = player.is_secondary_use_active(&**host).unwrap_or(false);
            let place = stacked(&**host, click, player.entity(), sneaking);
            if let (Some(Some((pos, state))), Some(stack)) = (place, click.stack) {
                super::cog_placement::place_for(&mut **host, click.hand, stack, player, pos, state);
            }
            place.is_some()
        }
        mod_api::HostSide::Client(host) => {
            let host: &dyn mod_api::ClientHost = &**host;
            let Some(entity) = host.camera_entity() else { return mod_api::Flow::Continue };
            let sneaking = entity.is_shift_key_down(host).unwrap_or(false);
            stacked(host, click, entity, sneaking).is_some()
        }
    };
    if !taken {
        return mod_api::Flow::Continue;
    }
    *event.cancellation_result = mod_api::InteractionResult::Success;
    mod_api::Flow::Cancel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_a_player_looks() {
        let ways = [0.0, 44.0, 90.0, 180.0, -180.0, -90.0, 270.0, 359.0].map(looking);
        let (s, w, n, e) = (Dir::South, Dir::West, Dir::North, Dir::East);
        assert_eq!(ways, [s, s, w, n, n, e, e, s]);
    }
}
