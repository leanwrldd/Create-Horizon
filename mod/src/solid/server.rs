//! The server half: reporting each running structure after its controller's tick, and
//! `ContraptionCollider.collideEntities` for every entity but a player at the end of the level tick. A player's own
//! client says when it stands on one ([`client_motion`]).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use create_kinetics::Pos;
use create_kinetics::rules::collider::{StructurePose, ColliderFrame, Colliders, EntityBody, broad_phase_area, can_collide_with, collide_entities};
use create_kinetics::rules::collider_obb::{Aabb, CollisionList};
use create_kinetics::rules::run_over;
use create_kinetics::rules::client_motion::{ClientMotion, REACH, Standing};
use create_kinetics::rules::contraption::Transform;
use create_kinetics::rules::stabilized::{self, Hung};
use create_kinetics::rules::solid::{
    Colliding, SetDownNews, Snap, entity_facts, moved_by_snap,
};
use mod_api::{EntityRef, Host, LevelRef, PlayerRef, ServerHost};

use super::registry::{self, Entry, Side};
use super::{Sample, build_solid, shapes, world_collide};
use crate::compat::{Adapter, ModBlockEntity};
use crate::machines::contraption as engine;
use crate::machines::seat;
use crate::util;

/// The most entities one structure collides in a tick.
const MAX_ENTITIES: usize = 256;

/// A controller's tick has run: report where its structure is, so the level tick can collide
/// entities with it. `entity` is the block entity after its tick.
pub fn observe(host: &mut dyn ServerHost, pos: Pos, entity: &ModBlockEntity) {
    if !super::is_controller(&entity.id) {
        return;
    }
    for (at, key) in super::structures_of(&entity.id, &entity.nbt, pos) {
        observe_one(host, pos, entity, at, key);
    }
}

/// [`observe`] for the structure the engine knows by `at`, kept here under `key`.
fn observe_one(host: &mut dyn ServerHost, pos: Pos, entity: &ModBlockEntity, at: Pos, key: Pos) {
    let dimension = host.dimension();
    if !util::boolean(&entity.nbt, engine::RUNNING) {
        colliding().remove(&(dimension.to_owned(), at));
        return;
    }
    let Some(live) = engine::live(dimension, at, &entity.nbt) else {
        registry::forget(Side::Server, dimension, key);
        return;
    };
    let Some(level) = host.level(dimension) else { return };
    let Some(now) = level.game_time(&*host) else { return };
    let anchor = live.moving.anchor;
    let sample = {
        let adapter = Adapter::Server(&mut *host);
        super::sample_of(&adapter, pos, at, entity, anchor, now as f64, Side::Server)
    };
    let Some(sample) = sample else {
        registry::forget(Side::Server, dimension, key);
        return;
    };
    let sample = registry::get(Side::Server, dimension, key).map_or(sample, |last| sample.following(&entity.id, &last.sample, now - last.seen));
    let turn_axis = match sample {
        Sample::Turn { axis, .. } => Some(axis),
        Sample::Slide { .. } => None,
        // `expandBoundsAroundAxis(Axis.Y)` of an assembled carriage.
        Sample::Oriented { .. } => Some(create_kinetics::Axis::Y),
    };
    let token_of = |version: u64| (Arc::as_ptr(&live) as usize as u64) ^ version.rotate_left(32);
    let mut token = token_of(shapes::version());
    let solids = match registry::token(Side::Server, dimension, key) {
        Some((known, solids)) if known == token => solids,
        _ => {
            // The game's shapes of the structure's states: asked once for each, put in the update
            // tag (a client can't ask), so it is sent again when any was new.
            // The outlines (what a click's ray meets) ride with them, for the client's own ray.
            let filled = shapes::fill(&*host, level, pos, live.moving.blocks.iter().map(|b| &b.state));
            let outlined = shapes::fill_outlines(&*host, level, pos, live.moving.blocks.iter().map(|b| &b.state));
            if filled || outlined {
                host.block_entity_sync(pos);
            }
            token = token_of(shapes::version());
            build_solid(&live.moving, turn_axis, &shapes::boxes_of)
        }
    };
    registry::put(Side::Server, dimension, key, Entry { controller: at, solid: solids.whole, anchor, sample, seen: now, token, parts: solids.parts, part: None });
}

/// `level_tick_post` on the server: every structure of the level, against the entities near it.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dimension = host.dimension();
    let Some(now) = level.game_time(&*host) else { return };
    for (pos, entry) in registry::active(Side::Server, dimension, now) {
        if !entry.solid.is_empty() {
            pass(host, level, dimension, pos, &entry, now);
        }
    }
    // `collidingEntities.entrySet().removeIf(.. incrementAndGet() > 3)`, in each structure's tick.
    let mut map = colliding();
    map.retain(|(d, _), set| {
        if d != dimension {
            return true;
        }
        set.prune(now);
        !set.is_empty()
    });
}

/// `AbstractContraptionEntity.collidingEntities` of each structure of the server (dimension and
/// controller), by entity. Players are never in it: the server doesn't collide them (the client owns
/// the local player's move, `client::local_player_pass`).
static COLLIDING: LazyLock<Mutex<HashMap<(String, Pos), Colliding<EntityRef>>>> = LazyLock::new(Mutex::default);

fn colliding() -> MutexGuard<'static, HashMap<(String, Pos), Colliding<EntityRef>>> {
    COLLIDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `moveCollidedEntitiesOnDisassembly`, as the structure of the controller at `pos` is set down with `transform`: every
/// entity that stood on it in the last three ticks is put where that takes it, a sixteenth up.
///
/// Difference from Create: its server entity has already been moved to the grid cell when this
/// runs (`resetContraptionToOffset`), so a mob there is moved a sixteenth only; the client, whose
/// copy hasn't, applies the whole snap to the player. Here every entity gets the snap, so a mob
/// isn't left in the stone that was just placed.
pub fn controller_set_down(host: &mut dyn crate::compat::Host, pos: Pos, transform: &Transform) {
    let dimension = host.dimension();
    // What was placed is still at hand (`engine::forget_live` comes after).
    if let Some(live) = engine::live(dimension, pos, &crate::compat::Compound::new()) {
        seat::landed(dimension, pos, &|local| stabilized::landed(&live.moving.hung, transform, local));
    }
    let Some(last) = registry::take(Side::Server, dimension, pos) else { return };
    move_by_snaps(host.new_server(), dimension, pos, &last, &last.pose(last.seen), &Snap::of(transform));
}

/// [`move_by_snap`] for a structure set down with `snap`, and for what hangs on it.
fn move_by_snaps(host: &mut dyn ServerHost, dimension: &str, pos: Pos, last: &Entry, pose: &StructurePose, snap: &Snap) {
    move_by_snap(host, dimension, pos, pose, snap);
    for (i, part) in last.parts.iter().enumerate() {
        let pose = last.hanging(i, part).pose(last.seen);
        move_by_snap(host, dimension, stabilized::part_key(pos, i), &pose, &stabilized::snap(snap, part.bearing));
    }
}

fn move_by_snap(host: &mut dyn ServerHost, dimension: &str, pos: Pos, pose: &StructurePose, snap: &Snap) {
    let Some(set) = colliding().remove(&(dimension.to_owned(), pos)) else { return };
    let Some(level) = host.level(dimension) else { return };
    let Some(now) = level.game_time(&*host) else { return };
    for entity in set.alive(now) {
        let Some(at) = entity.position(&*host) else { continue };
        let velocity = entity.velocity(&*host);
        let to = moved_by_snap(pose, snap, at);
        // `entity.teleportTo`: the host's clears the velocity, Create's doesn't.
        entity.teleport_to(host, to, None);
        if let Some(velocity) = velocity {
            entity.set_velocity(host, velocity);
        }
    }
}

// --- a structure whose controller goes with it ------------------------------------------------------

/// The message a client reads in [`super::client::set_down_news`].
pub(crate) const SET_DOWN_CHANNEL: &str = "create_rs:set_down";
/// Ticks a set-down is kept for the players' ticks to send.
const SET_DOWN_LIFE: i64 = 20;
/// How far (blocks) from a set-down a player is told of it.
const SET_DOWN_RANGE: f64 = 128.0;

/// The set-downs of the last ticks, for the players near them to be told of in their own ticks (`server_players` can be
/// empty in single player), and the number of the last one each player was told of.
#[derive(Default)]
struct SetDowns {
    count: u64,
    /// The number, dimension and game time of each.
    recent: Vec<(u64, String, i64, SetDownNews)>,
    told: HashMap<u128, u64>,
}

static SET_DOWNS: LazyLock<Mutex<SetDowns>> = LazyLock::new(Mutex::default);

fn set_downs() -> MutexGuard<'static, SetDowns> {
    SET_DOWNS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The structure kept under `key`, a carriage's, was set down with `transform`: no block entity is left to say so.
pub fn set_down(host: &mut dyn crate::compat::Host, key: Pos, hung: &[Hung], transform: &Transform) {
    let last = registry::take(Side::Server, host.dimension(), key);
    moved_by_set_down(host, key, last, hung, transform);
}

/// `moveCollidedEntitiesOnDisassembly` and `ContraptionDisassemblyPacket` for a structure last at `last` whose blocks
/// `transform` has put into the world: the entities on it go with them, and the clients take their own player. `hung` is
/// what hung on it.
pub fn moved_by_set_down(host: &mut dyn crate::compat::Host, key: Pos, last: Option<Entry>, hung: &[Hung], transform: &Transform) {
    let dimension = host.dimension();
    seat::landed(dimension, key, &|local| stabilized::landed(hung, transform, local));
    let news = SetDownNews { structure: key, offset: transform.offset, quarters: transform.quarters };
    if let Some(last) = last {
        move_by_snaps(host.new_server(), dimension, key, &last, &last.pose(last.seen), &news.snap());
    }
    let now = util::game_time(&*host);
    let mut downs = set_downs();
    downs.count += 1;
    let number = downs.count;
    downs.recent.push((number, dimension.to_owned(), now, news));
}

/// In a player's tick: the set-downs near them they haven't been told of.
pub fn send_set_downs(host: &mut dyn crate::compat::Host) {
    let Some(player) = host.acting_player() else { return };
    let dimension = host.dimension();
    let now = util::game_time(&*host);
    let news: Vec<SetDownNews> = {
        let mut downs = set_downs();
        downs.recent.retain(|(_, d, at, _)| d != dimension || (0..=SET_DOWN_LIFE).contains(&(now - at)));
        if downs.recent.is_empty() {
            return;
        }
        let count = downs.count;
        let told = downs.told.insert(player.uuid, count).unwrap_or(0);
        downs
            .recent
            .iter()
            .filter(|(number, d, _, news)| {
                *number > told
                    && d == dimension
                    && (0..3).all(|i| (f64::from(news.offset[i]) - player.position[i]).abs() < SET_DOWN_RANGE)
            })
            .map(|(.., news)| *news)
            .collect()
    };
    for news in news {
        let _ = host.net_send_to_player(player.uuid, SET_DOWN_CHANNEL, &news.encode());
    }
}

/// An entity as `collideEntities` takes it, or `None` for one Create leaves alone
/// (`canCollideWith`, a player on the server). `mounted`: the structure rides on a minecart, and passes through all of them.
fn candidate(host: &dyn Host, entity: EntityRef, mounted: bool) -> Option<EntityBody> {
    let kind = entity.kind(host)?.id(host);
    let facts = entity_facts(&kind);
    if facts.is_player {
        return None;
    }
    let mut collide = facts.collide;
    collide.no_physics = entity.no_physics(host).unwrap_or(false);
    collide.has_vehicle = entity.vehicle(host).is_some();
    if !can_collide_with(&collide, mounted) {
        return None;
    }
    let position = entity.position(host)?;
    let [min, max] = entity.bounding_box(host)?;
    let mut body = EntityBody::new(position, 0.0, 0.0);
    body.bounding_box = Aabb::new(min, max);
    body.motion = entity.velocity(host).unwrap_or([0.0; 3]);
    body.on_ground = entity.on_ground(host).unwrap_or(false);
    // `Entity.maxUpStep`: the step height attribute for a living entity, 0 for the rest.
    body.max_up_step = if host.living(entity).is_some() { 0.6 } else { 0.0 };
    body.is_item = facts.is_item;
    Some(body)
}

/// One structure's loop over the entities near it.
fn pass(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, pos: Pos, entry: &Entry, now: i64) {
    let pose = entry.pose(now);
    let frame = ColliderFrame::new(&pose);
    let area = broad_phase_area(&entry.solid.world_bounds(&pose));
    let Some(found) = level.entities_in(&*host, area.min, area.max) else { return };
    // A structure on a cart doesn't collide with its own carrier or the cart that carries it.
    let own = crate::machines::minecart_contraption::own_entities(&*host, entry.controller);
    let mounted = !own.is_empty();
    let found = found.into_iter().filter(|e| !own.contains(&e.id())).collect::<Vec<_>>();
    let carriage = crate::machines::trains::is_carriage_key(pos);
    let riding = colliding().get(&(dimension.to_owned(), pos)).map(|set| set.alive(now)).unwrap_or_default();
    let mut entities: Vec<EntityRef> = Vec::new();
    let mut bodies: Vec<EntityBody> = Vec::new();
    for entity in found {
        if bodies.len() >= MAX_ENTITIES {
            break;
        }
        if let Some(mut body) = candidate(&*host, entity, mounted) {
            if carriage && !riding.contains(&entity) {
                let monster = entity.classification(&*host) == Some(mod_api::MobCategory::Monster);
                body.run_over = Some(run_over::Victim { monster, spared: false });
            }
            entities.push(entity);
            bodies.push(body);
        }
    }
    if bodies.is_empty() {
        return;
    }
    let before = bodies.clone();
    let mut scratch = CollisionList::new();
    let outcomes = {
        let reader: &dyn Host = &*host;
        collide_entities(
            &frame,
            &Colliders::Simplified(&entry.solid.list),
            &mut scratch,
            &|p| entry.solid.props_at(p),
            &mut bodies,
            &mut |_, motion, bb| world_collide(reader, level, motion, bb),
        )
    };
    for (((entity, was), now_body), outcome) in entities.iter().zip(&before).zip(&bodies).zip(&outcomes) {
        if outcome.skipped || !outcome.collided {
            continue;
        }
        if outcome.registered_colliding {
            // `contraptionEntity.registerColliding(entity)`.
            colliding().entry((dimension.to_owned(), pos)).or_default().register(*entity, now);
        }
        if let Some(damage) = outcome.run_over {
            hit(host, level, dimension, pos, *entity, damage);
            if entity.is_alive(&*host) == Some(false) {
                continue;
            }
        }
        // Create sets the position (`setPos`) and the motion; the host's teleport clears the
        // velocity, so it is set after.
        let moved = (0..3).any(|i| (now_body.position[i] - was.position[i]).abs() > 1.0E-6);
        if moved {
            entity.teleport_to(host, now_body.position, None);
        }
        if moved || now_body.motion != was.motion {
            entity.set_velocity(host, now_body.motion);
        }
        if outcome.fall_distance_reset {
            entity.reset_fall_distance(host);
        }
    }
}

/// `handleDamageFromTrain`: the carriage kept under `key` hits `entity`. Its driver is awarded a kill.
fn hit(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, key: Pos, entity: EntityRef, damage: i32) {
    let Some(at) = entity.position(&*host) else { return };
    let _ = entity.hurt(host, run_over::DAMAGE, damage as f32, None, None);
    let (sound, volume, pitch) = run_over::SOUND;
    level.play_sound(host, sound, at, mod_api::SoundSource::Neutral, volume, pitch);
    let dead = host.living(entity).and_then(|living| living.health(&*host)).is_none_or(|health| health <= 0.0);
    if dead && let Some(driver) = crate::machines::trains::driver_of(dimension, key) {
        crate::machines::advancements::give(host, driver, create_kinetics::rules::advancements::TRAIN_ROADKILL);
    }
}

/// `TrainCollisionPacket.handle`: the client of `player` says a carriage hit it. Heard only near one.
pub fn client_hit(host: &mut dyn ServerHost, player: PlayerRef, data: &[u8]) {
    let Some(damage) = run_over::decode(data) else { return };
    let near = near_structures(&*host, player);
    let Some(key) = near.into_iter().find(|key| crate::machines::trains::is_carriage_key(*key)) else { return };
    let dimension = host.dimension();
    let Some(level) = host.level(dimension) else { return };
    hit(host, level, dimension, key, player.entity(), damage);
}

// --- the players ------------------------------------------------------------------------------------

/// The players whose client says they stand on a structure, by uuid.
static STANDING: LazyLock<Mutex<HashMap<u128, Standing>>> = LazyLock::new(Mutex::default);

fn standing() -> MutexGuard<'static, HashMap<u128, Standing>> {
    STANDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `ClientMotionPacket.handle`: the client of `player` says whether it stands on a structure. Kept only where the
/// server has a structure too, so a client can't call itself grounded (and fall unhurt) anywhere else.
pub fn client_motion(host: &mut dyn ServerHost, player: PlayerRef, data: &[u8]) {
    let kept = match ClientMotion::decode(data) {
        Some(ClientMotion::Standing { ceiling }) => near_structure(&*host, player)
            .filter(|(y, _)| ceiling <= y + REACH)
            .map(|(_, now)| Standing { ceiling, since: now }),
        _ => None,
    };
    let mut players = standing();
    match kept {
        Some(state) => players.insert(player.uuid(), state),
        None => players.remove(&player.uuid()),
    };
}

/// The player's height and the game time, when it is within [`REACH`] of a structure of the server.
fn near_structure(host: &dyn Host, player: PlayerRef) -> Option<(f64, i64)> {
    let now = host.level(host.dimension())?.game_time(host)?;
    let position = player.entity().position(host)?;
    (!near_structures(host, player).is_empty()).then_some((position[1], now))
}

/// The structures of the server within [`REACH`] of the player.
fn near_structures(host: &dyn Host, player: PlayerRef) -> Vec<Pos> {
    let dimension = host.dimension();
    let Some(now) = host.level(dimension).and_then(|level| level.game_time(host)) else { return Vec::new() };
    let Some(position) = player.entity().position(host) else { return Vec::new() };
    let near = |entry: &Entry| {
        let bounds = entry.solid.world_bounds(&entry.pose(now));
        !entry.solid.is_empty()
            && (0..3).all(|i| (bounds.min[i] - REACH..=bounds.max[i] + REACH).contains(&position[i]))
    };
    registry::active(Side::Server, dimension, now).into_iter().filter(|(_, entry)| near(entry)).map(|(key, _)| key).collect()
}

/// `serverbound_packet_body`: a movement report of a player on a structure says it is on the ground, before the
/// server works out its fall from it.
pub fn movement_report(host: &dyn Host, event: &mut mod_api::ServerboundPacketBodyEvent<'_>) {
    let id = &event.packet.id;
    if id.namespace() != "minecraft" || !id.path().starts_with("move_player_") {
        return;
    }
    let now = host.level(host.dimension()).and_then(|level| level.game_time(host));
    if let Some(state) = now.and_then(|now| crate::machines::chain_interaction::footing(event.player, now)) {
        state.correct(id.path(), event.body);
        return;
    }
    let Some(state) = standing().get(&event.player).copied() else { return };
    if now.is_some_and(|now| state.holds(now)) {
        state.correct(id.path(), event.body);
    } else {
        standing().remove(&event.player);
    }
}
