//! The moving half of the Portable Storage and Fluid Interfaces on a structure
//! (`PortableStorageInterfaceMovement`), and the one change this makes to the contraption engine:
//! a structure can be **held still**.
//!
//! # What the engine gains
//!
//! A controller (`piston.rs`, `bearing.rs`) saves a snapshot of where its structure is and follows
//! the speed from it (`contraption.rs`). Create stalls a structure (`Contraption.stalled`) while a
//! moving interface works with a stationary one; here that is the controller's saved `Stalled` flag,
//! and **a stalled structure's speed is zero**: [`moving_rpm`] is the rpm the offset or the angle
//! follows (the real rpm still decides assembling and setting down). Setting or clearing the flag
//! moves the snapshot to the present first (the controller does that with [`tick`]'s answer), so
//! nothing jumps; the flag is in the controller's update tag, so a client holds the drawing still
//! too. It is cleared when the structure is set down.
//!
//! # The moving interface
//!
//! Each tick the controller calls [`tick`] with a [`Pose`] (where the structure is at any game
//! time). For each interface block of the structure it works out where the block's probe is
//! (1.85 blocks in front of its centre, turned with the structure), finds a stationary interface
//! facing it in its cell or the next when that cell changes (`findInterface`), links with it
//! (`startTransferringTo`), stalls the structure when it comes to its closest and holds the link
//! (`keepAlive`) until the stationary interface's timer is down (nothing more moved for the
//! timeout), and goes on. The decisions are `rules::portable_interface`.
//!
//! Every controller stalls its structure this way (the piston, the bearing and so the windmill, the
//! gantry, the rope pulley and the elevator; the Clockwork Bearing each of its hands), and so does a cart (`minecart_run.rs`). Known difference from Create: the moving
//! interface goes back in as soon as the structure goes on, not once it has left the block it linked in.
//!
//! A train's carriage ([`tick_on_carriage`]) isn't stalled: its interfaces link while the train is slow enough, for as long
//! as it stays there, and the schedule decides when it goes on.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

use create_kinetics::rules::portable_interface::{self as rules, Actor, KEEP_ALIVE, Stationary, TIMEOUT};
use create_kinetics::{Axis, Dir, Pos};
use crate::compat::{BlockEntityDraw, Compound, Hooks, Host, ModBlockEntity, Tag};

use create_kinetics::rules::collider::StructurePose;
use create_kinetics::rules::contraption::State;

use create_kinetics::rules::stabilized::{self, Hung};

use super::contraption::{self as engine, Moving};
use super::portable_interface as stationary;
use crate::util;

struct Shared;

impl Hooks for Shared {}

/// A module of shared code: no hooks of its own.
pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// Saved on a controller while an interface holds its structure still (Create's
/// `Contraption.stalled`).
pub const STALLED: &str = "Stalled";

/// Whether the controller's structure is held still.
pub fn is_stalled(nbt: &Compound) -> bool {
    util::boolean(nbt, STALLED)
}

/// [`is_stalled`] for the structure known by `key`: a clock's two hands are held each on their own.
pub fn is_held(nbt: &Compound, key: Pos) -> bool {
    util::boolean(nbt, names_of(key)[0])
}

/// What [`STALLED`], [`REACH`] and [`REACH_SINCE`] are called for the structure known by `key`.
fn names_of(key: Pos) -> [&'static str; 3] {
    if engine::saved_as(key).1 == engine::MINUTE {
        ["MinuteStalled", "MinuteReach", "MinuteReachSince"]
    } else {
        [STALLED, REACH, REACH_SINCE]
    }
}

/// `LinearActuatorBlockEntity.waitingForSpeedChange`: a structure that stopped without being set down.
pub const WAITING: &str = "Waiting";

pub fn is_waiting(nbt: &Compound) -> bool {
    util::boolean(nbt, WAITING)
}

/// The rpm a structure follows: none while it is held still or waits.
pub fn moving_rpm(entity: &ModBlockEntity, rpm: f32) -> f32 {
    rules::moving_speed(is_stalled(&entity.nbt) || is_waiting(&entity.nbt), rpm)
}

/// The interfaces that hold, or last held, the structure still: `x, y, z` in the structure and the link's distance
/// (its bits), four numbers each. With [`REACH_SINCE`], when that began or ended, a client draws them reaching out.
const REACH: &str = "Reach";
const REACH_SINCE: &str = "ReachSince";

/// Holds the structure of the controller at `controller` still, or lets it go (only a write when that changes
/// anything).
pub fn set_stalled(host: &dyn Host, controller: Pos, entity: &mut ModBlockEntity, on: bool, now: i64) {
    if is_held(&entity.nbt, controller) == on {
        return;
    }
    let [stalled, reach, since] = names_of(controller);
    entity.nbt.insert(stalled.into(), Tag::Byte(i8::from(on)));
    entity.nbt.insert(since.into(), Tag::Long(now));
    if on {
        let reaching = with_actors(|actors| {
            let dimension = host.dimension();
            let mut out: Vec<i32> = Vec::new();
            for ((_, _, local), memory) in
                actors.iter().filter(|((at, pos, _), m)| m.actor.stall && *pos == controller && at == dimension)
            {
                out.extend(local);
                out.push(memory.distance.to_bits() as i32);
            }
            out
        });
        entity.nbt.insert(reach.into(), Tag::IntArray(reaching));
    }
}

/// The interfaces of the structure of `controller` that are linked now, with how far they reach.
pub fn linked(dimension: &str, controller: Pos) -> Vec<(Pos, f32)> {
    let mut out: Vec<(Pos, f32)> = with_actors(|actors| {
        actors
            .iter()
            .filter(|((at, pos, _), m)| *pos == controller && at == dimension && m.actor.working.is_some() && !m.passing)
            .map(|((_, _, local), m)| (*local, m.distance))
            .collect()
    });
    out.sort_by_key(|(local, _)| *local);
    out
}

/// What a carriage's drawing block tells the clients of its linked interfaces: `linked` since `now`, or `last` that let go.
pub fn write_reach(nbt: &mut Compound, reaching: &[(Pos, f32)], out: bool, since: i64) {
    let list = reaching.iter().flat_map(|(at, distance)| [at[0], at[1], at[2], distance.to_bits() as i32]).collect();
    nbt.insert(STALLED.into(), Tag::Byte(i8::from(out)));
    nbt.insert(REACH.into(), Tag::IntArray(list));
    nbt.insert(REACH_SINCE.into(), Tag::Long(since));
}

/// `notifyContraptions`: the stationary interface at `pos` lost its redstone signal, so the moving ones near it look again
/// (`refreshPSIs`).
pub fn look_again(dimension: &str, pos: Pos) {
    with_actors(|actors| {
        for (_, memory) in actors.iter_mut().filter(|((at, _, _), _)| at == dimension) {
            if memory.cell.is_some_and(|cell| (0..3).all(|i| (cell[i] - pos[i]).abs() <= 3)) {
                memory.cell = None;
            }
        }
    });
}

/// Forgets that the structure was held (it was set down).
pub fn clear(nbt: &mut Compound) {
    clear_of(nbt, [0; 3]);
}

/// [`clear`] for the structure known by `key`.
pub fn clear_of(nbt: &mut Compound, key: Pos) {
    for name in names_of(key) {
        nbt.remove(&name.into());
    }
}

/// What the controller's update tag carries (always sent, so a client drops it when it goes).
pub fn add_to_tag(tag: &mut Compound, nbt: &Compound) {
    add_to_tag_of(tag, nbt, [0; 3]);
}

/// [`add_to_tag`] for the structure known by `key`.
pub fn add_to_tag_of(tag: &mut Compound, nbt: &Compound, key: Pos) {
    let [stalled, reach, since] = names_of(key);
    tag.insert(stalled.into(), Tag::Byte(i8::from(util::boolean(nbt, stalled))));
    tag.insert(reach.into(), util::get(nbt, reach).cloned().unwrap_or_else(|| Tag::IntArray(Vec::new())));
    tag.insert(since.into(), Tag::Long(util::long(nbt, since)));
}

/// How the interfaces of the structure being drawn reach out (client).
#[derive(Clone, Default)]
struct Reaching {
    /// Each one's position in the structure and its link's distance.
    of: Vec<(Pos, f32)>,
    out: bool,
    ticks: f32,
    /// The block being drawn.
    at: Pos,
}

thread_local! {
    static REACHING: RefCell<Reaching> = RefCell::default();
}

/// Reads from a controller's data how its structure's interfaces reach out, for the next `draw_blocks`. Whether
/// they move on this frame: what is drawn then isn't kept.
pub fn set_reach(nbt: &Compound, draw: &BlockEntityDraw) -> bool {
    set_reach_of(nbt, [0; 3], draw)
}

/// [`set_reach`] for the structure known by `key`.
pub fn set_reach_of(nbt: &Compound, key: Pos, draw: &BlockEntityDraw) -> bool {
    let [stalled, reach, since] = names_of(key);
    let of: Vec<(Pos, f32)> = match util::get(nbt, reach) {
        Some(Tag::IntArray(all)) => {
            all.chunks_exact(4).map(|c| ([c[0], c[1], c[2]], f32::from_bits(c[3] as u32))).collect()
        }
        _ => Vec::new(),
    };
    let ticks = (draw.game_time - util::long(nbt, since)) as f32 + draw.partial;
    let moves = of.iter().any(|(_, distance)| !rules::reach_settled(*distance, ticks));
    REACHING.with(|r| *r.borrow_mut() = Reaching { of, out: util::boolean(nbt, stalled), ticks, at: [0; 3] });
    moves
}

/// `draw_blocks` is at the structure's block at `local`.
pub(super) fn at_block(local: Pos) {
    REACHING.with(|r| r.borrow_mut().at = local);
}

/// `draw_blocks` is done: what draws next has its interfaces at rest.
pub(super) fn end_reach() {
    REACHING.with(|r| *r.borrow_mut() = Reaching::default());
}

/// Where a structure is at a game time, for a controller.
#[derive(Clone, Copy)]
pub enum Pose<'a> {
    /// A structure that slides: the world position of the anchor cell's minimum corner at game time `t`.
    Translating { origin: &'a dyn Fn(f64) -> [f64; 3] },
    /// A structure that turns right-handed about the axis through the anchor cell's centre by
    /// `angle(t)` degrees.
    Turning { anchor: Pos, axis: Axis, angle: &'a dyn Fn(f64) -> f64 },
    /// A structure on a minecart (`OrientedContraptionEntity`): the world position of the anchor cell's
    /// minimum corner at `t`, turned about Y through the anchor cell's centre by `angle(t)` degrees
    /// (`initialYaw - yaw`).
    Oriented { origin: &'a dyn Fn(f64) -> [f64; 3], angle: &'a dyn Fn(f64) -> f64 },
    /// A train's carriage where it is this tick, whatever the time asked for.
    Carriage(&'a StructurePose),
    /// What hangs from the structure's bearing at `bearing` (`rules::stabilized`): it goes with that and doesn't turn.
    Hung { parent: &'a Pose<'a>, bearing: Pos },
}

impl Pose<'_> {
    /// The pose of the block at `local`: the structure's own, or that of what hangs on it.
    pub(crate) fn of(&self, hung: &[Hung], local: Pos) -> Pose<'_> {
        match stabilized::index_of(hung, local) {
            Some(part) => Pose::Hung { parent: self, bearing: hung[part].bearing },
            None => *self,
        }
    }

    /// The world position of the centre of the structure's block at `local` (relative to the anchor).
    pub(crate) fn centre(&self, t: f64, local: Pos) -> [f64; 3] {
        let l = local.map(f64::from);
        match self {
            Pose::Translating { origin } => {
                let o = origin(t);
                [o[0] + l[0] + 0.5, o[1] + l[1] + 0.5, o[2] + l[2] + 0.5]
            }
            Pose::Turning { anchor, axis, angle } => {
                let turned = rules::rotate_vec(l, *axis, angle(t));
                let a = rules::centre(*anchor);
                [a[0] + turned[0], a[1] + turned[1], a[2] + turned[2]]
            }
            Pose::Oriented { origin, angle } => {
                let turned = rules::rotate_vec(l, Axis::Y, angle(t));
                let o = origin(t);
                [o[0] + 0.5 + turned[0], o[1] + 0.5 + turned[1], o[2] + 0.5 + turned[2]]
            }
            Pose::Carriage(at) => at.to_global_vector(l.map(|c| c + 0.5), 1.0, false),
            Pose::Hung { parent, bearing } => {
                let at = parent.centre(t, *bearing);
                [0, 1, 2].map(|i| at[i] + f64::from(local[i] - bearing[i]))
            }
        }
    }

    /// How a vector fixed in the structure is turned at `t`.
    pub(crate) fn rotate(&self, t: f64, v: [f64; 3]) -> [f64; 3] {
        match self {
            Pose::Translating { .. } | Pose::Hung { .. } => v,
            Pose::Turning { axis, angle, .. } => rules::rotate_vec(v, *axis, angle(t)),
            Pose::Oriented { angle, .. } => rules::rotate_vec(v, Axis::Y, angle(t)),
            Pose::Carriage(at) => at.apply_rotation(v, 1.0),
        }
    }

    /// The other way: a world vector in the structure's own frame (`reverseRotation`), for the
    /// actors (`actor.rs`).
    pub(crate) fn unrotate(&self, t: f64, v: [f64; 3]) -> [f64; 3] {
        match self {
            Pose::Translating { .. } | Pose::Hung { .. } => v,
            Pose::Turning { axis, angle, .. } => rules::rotate_vec(v, *axis, -angle(t)),
            Pose::Oriented { angle, .. } => rules::rotate_vec(v, Axis::Y, -angle(t)),
            Pose::Carriage(at) => at.reverse_rotation(v, 1.0),
        }
    }
}

// --- each moving interface's memory -----------------------------------------------------------------------------

struct Memory {
    actor: Actor,
    /// The grid cell the probe was in last (`shouldActorTrigger`).
    cell: Option<Pos>,
    /// How far apart the two of the last link are.
    distance: f32,
    /// Where the probe was last.
    position: Option<[f64; 3]>,
    /// On a carriage that is too fast to link.
    passing: bool,
    seen: i64,
}

type Key = (String, Pos, Pos);

static ACTORS: Mutex<Option<HashMap<Key, Memory>>> = Mutex::new(None);

fn with_actors<R>(f: impl FnOnce(&mut HashMap<Key, Memory>) -> R) -> R {
    let mut guard = ACTORS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(guard.get_or_insert_with(HashMap::new))
}

/// How long a moving interface nobody ticked stays in the table.
const STALE: i64 = 400;

/// `getStationaryInterfaceAt` as the rules want it: the interface of `block` at `pos`.
fn stationary_at(host: &dyn Host, pos: Pos, block: &str) -> Option<Stationary> {
    if host.block(pos) != block {
        return None;
    }
    let facing = host.block_property(pos, "facing").as_deref().and_then(Dir::from_name)?;
    let powered = stationary::peek(host.dimension(), pos).is_some_and(|link| link.powered);
    Some(Stationary { facing, powered })
}

fn floor(v: [f64; 3]) -> Pos {
    v.map(|c| c.floor() as i32)
}

/// One tick of every interface on the structure of the controller at `controller`, `now` being
/// the game time. Answers whether the structure is to be held still.
pub fn tick(host: &mut dyn Host, controller: Pos, moving: &Moving, pose: &Pose<'_>, now: i64) -> bool {
    tick_each(host, controller, moving, pose, now, None)
}

/// [`tick`] for a train's carriage, known by `key`, `speed` being its train's: nothing holds it still.
pub fn tick_on_carriage(host: &mut dyn Host, key: Pos, moving: &Moving, pose: &Pose<'_>, now: i64, speed: f64) {
    tick_each(host, key, moving, pose, now, Some(speed));
}

fn tick_each(
    host: &mut dyn Host,
    controller: Pos,
    moving: &Moving,
    pose: &Pose<'_>,
    now: i64,
    train_speed: Option<f64>,
) -> bool {
    let dimension = host.dimension();
    let mut any = false;
    let mut stalled = false;
    for block in &moving.blocks {
        if !stationary::is_ours(&block.state.name) {
            continue;
        }
        any = true;
        let Some(facing) = block.state.dir("facing") else { continue };
        stalled |= tick_one(host, dimension, controller, &pose.of(&moving.hung, block.local), now, block.local, &block.state, facing, train_speed);
    }
    if any && now.rem_euclid(200) == 0 {
        with_actors(|actors| actors.retain(|_, memory| now - memory.seen < STALE));
    }
    stalled
}

#[allow(clippy::too_many_arguments)]
fn tick_one(
    host: &mut dyn Host,
    dimension: &'static str,
    controller: Pos,
    pose: &Pose<'_>,
    now: i64,
    local: Pos,
    state: &State,
    facing: Dir,
    train_speed: Option<f64>,
) -> bool {
    let t = now as f64;
    // `actorPosition`: the block's centre plus the active area (1.85 along its facing), turned.
    let normal = facing.normal().map(f64::from);
    let reach = normal.map(|c| c * rules::ACTIVE_AREA);
    let probe_at = |time: f64| {
        let centre = pose.centre(time, local);
        let offset = pose.rotate(time, reach);
        [centre[0] + offset[0], centre[1] + offset[1], centre[2] + offset[2]]
    };
    let position = probe_at(t);
    let ahead = probe_at(t + 1.0);
    let motion = [ahead[0] - position[0], ahead[1] - position[1], ahead[2] - position[2]];
    let current = rules::current_facing(pose.rotate(t, normal));

    let key: Key = (dimension.to_owned(), controller, local);
    let mut memory = with_actors(|actors| actors.remove(&key)).unwrap_or(Memory {
        actor: Actor::default(),
        cell: None,
        distance: 0.0,
        position: None,
        passing: false,
        seen: now,
    });
    memory.seen = now;
    let moved = memory.position.replace(position).is_some_and(|before| before != position);
    // The Contraption Controls switched it off: it lets go (`onDisabledByControls`).
    if super::actor::is_off(dimension, controller, &state.name) {
        memory.actor.reset();
        with_actors(|actors| actors.insert(key, memory));
        return false;
    }
    memory.passing = moved && train_speed.is_some_and(rules::passes_by);

    // `visitNewPosition`: a new grid cell is a new look for a stationary interface.
    let cell = floor(position);
    if memory.cell != Some(cell) {
        memory.cell = Some(cell);
        if !memory.actor.stall && !memory.passing {
            let found = current.and_then(|face| {
                let host_ref: &dyn Host = &*host;
                rules::find_interface(cell, face, &|pos| stationary_at(host_ref, pos, &state.name))
            });
            memory.actor.visit(found);
            if let (Some(found), Some(face)) = (found, current) {
                // `findInterface`: link, reaching `distance` out.
                let distance = rules::link_distance(found, position, face);
                let link = stationary::with_link(dimension, found, now, |link| {
                    link.start(controller, distance);
                    *link
                });
                memory.distance = link.distance;
                stationary::publish(host, found, &link, now);
            }
        }
    }

    if memory.passing {
        with_actors(|actors| actors.insert(key, memory));
        return false;
    }
    let actor = &mut memory.actor;
    let Some(working) = actor.working else {
        if actor.stall {
            actor.reset();
        }
        let stall = actor.stall;
        with_actors(|actors| actors.insert(key, memory));
        return stall;
    };
    if train_speed.is_none() {
        actor.arrive(position, motion, rules::centre(working));
    }
    let Some(face) = current else {
        actor.reset();
        with_actors(|actors| actors.insert(key, memory));
        return false;
    };
    let here = stationary_at(&*host, working, &state.name);
    if !rules::links_with(here, face) {
        actor.reset();
        with_actors(|actors| actors.insert(key, memory));
        return false;
    }
    // `startTransferringTo` again when the link let go, then `keepAlive = 2` and the timer.
    let (link, started) = stationary::with_link(dimension, working, now, |link| {
        let started = link.controller.is_none() && link.start(controller, link.distance);
        link.keep_alive = KEEP_ALIVE;
        (*link, started)
    });
    if started {
        stationary::publish(host, working, &link, now);
    }
    actor.release(link.timer);
    let stall = actor.stall;
    with_actors(|actors| actors.insert(key, memory));
    let _ = TIMEOUT;
    stall
}

/// What a controller's `block_entity_submit` leaves out of a structure block that is an interface:
/// its middle and top, as far out as [`set_reach`] says (Create's renderer draws them as the block's own
/// parts in the structure).
pub fn draw_moving(host: &dyn Host, draw: &mut BlockEntityDraw, state: &State) {
    if !stationary::is_ours(&state.name) {
        return;
    }
    if let Some(facing) = state.dir("facing") {
        let (lit, out) = REACHING.with(|r| {
            let r = r.borrow();
            r.of.iter().find(|(local, _)| *local == r.at).map_or((true, 0.0), |(_, distance)| {
                (rules::reach_settled(*distance, r.ticks), rules::reach(*distance, r.out, r.ticks))
            })
        });
        stationary::draw_parts(host, draw, &state.name, facing, lit, out);
    }
}
