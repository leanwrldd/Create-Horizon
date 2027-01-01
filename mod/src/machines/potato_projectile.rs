//! The Potato Cannon's shots in the world (`PotatoProjectileEntity`, `PotatoProjectileRenderer`): the entity
//! `create:potato_projectile`, a thrown type of the content's own whose flight, hits and look are done here. What a shot is and
//! does is `create_kinetics::rules::potato_projectile`; firing one is `potato_cannon.rs`.
//!
//! The server moves a shot by setting its motion every tick (it has no gravity of its own) and hears what it runs into
//! (`projectile_impact`). Each client near is told what the shot carries, that it has stuck and where it burst.
//!
//! Known differences from Create, for the README:
//! - a shot in the air when its world is closed is gone when it opens;
//! - two shots never burst each other;
//! - extra knockback is a push along the flight, not `LivingEntity.knockback`, which would add half the target's own motion.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::advancements::{POTATO_CANNON, POTATO_CANNON_COLLIDE};
use create_kinetics::rules::fx as fx_rules;
use create_kinetics::rules::potato_cannon::{self as ammo, Type};
use create_kinetics::rules::potato_projectile::{self as rules, BlockHit, EntityHit, Stuck};

use super::advancements;
use crate::compat::{
    events, Compound, Flow, HearsProjectileImpactsEvent, Hooks, Host, ItemStack, LevelTickPostEvent, NetFromServerEvent,
    ProjectileImpactEvent, Tag, UseItemEvent, WorldPrimitivesEvent,
};
use crate::util;

use super::{fx, held_tools};

const CHANNEL: &str = "create:potato_projectile";
/// The item the entity type is declared with (each needs one of its own). Using it throws nothing.
const DECLARED_WITH: &str = "create:incomplete_track";
/// Players this near are told of a shot.
const SEEN_FROM: f64 = 160.0;
/// The most shots a client remembers.
const REMEMBERED: usize = 512;

/// `SoundSource.PLAYERS`.
const PLAYERS: usize = 7;

const CARRIES: u8 = 0;
const STUCK: u8 = 1;
const LOOSE: u8 = 2;
const BURST: u8 = 3;
const MUZZLE: u8 = 4;

struct Projectile;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Projectile)
}

struct Shot {
    kind: &'static Type,
    stack: ItemStack,
    /// The shooter's entity id.
    owner: u32,
    dimension: &'static str,
    motion: [f64; 3],
    recovery: f32,
    /// What it is stuck to.
    stuck: Option<(u32, Stuck)>,
    /// `tickCount`.
    age: u32,
}

/// The server's shots, by entity id.
static SHOTS: Mutex<BTreeMap<u32, Shot>> = Mutex::new(BTreeMap::new());

fn shots() -> MutexGuard<'static, BTreeMap<u32, Shot>> {
    SHOTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sends off one shot of `stack` from `at` with `motion`.
pub(super) fn fire(host: &mut dyn Host, stack: &ItemStack, kind: &'static Type, owner: u32, at: [f64; 3], motion: [f64; 3], recovery: f32) {
    let dimension = host.dimension();
    let (first, motion) = rules::flight(motion, false);
    let nbt = Compound::from([
        ("Motion".into(), Tag::List(rules::motion_for(first).iter().map(|c| Tag::Double(c.to_bits())).collect())),
        ("NoGravity".into(), Tag::Byte(1)),
    ]);
    let Some(id) = host.summon(dimension, rules::ENTITY, at, nbt) else { return };
    let stack = ItemStack { count: 1, ..stack.clone() };
    let mut told = vec![CARRIES];
    told.extend_from_slice(&id.to_le_bytes());
    told.extend_from_slice(stack.item.as_bytes());
    tell(host, dimension, at, &told);
    shots().insert(id, Shot { kind, stack, owner, dimension, motion, recovery, stuck: None, age: 0 });
}

fn tell(host: &mut dyn Host, dimension: &str, at: [f64; 3], data: &[u8]) {
    for player in host.server_players() {
        let near = (0..3).map(|i| (player.position[i] - at[i]).powi(2)).sum::<f64>() < SEEN_FROM * SEEN_FROM;
        if near && player.dimension == dimension {
            let _ = host.net_send_to_player(player.uuid, CHANNEL, data);
        }
    }
}

/// `PotatoCannonPacket`: everyone near sees the shot of `item` leave the muzzle `at` along `look`.
pub(super) fn muzzle(host: &mut dyn Host, dimension: &str, at: [f64; 3], look: [f64; 3], item: &str) {
    let mut told = vec![MUZZLE];
    for c in at.into_iter().chain(look) {
        told.extend_from_slice(&c.to_le_bytes());
    }
    told.extend_from_slice(item.as_bytes());
    tell(host, dimension, at, &told);
}

/// `pop`: crumbs and the sound.
fn burst(host: &mut dyn Host, shot: &Shot, at: [f64; 3]) {
    let mut told = vec![BURST];
    for c in at {
        told.extend_from_slice(&c.to_le_bytes());
    }
    told.extend_from_slice(shot.stack.item.as_bytes());
    tell(host, shot.dimension, at, &told);
    // `playOnServer(world, BlockPos.containing(location))`: the centre of the block it hit, at 1 and 1.
    util::create_sound_at(host, "potato_hit", at.map(|v| v.floor() as i32), 1.0, 1.0);
}

/// `recoverItem`, else `dropStack`.
fn leave(host: &mut dyn Host, shot: &Shot, at: [f64; 3]) {
    let stack = if util::random_unit() < shot.recovery {
        shot.stack.clone()
    } else if let Some(drop) = shot.kind.drop {
        ItemStack { item: drop.into(), count: 1, damage: 0, extra: None }
    } else {
        return;
    };
    util::spawn_item(host, at, &stack, [0.0; 3], 10);
}

fn replaceable(host: &dyn Host, pos: [i32; 3]) -> bool {
    let block = host.block(pos);
    matches!(block.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air") || host.block_name_in_tag(&block, "minecraft:replaceable").unwrap_or(false)
}

/// `type.onBlockHit`: whether it used the shot up.
fn hit_block(host: &mut dyn Host, shot: &Shot, pos: [i32; 3], face: [i32; 3], at: [f64; 3]) -> bool {
    let Some(action) = rules::block_hit(shot.kind) else { return false };
    let place = util::add(pos, face);
    let top = face == [0, 1, 0];
    match action {
        BlockHit::Plant(crop) => {
            if !top || !replaceable(host, place) {
                return false;
            }
            if host.block(pos) == "minecraft:farmland"
                && let Some(state) = host.default_state(crop)
            {
                host.set_block(shot.dimension, place, state, 3);
            }
            true
        }
        BlockHit::Place(block) => {
            if !replaceable(host, place) {
                return false;
            }
            if top {
                if let Some(state) = host.default_state(block) {
                    host.set_block(shot.dimension, place, state, 3);
                }
                return true;
            }
            let solid = |host: &dyn Host, up: i32| !matches!(host.block(util::add(place, [0, up, 0])).as_ref(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air");
            let y = rules::falling_height(at[1], place[1], solid(host, 1), solid(host, -1));
            let nbt = Compound::from([
                ("BlockState".into(), Tag::Compound(Compound::from([("Name".into(), Tag::String(block.into()))]))),
                ("Time".into(), Tag::Int(1)),
            ]);
            host.summon(shot.dimension, "minecraft:falling_block", [f64::from(place[0]) + 0.5, y, f64::from(place[2]) + 0.5], nbt);
            true
        }
    }
}

/// A shot read back from a saved chunk: what it was isn't saved, so it doesn't come back.
pub(crate) fn is_stale(event: &mod_api::EntityJoinLevelEvent<'_>) -> bool {
    event.loaded_from_disk && event.kind == rules::ENTITY
}

/// `CureZombieVillager`: a weakened zombie villager starts to turn back, as a golden apple by hand makes it.
fn cure(host: &mut dyn Host, target: u32, kind: &str, uuid: u128) -> bool {
    let weak = kind == "minecraft:zombie_villager"
        && host
            .entity(target)
            .and_then(|entity| host.living(entity))
            .and_then(|living| living.effects(host.new_host()))
            .is_some_and(|all| all.iter().any(|effect| effect.id.id(host.new_host()) == "minecraft:weakness"));
    if !weak {
        return false;
    }
    let id = ammo::uuid_text(uuid);
    // `ZombieVillager.mobInteract`: `startConverting(random.nextInt(2401) + 3600)`.
    let time = 3600 + (util::random() % 2401) as i32;
    host.run_command(&format!("data merge entity {id} {{ConversionTime:{time}}}"));
    host.run_command(&format!("effect clear {id} minecraft:weakness"));
    host.run_command(&format!("effect give {id} minecraft:strength {} 0", time / 20));
    true
}

/// `ChorusTeleport`.
fn teleport(host: &mut dyn Host, target: u32, kind: &str, diameter: i32) -> bool {
    let Some(entity) = host.entity(target) else { return false };
    let (Some(from), Some(living)) = (entity.position(host.new_host()), host.living(entity)) else { return false };
    for _ in 0..16 {
        let rolls = std::array::from_fn(|_| f64::from(util::random_unit()));
        // `Mth.clamp(y, 0, level.getHeight() - 1)`.
        let to = rules::teleport_to(from, diameter, rolls, 0.0, 383.0);
        if living.random_teleport(host.new_server(), to, None) {
            let sound = if kind == "minecraft:fox" { "minecraft:entity.fox.teleport" } else { "minecraft:item.chorus_fruit.teleport" };
            for at in [Some(from), entity.position(host.new_host())].into_iter().flatten() {
                host.play_sound(sound, at, PLAYERS, 1.0, 1.0);
            }
            entity.set_velocity(host.new_server(), [0.0; 3]);
            return true;
        }
    }
    false
}

/// The effects of the stew that was shot.
fn stew(host: &mut dyn Host, stack: &ItemStack, uuid: u128) {
    let Some(Tag::List(effects)) = stack.data().and_then(|data| data.other("minecraft:suspicious_stew_effects")).cloned() else { return };
    for effect in effects {
        let Tag::Compound(effect) = effect else { continue };
        let Some(Tag::String(id)) = util::get(&effect, "id") else { continue };
        let ticks = match util::get(&effect, "duration") {
            Some(Tag::Int(ticks)) => *ticks,
            _ => 160,
        };
        let line = format!("effect give {} {} {} 0", ammo::uuid_text(uuid), id.to_string_lossy(), (ticks / 20).max(1));
        host.run_command(&line);
    }
}

/// `onHitEntity` past the burst: whether the shot goes on (it stuck to what it hit).
fn hit_entity(host: &mut dyn Host, projectile: u32, shot: &mut Shot, target: u32, kind: &str, at: [f64; 3]) -> bool {
    let Some(entity) = host.entity(target) else { return false };
    let owner = host.entity(shot.owner);
    let burning = entity.fire_ticks(host.new_host()).unwrap_or(0);
    let is_monster = entity.classification(host.new_host()) == Some(mod_api::MobCategory::Monster);
    if shot.kind.fire_ticks > 0 {
        entity.set_remaining_fire_ticks(host.new_server(), shot.kind.fire_ticks);
    }
    let direct = host.entity(projectile);
    if entity.hurt(host.new_server(), ammo::DAMAGE_TYPE, shot.kind.damage as f32, direct, owner) != Some(true) {
        if shot.kind.fire_ticks > 0 {
            entity.set_remaining_fire_ticks(host.new_server(), burning);
        }
        return false;
    }
    if kind == "minecraft:enderman" {
        return false;
    }
    let mut spent = !rules::recoverable(shot.kind);
    if let Some(uuid) = entity.uuid(host.new_server()) {
        let cured = match rules::entity_hit(shot.kind) {
            Some(EntityHit::Cure) => cure(host, target, kind, uuid),
            Some(EntityHit::Teleport(diameter)) => {
                spent = teleport(host, target, kind, diameter);
                false
            }
            Some(EntityHit::Stew) => {
                stew(host, &shot.stack, uuid);
                false
            }
            None => false,
        };
        if !cured {
            for effect in shot.kind.effects {
                host.run_command(&ammo::effect_command(uuid, effect));
            }
        }
    }
    if !spent {
        leave(host, shot, at);
    }
    if kind == "minecraft:player" || is_monster && entity.is_alive(host.new_host()) != Some(true) {
        award_owner(host, shot, POTATO_CANNON);
    }
    if host.living(entity).is_none() {
        return false;
    }
    if let Some(ticks) = rules::hurt_pause(shot.kind) {
        entity.set_damage_cooldown_time(host.new_server(), ticks);
    }
    if let Some(push) = ammo::extra_knockback_push(shot.kind, [shot.motion[0], shot.motion[2]]) {
        entity.push(host.new_server(), push);
    }
    if !shot.kind.sticky || entity.is_alive(host.new_host()) != Some(true) {
        return false;
    }
    let Some(feet) = entity.position(host.new_host()) else { return false };
    let offset = std::array::from_fn(|i| at[i] - feet[i]);
    shot.stuck = Some((target, Stuck { offset, fall: 0.0 }));
    let mut told = vec![STUCK];
    told.extend_from_slice(&projectile.to_le_bytes());
    for c in offset {
        told.extend_from_slice(&c.to_le_bytes());
    }
    tell(host, shot.dimension, at, &told);
    true
}

/// `onHitEntity` for another shot in the air: both burst, and the one that hit drops what it would.
fn meet(host: &mut dyn Host, shot: &Shot, other: &Shot, at: [f64; 3]) {
    if !std::ptr::eq(shot.kind, other.kind) {
        award_owner(host, shot, POTATO_CANNON_COLLIDE);
        award_owner(host, other, POTATO_CANNON_COLLIDE);
    }
    burst(host, shot, at);
    burst(host, other, at);
    leave(host, shot, at);
}

fn award_owner(host: &mut dyn Host, shot: &Shot, id: &'static str) {
    if let Some(uuid) = host.entity(shot.owner).and_then(|owner| owner.uuid(host.new_server())) {
        advancements::award_player(host, uuid, id);
    }
}

impl Hooks for Projectile {
    /// The item the entity type is declared with isn't for throwing.
    fn use_item(&self, _: &mut dyn Host, event: &mut UseItemEvent<'_>) -> Flow {
        if &*event.stack.item == DECLARED_WITH { Flow::Cancel } else { Flow::Continue }
    }

    /// Asked once a tick: only a game with shots in the air wants to hear impacts.
    fn hears_projectile_impacts(&self, _: &dyn Host, event: &mut HearsProjectileImpactsEvent) {
        if !shots().is_empty() {
            event.hears = true;
        }
    }

    /// `PotatoProjectileEntity.onHitEntity` and `onHitBlock`.
    fn projectile_impact(&self, host: &mut dyn Host, event: &mut ProjectileImpactEvent<'_>) -> Flow {
        let Some(mut shot) = shots().remove(&event.projectile) else {
            return Flow::Continue;
        };
        if event.entity_kind == rules::ENTITY {
            let other = event.entity.and_then(|id| Some((id, shots().remove(&id)?)));
            match other {
                Some((id, other)) if shot.stuck.is_none() && rules::shots_meet(shot.age, other.age) => {
                    meet(host, &shot, &other, event.at);
                    host.remove_entity(event.dimension, id);
                    host.remove_entity(event.dimension, event.projectile);
                }
                other => {
                    let mut shots = shots();
                    shots.extend(other);
                    shots.insert(event.projectile, shot);
                }
            }
            return Flow::Cancel;
        }
        let ignored = shot.stuck.is_some() || event.entity == Some(shot.owner);
        let goes_on = if ignored {
            true
        } else {
            burst(host, &shot, event.at);
            match event.entity {
                Some(target) => hit_entity(host, event.projectile, &mut shot, target, event.entity_kind, event.at),
                None => {
                    if !hit_block(host, &shot, event.block, event.face, event.at) {
                        leave(host, &shot, event.at);
                    }
                    false
                }
            }
        };
        if goes_on {
            shots().insert(event.projectile, shot);
        } else {
            host.remove_entity(event.dimension, event.projectile);
        }
        Flow::Cancel
    }

    /// `PotatoProjectileEntity.tick`.
    fn level_tick_post(&self, host: &mut dyn Host, event: &mut LevelTickPostEvent<'_>) {
        let ids: Vec<u32> = shots().iter().filter(|(_, shot)| shot.dimension == event.dimension).map(|(id, _)| *id).collect();
        for id in ids {
            let Some(mut shot) = shots().remove(&id) else { continue };
            // One that is gone (killed, unloaded) is forgotten.
            let Some(entity) = host.entity(id) else { continue };
            let Some(at) = entity.position(host.new_host()) else { continue };
            let by = match &mut shot.stuck {
                Some((target, stuck)) => {
                    let target = host.entity(*target).filter(|target| target.is_alive(host.new_host()) == Some(true));
                    match target.and_then(|target| target.position(host.new_host())) {
                        Some(feet) => {
                            let Some(offset) = stuck.slide() else {
                                burst(host, &shot, at);
                                host.remove_entity(event.dimension, id);
                                continue;
                            };
                            std::array::from_fn(|i| feet[i] + offset[i] - at[i])
                        }
                        None => {
                            // What it was stuck to died: it falls.
                            shot.stuck = None;
                            shot.motion = [0.0; 3];
                            let mut told = vec![LOOSE];
                            told.extend_from_slice(&id.to_le_bytes());
                            tell(host, shot.dimension, at, &told);
                            [0.0; 3]
                        }
                    }
                }
                None => {
                    let wet = host.block(at.map(|c| c.floor() as i32)) == "minecraft:water";
                    let (by, motion) = rules::flight(shot.motion, wet);
                    shot.motion = motion;
                    by
                }
            };
            entity.set_velocity(host.new_server(), rules::motion_for(by));
            shot.age += 1;
            shots().insert(id, shot);
        }
    }

    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != CHANNEL || !host.window() {
            return;
        }
        let Some((what, rest)) = event.data.split_first() else { return };
        let mut client = seen();
        if *what == BURST {
            let Some((at, item)) = rest.split_first_chunk::<24>() else { return };
            if let Ok(item) = std::str::from_utf8(item) {
                client.bursts.push((point(at), item.to_owned()));
            }
            return;
        }
        if *what == MUZZLE {
            let Some((at, rest)) = rest.split_first_chunk::<24>() else { return };
            let Some((look, item)) = rest.split_first_chunk::<24>() else { return };
            if let Ok(item) = std::str::from_utf8(item) {
                client.muzzles.push((point(at), point(look), item.to_owned()));
            }
            return;
        }
        let Some((id, rest)) = rest.split_first_chunk::<4>() else { return };
        let id = u32::from_le_bytes(*id);
        match *what {
            CARRIES => {
                let Ok(item) = std::str::from_utf8(rest) else { return };
                let Some(kind) = ammo::type_for(item) else { return };
                let old = ItemStack { item: item.into(), count: 1, damage: 0, extra: None };
                let Some(stack) = events::stack_new(host.new_host(), &old) else { return };
                client.shots.insert(id, Seen { kind, stack, stuck: None });
                while client.shots.len() > REMEMBERED {
                    client.shots.pop_first();
                }
            }
            STUCK => {
                let offset = rest.first_chunk::<24>().map(point);
                if let Some(shot) = client.shots.get_mut(&id) {
                    shot.stuck = offset;
                }
            }
            LOOSE => {
                if let Some(shot) = client.shots.get_mut(&id) {
                    shot.stuck = None;
                }
            }
            _ => {}
        }
    }

    /// Where the camera is, for the shots that face it.
    fn world_primitives(&self, _: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        seen().camera = event.camera;
    }
}

fn point(bytes: &[u8; 24]) -> [f64; 3] {
    std::array::from_fn(|i| bytes[i * 8..].first_chunk().map_or(0.0, |c| f64::from_le_bytes(*c)))
}

// --- the client's side ----------------------------------------------------------------------------------------------------

struct Seen {
    kind: &'static Type,
    stack: mod_api::ItemStack,
    stuck: Option<[f64; 3]>,
}

struct Client {
    shots: BTreeMap<u32, Seen>,
    bursts: Vec<([f64; 3], String)>,
    /// Where a shot left, which way, and what it was.
    muzzles: Vec<([f64; 3], [f64; 3], String)>,
    camera: [f64; 3],
}

static CLIENT: Mutex<Client> = Mutex::new(Client { shots: BTreeMap::new(), bursts: Vec::new(), muzzles: Vec::new(), camera: [0.0; 3] });

fn seen() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Crumbs of an item (`new ItemParticleOption(ParticleTypes.ITEM, stack)`).
fn crumb_of(host: &dyn mod_api::ClientHost, item: &str) -> Option<mod_api::ParticleOptions> {
    let old = ItemStack { item: item.into(), count: 1, damage: 0, extra: None };
    events::stack_new(host, &old).and_then(|stack| host.item_particle_options(&stack))
}

/// `pop`: seven crumbs of the item for each burst; `beforeShoot`: crumbs and air for each shot.
pub(crate) fn client_tick(host: &mut dyn mod_api::ClientHost) {
    let (bursts, muzzles) = {
        let mut client = seen();
        (std::mem::take(&mut client.bursts), std::mem::take(&mut client.muzzles))
    };
    for (at, look, item) in muzzles {
        let crumb = crumb_of(&*host, &item);
        for (motion, air) in fx_rules::muzzle(at, look, &mut util::random_unit) {
            if let Some(crumb) = &crumb {
                host.add_particle(crumb, at, motion);
            }
            fx::add_drift(host, air);
        }
    }
    for (at, item) in bursts {
        let Some(crumb) = crumb_of(&*host, &item) else { continue };
        for _ in 0..7 {
            // `VecHelper.offsetRandomly(ZERO, random, .25f)`.
            let motion = std::array::from_fn(|_| (f64::from(util::random_unit()) - 0.5) * 2.0 * 0.25);
            host.add_particle(&crumb, at, motion);
        }
    }
    if !util::in_world(&*host) {
        seen().shots.clear();
    }
}

/// `PotatoProjectileRenderer`.
struct Drawn;

impl mod_api::EntityRenderer for Drawn {
    fn submit(&self, entity: &mod_api::EntityRenderState, draw: &mut dyn mod_api::BlockEntityDrawContext) -> Result<(), String> {
        let client = seen();
        let Some(shot) = client.shots.get(&entity.id) else { return Ok(()) };
        let ops = match (shot.stuck, draw.entity_transform()) {
            (Some(offset), _) => rules::stuck_pose(offset),
            (None, Some(way)) => {
                let at = way.position_at(entity.partial);
                let moved = std::array::from_fn(|i| way.position[i] - way.previous_position[i]);
                rules::pose(shot.kind, entity.id, entity.age, moved, std::array::from_fn(|i| at[i] - client.camera[i]))
            }
            _ => Vec::new(),
        };
        draw.push();
        held_tools::apply(draw, &ops);
        draw.item(&shot.stack, mod_api::ItemDisplayContext::Ground, None, 0);
        draw.pop();
        Ok(())
    }
}

pub(crate) fn register_entity_renderers(event: &mut mod_api::RegisterEntityRenderersEvent<'_>) {
    event.renderers.register(rules::ENTITY.into(), Arc::new(Drawn));
}
