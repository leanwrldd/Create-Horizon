//! Metal Girders and the Metal Girder Encased Shaft (`GirderBlock`, `GirderEncasedShaftBlock`,
//! `GirderWrenchBehavior`, `GirderPlacementHelper`, `ShaftBlock.useItemOn`). Every rule is in
//! `create_kinetics::rules::girder`; this reads the world, asks the rules and writes what they say.
//!
//! Known differences from Create, for the README:
//! - The point the Wrench clicked is worked out from the player's look (a hook doesn't carry it).
//! - The Extendo Grip's longer placement-assist range isn't there.
//! - The encased shaft carries rotation like an Encased Shaft: no stress of its own
//!   (`BlockStressValues.getImpact` of an unregistered block is 0).

use std::sync::{Mutex, PoisonError};

use create_kinetics::rules::contraption::State as Block;
use create_kinetics::rules::girder::{self as rules, ENCASED_SHAFT, GIRDER, Side, State};
use create_kinetics::rules::standing::is_face_full;
use create_kinetics::{Axis, Dir, Kind, Node, Pos};
use crate::compat::{
    BlockEntityEvent, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockStateId, Compound, Flow, Hooks, Host, ItemStack, LevelHost,
    LevelTickPostEvent, LevelTicksHost, StateForPlacementEvent, UpdateShapeEvent, UseItemOnEvent,
};

use crate::machines::{bracket, encased};
use crate::{kinetic, util};

const SHAFT: &str = "create:shaft";
/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;
/// `Block.UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE`, as `GirderWrenchBehavior` writes (`2 | 16`).
const QUIET: i32 = 2 | 16;

struct Girders;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Girders)
}

// --- reading the world -------------------------------------------------------------------------

/// What a girder asks of the world around it.
trait Around {
    fn block(&self, pos: Pos) -> Option<Block>;
    fn collision(&self, pos: Pos) -> Option<Vec<[f64; 6]>>;
    fn data(&self, pos: Pos) -> Option<Compound>;
}

/// The level a placement or a shape update is lent.
struct Lent<'a>(&'a dyn mod_api::LevelHost);

impl Around for Lent<'_> {
    fn block(&self, pos: Pos) -> Option<Block> {
        Some(Block::parse(&self.0.state_string(self.0.block_state(pos)?)?))
    }
    fn collision(&self, pos: Pos) -> Option<Vec<[f64; 6]>> {
        self.0.collision_shape(pos)
    }
    fn data(&self, pos: Pos) -> Option<Compound> {
        self.0.block_entity_data_at(pos)
    }
}

/// The world, for a block that isn't being placed by the game.
struct World<'a>(&'a dyn Host);

impl Around for World<'_> {
    fn block(&self, pos: Pos) -> Option<Block> {
        let mut block = Block::new(&self.0.block(pos));
        for key in ["up", "hanging", "axis", "face", "double_face", "facing", "shape", "x", "z", "top", "bottom"] {
            if let Some(value) = self.0.block_property(pos, key) {
                block.set(key, &value);
            }
        }
        Some(block)
    }
    fn collision(&self, pos: Pos) -> Option<Vec<[f64; 6]>> {
        Some(self.0.block_collision(pos))
    }
    fn data(&self, pos: Pos) -> Option<Compound> {
        Some(self.0.mod_block_entity(pos)?.nbt)
    }
}

/// What the block beside `pos` in the direction `d` is.
fn side(around: &dyn Around, pos: Pos, d: Dir) -> Side {
    let at = util::add(pos, d.normal());
    let Some(block) = around.block(at) else { return Side::default() };
    let mut side = Side::of(&block);
    if d.axis() != Axis::Y {
        side.rail = around.block(util::add(at, Dir::Up.normal())).as_ref().and_then(rules::rail_axis);
    }
    if side.air || side.fluid || side.girder.is_some() {
        return side;
    }
    match around.collision(at) {
        Some(boxes) => {
            side.open = boxes.is_empty();
            side.full = is_face_full(&boxes, d.opposite());
        }
        None => side.full = true,
    }
    if bracket::can_have_bracket(&block.name) {
        side.bracket = around.data(at).and_then(|nbt| bracket::facing(&nbt));
    }
    side
}

/// `state` with the girder properties of `new` set.
fn apply(level: &dyn LevelHost, base: BlockStateId, new: &State) -> Option<BlockStateId> {
    let mut id = base;
    for (key, value) in new.properties() {
        id = level.state_with_property(id, key, value)?;
    }
    Some(id)
}

// --- reading and writing a placed block ----------------------------------------------------------

fn read(host: &dyn Host, pos: Pos) -> Option<State> {
    let block = host.block(pos);
    let encased = block == ENCASED_SHAFT;
    if !encased && block != GIRDER {
        return None;
    }
    let on = |key: &str| host.block_property(pos, key).as_deref() == Some("true");
    let axis = host.block_property(pos, "axis").as_deref().and_then(Axis::from_name)?;
    Some(State { encased, x: on("x"), z: on("z"), top: on("top"), bottom: on("bottom"), axis })
}

/// Writes `state` to the block at `pos` (the block `block`), a property at a time; only the last
/// write tells the neighbours, with `last`, the ones before it with `QUIET`.
fn write(host: &mut dyn Host, pos: Pos, state: &State, quiet: bool) {
    let wanted: Vec<_> = state
        .properties()
        .into_iter()
        .filter(|(key, value)| host.block_property(pos, key).as_deref() != Some(*value))
        .collect();
    let last = wanted.len().saturating_sub(1);
    for (i, (key, value)) in wanted.into_iter().enumerate() {
        let flags = if quiet && i < last { QUIET } else { util::UPDATE_ALL };
        host.set_block_property_with(pos, key, value, flags);
    }
}

/// `BlockState.canBeReplaced` of the block at `pos`, as far as the world says: air and fluids.
fn replaceable(host: &dyn Host, pos: Pos) -> bool {
    matches!(host.block(pos).as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava")
}

/// Puts the block `block` with `state` where `pos` is.
fn place(host: &mut dyn Host, pos: Pos, block: &str, state: &State) -> bool {
    if host.block(pos) != block {
        if !encased::switch_block(host, pos, block, &[]) {
            return false;
        }
    }
    write(host, pos, state, true);
    true
}

fn consume(host: &mut dyn Host, item: &str) {
    if host.acting_player().is_some_and(|p| p.game_mode != util::CREATIVE) {
        host.take_items(item, 1);
    }
}

/// `Block.updateFromNeighbourShapes` for the girder at `pos`, one tick after a track beside it came or went
/// (`TrackBlock.updateGirders`).
fn refresh(host: &mut dyn Host, pos: Pos) {
    let Some(state) = read(host, pos).filter(|state| !state.encased) else { return };
    let new = rules::settle(state, &|d| side(&World(&*host), pos, d));
    if new != state {
        write(host, pos, &new, true);
    }
}

/// The girders to look at again at the end of the next tick, with the dimension.
static STALE: Mutex<Vec<(String, Pos, bool)>> = Mutex::new(Vec::new());

/// A track that runs along `along` at `pos` came or goes: the girders under its two sides look again.
pub(super) fn track_changed(dimension: &str, pos: Pos, along: Axis) {
    let sides = rules::directions_in_axis(if along == Axis::X { Axis::Z } else { Axis::X });
    let mut stale = STALE.lock().unwrap_or_else(PoisonError::into_inner);
    for d in sides {
        let at = util::add(util::add(pos, Dir::Down.normal()), d.normal());
        stale.push((dimension.to_owned(), at, false));
    }
}

// --- the hooks ---------------------------------------------------------------------------------

impl Hooks for Girders {
    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        (event.block == ENCASED_SHAFT).then(|| (ENCASED_SHAFT.to_owned(), kinetic::new_entity()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == ENCASED_SHAFT {
            event.ticks = true;
        }
    }

    /// `HorizontalAxisKineticBlock`: a shaft along its `axis`, both ends.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != ENCASED_SHAFT {
            return;
        }
        let Some(axis) = host.block_property(event.pos, "axis").as_deref().and_then(Axis::from_name) else {
            return;
        };
        let Some((_, changed)) = kinetic::tick(host, event.pos, event.entity, Node::passive(Kind::Shaft(axis))) else {
            return;
        };
        if changed {
            host.block_entity_sync(event.pos);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        (event.entity.id == ENCASED_SHAFT).then(|| kinetic::update_tag(event.entity))
    }

    /// `ShaftRenderer` (the entity type is `ENCASED_SHAFT`'s).
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if event.block != ENCASED_SHAFT {
            return;
        }
        let Some(axis) = host.block_state_property(event.state, "axis").and_then(Axis::from_name) else {
            return;
        };
        encased::draw_shaft(host, &mut *event.draw, axis, event.pos, kinetic::speed(event.entity));
        event.draw.keep();
    }

    /// The girders beside tracks that came or went, once the track itself is in or out of the world.
    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        let dimension = host.dimension();
        let mut due = Vec::new();
        STALE.lock().unwrap_or_else(PoisonError::into_inner).retain_mut(|(level, pos, seen)| {
            if level != dimension {
                return true;
            }
            if *seen {
                due.push(*pos);
            }
            !std::mem::replace(seen, true)
        });
        for pos in due {
            refresh(host, pos);
        }
    }

    /// `GirderBlock.getStateForPlacement`.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        if context.item != GIRDER {
            return None;
        }
        let pos = [context.pos.x, context.pos.y, context.pos.z];
        let around = Lent(level.inner()?);
        let state = rules::for_placement(util::dir(context.face).axis(), &|d| side(&around, pos, d));
        apply(level, event.state, &state).map(Some)
    }

    /// `GirderBlock.updateShape`, `GirderEncasedShaftBlock.updateShape`.
    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockStateId> {
        let level: &dyn LevelHost = &*level;
        // Every block of the game asks here: the name is looked at first.
        if !matches!(level.state_block(event.state)?.as_str(), GIRDER | ENCASED_SHAFT) {
            return None;
        }
        let around = Lent(level.inner()?);
        let state = rules::girder_at(&Block::parse(&around.0.state_string(event.state.state()?)?))?;
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let new = rules::update_shape(state, util::dir(event.direction), &|d| side(&around, pos, d));
        if new == state {
            return Some(event.state);
        }
        apply(level, event.state, &new)
    }

    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let pos = event.pos;
        let item = event.stack.item.to_string();
        let block = host.block(pos);
        let mine = block == GIRDER || block == ENCASED_SHAFT;
        let relevant = (mine && (item == util::WRENCH || item == SHAFT || item == GIRDER))
            || (block == SHAFT && item == GIRDER);
        if !relevant {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let Some(face) = Dir::from_normal(event.face) else {
            return Flow::Continue;
        };
        // `IWrenchable.onSneakWrenched`.
        if item == util::WRENCH && player.sneaking {
            return util::wrench(host, pos, |_| {});
        }
        if player.sneaking {
            return Flow::Continue;
        }
        let eye = [player.position[0], player.position[1] + f64::from(player.eye_height), player.position[2]];
        let hit = rules::hit_from_centre(eye, player.yaw, player.pitch, pos, face);
        match (block.as_str(), item.as_str()) {
            (GIRDER, SHAFT) => {
                let Some(state) = read(host, pos) else {
                    return Flow::Continue;
                };
                let encased = rules::encase_girder(&state, face.axis());
                place(host, pos, ENCASED_SHAFT, &encased);
                host.play_sound("minecraft:block.netherite_block.hit", util::centre(pos), BLOCKS, 0.5, 1.25);
                consume(host, SHAFT);
                Flow::Cancel
            }
            (SHAFT, GIRDER) => {
                let axis = host.block_property(pos, "axis").as_deref().and_then(Axis::from_name);
                let Some(encased) = axis.and_then(rules::encase_shaft) else {
                    return Flow::Continue;
                };
                place(host, pos, ENCASED_SHAFT, &encased);
                consume(host, GIRDER);
                Flow::Cancel
            }
            (_, WRENCH_ITEM) => wrench(host, pos, &block, hit),
            (_, GIRDER) => extend(host, pos, hit),
            _ => Flow::Continue,
        }
    }
}

// The match above compares against this as a pattern.
const WRENCH_ITEM: &str = util::WRENCH;

/// `GirderBlock.useItemOn` and `GirderEncasedShaftBlock.onWrenched` with the Wrench.
/// The connection a click of the Wrench at the point `at` of the girder at `pos` toggles.
pub(super) fn wrench_target(host: &dyn Host, pos: Pos, at: [f64; 3]) -> Option<(Dir, rules::Action)> {
    let state = read(host, pos)?;
    let beside = |y: i32| read(host, util::add(pos, [0, y, 0])).filter(|state| !state.encased);
    let centre = util::centre(pos);
    rules::wrench_target(&state, beside(1), beside(-1), [0, 1, 2].map(|i| at[i] - centre[i]))
}

fn wrench(host: &mut dyn Host, pos: Pos, block: &str, hit: [f64; 3]) -> Flow {
    let Some(state) = read(host, pos) else {
        return Flow::Continue;
    };
    if block == ENCASED_SHAFT {
        // `IWrenchable.onWrenched`: the girder with the shaft given back.
        place(host, pos, GIRDER, &rules::girder_of(&state));
        host.play_sound("minecraft:block.netherite_block.hit", util::centre(pos), BLOCKS, 0.5, 1.0);
        if let Some(player) = host.acting_player()
            && player.game_mode != util::CREATIVE
            && let Some(rest) = host.give_stack(player.uuid, ItemStack::new(SHAFT, 1))
        {
            util::spawn_item(host, util::centre(pos), &rest, [0.0; 3], 10);
        }
        return Flow::Cancel;
    }
    let above = read(host, util::add(pos, [0, 1, 0]));
    let below = read(host, util::add(pos, [0, -1, 0]));
    // `GirderWrenchBehavior.handleClick`: only girders count as the other block (`METAL_GIRDER.has`).
    let girders = |s: Option<State>| s.filter(|s| !s.encased);
    if let Some(change) = rules::wrench_click(&state, girders(above), girders(below), hit) {
        write(host, pos, &change.this, false);
        if let Some((d, other)) = change.other {
            write(host, util::add(pos, d.normal()), &other, false);
        }
    }
    Flow::Cancel
}

/// `GirderPlacementHelper.getOffset(...).placeInWorld`: a girder item clicked on a girder goes at
/// the end of the line.
fn extend(host: &mut dyn Host, pos: Pos, hit: [f64; 3]) -> Flow {
    let Some(state) = read(host, pos) else {
        return Flow::Continue;
    };
    let found = {
        let world = &*host;
        rules::extension(&state, pos, hit, &|p| read(world, p), &|p| replaceable(world, p))
    };
    let Some((at, axis)) = found else {
        return Flow::Continue;
    };
    // `getStateForPlacement` then `withAxis`, then `Block.updateFromNeighbourShapes`.
    let mut new = rules::with_axis(&State::GIRDER, axis);
    {
        let world = &*host;
        new = rules::settle(new, &|d| side(&World(world), at, d));
    }
    if !place(host, at, GIRDER, &new) {
        return Flow::Continue;
    }
    host.play_sound("minecraft:block.netherite_block.place", util::centre(at), BLOCKS, 1.0, 0.8);
    consume(host, GIRDER);
    Flow::Cancel
}
