//! The client half: reporting each structure from the client's copy of its controller, and
//! colliding the local player with them (`ContraptionCollider.collideEntities` for
//! `PlayerType.CLIENT`, with `saveClientPlayerFromClipping`).
//!
//! The client moves its own player and the server doesn't predict it, so the player has to be
//! collided here. [`player_tick_post`] runs right after the local player's tick (Create does it at the
//! end of the level tick, after the player has moved and reported its move), and tells the server when
//! the player stands on a structure (`ClientMotionPacket`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use create_kinetics::Pos;
use create_kinetics::rules::collider::{
    ColliderFrame, Colliders, EntityBody, PlayerType, StructurePose, broad_phase, collide_entity,
    save_client_player_from_clipping,
};
use create_kinetics::rules::client_motion::{ClientMotion, RiddenFall, kept_footing};
use create_kinetics::rules::collider_obb::{Aabb, CollisionList};
use create_kinetics::rules::contraption::State;
use create_kinetics::rules::run_over;
use create_kinetics::rules::stabilized;
use create_kinetics::rules::solid::{
    Colliding, SetDownNews, Snap, disassembly_pose, disassembly_snap, moved_by_snap, ray_boxes,
};
use mod_api::{BlockEntityClientTickEvent, ClientHost, Compound, PlayerRef, Tag};

use super::registry::{self, Entry, Side};
use super::{Sample, build_solid, shapes, world_collide};
use crate::compat::Adapter;
use crate::machines::contraption::{self as engine, Moving};
use crate::util;

/// A controller's client tick: report where its structure is (at the game time the client draws
/// it) so the local player can be collided with it.
pub fn observe(host: &mut dyn ClientHost, event: &BlockEntityClientTickEvent<'_>) {
    let entity = event.entity;
    let id = entity.id();
    if !super::is_controller(id) {
        return;
    }
    for (at, key) in super::structures_of(id, &entity.nbt, event.pos) {
        observe_one(host, event, at, key);
    }
}

/// [`observe`] for the structure the engine knows by `at`, kept here under `key`.
fn observe_one(host: &mut dyn ClientHost, event: &BlockEntityClientTickEvent<'_>, at: Pos, key: Pos) {
    let (entity, pos) = (event.entity, event.pos);
    let id = entity.id();
    let dimension = host.dimension();
    let nbt = &entity.nbt;
    if !util::boolean(nbt, "Running") {
        // The structure was set down (the entry is there only if it ran): the packet
        // `ContraptionDisassemblyPacket` makes the client run `moveCollidedEntitiesOnDisassembly`.
        if let Some(last) = registry::take(Side::Client, dimension, at) {
            set_down(dimension, at, &last, super::lands_unturned(id), registry::client_now());
        }
        return;
    }
    let Some(contraption) = contraption_of(nbt, at) else {
        registry::forget(Side::Client, dimension, key);
        return;
    };
    let Some(anchor) = anchor_of(contraption) else { return };
    let Some(time) = host.level(dimension).and_then(|level| level.game_time(&*host)) else { return };
    let now = registry::client_now();
    let light = super::light_copy(id, nbt);
    let sample = {
        let adapter = Adapter::Client(&*host);
        super::sample_of(&adapter, pos, at, &light, anchor, time as f64, Side::Client)
    };
    let Some(sample) = sample else {
        registry::forget(Side::Client, dimension, key);
        return;
    };
    let sample = registry::get(Side::Client, dimension, key).map_or(sample, |last| sample.following(id, &last.sample, now - last.seen));
    // The structure is read again when the block entity's data changed (the client keeps a
    // revision for each copy; an update tag that brings nothing new keeps it).
    let revision = entity.revision();
    let token = revision.identity().wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ revision.changes();
    let solids = match registry::token(Side::Client, dimension, key) {
        Some((known, solids)) if known == token => solids,
        _ => {
            let Some(moving) = Moving::from_nbt(contraption) else { return };
            let shapes = palette_shapes(contraption, "Shape");
            remember_blocks(dimension, key, id == "create:elevator_pulley", &moving, &palette_shapes(contraption, "Outline"));
            let turn_axis = match sample {
                Sample::Turn { axis, .. } => Some(axis),
                Sample::Slide { .. } => None,
                // `expandBoundsAroundAxis(Axis.Y)` of an assembled carriage.
                Sample::Oriented { .. } => Some(create_kinetics::Axis::Y),
            };
            build_solid(&moving, turn_axis, &|state: &State| match shapes.get(&shapes::text(state)) {
                Some(boxes) => boxes.clone(),
                None => shapes::boxes_of(state),
            })
        }
    };
    registry::put(Side::Client, dimension, key, Entry { controller: at, solid: solids.whole, anchor, sample, seen: now, token, parts: solids.parts, part: None });
    *DIMENSION.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = dimension.to_owned();
}

/// The dimension the client's structures are in.
static DIMENSION: Mutex<String> = Mutex::new(String::new());

/// A structure that isn't a block entity (a cart's) reports the dimension it is in.
pub(crate) fn note_dimension(dimension: &str) {
    let mut guard = DIMENSION.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if *guard != dimension {
        *guard = dimension.to_owned();
    }
}

fn contraption_of(nbt: &Compound, at: Pos) -> Option<&Compound> {
    match util::get(nbt, engine::saved_as(at).1)? {
        Tag::Compound(c) if !c.is_empty() => Some(c),
        _ => None,
    }
}

fn anchor_of(contraption: &Compound) -> Option<Pos> {
    match util::get(contraption, "Anchor")? {
        Tag::IntArray(v) => <Pos>::try_from(v.as_slice()).ok(),
        _ => None,
    }
}

/// What a click's ray meets of a structure, by its dimension and controller: each block's name and
/// outline (`Contraption.getBlocks()` and `BlockState.getShape`, as the update tag carries them).
type ClickBlocks = Arc<Vec<(Pos, String, Arc<[Aabb]>)>>;

static CLICK_BLOCKS: Mutex<Option<HashMap<(String, Pos), (bool, ClickBlocks)>>> = Mutex::new(None);

/// What a click meets of a structure on a cart, whose data arrives on its carrier and not in a controller's update tag.
pub(crate) fn note_clickable(dimension: &str, key: Pos, moving: &Moving, contraption: &Compound) {
    remember_blocks(dimension, key, false, moving, &palette_shapes(contraption, "Outline"));
}

/// The structure's under its `controller`, and those of what hangs on it each under its own key.
fn remember_blocks(dimension: &str, controller: Pos, elevator: bool, moving: &Moving, outlines: &HashMap<String, Arc<[Aabb]>>) {
    let mut of: Vec<Vec<_>> = vec![Vec::new(); moving.hung.len() + 1];
    let blocks = moving
        .blocks
        .iter()
        .map(|block| {
            let boxes = match outlines.get(&shapes::text(&block.state)) {
                Some(boxes) => boxes.clone(),
                // The server hadn't asked yet: the collision boxes, or a cube.
                None => {
                    let collision = shapes::boxes_of(&block.state);
                    if collision.is_empty() && !block.state.is_air() {
                        Arc::from(vec![Aabb::new([0.0; 3], [1.0; 3])])
                    } else {
                        collision
                    }
                }
            };
            (block.local, block.state.name.clone(), boxes)
        });
    for (block, hung) in blocks.zip(moving.hangs()) {
        of[hung.map_or(0, |i| i + 1)].push(block);
    }
    let mut known = CLICK_BLOCKS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let known = known.get_or_insert_with(HashMap::new);
    for (i, blocks) in of.into_iter().enumerate() {
        let key = if i == 0 { controller } else { stabilized::part_key(controller, i - 1) };
        known.insert((dimension.to_owned(), key), (elevator, Arc::new(blocks)));
    }
}

/// The block of a structure a client ray met.
#[derive(Clone, Debug)]
pub struct ClientHit {
    /// How far from the eye, in blocks.
    pub distance: f64,
    /// What the engine knows the structure by.
    pub controller: Pos,
    pub local: Pos,
    pub name: String,
    /// The structure is an elevator's cabin.
    pub elevator: bool,
}

/// `ContraptionHandlerClient.rayTraceContraption` for every structure of the client: the nearest block the
/// ray from `eye` along `look` meets within `reach` (the player's reach, or the distance to the real block
/// aimed at when that is nearer: `getRayInputs`).
pub fn click_ray(eye: [f64; 3], look: [f64; 3], reach: f64) -> Option<ClientHit> {
    use create_kinetics::rules::contraption_click::{ClickBlock, ray_trace};
    let now = registry::client_now();
    let dimension = DIMENSION.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let target = [0, 1, 2].map(|i| eye[i] + look[i] * reach);
    let mut best: Option<ClientHit> = None;
    for (key, entry) in registry::active(Side::Client, &dimension, now) {
        let bounds = entry.solid.world_bounds(&entry.pose(now));
        if (0..3).any(|i| eye[i].max(target[i]) + 1.0 < bounds.min[i] || eye[i].min(target[i]) - 1.0 > bounds.max[i]) {
            continue;
        }
        let Some((elevator, blocks)) = CLICK_BLOCKS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(|map| map.get(&(dimension.clone(), key)).cloned())
        else {
            continue;
        };
        let pose = entry.pose(now);
        let from = pose.to_local_vector(eye, 1.0, false);
        let to = pose.to_local_vector(target, 1.0, false);
        let clicks = blocks.iter().map(|(local, _, boxes)| ClickBlock { local: *local, boxes });
        let Some(hit) = ray_trace(clicks, from, to) else { continue };
        let world = pose.to_global_vector(hit.point, 1.0, false);
        let distance = (0..3).map(|i| (eye[i] - world[i]).powi(2)).sum::<f64>().sqrt();
        if best.as_ref().is_none_or(|b| distance < b.distance) {
            let name = blocks.iter().find(|(local, ..)| *local == hit.local).map(|(_, n, _)| n.clone()).unwrap_or_default();
            best = Some(ClientHit { distance, controller: entry.controller, local: hit.local, name, elevator });
        }
    }
    best
}

/// The palette's `key` shape (`Shape` or `Outline`) of each entry of the structure, by the state's text.
pub(crate) fn palette_shapes(contraption: &Compound, key: &str) -> HashMap<String, Arc<[Aabb]>> {
    let mut out = HashMap::new();
    let Some(Tag::Compound(blocks)) = util::get(contraption, "Blocks") else { return out };
    let Some(Tag::List(palette)) = util::get(blocks, "Palette") else { return out };
    for entry in palette {
        let Tag::Compound(entry) = entry else { continue };
        let Some(Tag::String(name)) = util::get(entry, "Name") else { continue };
        let Some(shape) = util::get(entry, key).and_then(shapes::from_tag) else { continue };
        let mut state = State::new(&name.to_string_lossy());
        if let Some(Tag::Compound(props)) = util::get(entry, "Properties") {
            for (key, value) in props {
                if let Tag::String(value) = value {
                    state.props.push((key.to_string_lossy(), value.to_string_lossy()));
                }
            }
        }
        out.insert(shapes::text(&state), Arc::from(shape));
    }
    out
}

// --- the local player -------------------------------------------------------------------------------

/// The local player as the pass takes it: plain numbers, changed in place.
struct LocalPlayer {
    position: [f64; 3],
    velocity: [f64; 3],
    width: f64,
    height: f64,
    /// `Entity.maxUpStep` (the step height attribute).
    max_up_step: f32,
    on_ground: bool,
    /// Set by the pass: a structure is under the player's feet (`registerColliding`, which also ends its fall).
    standing: bool,
    /// `isPassenger()`: Create's rescue leaves a rider alone, and a rider isn't collided.
    passenger: bool,
    /// Creative or spectator: a train doesn't hurt it.
    spared: bool,
    /// Set by the pass: the damage a carriage did.
    hurt: Option<i32>,
}

/// `ContraptionCollider.safetyLock`: the structure the player stood on (dimension, controller) and
/// how far above its position the player was (`entity.getY() - contraptionEntity.getY()`).
static LOCK: Mutex<Option<(String, Pos, f64)>> = Mutex::new(None);
/// `packetCooldown`: the rescue counts it down only in multiplayer, for the packet we don't send.
static COOLDOWN: Mutex<i32> = Mutex::new(0);

/// The message the server reads in [`super::server::client_motion`].
pub(crate) const MOTION_CHANNEL: &str = "create_rs:client_motion";

/// The message the server reads in [`super::server::client_hit`].
pub(crate) const RUN_OVER_CHANNEL: &str = "create_rs:run_over";

/// The local player's ride as its ticks go by.
#[derive(Default)]
struct Ride {
    /// The last message said the player stands on a structure.
    told: bool,
    fall: RiddenFall,
    /// The local player's entity id and height before its move, while its tick runs. In single player the server's
    /// copy of the player has the same id in the same process, but falls on another thread or outside this tick.
    ticking: Option<(u32, f64)>,
    /// The vertical speed the last tick left the player with, when it stood on a structure.
    left: Option<f64>,
}

thread_local! {
    static RIDE: RefCell<Ride> = RefCell::default();
}

fn ride<R>(f: impl FnOnce(&mut Ride) -> R) -> R {
    RIDE.with(|ride| f(&mut ride.borrow_mut()))
}

/// `player_tick_pre` on the client: the local player's tick begins.
pub fn player_tick_pre(host: &mut dyn ClientHost, player: PlayerRef) {
    if host.local_player() != Some(player) {
        return;
    }
    let entity = player.entity();
    let y = entity.position(&*host).map(|p| p[1]);
    let left = ride(|ride| {
        ride.ticking = y.map(|y| (entity.id(), y));
        ride.left.take()
    });
    if let Some(left) = left
        && let Some([x, y, z]) = entity.velocity(&*host)
        && let Some(y) = kept_footing(left, y)
    {
        host.set_local_player_velocity([x, y, z]);
    }
}

/// `living_fall` in the local player's own tick: the part of the distance that was a ride is no fall.
pub fn living_fall(event: &mut mod_api::LivingFallEvent<'_>) {
    ride(|ride| {
        if ride.ticking.is_some_and(|(id, _)| id == event.entity) {
            event.distance = ride.fall.fallen(event.distance);
        }
    });
}

/// `player_tick_post` on the client: the local player moved by itself and reported it. Now the structures move it.
pub fn player_tick_post(host: &mut dyn ClientHost, player: PlayerRef) {
    if host.local_player() != Some(player) {
        return;
    }
    // The carts have ticked by now, the player's pass takes them where this tick left them.
    crate::machines::minecart_view::client_tick(&*host);
    let before = ride(|ride| ride.ticking).map(|(_, y)| y);
    let standing = collide(host, player, before).unwrap_or(false);
    let left = if standing { player.entity().velocity(&*host).map(|v| v[1]) } else { None };
    ride(|ride| {
        ride.ticking = None;
        ride.left = left;
    });
    // Said each tick it stands, and once when it no longer does.
    let told = ride(|ride| std::mem::replace(&mut ride.told, standing));
    if !standing && !told {
        return;
    }
    let message = match player.entity().position(&*host) {
        Some(at) if standing => {
            let motion = player.entity().velocity(&*host).unwrap_or([0.0; 3]);
            ClientMotion::standing(at[1], motion[1])
        }
        _ => ClientMotion::Left,
    };
    // A server that doesn't take it (one without the mod) has no structures either.
    let _ = Adapter::ClientMut(host).net_to_server(MOTION_CHANNEL, &message.encode());
}

/// Runs the pass and moves the player by what it asks. `before` is the player's height before its own move. Whether it
/// stands on a structure; `None` when there is nothing to do.
fn collide(host: &mut dyn ClientHost, player: PlayerRef, before: Option<f64>) -> Option<bool> {
    let set_down = !SET_DOWNS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_empty();
    if !registry::client_any() && !set_down && ride(|ride| ride.fall.is_empty()) {
        return None;
    }
    if player.is_spectator(&*host)? {
        return None;
    }
    let entity = player.entity();
    let position = entity.position(&*host)?;
    let velocity = entity.velocity(&*host)?;
    let [min, max] = entity.bounding_box(&*host)?;
    // The player's `onGround` can't be read on a client; its own move has just left it as this flag.
    let on_ground = player.collision_flags(&*host)?.below;
    let mut view = LocalPlayer {
        position,
        velocity,
        width: max[0] - min[0],
        height: max[1] - min[1],
        max_up_step: 0.6,
        on_ground,
        standing: false,
        passenger: entity.vehicle(&*host).is_some(),
        spared: player.is_creative(&*host).unwrap_or(false),
        hurt: None,
    };
    let changed = {
        let reader: &dyn mod_api::Host = &*host;
        let level = reader.level(reader.dimension())?;
        let time = level.game_time(reader)?;
        local_player_pass(&mut view, registry::client_now(), time, &mut |motion, bb| world_collide(reader, level, motion, bb))
    };
    if let Some(damage) = view.hurt {
        let _ = Adapter::ClientMut(&mut *host).net_to_server(RUN_OVER_CHANNEL, &run_over::encode(damage));
    }
    let mut landed = on_ground;
    let mut dropped = before.map_or(0.0, |before| position[1] - before);
    if changed {
        let delta = [0, 1, 2].map(|i| view.position[i] - position[i]);
        if delta != [0.0; 3] {
            // `setPos`, as near as the API has it: a move that stops at blocks. The pass already kept the way clear of
            // them. Off the ground first, or the move would step up and hold a sneaking player back from an edge.
            host.set_local_player_on_ground(false);
            let moved = host.move_local_player_by(delta);
            if let Ok(Some(moved)) = moved {
                dropped = dropped.min(0.0) + moved[1].min(0.0);
                landed |= player.collision_flags(&*host).is_some_and(|flags| flags.below);
            }
        }
        // The move wrote both.
        host.set_local_player_velocity(view.velocity);
        host.set_local_player_on_ground(view.on_ground);
    }
    ride(|ride| ride.fall.tick(dropped, landed, view.standing));
    Some(view.standing)
}

/// `Entity.collideBoundingBox` against the world's blocks.
type WorldCollide<'a> = dyn FnMut([f64; 3], &Aabb) -> [f64; 3] + 'a;

/// `collideEntities` for the local player over every structure of the client, in Create's order,
/// then `saveClientPlayerFromClipping` on the one the lock is on. Whether the player changed.
fn local_player_pass(player: &mut LocalPlayer, now: i64, time: i64, world: &mut WorldCollide<'_>) -> bool {
    follow_carriages(now, time);
    // A structure set down since the last tick first: the shift the blocks' snap asks of the player.
    let shifted = apply_set_downs(player, now, world);
    collide_local_player(player, now, world) || shifted
}

/// A carriage's anchor block moves every few blocks it runs, and for a few ticks a client has neither the old one nor
/// the new: the carriage goes on by its pose news.
fn follow_carriages(now: i64, time: i64) {
    let dimension = DIMENSION.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    for key in registry::unreported(&dimension, now) {
        let Some(mut entry) = registry::get(Side::Client, &dimension, key) else { continue };
        let Sample::Oriented { initial_yaw, .. } = entry.sample else { continue };
        let Some(sample) = crate::machines::train_draw::sample_without_anchor(key, initial_yaw, time as f64) else { continue };
        entry.sample = sample.after(&entry.sample, now - entry.seen);
        entry.seen = now;
        registry::put(Side::Client, &dimension, key, entry);
    }
}

/// `AbstractContraptionEntity.collidingEntities` for the local player, the only entity the client
/// moves: the game time it was last registered by each structure (dimension, controller).
static COLLIDING: Mutex<Option<HashMap<(String, Pos), Colliding<()>>>> = Mutex::new(None);

/// A structure the local player stood on, set down: the pose it was last in and the transform of its blocks.
struct SetDown {
    pose: StructurePose,
    snap: Snap,
    /// The structure as it stood, holding the player up until its blocks are there, and until when at most: the message
    /// can be ahead of the blocks. `None` for a controller, whose own block came with them.
    held: Option<(Pos, Entry, i64)>,
}

/// Ticks a structure set down holds the player up while its blocks haven't come.
const BLOCKS_WAIT: i64 = 10;

static SET_DOWNS: Mutex<Vec<SetDown>> = Mutex::new(Vec::new());

fn colliding() -> std::sync::MutexGuard<'static, Option<HashMap<(String, Pos), Colliding<()>>>> {
    COLLIDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A controller's structure was set down (its client copy stopped running): if the local player
/// stood on it in the last three ticks, remember the shift for [`local_player_pass`] to make once.
/// The server doesn't move players (`PlayerType.SERVER` is skipped), so this is the player's only
/// owner: the game's own teleport of the player never happens, and the shift is not made twice.
/// `unturned`: `solid::lands_unturned`.
fn set_down(dimension: &str, pos: Pos, last: &Entry, unturned: bool, now: i64) {
    let pose = last.pose(last.seen);
    let down = (disassembly_pose(&pose, unturned), disassembly_snap(&pose, unturned));
    remember_set_down(dimension, pos, last, down, now, None);
}

/// Remembers the shift for who stood on the structure known by `key`, or on what hangs on it: `down` is the pose the
/// structure was in and the transform its blocks were set down with, `held` until when its solid stays at most.
fn remember_set_down(dimension: &str, key: Pos, last: &Entry, down: (StructurePose, Snap), now: i64, held: Option<i64>) {
    let (pose, snap) = down;
    let hanging = last.parts.iter().enumerate().map(|(i, part)| {
        let entry = last.hanging(i, part);
        (stabilized::part_key(key, i), entry.pose(entry.seen), stabilized::snap(&snap, part.bearing), entry)
    });
    for (key, pose, snap, entry) in std::iter::once((key, pose, snap, last.clone())).chain(hanging) {
        if stood_on(dimension, key, now) {
            let done = SetDown { pose, snap, held: held.map(|until| (key, entry, until)) };
            SET_DOWNS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(done);
        }
    }
}

/// Whether the local player stood on the structure in the last three ticks. Asked once: the structure is gone.
fn stood_on(dimension: &str, pos: Pos, now: i64) -> bool {
    let set = colliding().as_mut().and_then(|map| map.remove(&(dimension.to_owned(), pos)));
    set.is_some_and(|set| !set.alive(now).is_empty())
}

/// `ContraptionDisassemblyPacket`: a cart's or a carriage's structure was set down, with the transform of its blocks.
pub fn set_down_news(host: &dyn ClientHost, data: &[u8]) {
    let Some(news) = SetDownNews::decode(data) else { return };
    let dimension = host.dimension();
    let now = registry::client_now();
    let Some(last) = registry::take(Side::Client, dimension, news.structure) else { return };
    let down = (last.pose(last.seen), news.snap());
    remember_set_down(dimension, news.structure, &last, down, now, Some(now + BLOCKS_WAIT));
}

/// `entity.setPos(transformed.x, transformed.y + 1 / 16f, transformed.z)` for each structure set down.
/// One whose blocks haven't come waits for them.
fn apply_set_downs(player: &mut LocalPlayer, now: i64, world: &mut WorldCollide<'_>) -> bool {
    let mut downs = SET_DOWNS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut shifted = false;
    downs.retain(|done| {
        let to = moved_by_snap(&done.pose, &done.snap, player.position);
        if let Some((_, _, until)) = &done.held
            && now < *until
        {
            // A block under the place the player is to stand.
            let feet = EntityBody::new(to, player.width, player.height).bounding_box;
            if world([0.0, -FOOTING, 0.0], &feet)[1] <= -FOOTING {
                return true;
            }
        }
        player.position = to;
        shifted = true;
        false
    });
    shifted
}

/// How far under the player's new place its blocks are looked for: the sixteenth it is put above them, and a little.
const FOOTING: f64 = 0.25;

/// How far (blocks) a structure may move under who stands on it in one pass. A cart goes 0.4 a tick.
const STRIDE: f64 = 0.4;

/// The collider looks for a structure where it is now under a player who is still where it was: one that went more than
/// their footing in a tick (a fast train's end, a cart that catches up after the server was late) is gone from under
/// them. So who stood on it is taken along first, as far as blocks let them, but for the last [`STRIDE`]; the pose
/// left to collide with is one that moved only that.
fn take_along(body: &mut EntityBody, entry: &Entry, now: i64, world: &mut WorldCollide<'_>) -> StructurePose {
    let pose = entry.pose(now);
    let length = |v: [f64; 3]| v.iter().map(|c| c * c).sum::<f64>().sqrt();
    let way = length(pose.contact_point_motion(body.position));
    if way <= STRIDE || way > super::JUMP {
        return pose;
    }
    let (first, last) = entry.sample.split(1.0 - STRIDE / way);
    let at = |sample| Entry { sample, ..entry.clone() }.pose(now);
    let step = at(first).contact_point_motion(body.position);
    let step = world(step, &body.bounding_box);
    body.set_pos([0, 1, 2].map(|i| body.position[i] + step[i]));
    at(last)
}

fn collide_local_player(player: &mut LocalPlayer, now: i64, world: &mut WorldCollide<'_>) -> bool {
    if player.passenger {
        return false;
    }
    let dimension = DIMENSION.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let mut entries = registry::active(Side::Client, &dimension, now);
    entries.extend(
        SET_DOWNS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter_map(|done| done.held.as_ref().map(|(pos, entry, _)| (*pos, entry.clone()))),
    );
    if entries.is_empty() {
        return false;
    }
    let mut body = EntityBody::new(player.position, player.width, player.height);
    body.player_type = PlayerType::Client;
    body.motion = player.velocity;
    body.max_up_step = player.max_up_step;
    body.on_ground = player.on_ground;
    let start = body;
    let mut scratch = CollisionList::new();
    let mut lock = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (pos, entry) in &entries {
        if entry.solid.is_empty() {
            continue;
        }
        let stood = colliding()
            .as_ref()
            .and_then(|map| map.get(&(dimension.clone(), *pos)))
            .is_some_and(|set| !set.alive(now).is_empty());
        let pose = if stood { take_along(&mut body, entry, now, world) } else { entry.pose(now) };
        let frame = ColliderFrame::new(&pose);
        // The rescue first, for the structure the player last stood on.
        if let Some((lock_dimension, lock_pos, offset)) = lock.clone()
            && lock_dimension == dimension
            && lock_pos == *pos
        {
            let mut cooldown = COOLDOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut ray = |from: [f64; 3], to: [f64; 3]| {
                ray_boxes(&entry.solid.list, pose.to_local_vector(from, 1.0, false), pose.to_local_vector(to, 1.0, false))
            };
            let decision = save_client_player_from_clipping(
                &pose,
                frame.contraption_motion,
                &body.bounding_box,
                body.position,
                body.motion,
                body.max_up_step,
                player.passenger,
                offset,
                false,
                &mut cooldown,
                &mut ray,
            );
            if let Some(y) = decision.new_y {
                body.set_pos([body.position[0], y, body.position[2]]);
            }
            if decision.clear_lock {
                *lock = None;
            }
        }
        if !broad_phase(&entry.solid.world_bounds(&pose), &body.bounding_box) {
            continue;
        }
        body.run_over = (crate::machines::trains::is_carriage_key(*pos) && !stood)
            .then_some(run_over::Victim { monster: false, spared: player.spared });
        let outcome = collide_entity(
            &frame,
            &Colliders::Simplified(&entry.solid.list),
            &mut scratch,
            &|p| entry.solid.props_at(p),
            &mut body,
            world,
        );
        player.hurt = player.hurt.max(outcome.run_over);
        if outcome.registered_colliding {
            player.standing = true;
            // `contraptionEntity.registerColliding(entity)`.
            colliding().get_or_insert_with(HashMap::new).entry((dimension.clone(), *pos)).or_default().register((), now);
        }
        if let Some(offset) = outcome.safety_lock {
            *lock = Some((dimension.clone(), *pos, offset));
        }
    }
    let changed = body.position != start.position
        || body.motion != start.motion
        || body.on_ground != start.on_ground;
    if changed {
        player.position = body.position;
        player.velocity = body.motion;
        player.on_ground = body.on_ground;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use create_kinetics::rules::solid::{Solid, SolidBlock};
    use create_kinetics::rules::trains::carriage_pose::{CarriagePose, Motion, PoseNews};

    /// The tests share the module's statics.
    static ALONE: Mutex<()> = Mutex::new(());

    fn alone(dimension: &str) -> std::sync::MutexGuard<'static, ()> {
        let guard = ALONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        note_dimension(dimension);
        guard
    }

    /// A 7x7 floor whose top is a block above the structure's position.
    fn floor() -> Arc<Solid> {
        let cube = [Aabb::new([0.0; 3], [1.0; 3])];
        let blocks: Vec<SolidBlock<'_>> = (-3..=3)
            .flat_map(|x| (-3..=3).map(move |z| [x, 0, z]))
            .map(|local| SolidBlock { local, name: "minecraft:stone", boxes: &cube })
            .collect();
        Arc::new(Solid::build(&blocks, Some(create_kinetics::Axis::Y)))
    }

    fn player(position: [f64; 3]) -> LocalPlayer {
        LocalPlayer { position, velocity: [0.0; 3], width: 0.6, height: 1.8, max_up_step: 0.6, on_ground: true, standing: false, passenger: false, spared: false, hurt: None }
    }

    /// A tick of a player who stands still: gravity's pull, then the pass.
    fn tick(player: &mut LocalPlayer, now: i64, world: &mut WorldCollide<'_>) {
        player.velocity = [0.0, -0.0784, 0.0];
        player.position[1] += player.velocity[1];
        player.standing = false;
        local_player_pass(player, now, now, world);
    }

    fn report(dimension: &str, key: Pos, solid: &Arc<Solid>, sample: Sample, now: i64) {
        let sample = registry::get(Side::Client, dimension, key).map_or(sample, |last| sample.after(&last.sample, now - last.seen));
        registry::put(Side::Client, dimension, key, Entry { controller: key, solid: solid.clone(), anchor: [0; 3], sample, seen: now, token: 0, parts: Arc::default(), part: None });
    }

    fn sample(motion: &Motion, t: f64) -> Sample {
        let (now, prev) = (motion.at(t), motion.at(t - 1.0));
        Sample::Oriented { now: now.position, prev: prev.position, initial_yaw: 0.0, yaw: now.yaw, prev_yaw: prev.yaw, pitch: 0.0, prev_pitch: 0.0 }
    }

    #[test]
    fn a_player_stays_at_their_place_on_a_carriage_through_a_curve() {
        let dimension = "test:curve";
        let _alone = alone(dimension);
        let (key, solid) = ([1, 2, 3], floor());
        // Sets off, takes a quarter turn at 0.6 blocks a tick, brakes and stops.
        let mut at = CarriagePose { position: [0.0, 64.0, 0.0], yaw: 0.0, pitch: 0.0 };
        let mut rider = player([1.5, 65.0, 0.5]);
        let mut motion = Motion::new(&at, &at, 0);
        let mut on_the_way = std::collections::VecDeque::new();
        let mut place = None;
        let (mut last, mut last_step) = (rider.position, [0.0; 2]);
        for now in 1..=160i64 {
            let before = at;
            let speed = 0.6 * (now as f64 / 40.0).min(1.0).min((150 - now).max(0) as f64 / 40.0);
            // Two degrees a tick, eased in and out as the second bogey follows the first into the curve.
            at.yaw += 2.0 * (((now - 45) as f32 / 10.0).min((110 - now) as f32 / 10.0)).clamp(0.0, 1.0);
            let way = f64::from(at.yaw).to_radians();
            at.position[0] += speed * way.cos();
            at.position[2] += speed * way.sin();
            // The news reaches the client two ticks late. While the anchor block changes there is only that.
            if now % crate::machines::trains::NEWS_EVERY == 0 {
                on_the_way.push_back(Motion::new(&at, &before, now));
            }
            while on_the_way.front().is_some_and(|m| m.time <= now - 2) {
                motion = on_the_way.pop_front().unwrap();
                crate::machines::train_draw::receive(PoseNews { carriage: key, motion, derailed: false, bogeys: Vec::new() });
            }
            if !(70..74).contains(&now) {
                report(dimension, key, &solid, sample(&motion, now as f64), now);
            }
            tick(&mut rider, now, &mut |motion, _| motion);
            assert!(rider.standing && rider.on_ground, "off at {now}: {:?}", rider.position);
            assert!((rider.position[1] - 65.0).abs() < 0.01, "{now}: {:?}", rider.position);
            // No shaking: a step is much like the one before it.
            let step = [rider.position[0] - last[0], rider.position[2] - last[2]];
            let change = (step[0] - last_step[0]).hypot(step[1] - last_step[1]);
            assert!(change < 0.12, "shakes at {now}: {last_step:?} then {step:?}");
            (last, last_step) = (rider.position, step);
            let pose = registry::get(Side::Client, dimension, key).unwrap().pose(now);
            let local = pose.to_local_vector(rider.position, 1.0, false);
            let first = *place.get_or_insert(local);
            assert!((0..3).all(|i| (local[i] - first[i]).abs() < 0.05), "slid at {now}: {local:?} from {first:?}");
        }
        assert!(at.position[0] > 20.0 && at.position[2] > 20.0);
        registry::forget(Side::Client, dimension, key);
    }

    #[test]
    fn a_structure_set_down_holds_the_player_until_its_blocks_are_there() {
        let dimension = "test:set_down";
        let _alone = alone(dimension);
        let (key, solid) = ([4, 5, 6], floor());
        let pose = CarriagePose { position: [0.7, 64.0625, 0.5], yaw: 0.0, pitch: 0.0 };
        let still = Motion::new(&pose, &pose, 0);
        let mut rider = player([1.7, 65.0625, 0.5]);
        for now in 1..=5 {
            report(dimension, key, &solid, sample(&still, now as f64), now);
            tick(&mut rider, now, &mut |motion, _| motion);
        }
        assert!(rider.standing);
        let last = registry::take(Side::Client, dimension, key).unwrap();
        assert!(stood_on(dimension, key, 6));
        let snap = Snap::quarters([0, 64, 0], 0);
        SET_DOWNS.lock().unwrap().push(SetDown { pose: last.pose(last.seen), snap, held: Some((key, last, 6 + BLOCKS_WAIT)) });
        // No blocks yet: the player keeps standing where the structure was.
        for now in 6..=8 {
            tick(&mut rider, now, &mut |motion, _| motion);
            assert!(rider.standing && (rider.position[1] - 65.0625).abs() < 0.01, "{:?}", rider.position);
        }
        // They came: a floor at 65. The player goes with them.
        let mut blocks = |motion: [f64; 3], bb: &Aabb| [motion[0], motion[1].max((65.0 - bb.min[1]).min(0.0)), motion[2]];
        assert!(local_player_pass(&mut rider, 9, 9, &mut blocks));
        assert!(SET_DOWNS.lock().unwrap().is_empty());
        assert!((rider.position[0] - 1.5).abs() < 0.01 && (65.0..65.1).contains(&rider.position[1]), "{:?}", rider.position);
    }

    #[test]
    fn a_cart_that_catches_up_after_a_late_server_keeps_its_player() {
        let dimension = "test:late";
        let _alone = alone(dimension);
        let (key, solid) = ([7, 8, 9], floor());
        // Behind the middle, a block and a half from the floor's end.
        let mut rider = player([-1.5, 65.0, 0.3]);
        let (mut x, mut yaw) = (0.0, 0.0f32);
        let mut place = None;
        // As traced in game: on its way, held for six ticks, then three ticks' way in each tick, turning.
        let steps = [0.4, 0.4, 0.4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.2, 1.2, 1.2, 2.6, 0.4, 0.4];
        for (now, step) in (1..).zip(steps) {
            let (prev, prev_yaw) = (x, yaw);
            x += step;
            yaw += 12.0 * step as f32;
            let sample = Sample::Oriented { now: [x, 64.0, 0.0], prev: [prev, 64.0, 0.0], initial_yaw: 0.0, yaw, prev_yaw, pitch: 0.0, prev_pitch: 0.0 };
            registry::put(Side::Client, dimension, key, Entry { controller: key, solid: solid.clone(), anchor: [0; 3], sample, seen: now, token: 0, parts: Arc::default(), part: None });
            tick(&mut rider, now, &mut |motion, _| motion);
            assert!(rider.standing && (rider.position[1] - 65.0).abs() < 0.01, "off at {now}: {:?}", rider.position);
            let local = registry::get(Side::Client, dimension, key).unwrap().pose(now).to_local_vector(rider.position, 1.0, false);
            let first = *place.get_or_insert(local);
            assert!((0..3).all(|i| (local[i] - first[i]).abs() < 0.05), "slid at {now}: {local:?} from {first:?}");
        }
        registry::forget(Side::Client, dimension, key);
    }

    #[test]
    fn a_player_who_falls_on_a_structure_lands_on_it() {
        let dimension = "test:fall";
        let _alone = alone(dimension);
        let (key, solid) = ([20, 64, 20], floor());
        let mut bad = Vec::new();
        for tenths in 5..130 {
            for (dx, dz) in [(0.0, 0.0), (1.7, 0.4), (3.0, 0.2), (2.4, 2.4), (-2.2, 1.1)] {
                let height = f64::from(tenths) / 10.0;
                let start = 65.0 + height;
                let mut rider = player([20.5 + dx, start, 20.5 + dz]);
                rider.on_ground = false;
                let mut angle = 0.0f32;
                let mut lowest = start;
                for now in 1..=70i64 {
                    let prev = angle;
                    angle += 4.8;
                    let sample = Sample::Turn { axis: create_kinetics::Axis::Y, now: angle, prev };
                    registry::put(Side::Client, dimension, key, Entry { controller: key, solid: solid.clone(), anchor: key, sample, seen: now, token: 0, parts: Arc::default(), part: None });
                    // The player's own move, then gravity and drag, as the game leaves the velocity.
                    let v = rider.velocity;
                    for i in 0..3 {
                        rider.position[i] += v[i];
                    }
                    rider.velocity = [v[0] * 0.91, (v[1] - 0.08) * 0.98, v[2] * 0.91];
                    rider.on_ground = false;
                    rider.standing = false;
                    local_player_pass(&mut rider, now, now, &mut |motion, _| motion);
                    lowest = lowest.min(rider.position[1]);
                }
                if lowest < 64.9 || !rider.standing {
                    bad.push(format!("{height} at {dx},{dz}: lowest {lowest:.3}, ends {:?} standing {}", rider.position, rider.standing));
                }
                registry::forget(Side::Client, dimension, key);
            }
        }
        assert!(bad.is_empty(), "{} bad:\n{}", bad.len(), bad.join("\n"));
    }
}
