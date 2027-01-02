//! Contraptions: the engine that lifts a group of blocks out of the world, moves or turns them as
//! one and sets them down again, and the blocks that make it up (`Contraption`,
//! `AbstractContraptionEntity`, `ControlledContraptionEntity`, `BlockMovementChecks`,
//! `ContraptionCollider`, `StructureTransform`). The Mechanical Piston (`piston.rs`), the
//! Mechanical and Windmill Bearings (`bearing.rs`), the gantry (`gantry.rs`), the Rope Pulley
//! (`pulley.rs`) and the Elevator Pulley (`elevator.rs`) are built on it, and what gathers into
//! it comes from the chassis (`chassis.rs`) and Super Glue (`super_glue.rs`). This file holds the
//! shared glue and the blocks without a machine of their own (the Piston Extension Pole and the
//! Mechanical Piston Head); the rules, with no game types, are
//! `create_kinetics::rules::contraption`.
//!
//! # Design
//!
//! When this was written, Horizon had no entity type a mod could give physics, rendering or a
//! block list, and no moving collider. What it did have is the block entity: it ticks on the server, it is saved with its chunk, an update tag
//! reaches clients, and its draw hook can put any block model at any pose. So:
//!
//! - **Stored.** A moving structure belongs to its controller block entity (the piston, the
//!   bearing), in Create's own layout under `Contraption`: `Anchor` (an int array),
//!   `Blocks.Palette` (`{Name, Properties}`), `Blocks.BlockList` (`{Pos (BlockPos.asLong,
//!   relative to the anchor), State, Data}`), `Data` being the block's own block entity data as
//!   `block_entity_tag` reads it. The blocks are out of the world while it moves (`set_block`
//!   to air, as `removeBlocksFromWorld`), so the structure is saved with the chunk of its
//!   controller and a reload picks it up as it was. A block entity holds nothing in the world
//!   at the place it moves to, so the controller keeps no `ContraptionEntity`: the controller's
//!   own `Running`, `Offset` / `Angle`, `SyncTime` and the saved speed are the whole state.
//! - **Moved without per-tick writes.** The position is a function of time: the controller saves a
//!   snapshot (`Offset` or `Angle`, at game time `SyncTime`) whenever the speed changes, and
//!   both server and client work out where the structure is from the snapshot and the speed
//!   (`offset_at`, `angle_at`). No block entity data changes between syncs, and a reload resumes
//!   exactly. The server only looks at the structure each tick to check what is in its way
//!   and whether it has reached its end.
//! - **Drawn.** By the controller's `block_entity_submit`: every block of the structure through
//!   `draw_block` (its baked model with its state's properties) under a pose that moves it
//!   (a piston: translated by the offset, drawn afresh each frame) or turns it (a bearing: one
//!   `spin` about the axis, then `keep`: the game turns the geometry itself, no per-frame
//!   cost). Chests, ender chests and shulker boxes, which a block entity draws, are drawn as
//!   their item, as Create's contraption renderer does. The controller's render bounding box is
//!   widened to the structure. The light is the controller's. Horizon's update tag carries the
//!   block list (without the blocks' own data) at each sync and when a chunk is sent, so a
//!   client that joins midway sees it.
//! - **Collision.** A structure is solid, carries what stands on it and pushes what is in its way:
//!   `src/solid` (`ContraptionCollider`). It stops against the *world* here: a piston meets a block
//!   in its way (`isCollidingWithWorld`) and sets what it carries down at the grid cell behind.
//! - **Assembly.** `rules::contraption::search` is Create's `searchMovedStructure`: attached
//!   blocks (torches, ladders, signs, doors, beds...: `isBlockAttachedTowards`), slime and honey
//!   (`canStickTo`), double chests, the forced direction of a piston, the poles and the head of a
//!   piston, a bearing's front block, a gantry's carriage and shafts, up to 2048 blocks. Super
//!   Glue and chassis ranges are queried through `World::glued` and `World::chassis` and answered
//!   by `HostWorld` (`super_glue::glued` from a copy of the level's glue that `prepare` reads
//!   before each assembly, `chassis::range_at`). The block entity data of every block is read
//!   before it is removed.
//! - **Glue and sails travel with the structure.** `capture` takes the glue that holds the
//!   structure's blocks (`Moving.glue`, saved as `Superglue`) out of the level's attachment and
//!   `place_in_world` puts it back where the structure lands; `Moving.sails` counts a windmill's
//!   sail blocks (`Sails`).
//! - **Controllers that are not a block of their own.** A gantry's carriage moves with the
//!   structure, so its structure is kept by the gantry shaft it started on; the engine only needs
//!   a block entity that stays and ticks.
//! - **Disassembly.** `place_in_world` turns each position and state by the structure's
//!   `Transform` (`StructureTransform`: rotation about one axis, in quarter turns, then a move),
//!   breaks what stands in the way (with drops, as `destroyBlock`), places the state and
//!   hands the saved data back with `set_block_tag`. Brittle blocks (torches...) go last and
//!   first out, as Create orders them. A controller that is removed with the structure out
//!   (`destroy_block` hook) disassembles first; one that vanishes some other way (an explosion,
//!   `/setblock`) loses the structure: no hook says a block entity went away.
//! - **Rejected.** Block display entities (`client_entity_spawn`): per viewer, not saved or
//!   tracked, a spawn per block per player, and mod blocks drawn by block entities would not
//!   show. A falling block per moved block (`spawn_falling_block`): real entities but it lands
//!   and places itself, and can't turn. The world-level draw hook (`world_submit`): sprite quads
//!   only, no block models. Both would add a per-tick packet for every block; the block entity
//!   draw needs one update per speed change.
//!
//! # Known differences from Create
//!
//! - Each block has one light, its middle's (`rules::structure_light`). What their block
//!   entities draw is drawn at rest (`rules::carried_block`), as in Create.
//! - Actors (`MovementBehaviour`: drills, saws, harvesters, ploughs, deployers, funnels) act on the
//!   structures of pistons, bearings, windmills, gantries, rope pulleys and elevators through one
//!   hook, `actor.rs` (`actor::tick` each tick the structure runs, `actor::stop` first thing in the
//!   controller's `set_down`); every one of them can be held still by its actors. Seats carry riders (`seat.rs`) and doors,
//!   levers, chests and the like are clicked through `structure_click.rs`.
//! - A structure whose controller disappears without the `destroy_block` hook (an explosion, a
//!   command) is lost, and one in a chunk that unloads stops until it loads.
//! - Sculk sensors and some other special cases of `Contraption.capture` and `addBlocksToWorld` aren't here.
//! - Drops and break particles of blocks the structure lands in use `destroy_block`; a structure
//!   block that lands on an unbreakable block is dropped as an item.

// Shared with the piston and the bearing, which don't use every helper.
#![allow(dead_code, unused_imports)]

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use create_kinetics::rules::contraption::{
    self as rules, Fail, State, Transform, World, pack, unpack,
};
use create_kinetics::rules::actor as rules_actor;
use create_kinetics::rules::carried_block;
use create_kinetics::rules::fluid_tank::CAPACITY;
use create_kinetics::rules::moved_multiblock as multiblock;
use create_kinetics::rules::trains::train_doors::is_sliding_door;
use create_kinetics::rules::ct_faces::Drawn;
use create_kinetics::rules::stabilized::{self, Hung};
use create_kinetics::rules::super_glue::GlueBox;
use create_kinetics::rules::drill::hardness;
use create_kinetics::{Axis, Dir, Pos};
use crate::compat::{
    BlockEntityDraw, BlockEntityEvent, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockStateId, Compound, DisplayContext,
    Flow, Hooks, Host, ItemStack, LevelDimension, LevelHost, LevelRef, ModBlockEntity,
    StateForPlacementEvent, StandaloneModelsEvent, Tag, Text, UseItemOnEvent,
};

use crate::util;

pub const POLE: &str = "create:piston_extension_pole";
pub const HEAD: &str = "create:mechanical_piston_head";

// Saved as Create's `LinearActuatorBlockEntity` and `MechanicalBearingBlockEntity` write them.
pub const RUNNING: &str = "Running";
pub const CONTRAPTION: &str = "Contraption";
/// The second structure of a controller that has two: the Clockwork Bearing's minute hand.
pub const MINUTE: &str = "Minute";

/// The block a structure known by `key` is saved in, and under what name: a controller's own is known by the controller's
/// position, a minute hand by `clockwork::minute_key` of its bearing's.
pub fn saved_as(key: Pos) -> (Pos, &'static str) {
    create_kinetics::rules::clockwork::bearing_of_minute(key).map_or((key, CONTRAPTION), |bearing| (bearing, MINUTE))
}
pub const LAST_EXCEPTION: &str = "LastException";
/// A request to assemble on the next tick, `assembleNextTick`: 1 when the speed changed, 2 when
/// a hand asked (then a failure is told to the players near). Saved, so it survives a reload.
pub const ASSEMBLE: &str = "Assemble";
/// The value of [`ASSEMBLE`] a click leaves.
pub const ASKED: i8 = 2;
/// The game time of the snapshot a client and the server follow the structure from.
pub const SYNC_TIME: &str = "SyncTime";

/// `Level.setBlock`'s flags for taking a block out of a structure and putting it in
/// (`UPDATE_NEIGHBORS | UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE | UPDATE_SUPPRESS_DROPS |
/// UPDATE_MOVE_BY_PISTON`).
const MOVE_FLAGS: i32 = 1 | 2 | 16 | 32 | 64 | super::removed::SKIP_DROPS;

struct Contraptions;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Contraptions)
}

// --- the world as the rules see it ---------------------------------------------------------------

/// The server's level read through the host, for [`rules::search`] and friends.
pub struct HostWorld<'a> {
    host: &'a dyn Host,
    level: LevelRef,
    cache: RefCell<HashMap<Pos, Option<State>>>,
    tags: RefCell<HashMap<(String, String), bool>>,
}

impl<'a> HostWorld<'a> {
    pub fn new(host: &'a dyn Host) -> Option<Self> {
        let level = host.level(host.dimension())?;
        Some(HostWorld {
            host,
            level,
            cache: RefCell::default(),
            tags: RefCell::default(),
        })
    }
}

impl World for HostWorld<'_> {
    fn state(&self, pos: Pos) -> Option<State> {
        if let Some(known) = self.cache.borrow().get(&pos) {
            return known.clone();
        }
        let state = crate::compat::state_text(self.host, self.level, pos).map(|text| State::parse(&text));
        self.cache.borrow_mut().insert(pos, state.clone());
        state
    }

    fn collision_empty(&self, pos: Pos) -> bool {
        self.host.block_collision(pos).is_empty()
    }

    fn in_tag(&self, block: &str, tag: &str) -> bool {
        let key = (block.to_owned(), tag.to_owned());
        if let Some(known) = self.tags.borrow().get(&key) {
            return *known;
        }
        let answer = self.host.block_name_in_tag(block, tag).unwrap_or(false);
        self.tags.borrow_mut().insert(key, answer);
        answer
    }

    fn running(&self, pos: Pos) -> bool {
        self.host
            .mod_block_entity(pos)
            .is_some_and(|entity| util::boolean(&entity.nbt, RUNNING))
    }

    fn glued(&self, pos: Pos, face: Dir) -> bool {
        super::super_glue::glued(self.host, pos, face)
    }

    fn one_container(&self, a: Pos, b: Pos) -> bool {
        let controller = |pos: Pos| {
            let entity = self.host.mod_block_entity(pos)?;
            let at = match util::get(&entity.nbt, "Controller") {
                Some(Tag::IntArray(c)) if c.len() == 3 => [c[0], c[1], c[2]],
                _ => pos,
            };
            Some((entity.id.to_string(), at))
        };
        let one = controller(a);
        one.is_some() && one == controller(b)
    }

    fn chassis(&self, pos: Pos) -> Option<rules::ChassisInfo> {
        chassis_hook(self.host, pos)
    }

    fn clears(&self, mover: &State, pos: Pos) -> Option<bool> {
        super::actor_tools::clears(self.host, &mover.name, pos)
    }
}

/// Reads what a search needs of the level that only the host's `&mut` can reach (the glue,
/// `super_glue.rs`): call it before `HostWorld::new` for an assembly.
pub fn prepare(host: &mut dyn Host) {
    super::super_glue::refresh(host);
}

/// A chassis at `pos` and its range (`ChassisBlockEntity.getRange`, kept by `chassis.rs`).
pub(crate) fn chassis_hook(host: &dyn Host, pos: Pos) -> Option<rules::ChassisInfo> {
    super::chassis::range_at(host, pos).map(|range| rules::ChassisInfo { range })
}

/// Whether a moved state has a collision shape (`getCollisionShape().isEmpty()` of the state;
/// the game can only be asked about a block in the world, so it is told by name).
pub fn solid(state: &State) -> bool {
    !state.is_air()
        && !rules::replaceable(state)
        && (!rules::is_brittle_name(state) || rules::brittle_but_solid(state))
        && !rules::movable_empty(state)
}

// --- a structure and its NBT ----------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct MovedBlock {
    /// Relative to the anchor (`StructureBlockInfo.pos`).
    pub local: Pos,
    pub state: State,
    /// The block entity's saved data, if it has one.
    pub data: Option<Compound>,
}

/// A moving structure: Create's `Contraption`'s `blocks` and `anchor`.
#[derive(Clone, Debug, Default)]
pub struct Moving {
    pub anchor: Pos,
    pub blocks: Vec<MovedBlock>,
    /// The Super Glue the structure carries (`Contraption.superglue`), in the same frame as the
    /// blocks: put back where it lands.
    pub glue: Vec<GlueBox>,
    /// The sail-like blocks in it (`BearingContraption.sailBlocks`, saved as `Sails`).
    pub sails: i32,
    /// `Contraption.disabledActors`: the filters (a block name, "" for all) the Contraption Controls switched
    /// off, saved with the structure. `None` before any click: the Controls' own `Disabled` decide at the start.
    pub disabled: Option<Vec<String>>,
    /// What hangs from its bearings (`StabilizedContraption`): which of `blocks` go with a bearing and don't turn.
    pub hung: Vec<Hung>,
}

fn string(value: &str) -> Tag {
    Tag::String(value.into())
}

fn get_str(nbt: &Compound, key: &str) -> Option<String> {
    match util::get(nbt, key)? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

impl Moving {
    /// `Contraption.writeNBT`: `for_client` leaves the blocks' own data out (`spawnPacket`).
    pub fn to_nbt(&self, for_client: bool) -> Compound {
        // What is switched off now: what the clicks made it, or the Controls' own switches.
        let off = for_client.then(|| self.disabled.clone().unwrap_or_else(|| super::actor::disabled_on_start(self)));
        let mut palette: Vec<State> = Vec::new();
        let mut list = Vec::with_capacity(self.blocks.len());
        for block in &self.blocks {
            let id = palette
                .iter()
                .position(|s| *s == block.state)
                .unwrap_or_else(|| {
                    palette.push(block.state.clone());
                    palette.len() - 1
                });
            let mut entry = Compound::new();
            entry.insert("Pos".into(), Tag::Long(pack(block.local)));
            entry.insert("State".into(), Tag::Int(id as i32));
            // For a client the update tag is the data (`writeBlocksCompound`'s `spawnPacket`).
            let mut data = if for_client { carried_tag(block) } else { block.data.clone() };
            // `ContraptionControlsMovement.tick`: the dial shows what is off now.
            if let (Some(off), Some(data)) = (&off, data.as_mut().filter(|_| block.state.is(rules_actor::CONTROLS))) {
                super::actor::write_dial(data, block.data.as_ref(), off);
            }
            if let Some(data) = data {
                entry.insert("Data".into(), Tag::Compound(data));
            }
            list.push(Tag::Compound(entry));
        }
        let palette_tag = palette
            .iter()
            .map(|state| {
                let mut entry = Compound::new();
                entry.insert("Name".into(), string(&state.name));
                // A client can't ask the game for a state's collision shape: the server's answer
                // rides in the palette (`solid::shapes`).
                if for_client {
                    if let Some(boxes) = crate::solid::shapes::lookup(state) {
                        entry.insert("Shape".into(), crate::solid::shapes::to_tag(&boxes));
                    }
                    // The selection outline, for the client's click ray (`rayTraceContraption`).
                    if let Some(boxes) = crate::solid::shapes::outline_lookup(state) {
                        entry.insert("Outline".into(), crate::solid::shapes::to_tag(&boxes));
                    }
                }
                if !state.props.is_empty() {
                    let mut props = Compound::new();
                    for (key, value) in &state.props {
                        props.insert(key.as_str().into(), string(value));
                    }
                    entry.insert("Properties".into(), Tag::Compound(props));
                }
                Tag::Compound(entry)
            })
            .collect();
        let mut blocks = Compound::new();
        blocks.insert("Palette".into(), Tag::List(palette_tag));
        blocks.insert("BlockList".into(), Tag::List(list));
        let mut out = Compound::new();
        out.insert("Anchor".into(), Tag::IntArray(self.anchor.to_vec()));
        out.insert("Blocks".into(), Tag::Compound(blocks));
        // `Contraption.writeNBT`'s `Superglue`, as boxes of whole blocks.
        out.insert(GLUE.into(), glue_tag(&self.glue));
        out.insert("Sails".into(), Tag::Int(self.sails));
        // `Contraption.writeNBT`'s `DisabledActors` (Create saves each filter as an item stack).
        // A client gets what is off now (`ContraptionDisableActorPacket`), also before any click.
        if let Some(disabled) = if for_client { off.as_ref().filter(|off| !off.is_empty()) } else { self.disabled.as_ref() } {
            out.insert("DisabledActors".into(), Tag::List(disabled.iter().map(|f| string(f)).collect()));
        }
        if !self.hung.is_empty() {
            out.insert(HUNG.into(), Tag::List(self.hung.iter().map(|hung| Tag::Compound(hung_tag(hung))).collect()));
        }
        out
    }

    /// `Contraption.readNBT`.
    pub fn from_nbt(nbt: &Compound) -> Option<Moving> {
        let Some(Tag::IntArray(anchor)) = util::get(nbt, "Anchor") else {
            return None;
        };
        let anchor: Pos = anchor.as_slice().try_into().ok()?;
        let Some(Tag::Compound(blocks)) = util::get(nbt, "Blocks") else {
            return None;
        };
        let Some(Tag::List(palette)) = util::get(blocks, "Palette") else {
            return None;
        };
        let states: Vec<State> = palette
            .iter()
            .map(|entry| {
                let mut state = State::new(&get_str(compound(entry)?, "Name")?);
                if let Some(Tag::Compound(props)) = util::get(compound(entry)?, "Properties") {
                    for (key, value) in props {
                        if let Tag::String(value) = value {
                            state.props.push((key.to_string_lossy(), value.to_string_lossy()));
                        }
                    }
                }
                Some(state)
            })
            .collect::<Option<_>>()?;
        let Some(Tag::List(list)) = util::get(blocks, "BlockList") else {
            return None;
        };
        let mut out = Vec::with_capacity(list.len());
        for entry in list {
            let entry = compound(entry)?;
            let id = usize::try_from(util::int(entry, "State")).ok()?;
            let data = match util::get(entry, "Data") {
                Some(Tag::Compound(data)) => Some(data.clone()),
                _ => None,
            };
            out.push(MovedBlock {
                local: unpack(util::long(entry, "Pos")),
                state: states.get(id)?.clone(),
                data,
            });
        }
        let hung = match util::get(nbt, HUNG) {
            Some(Tag::List(list)) => list.iter().filter_map(|tag| hung_of(compound(tag)?)).collect(),
            _ => Vec::new(),
        };
        let disabled = match util::get(nbt, "DisabledActors") {
            Some(Tag::List(list)) => Some(
                list.iter()
                    .filter_map(|t| if let Tag::String(s) = t { Some(s.to_string_lossy()) } else { None })
                    .collect(),
            ),
            _ => None,
        };
        Some(Moving { anchor, blocks: out, glue: glue_of(nbt), sails: util::int(nbt, "Sails"), disabled, hung })
    }

    /// The block states by position, for the collision check.
    pub fn states(&self) -> BTreeMap<Pos, State> {
        self.blocks
            .iter()
            .map(|b| (b.local, b.state.clone()))
            .collect()
    }

    /// The bearing each block hangs from, as its place in `hung`, by the block's place in `blocks`.
    pub fn hangs(&self) -> Vec<Option<usize>> {
        if self.hung.is_empty() {
            return vec![None; self.blocks.len()];
        }
        let of: HashMap<Pos, usize> =
            self.hung.iter().enumerate().flat_map(|(i, hung)| hung.cells.iter().map(move |cell| (*cell, i))).collect();
        self.blocks.iter().map(|b| of.get(&b.local).copied()).collect()
    }

    /// The structure without what hangs on it, and each of those as one of its own in the same frame.
    fn apart(&self) -> (Moving, Vec<Moving>) {
        let with = |part: Option<usize>, glue: &[GlueBox]| Moving {
            anchor: self.anchor,
            blocks: self.blocks.iter().zip(self.hangs()).filter(|(_, of)| *of == part).map(|(b, _)| b.clone()).collect(),
            glue: glue.to_vec(),
            ..Moving::default()
        };
        (with(None, &self.glue), self.hung.iter().enumerate().map(|(i, hung)| with(Some(i), &hung.glue)).collect())
    }

    /// How far out from the anchor the blocks reach along each axis, for the draw bounds. What hangs on it isn't in it.
    pub fn extent(&self) -> [i32; 6] {
        let mut e = [0, 0, 0, 0, 0, 0];
        for (b, _) in self.blocks.iter().zip(self.hangs()).filter(|(_, hung)| hung.is_none()) {
            for i in 0..3 {
                e[i] = e[i].min(b.local[i]);
                e[i + 3] = e[i + 3].max(b.local[i]);
            }
        }
        e
    }
}

/// `Contraption.writeNBT`'s `SubContraptions`, which names entities; here the blocks themselves.
const HUNG: &str = "Hung";
const GLUE: &str = "Superglue";

fn glue_tag(glue: &[GlueBox]) -> Tag {
    let boxes = glue.iter().map(|g| {
        let mut entry = Compound::new();
        entry.insert("From".into(), Tag::IntArray(g.min.to_vec()));
        entry.insert("To".into(), Tag::IntArray(g.max.to_vec()));
        Tag::Compound(entry)
    });
    Tag::List(boxes.collect())
}

fn glue_of(nbt: &Compound) -> Vec<GlueBox> {
    let Some(Tag::List(list)) = util::get(nbt, GLUE) else { return Vec::new() };
    let of = |tag| {
        let entry = compound(tag)?;
        Some(GlueBox { min: pos_of(entry, "From")?, max: pos_of(entry, "To")? })
    };
    list.iter().filter_map(of).collect()
}

fn pos_of(nbt: &Compound, key: &str) -> Option<Pos> {
    match util::get(nbt, key)? {
        Tag::IntArray(v) => v.as_slice().try_into().ok(),
        _ => None,
    }
}

fn hung_tag(hung: &Hung) -> Compound {
    let mut out = Compound::new();
    out.insert("Bearing".into(), Tag::IntArray(hung.bearing.to_vec()));
    out.insert("Facing".into(), string(hung.facing.name()));
    out.insert("Cells".into(), Tag::LongArray(hung.cells.iter().map(|cell| pack(*cell)).collect()));
    out.insert(GLUE.into(), glue_tag(&hung.glue));
    out
}

fn hung_of(nbt: &Compound) -> Option<Hung> {
    let Some(Tag::LongArray(cells)) = util::get(nbt, "Cells") else { return None };
    Some(Hung {
        bearing: pos_of(nbt, "Bearing")?,
        facing: Dir::from_name(&get_str(nbt, "Facing")?)?,
        cells: cells.iter().map(|cell| unpack(*cell)).collect(),
        glue: glue_of(nbt),
    })
}

fn compound(tag: &Tag) -> Option<&Compound> {
    match tag {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

// --- capture, removal and placement (server) --------------------------------------------------------

/// Reads the blocks of a structure out of the world: states from `found` and `extra` (a piston's
/// poles), block entity data from the world. `local_of` gives a block's position relative to the
/// structure's anchor. Doesn't change the world.
pub fn capture(
    host: &mut dyn Host,
    anchor: Pos,
    found: &[(Pos, State)],
    extra: &[(Pos, State)],
    local_of: &dyn Fn(Pos) -> Pos,
) -> Moving {
    let dimension = host.dimension();
    let mut blocks = Vec::with_capacity(found.len() + extra.len());
    let in_structure: std::collections::HashSet<Pos> =
        found.iter().chain(extra.iter()).map(|(p, _)| *p).collect();
    for (pos, state) in extra {
        blocks.push(MovedBlock {
            local: local_of(*pos),
            state: state.clone(),
            data: None,
        });
    }
    for (pos, state) in found {
        let data = match host.block_entity_tag(dimension, *pos) {
            // It leaves as a plain shaft, and is powered again where an engine finds it.
            _ if state.is("create:powered_shaft") => None,
            Some(Tag::Compound(mut data)) if !data.is_empty() => {
                localise_controller(&mut data, local_of, &|p| in_structure.contains(&p));
                Some(data)
            }
            _ => None,
        };
        blocks.push(MovedBlock {
            local: local_of(*pos),
            state: capture_state(state),
            data,
        });
    }
    // `removeBlocksFromWorld`: the glue that holds the structure leaves the level with it.
    let structure: Vec<Pos> = extra.iter().chain(found.iter()).map(|(p, _)| *p).collect();
    let found_cells: Vec<Pos> = found.iter().map(|(p, _)| *p).collect();
    let glue = super::super_glue::capture(host, &found_cells, &structure, [0; 3])
        .into_iter()
        .map(|g| GlueBox::span(local_of(g.min), local_of(g.max)))
        .collect();
    Moving { anchor, blocks, glue, ..Moving::default() }
}

/// `Contraption.onEntityCreated`: what the structure's `bearings` (in the world) hold hangs from it now. Its own blocks have
/// left the world, so nothing of it is taken twice. A bearing that holds nothing, or what can't be moved, hangs empty.
pub fn hang(host: &mut dyn Host, moving: &mut Moving, bearings: &[(Pos, Dir)]) {
    let anchor = moving.anchor;
    for (pos, facing) in bearings {
        prepare(host);
        let found = {
            let Some(world) = HostWorld::new(&*host) else { return };
            stabilized::search(&world, *pos, *facing).unwrap_or_default()
        };
        let part = capture(host, anchor, &found.blocks, &[], &|p| rules::sub(p, anchor));
        remove_from_world(host, &part, &|local| rules::add(local, anchor), &mut |_, _, _| false);
        let cells = part.blocks.iter().map(|b| b.local).collect();
        moving.hung.push(Hung { bearing: rules::sub(*pos, anchor), facing: *facing, cells, glue: part.glue });
        moving.blocks.extend(part.blocks);
    }
}

/// `Contraption.moveBlock`'s handling of a multi-block's controller (a Fluid Tank's, an Item Vault's):
/// its saved `Controller` is kept relative to the structure's anchor. One that points outside
/// the structure (the multi-block is only partly in it) is dropped and the block stands alone.
pub fn localise_controller(data: &mut Compound, local_of: &dyn Fn(Pos) -> Pos, inside: &dyn Fn(Pos) -> bool) {
    let world: Pos = match util::get(data, "Controller") {
        Some(Tag::IntArray(c)) if c.len() == 3 => [c[0], c[1], c[2]],
        _ => return,
    };
    if inside(world) {
        data.insert("Controller".into(), Tag::IntArray(local_of(world).to_vec()));
        return;
    }
    util::remove(data, "Controller");
    for key in ["Size", "Height", "Length"] {
        if util::has(data, key) {
            data.insert(key.into(), Tag::Int(1));
        }
    }
}

/// The `Controller` of a carried multi-block's block, by its position in the structure.
fn local_controller(data: &Compound) -> Option<Pos> {
    match util::get(data, "Controller") {
        Some(Tag::IntArray(c)) if c.len() == 3 => Some([c[0], c[1], c[2]]),
        _ => None,
    }
}

/// The blocks' data as it is where the structure lands, by position in the structure: tanks and vaults have the
/// controller they get there (`Contraption.translateMultiblockControllers`, `rules::moved_multiblock`), and belts find
/// their place in the chain again.
fn settle_data(moving: &Moving, transform: &Transform) -> HashMap<Pos, Compound> {
    let mut out: HashMap<Pos, Compound> =
        moving.blocks.iter().filter_map(|b| Some((b.local, b.data.clone()?))).collect();
    for belt in moving.blocks.iter().filter(|b| b.state.is(crate::belt::ID)) {
        if let Some(data) = out.get_mut(&belt.local) {
            data.insert("Length".into(), Tag::Int(0));
        }
    }
    let parts = moving.blocks.iter().filter(|b| multiblock::is_multiblock(&b.state.name)).filter_map(|b| {
        let data = b.data.as_ref()?;
        Some((b.local, local_controller(data).unwrap_or(b.local)))
    });
    for group in multiblock::group(parts) {
        if multiblock::turned_over(transform) {
            stand_alone(&mut out, &group);
            continue;
        }
        let controller = multiblock::new_controller(&group, transform);
        if controller != group.controller
            && let (Some(old), Some(new)) = (out.remove(&group.controller), out.remove(&controller))
        {
            out.insert(controller, old);
            out.insert(group.controller, new);
        }
        let at = Tag::IntArray(transform.apply(controller).to_vec());
        for member in &group.members {
            let Some(data) = out.get_mut(member) else { continue };
            if *member == controller {
                util::remove(data, "Controller");
            } else {
                data.insert("Controller".into(), at.clone());
            }
        }
    }
    out
}

/// A tank or vault that was turned over: each block is one of its own that looks for its neighbours on its next tick
/// (`removeController`), with its share of the fluid.
fn stand_alone(data: &mut HashMap<Pos, Compound>, group: &multiblock::Moved) {
    const CONTENT: &str = "TankContent";
    if group.members.len() == 1 {
        return;
    }
    let content = data.get(&group.controller).and_then(|d| match util::get(d, CONTENT) {
        Some(Tag::Compound(content)) => Some((content.clone(), util::int(content, "amount"))),
        _ => None,
    });
    let shares = multiblock::share(content.as_ref().map_or(0, |(_, amount)| *amount), group.members.len(), CAPACITY);
    for (member, share) in group.members.iter().zip(shares) {
        let Some(data) = data.get_mut(member) else { continue };
        util::remove(data, "Controller");
        for key in ["Size", "Height", "Length"] {
            if util::has(data, key) {
                data.insert(key.into(), Tag::Int(1));
            }
        }
        data.insert("Uninitialized".into(), Tag::Byte(1));
        if let Some((content, _)) = &content {
            let mut content = content.clone();
            if share == 0 {
                content.insert("id".into(), string("minecraft:empty"));
            }
            content.insert("amount".into(), Tag::Int(share));
            data.insert(CONTENT.into(), Tag::Compound(content));
        }
    }
}

/// What a client is told of a carried block entity (`Contraption.addBlock`'s `be.getUpdateTag`), with a kinetic one's
/// speed at 0 (`ClientContraption.postprocessReadBlockEntity`). `None` for a block that isn't drawn by one.
fn carried_tag(block: &MovedBlock) -> Option<Compound> {
    let data = block.data.as_ref().filter(|_| carried_block::sends_data(&block.state.name))?;
    let mut nbt = data.clone();
    let mut items: Vec<Option<crate::compat::ItemStack>> = Vec::new();
    if let Some(Tag::List(list)) = util::remove(&mut nbt, "Items") {
        for entry in &list {
            let Some(slot) = compound(entry).map(|e| util::int(e, "Slot")).and_then(|s| usize::try_from(s).ok()) else {
                continue;
            };
            if slot < 256 {
                items.resize(items.len().max(slot + 1), None);
                items[slot] = util::stack_of(entry);
            }
        }
    }
    for key in ["id", "x", "y", "z"] {
        util::remove(&mut nbt, key);
    }
    if block.state.is(crate::depot::ID) && items.first().is_some_and(Option::is_some) {
        let [x, y, z] = block.local;
        crate::depot::lay_carried(&mut nbt, 1 + x.wrapping_mul(31).wrapping_add(y).wrapping_mul(31).wrapping_add(z).rem_euclid(1000));
    }
    let entity = ModBlockEntity { id: block.state.name.clone(), nbt, items, data: Vec::new() };
    let mut event = BlockEntityUpdateTagEvent { pos: block.local, entity: &entity };
    let mut tag = crate::create().block_entity_update_tag(&mut event).unwrap_or(entity.nbt);
    if util::has(&tag, "Speed") {
        crate::set_float(&mut tag, "Speed", 0.0);
    }
    Some(tag)
}

/// What `Contraption.capture` changes in a state as it is taken: a button or pressure plate is
/// released, and a Powered Shaft is a shaft without its engine.
fn capture_state(state: &State) -> State {
    let mut state = state.clone();
    if state.is("create:powered_shaft") {
        state.name = "create:shaft".to_owned();
    }
    let path = state.path();
    if state.name.starts_with("minecraft:")
        && (path.ends_with("_button") || path.ends_with("pressure_plate"))
        && state.has("powered")
    {
        state.set("powered", "false");
    }
    state
}

fn air(host: &dyn Host) -> Option<BlockStateId> {
    host.default_state("minecraft:air")
}

/// `Contraption.removeBlocksFromWorld`: the blocks leave the world, brittle ones first (so they
/// don't pop off as what they hang on goes), without drops, leaving water where a block was
/// waterlogged. `skip` is `customBlockRemoval`: a block it takes stays where it is.
pub fn remove_from_world(
    host: &mut dyn Host,
    moving: &Moving,
    world_of: &dyn Fn(Pos) -> Pos,
    skip: &mut dyn FnMut(&mut dyn Host, Pos, &State) -> bool,
) {
    let dimension = host.dimension();
    let Some(air_state) = air(host) else { return };
    let water = host.default_state("minecraft:water");
    for brittle_pass in [true, false] {
        for block in &moving.blocks {
            let brittle = rules::is_brittle_name(&block.state);
            if brittle != brittle_pass {
                continue;
            }
            let at = world_of(block.local);
            if skip(host, at, &block.state) {
                continue;
            }
            // `UPDATE_SUPPRESS_DROPS` does not stop a container spilling its items here, so the
            // items are taken out first: they travel in the structure's data.
            if let Some(data) = &block.data {
                if matches!(util::get(data, "Items"), Some(Tag::List(items)) if !items.is_empty()) {
                    let mut emptied = Compound::new();
                    emptied.insert("Items".into(), Tag::List(Vec::new()));
                    host.set_block_tag(dimension, at, Tag::Compound(emptied));
                }
            }
            let wet = host
                .level(dimension)
                .and_then(|level| level.block_property(host.new_host(), at, "waterlogged"))
                .is_some_and(|v| v == "true");
            let target = if wet { water.unwrap_or(air_state) } else { air_state };
            host.set_block(dimension, at, target, MOVE_FLAGS);
        }
    }
}

/// Puts a state into the world at `pos` (`Level.setBlock` of a whole state). Where the game's
/// command can place it exactly, with every property at once; otherwise the default state and
/// its properties one by one.
pub fn place_state(host: &mut dyn Host, pos: Pos, state: &State) -> bool {
    let dimension = host.dimension();
    let command = format!(
        "execute in {dimension} run setblock {} {} {} {} replace",
        pos[0],
        pos[1],
        pos[2],
        state.text()
    );
    if host.run_command(&command) {
        return true;
    }
    // An unchanged block makes the command fail: that is a success too.
    if host.block(pos) == state.name {
        return true;
    }
    let Some(base) = host.default_state(&state.name) else {
        return false;
    };
    if !host.set_block(dimension, pos, base, MOVE_FLAGS) {
        return false;
    }
    for (key, value) in &state.props {
        host.set_block_property(pos, key, value);
    }
    true
}

/// `Contraption.addBlocksToWorld`: the structure is set down turned by `transform`, non-brittle
/// blocks first. `skip` is `customBlockPlacement`: a block it takes is not placed. What stands
/// in the way breaks and drops; a block that would land on an unbreakable one drops as an item.
/// Returns how many blocks were placed. What hangs on it comes after it, each beside its bearing and not turned
/// (`AbstractContraptionEntity.disassemble`).
pub fn place_in_world(
    host: &mut dyn Host,
    moving: &Moving,
    transform: &Transform,
    skip: &mut dyn FnMut(&mut dyn Host, Pos, &State) -> bool,
) -> usize {
    if moving.hung.is_empty() {
        return place_rigid(host, moving, transform, skip);
    }
    let (own, parts) = moving.apart();
    let mut placed = place_rigid(host, &own, transform, skip);
    for (hung, part) in moving.hung.iter().zip(&parts) {
        placed += place_rigid(host, part, &stabilized::transform(transform, hung.bearing), skip);
    }
    placed
}

fn place_rigid(
    host: &mut dyn Host,
    moving: &Moving,
    transform: &Transform,
    skip: &mut dyn FnMut(&mut dyn Host, Pos, &State) -> bool,
) -> usize {
    let dimension = host.dimension();
    let mut settled = settle_data(moving, transform);
    let mut placed = 0;
    for non_brittle_pass in [true, false] {
        for block in &moving.blocks {
            let brittle = rules::is_brittle_name(&block.state);
            if brittle == non_brittle_pass {
                continue;
            }
            let target = transform.apply(block.local);
            let mut state = transform.apply_state(&block.state);
            if skip(host, target, &state) {
                continue;
            }
            let existing = State::parse(&host.block(target));
            if hardness(&existing.name) < 0.0 {
                // `getDestroySpeed == -1`: the block is lost as an item (`dropResources`).
                if let Some(stack) = util::stack_of(&item_tag(&block.state.name)) {
                    util::spawn_item(host, util::centre(target), &stack, [0.0; 3], 10);
                }
                continue;
            }
            if state.has("waterlogged") {
                let wet = existing.is("minecraft:water");
                state.set("waterlogged", if wet { "true" } else { "false" });
            }
            if !existing.is_air() && existing.name != state.name {
                host.destroy_block(target, None, false);
            }
            if !place_state(host, target, &state) {
                continue;
            }
            placed += 1;
            if let Some(data) = settled.remove(&block.local) {
                host.set_block_tag(dimension, target, Tag::Compound(data));
                host.block_entity_sync(target);
            }
        }
    }
    // `addBlocksToWorld`: the glue comes back where it lands.
    super::super_glue::restore(host, &moving.glue, transform);
    placed
}

fn item_tag(id: &str) -> Tag {
    let mut tag = Compound::new();
    tag.insert("id".into(), string(id));
    tag.insert("count".into(), Tag::Int(1));
    Tag::Compound(tag)
}

// --- the structure while it runs (server) -----------------------------------------------------------

/// The parsed structure of one running controller, kept between ticks so the server doesn't read
/// the NBT each time.
pub struct Live {
    pub moving: Moving,
    states: BTreeMap<Pos, State>,
    colliders: Mutex<HashMap<Dir, Arc<Vec<Pos>>>>,
}

impl Live {
    pub fn new(moving: Moving) -> Self {
        let states = moving.states();
        Live {
            moving,
            states,
            colliders: Mutex::default(),
        }
    }

    /// `TranslatingContraption.getOrCreateColliders`: the blocks at the leading edge when moving
    /// along `direction`.
    pub fn colliders(&self, direction: Dir) -> Arc<Vec<Pos>> {
        let mut cache = self
            .colliders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache
            .entry(direction)
            .or_insert_with(|| Arc::new(rules::colliders(&self.states, direction, &solid)))
            .clone()
    }

    /// `isCollidingWithWorld`: something is in the structure's way along `direction` with its anchor at `at`.
    pub fn blocked(&self, host: &dyn Host, direction: Dir, at: Pos) -> bool {
        let colliders = self.colliders(direction);
        HostWorld::new(host)
            .is_some_and(|world| colliders.iter().any(|c| rules::blocked_by(&world, rules::add(*c, at), self.states.get(c))))
    }
}

type Key = (String, Pos);

static LIVE: LazyLock<Mutex<HashMap<Key, Arc<Live>>>> = LazyLock::new(Mutex::default);
/// Ticks each controller has seen no speed (see [`quiet_ticks`]).
static QUIET: LazyLock<Mutex<HashMap<Key, u32>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The structure known by `pos` ([`saved_as`]), from the cache or read from its controller's `nbt`.
pub fn live(dimension: &str, pos: Pos, nbt: &Compound) -> Option<Arc<Live>> {
    let key = (dimension.to_owned(), pos);
    let doubted = lock(&DOUBTED).contains(&key);
    if !doubted && let Some(known) = lock(&LIVE).get(&key) {
        return Some(known.clone());
    }
    let Some(Tag::Compound(saved)) = util::get(nbt, saved_as(pos).1) else {
        return None;
    };
    let live = Arc::new(Live::new(Moving::from_nbt(saved)?));
    if !doubted {
        lock(&LIVE).insert(key, live.clone());
    }
    Some(live)
}

/// The controllers whose saved structure was written in a transaction this tick. An undone one puts the saved data back
/// and tells nobody, so until the tick is over the structure is read from there each time.
static DOUBTED: LazyLock<Mutex<HashSet<Key>>> = LazyLock::new(Mutex::default);

/// The saved structure of the controller at `pos` is about to be written, for now.
pub(super) fn doubt(dimension: &str, pos: Pos) {
    let key = (dimension.to_owned(), pos);
    lock(&LIVE).remove(&key);
    lock(&DOUBTED).insert(key);
}

/// The tick is over: what is saved holds.
pub(super) fn settle_doubts(dimension: &str) {
    lock(&DOUBTED).retain(|(of, _)| of != dimension);
}

pub fn set_live(dimension: &str, pos: Pos, moving: Moving) {
    lock(&DOUBTED).remove(&(dimension.to_owned(), pos));
    lock(&LIVE).insert((dimension.to_owned(), pos), Arc::new(Live::new(moving)));
}

pub fn forget_live(dimension: &str, pos: Pos) {
    let key = (dimension.to_owned(), pos);
    lock(&DOUBTED).remove(&key);
    lock(&LIVE).remove(&key);
    lock(&QUIET).remove(&key);
    // The structure is set down: it is no longer solid (`solid`).
    crate::solid::registry::forget(crate::solid::registry::Side::Server, dimension, pos);
}

/// How many ticks in a row the controller has had no speed. A reload or a changed network leaves
/// a block with no speed for a tick or two before its network is solved again; a structure only
/// stops (and is set down) after this many.
pub const QUIET_TICKS: u32 = 10;

/// Counts a tick with (`rpm` nonzero: resets) or without speed; the count so far.
pub fn quiet_ticks(dimension: &str, pos: Pos, rpm: f32) -> u32 {
    let key = (dimension.to_owned(), pos);
    let mut quiet = lock(&QUIET);
    if rpm != 0.0 {
        quiet.remove(&key);
        return 0;
    }
    let count = quiet.entry(key).or_insert(0);
    *count = count.saturating_add(1);
    *count
}

/// Tells the players near `pos` why a structure did not assemble.
pub fn tell_near(host: &mut dyn Host, pos: Pos, fail: &Fail) {
    let dimension = host.dimension().to_owned();
    let line = fail.message();
    for player in host.server_players() {
        if player.dimension != dimension {
            continue;
        }
        let d: f64 = (0..3).map(|i| (player.position[i] - f64::from(pos[i])).powi(2)).sum();
        if d < 12.0 * 12.0 {
            host.action_bar(player.uuid, Text::literal(line.clone()));
        }
    }
}

/// Writes the exception into the block entity (`AssemblyException.write`) when it differs.
pub fn store_exception(entity: &mut ModBlockEntity, fail: Option<&Fail>) -> bool {
    let line = fail.map(Fail::message).unwrap_or_default();
    if get_str(&entity.nbt, LAST_EXCEPTION).unwrap_or_default() == line {
        return false;
    }
    entity.nbt.insert(LAST_EXCEPTION.into(), string(&line));
    true
}

const ELEVATOR: &str = "create:elevator_pulley";

/// The update tag's part for the structure: the `Contraption` compound without the blocks' data,
/// or an empty one when nothing runs (a client keeps what a missing key had).
pub fn client_contraption(entity: &ModBlockEntity) -> Tag {
    client_structure(entity, CONTRAPTION)
}

/// [`client_contraption`] for the structure saved as `name`.
pub fn client_structure(entity: &ModBlockEntity, name: &str) -> Tag {
    let Some(Tag::Compound(saved)) = util::get(&entity.nbt, name) else {
        return Tag::Compound(Compound::new());
    };
    match Moving::from_nbt(saved) {
        Some(mut moving) if util::boolean(&entity.nbt, RUNNING) => {
            // `ElevatorContraption.disableActorOnStart` does nothing.
            if entity.id == ELEVATOR {
                moving.disabled = Some(Vec::new());
            }
            Tag::Compound(moving.to_nbt(true))
        }
        _ => Tag::Compound(Compound::new()),
    }
}

// --- drawing (client) -----------------------------------------------------------------------------------

/// A structure as the client draws it each frame.
pub struct Parsed {
    pub moving: Moving,
    pub extent: [i32; 6],
    /// `Moving::hangs`.
    hangs: Vec<Option<usize>>,
    /// The carried block entities to draw, by the block's index in `moving.blocks`, made at their first draw.
    entities: OnceLock<Vec<Option<(BlockStateId, crate::compat::SceneBlockEntity)>>>,
    /// What the blocks whose textures join draw instead of their model, the same way.
    joined: OnceLock<Vec<Option<Vec<Drawn>>>>,
    /// What its own lamps give each block, the same way.
    glow: OnceLock<Vec<u8>>,
    /// The world's light at each, as last read.
    lights: Mutex<Vec<Option<create_kinetics::rules::structure_light::Read>>>,
}

impl Parsed {
    pub fn new(moving: Moving) -> Self {
        Parsed { extent: moving.extent(), hangs: moving.hangs(), moving, entities: OnceLock::new(), joined: OnceLock::new(), glow: OnceLock::new(), lights: Mutex::default() }
    }

    /// The filters its Contraption Controls switched off.
    pub fn disabled(&self) -> &[String] {
        self.moving.disabled.as_deref().unwrap_or_default()
    }

    /// How far from its anchor it reaches along any axis as it turns, with what hangs on it.
    pub fn reach(&self) -> i32 {
        let own = self.extent.iter().map(|c| c.abs()).max().unwrap_or(0);
        own.max(stabilized::reach(&self.moving.hung))
    }

    /// Whether a part of it turns on its own while it moves (a Drill's head), or hangs and doesn't.
    pub fn has_turning_part(&self) -> bool {
        !self.moving.hung.is_empty() || self.moving.blocks.iter().any(|block| carried_block::has_turning_part(&block.state.name))
    }

    /// Whether it carries one of Create's sliding doors, which move on their own (`sliding_door.rs`).
    pub fn has_sliding_door(&self) -> bool {
        self.moving.blocks.iter().any(|block| is_sliding_door(&block.state.name))
    }

    /// Lights what is drawn next, the block at `index` under its own pose.
    pub fn light(&self, host: &dyn Host, draw: &mut BlockEntityDraw, index: usize) {
        let glow = self.glow.get_or_init(|| super::structure_light::glow(host, self));
        let mut lights = self.lights.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        lights.resize(self.moving.blocks.len(), None);
        let Some(last) = lights.get_mut(index) else { return };
        super::structure_light::remembered(host, draw, [0.5; 3], glow.get(index).copied().unwrap_or(0), last);
    }

    fn entity(&self, host: &dyn Host, index: usize) -> Option<&(BlockStateId, crate::compat::SceneBlockEntity)> {
        let made = self.entities.get_or_init(|| {
            self.moving
                .blocks
                .iter()
                .map(|block| {
                    let nbt = block.data.as_ref().filter(|_| carried_block::draws_entity(&block.state.name))?;
                    Some((host.default_state(&block.state.text())?, crate::compat::client::scene_entity(&block.state.name, nbt)?))
                })
                .collect()
        });
        made.get(index)?.as_ref()
    }

    fn joined(&self, index: usize) -> Option<&Vec<Drawn>> {
        let made = self.joined.get_or_init(|| {
            let blocks: HashMap<Pos, (&State, Option<usize>)> =
                self.moving.blocks.iter().zip(&self.hangs).map(|(b, hung)| (b.local, (&b.state, *hung))).collect();
            let joined = |(b, hung): (&MovedBlock, &Option<usize>)| {
                let at = |pos: Pos| blocks.get(&pos).filter(|(_, of)| of == hung).map(|(state, _)| *state);
                crate::connected_textures::on_structure(&at, b.local)
            };
            self.moving.blocks.iter().zip(&self.hangs).map(joined).collect()
        });
        made.get(index)?.as_ref()
    }

    /// The model of the block at `index`, with its textures joined to its neighbours' in the structure.
    fn draw_model(&self, host: &dyn Host, draw: &mut BlockEntityDraw, index: usize, state: &State) {
        match self.joined(index) {
            Some(faces) => {
                for face in faces {
                    crate::connected_textures::draw_face(host, draw, face);
                }
            }
            None => draw_state(host, draw, state),
        }
    }
}

/// Draws the block at `index` of a structure under the pose in force: its model, then what its block entity draws
/// (`ContraptionEntityRenderer`). `state` is the block's own, or what it shows as (the open Train Controls).
pub fn draw_carried(host: &dyn Host, draw: &mut BlockEntityDraw, parsed: &Parsed, index: usize, state: &State) {
    let Some(block) = parsed.moving.blocks.get(index) else { return };
    let entity = parsed.entity(host, index);
    let whole = carried_block::entity_is_whole(&state.name);
    if !(whole && entity.is_some()) {
        parsed.draw_model(host, draw, index, state);
    }
    if let Some((id, entity)) = entity {
        if !host.draw_block_entity(draw, *id, entity, block.local) && whole {
            draw_state(host, draw, state);
        }
    }
}

static PARSED: LazyLock<Mutex<HashMap<Pos, (Option<Compound>, Option<Arc<Parsed>>)>>> =
    LazyLock::new(Mutex::default);

/// The structure known by `pos` ([`saved_as`]) in its controller's NBT, parsed again whenever the saved structure differs
/// from the one parsed.
///
/// The cache is told apart by the structure's own NBT, not by `ModBlockEntity::revision()`: the compat copy's
/// revision is always 0, so a revision key kept the first answer for a position for good (a structure that
/// failed to read once, or an earlier one, hid every later structure of that controller).
pub fn parsed(pos: Pos, entity: &ModBlockEntity) -> Option<Arc<Parsed>> {
    if !util::boolean(&entity.nbt, RUNNING) {
        return None;
    }
    let saved = match util::get(&entity.nbt, saved_as(pos).1) {
        Some(Tag::Compound(saved)) => Some(saved),
        _ => None,
    };
    let mut cache = lock(&PARSED);
    if let Some((seen, parsed)) = cache.get(&pos) {
        if seen.as_ref() == saved {
            return parsed.clone();
        }
    }
    let parsed = saved.and_then(Moving::from_nbt).map(|moving| {
        Arc::new(Parsed::new(moving))
    });
    if cache.len() > 512 {
        cache.clear();
    }
    cache.insert(pos, (saved.cloned(), parsed.clone()));
    parsed
}

/// Draws one block of a structure at the pose in force: its baked model with its state.
pub fn draw_state(host: &dyn Host, draw: &mut BlockEntityDraw, state: &State) {
    if super::sliding_door::draw_carried(host, draw, state) {
        return;
    }
    let path = state.path();
    if state.name.starts_with("minecraft:")
        && (matches!(path, "chest" | "trapped_chest" | "ender_chest") || path.ends_with("shulker_box"))
    {
        draw_entity_block(host, draw, state);
        return;
    }
    let props: Vec<(&str, &str)> = state
        .props
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    if !host.draw_block(draw, &state.name, &props) {
        host.draw_block(draw, &state.name, &[]);
    }
    // A Portable Interface's middle and top are drawn by its renderer, which doesn't run here.
    super::portable_interface_motion::draw_moving(host, draw, state);
}

/// A block a block entity draws all of (`ENTITYBLOCK_ANIMATED`): its item's model, turned to its
/// facing as `ChestRenderer` turns it (`BlockEntityRenderHelper.renderBlockEntities` does the same
/// for a riding one).
fn draw_entity_block(host: &dyn Host, draw: &mut BlockEntityDraw, state: &State) {
    let Some(stack) = util::stack_of(&item_tag(&state.name)) else {
        return;
    };
    draw.push();
    if state.path().ends_with("shulker_box") {
        let (axis, degrees) = match state.get("facing") {
            Some("down") => ([1.0, 0.0, 0.0], 180.0),
            Some("north") => ([1.0, 0.0, 0.0], -90.0),
            Some("south") => ([1.0, 0.0, 0.0], 90.0),
            Some("west") => ([0.0, 0.0, 1.0], 90.0),
            Some("east") => ([0.0, 0.0, 1.0], -90.0),
            _ => ([1.0, 0.0, 0.0], 0.0),
        };
        draw.rotate_about(axis, degrees, [0.5; 3]);
    } else {
        let y_rot = match state.get("facing") {
            Some("west") => 90.0,
            Some("north") => 180.0,
            Some("east") => 270.0,
            _ => 0.0,
        };
        draw.rotate_about([0.0, 1.0, 0.0], -y_rot, [0.5; 3]);
    }
    draw.translate([0.5; 3]);
    host.draw_item(draw, &stack, DisplayContext::None, None, 0);
    draw.pop();
}

/// Draws every block of a structure, each at `base` + its position (blocks, from the
/// controller's corner), under the pose in force. `skip` leaves a block out (a piston's pole at
/// the piston's own cell, which Create draws too: it's the shaft inside). `doors` tells its sliding doors from every other
/// structure's; without it they are drawn open or shut, not on their way.
pub fn draw_blocks(host: &dyn Host, draw: &mut BlockEntityDraw, parsed: &Parsed, base: [f32; 3], doors: Option<Pos>) {
    draw_each(host, draw, parsed, base, None, doors, &[]);
}

/// [`draw_blocks`] for a structure that turns: `upright` are the turns that undo its own, for what hangs on it.
pub fn draw_turned(
    host: &dyn Host,
    draw: &mut BlockEntityDraw,
    parsed: &Parsed,
    base: [f32; 3],
    doors: Option<Pos>,
    upright: &[(Axis, f32)],
) {
    draw_each(host, draw, parsed, base, None, doors, upright);
}

/// [`draw_blocks`] for a structure that only slides (a piston's, a pulley's, a gantry's, an elevator's): with the controller's
/// position `pos` its Blaze Burners' heads can turn to the camera.
pub fn draw_blocks_at(host: &dyn Host, draw: &mut BlockEntityDraw, parsed: &Parsed, base: [f32; 3], pos: Option<[i32; 3]>) {
    draw_each(host, draw, parsed, base, pos, pos, &[]);
}

fn draw_each(
    host: &dyn Host,
    draw: &mut BlockEntityDraw,
    parsed: &Parsed,
    base: [f32; 3],
    pos: Option<Pos>,
    doors: Option<Pos>,
    upright: &[(Axis, f32)],
) {
    // How the structure moves, for the actors' turning heads (`actor_draw.rs`).
    let motion = super::actor_draw::take_motion();
    // The camera in the structure's own frame: only slid, so the controller's corner and the offset.
    let aim = pos.and_then(|pos| {
        let eye = host.client_state()?.eye_position?;
        let camera = [0, 1, 2].map(|i| eye[i] - f64::from(pos[i]) - f64::from(base[i]));
        Some(super::burner::Aim { camera: Some(camera), motion: None, initial_along_x: false, owner: pos })
    });
    let light = draw.light();
    for (index, block) in parsed.moving.blocks.iter().enumerate() {
        let hung = parsed.hangs.get(index).copied().flatten().and_then(|i| parsed.moving.hung.get(i));
        draw.push();
        if let Some(hung) = hung {
            let pivot = [0, 1, 2].map(|i| base[i] + hung.bearing[i] as f32 + 0.5);
            for (axis, degrees) in upright {
                draw.rotate_about(axis.unit(), *degrees, pivot);
            }
        }
        draw.translate([
            base[0] + block.local[0] as f32,
            base[1] + block.local[1] as f32,
            base[2] + block.local[2] as f32,
        ]);
        parsed.light(host, draw, index);
        super::portable_interface_motion::at_block(block.local);
        super::sliding_door::on_structure(doors, block.local);
        draw_carried(host, draw, parsed, index, &block.state);
        // `BlazeBurnerMovementBehaviour.renderInContraption`: the burner's head (the block entity doesn't render here).
        let goggles = block.data.as_ref().is_some_and(|data| util::get(data, "Goggles").is_some());
        super::burner::draw_in_structure(host, draw, &block.state, block.local, false, goggles, aim.as_ref());
        let stabilized = parsed.moving.hung.iter().any(|hung| hung.bearing == block.local);
        super::bearing::draw_carried(host, draw, block, if stabilized { upright } else { &[] });
        let motion = hung.map_or(motion, |hung| motion.hung(hung.bearing, upright));
        super::actor_draw::draw_actor(host, draw, block, motion, parsed.disabled());
        draw.pop();
    }
    draw.set_light(light);
    super::portable_interface_motion::end_reach();
    super::sliding_door::off_structure();
}

// --- the hooks of the two blocks without a machine -----------------------------------------------------

impl Hooks for Contraptions {
    fn standalone_models(&self, event: &mut crate::compat::StandaloneModelsEvent<'_>) {
        event.models.push(create_kinetics::rules::ct_faces::UNIT_FACE.to_owned());
        event.models.push(create_kinetics::rules::ct_faces::UNIT_FACE_TRANSLUCENT.to_owned());
    }

    fn block_entity(
        &self,
        _: &mut dyn Host,
        _: &mut BlockEntityEvent<'_>,
    ) -> Option<(String, Compound)> {
        None
    }

    /// `PistonExtensionPoleBlock.getStateForPlacement`: facing the face clicked, turned round.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        if &*context.item != POLE {
            return None;
        }
        let clicked = util::dir(context.face);
        level
            .state_with_property(event.state, "facing", clicked.opposite().name())
            .map(Some)
    }

    /// The Wrench turns a pole or a head (`WrenchableDirectionalBlock`) and picks it up.
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        if &*event.stack.item != util::WRENCH || ![POLE, HEAD].contains(&&*host.block(event.pos)) {
            return Flow::Continue;
        }
        let (pos, clicked) = (event.pos, Dir::from_normal(event.face));
        util::wrench(host, pos, |host| {
            let (Some(facing), Some(clicked)) = (util::facing(host, pos, "facing"), clicked) else {
                return;
            };
            // `WrenchableDirectionalBlock.getRotatedBlockState`.
            let next = if facing.axis() == clicked.axis() {
                facing.opposite()
            } else {
                create_kinetics::rules::drill::clockwise(facing, clicked.axis())
            };
            if next != facing {
                host.set_block_property(pos, "facing", next.name());
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Moving {
        Moving {
            anchor: [10, 64, -5],
            blocks: vec![
                MovedBlock {
                    local: [0, 0, 0],
                    state: State::parse("minecraft:stone"),
                    data: None,
                },
                MovedBlock {
                    local: [-1, 2, -3],
                    state: State::parse("minecraft:oak_stairs[facing=east,half=top]"),
                    data: None,
                },
                MovedBlock {
                    local: [1, 0, 0],
                    state: State::parse("minecraft:chest[facing=north,type=single]"),
                    data: Some({
                        let mut data = Compound::new();
                        data.insert("Lock".into(), Tag::String("".into()));
                        data
                    }),
                },
                MovedBlock {
                    local: [2, 0, 0],
                    state: State::parse("minecraft:stone"),
                    data: None,
                },
            ],
            glue: vec![GlueBox { min: [0, 0, 0], max: [2, 0, 0] }],
            sails: 9,
            disabled: Some(vec!["create:mechanical_saw".to_owned(), String::new()]),
            hung: Vec::new(),
        }
    }

    #[test]
    fn what_hangs_survives_the_nbt_and_comes_apart() {
        let mut wheel = sample();
        let glue = vec![GlueBox { min: [2, 0, 0], max: [2, 0, 0] }];
        wheel.hung = vec![Hung { bearing: [1, 0, 0], facing: Dir::East, cells: vec![[2, 0, 0]], glue: glue.clone() }];
        assert_eq!(wheel.extent(), [-1, 0, -3, 1, 2, 0], "without the cabin");
        for for_client in [false, true] {
            assert_eq!(Moving::from_nbt(&wheel.to_nbt(for_client)).expect("reads back").hung, wheel.hung);
        }
        let (own, parts) = wheel.apart();
        assert_eq!((own.blocks.len(), &own.glue), (3, &wheel.glue));
        assert_eq!((parts.len(), parts[0].blocks[0].local, &parts[0].glue), (1, [2, 0, 0], &glue));
    }

    #[test]
    fn the_disabled_actors_survive_the_nbt() {
        let back = Moving::from_nbt(&sample().to_nbt(false)).expect("reads back");
        assert_eq!(back.disabled, Some(vec!["create:mechanical_saw".to_owned(), String::new()]));
        // Nothing clicked yet: no key, so the Controls' `Disabled` decide.
        let none = Moving { disabled: None, ..sample() };
        assert_eq!(Moving::from_nbt(&none.to_nbt(false)).expect("reads back").disabled, None);
        // An empty list is a click that switched everything back on.
        let empty = Moving { disabled: Some(Vec::new()), ..sample() };
        assert_eq!(Moving::from_nbt(&empty.to_nbt(false)).expect("reads back").disabled, Some(Vec::new()));
        // A client is told what is off, and nothing when all is on.
        assert_eq!(Moving::from_nbt(&sample().to_nbt(true)).expect("reads back").disabled, sample().disabled);
        assert_eq!(Moving::from_nbt(&empty.to_nbt(true)).expect("reads back").disabled, None);
    }

    /// The Controls start by their own switch, and their dial follows the list.
    #[test]
    fn a_client_is_told_what_the_controls_switched_off() {
        let controls = |on: bool| {
            let mut data = Compound::new();
            data.insert("Disabled".into(), Tag::Byte(i8::from(!on)));
            MovedBlock { local: [0; 3], state: State::new("create:contraption_controls"), data: Some(data) }
        };
        let moving = |on, disabled| Moving { blocks: vec![controls(on)], disabled, ..Moving::default() };
        let seen = |moving: Moving| {
            let client = Moving::from_nbt(&moving.to_nbt(true)).expect("reads back");
            let dial = client.blocks[0].data.as_ref().is_some_and(|data| util::boolean(data, "Disabled"));
            (client.disabled.unwrap_or_default(), dial)
        };
        assert_eq!(seen(moving(false, None)), (vec![String::new()], true));
        assert_eq!(seen(moving(true, None)), (Vec::new(), false));
        assert_eq!(seen(moving(false, Some(Vec::new()))), (Vec::new(), false));
        assert_eq!(seen(moving(true, Some(vec![String::new()]))), (vec![String::new()], true));
    }

    /// `writeBlocksCompound(true)`: a client gets a carried block entity's update tag, at rest; the server keeps it all.
    #[test]
    fn a_client_gets_the_carried_block_entities_at_rest() {
        let mut data = Compound::new();
        data.insert("Speed".into(), Tag::Float(64.0f32.to_bits()));
        data.insert("id".into(), Tag::String("create:cogwheel".into()));
        let cog = MovedBlock {
            local: [0, 1, 0],
            state: State::parse("create:cogwheel[axis=y]"),
            data: Some(data.clone()),
        };
        let moving = Moving { blocks: [sample().blocks, vec![cog]].concat(), ..sample() };
        let client = Moving::from_nbt(&moving.to_nbt(true)).expect("reads back");
        assert_eq!(client.blocks[2].data, None, "a chest isn't drawn by Create");
        let shown = client.blocks[4].data.as_ref().expect("the cogwheel's");
        assert_eq!(util::float(shown, "Speed"), Some(0.0));
        assert!(!util::has(shown, "id"));
        let server = Moving::from_nbt(&moving.to_nbt(false)).expect("reads back");
        assert_eq!(server.blocks[4].data.as_ref(), Some(&data));
    }

    #[test]
    fn the_glue_a_structure_carries_survives_its_nbt() {
        let back = Moving::from_nbt(&sample().to_nbt(false)).expect("reads back");
        assert_eq!(back.glue, vec![GlueBox { min: [0, 0, 0], max: [2, 0, 0] }]);
        assert_eq!(back.sails, 9);
        // An older save without the key has none.
        let mut nbt = sample().to_nbt(false);
        nbt.remove(&"Superglue".into());
        assert!(Moving::from_nbt(&nbt).expect("reads").glue.is_empty());
    }

    #[test]
    fn a_structure_survives_its_nbt() {
        let moving = sample();
        let back = Moving::from_nbt(&moving.to_nbt(false)).expect("reads back");
        assert_eq!(back.anchor, moving.anchor);
        assert_eq!(back.blocks.len(), 4);
        for (a, b) in moving.blocks.iter().zip(&back.blocks) {
            assert_eq!(a.local, b.local);
            assert_eq!(a.state, b.state);
            assert_eq!(a.data, b.data);
        }
    }

    #[test]
    fn the_palette_holds_each_state_once() {
        let nbt = sample().to_nbt(false);
        let Some(Tag::Compound(blocks)) = util::get(&nbt, "Blocks") else {
            panic!("no blocks")
        };
        let Some(Tag::List(palette)) = util::get(blocks, "Palette") else {
            panic!("no palette")
        };
        assert_eq!(palette.len(), 3);
    }

    #[test]
    fn a_clients_copy_has_no_block_data() {
        let nbt = sample().to_nbt(true);
        let back = Moving::from_nbt(&nbt).expect("reads back");
        assert!(back.blocks.iter().all(|b| b.data.is_none()));
        assert_eq!(back.blocks.len(), 4);
    }

    #[test]
    fn a_multi_blocks_controller_is_saved_relative_and_goes_where_the_structure_lands() {
        let anchor = [10, 64, 10];
        let local_of = |p: Pos| [p[0] - anchor[0], p[1] - anchor[1], p[2] - anchor[2]];
        let mut data = Compound::new();
        data.insert("Controller".into(), Tag::IntArray(vec![10, 65, 11]));
        data.insert("Size".into(), Tag::Int(2));
        localise_controller(&mut data, &local_of, &|p| p == [10, 65, 11]);
        assert_eq!(util::get(&data, "Controller"), Some(&Tag::IntArray(vec![0, 1, 1])));
        assert_eq!(util::int(&data, "Size"), 2);
        // A controller outside the structure is dropped and the block stands alone.
        let mut outside = Compound::new();
        outside.insert("Controller".into(), Tag::IntArray(vec![0, 0, 0]));
        outside.insert("Size".into(), Tag::Int(3));
        outside.insert("Height".into(), Tag::Int(4));
        localise_controller(&mut outside, &local_of, &|_| false);
        assert!(!util::has(&outside, "Controller"));
        assert_eq!((util::int(&outside, "Size"), util::int(&outside, "Height")), (1, 1));
        // A block with no controller is left alone.
        let mut plain = Compound::new();
        localise_controller(&mut plain, &local_of, &|_| true);
        assert!(plain.is_empty());
    }

    /// A Fluid Tank two blocks wide with a bucket more than three blocks hold, its controller at the anchor.
    fn wide_tank() -> Moving {
        let blocks = [[0, 0, 0], [0, 0, 1], [1, 0, 0], [1, 0, 1]].map(|local| {
            let mut data = Compound::new();
            let held = if local == [0, 0, 0] {
                data.insert("Size".into(), Tag::Int(2));
                25_000
            } else {
                data.insert("Controller".into(), Tag::IntArray(vec![0, 0, 0]));
                0
            };
            let mut content = Compound::new();
            content.insert("id".into(), string(if held > 0 { "minecraft:water" } else { "minecraft:empty" }));
            content.insert("amount".into(), Tag::Int(held));
            data.insert("TankContent".into(), Tag::Compound(content));
            MovedBlock { local, state: State::parse("create:fluid_tank"), data: Some(data) }
        });
        Moving { anchor: [0; 3], blocks: blocks.to_vec(), ..Moving::default() }
    }

    fn held(data: &Compound) -> i32 {
        match util::get(data, "TankContent") {
            Some(Tag::Compound(content)) => util::int(content, "amount"),
            _ => 0,
        }
    }

    #[test]
    fn a_turned_tank_has_its_controller_in_the_new_corner() {
        let transform = Transform { offset: [10, 64, 10], axis: create_kinetics::Axis::Y, quarters: 2 };
        let settled = settle_data(&wide_tank(), &transform);
        // Turned by half, the far corner is the smallest.
        assert_eq!((held(&settled[&[1, 0, 1]]), util::int(&settled[&[1, 0, 1]], "Size")), (25_000, 2));
        assert!(!util::has(&settled[&[1, 0, 1]], "Controller"));
        for other in [[0, 0, 0], [0, 0, 1], [1, 0, 0]] {
            assert_eq!(util::get(&settled[&other], "Controller"), Some(&Tag::IntArray(vec![9, 64, 9])));
            assert_eq!(held(&settled[&other]), 0);
        }
        // Not turned, it only moves.
        let settled = settle_data(&wide_tank(), &Transform::translation([5, 0, 0]));
        assert_eq!(held(&settled[&[0, 0, 0]]), 25_000);
        assert_eq!(util::get(&settled[&[1, 0, 1]], "Controller"), Some(&Tag::IntArray(vec![5, 0, 0])));
    }

    #[test]
    fn a_tank_turned_over_comes_apart_and_keeps_its_fluid() {
        let transform = Transform { offset: [0; 3], axis: create_kinetics::Axis::X, quarters: 1 };
        let settled = settle_data(&wide_tank(), &transform);
        assert_eq!(settled.values().map(held).sum::<i32>(), 25_000);
        assert!(settled.values().all(|d| held(d) <= CAPACITY && !util::has(d, "Controller") && util::has(d, "Uninitialized")));
    }

    #[test]
    fn the_extent_covers_every_block() {
        assert_eq!(sample().extent(), [-1, 0, -3, 2, 2, 0]);
    }

    #[test]
    fn colliders_of_a_live_structure() {
        let live = Live::new(sample());
        let east = live.colliders(Dir::East);
        assert!(east.contains(&[2, 0, 0]) && !east.contains(&[1, 0, 0]));
        // Cached: the same list again.
        assert!(Arc::ptr_eq(&east, &live.colliders(Dir::East)));
    }

    #[test]
    fn no_speed_has_to_last_before_a_structure_stops() {
        let (dimension, pos) = ("minecraft:overworld", [7, 7, 7]);
        for count in 1..=3 {
            assert_eq!(quiet_ticks(dimension, pos, 0.0), count);
        }
        assert_eq!(quiet_ticks(dimension, pos, 16.0), 0);
        assert_eq!(quiet_ticks(dimension, pos, 0.0), 1);
        forget_live(dimension, pos);
    }

    fn running_controller(id: &str, moving: &Moving) -> ModBlockEntity {
        let mut nbt = Compound::new();
        nbt.insert(RUNNING.into(), Tag::Byte(1));
        nbt.insert(CONTRAPTION.into(), Tag::Compound(moving.to_nbt(false)));
        ModBlockEntity { id: id.to_owned(), nbt, items: Vec::new(), data: Vec::new() }
    }

    /// The client draws only what the controller's update tag carried: the structure's `Anchor` and
    /// `Blocks` (palette and block list) must reach it whichever module answers the hook first.
    #[test]
    fn every_controllers_update_tag_carries_the_structure() {
        for id in ["create:mechanical_piston", "create:sticky_mechanical_piston", "create:mechanical_bearing", "create:rope_pulley"] {
            let entity = running_controller(id, &sample());
            let mut event = crate::compat::BlockEntityUpdateTagEvent { pos: [0, 64, 0], entity: &entity };
            let tag = crate::create().block_entity_update_tag(&mut event).unwrap_or_else(|| panic!("{id}: no update tag"));
            assert!(util::boolean(&tag, RUNNING), "{id}: Running");
            let Some(Tag::Compound(structure)) = util::get(&tag, CONTRAPTION) else {
                panic!("{id}: no Contraption in the update tag")
            };
            let drawn = Moving::from_nbt(structure).unwrap_or_else(|| panic!("{id}: the client can't read the structure"));
            assert_eq!(drawn.blocks.len(), 4, "{id}");
            assert_eq!(drawn.anchor, [10, 64, -5], "{id}");
        }
    }

    /// The client's copy of a block entity has no revision (`ModBlockEntity::revision` is 0), so the
    /// parsed structure is kept by what it says: a later structure at the same position is drawn.
    #[test]
    fn a_controller_draws_its_new_structure_not_the_first_it_saw() {
        let pos = [900, 64, 900];
        let mut entity = running_controller("create:mechanical_piston", &Moving { anchor: [1, 2, 3], ..Moving::default() });
        // A structure with nothing in it is a structure all the same, and is later replaced.
        assert_eq!(parsed(pos, &entity).expect("reads").moving.blocks.len(), 0);
        let one = running_controller("create:mechanical_piston", &sample());
        assert_eq!(parsed(pos, &one).expect("the new structure").moving.blocks.len(), 4);
        // One that could not be read does not hide the next that can.
        entity.nbt.insert(CONTRAPTION.into(), Tag::Compound(Compound::new()));
        assert!(parsed(pos, &entity).is_none());
        assert_eq!(parsed(pos, &one).expect("readable again").moving.blocks.len(), 4);
        // Not running: nothing is drawn.
        entity.nbt.insert(RUNNING.into(), Tag::Byte(0));
        assert!(parsed(pos, &entity).is_none());
    }
}
