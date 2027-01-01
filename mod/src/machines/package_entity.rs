//! A package lying about (`PackageEntity`, `PackageRenderer`): the entity `create:package`. A thrown, dropped or set-down
//! package becomes one; it stands on the ground and on other packages, is pushed about, is picked up with an empty hand and
//! bursts when it is hit, gets wet or burns up. Belts, Depots, Ejectors, Chutes and Funnels draw it in ([`settle`]). What
//! happens to it when is `create_kinetics::rules::package_entity`.
//!
//! The entity type is content made after the game's wandering trader, whose goals are taken away as each package joins a
//! level. It is always a young one, for that offers no trades. Its way through the world, its falls, boats, carts and
//! seats are the game's. The box is what it holds (in its off hand, Create has it in the main hand), so it is saved; clients aren't told what
//! a mob holds, so which box to draw is a synced attachment ([`LOOK`]). Its pose says how big it is (`entity_size` is
//! asked on both sides, and the pose is all a client knows by then).
//!
//! Known differences from Create:
//! - a client doesn't move a package ahead of the server in its first second;
//! - a click with something in the main hand puts it in a free off hand whatever that item is, and a food isn't eaten
//!   while looking at one;
//! - punching one in creative mode doesn't hold back the next punch, so a block behind it may break;
//! - a piercing arrow doesn't fly on through a package.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::package_entity::{self as rules, Blow, Settling, Struck, ENTITY};
use mod_api::{EntityRef, EntitySpawn, EquipmentSlot, HostSide, InteractionResult, ServerHost, SoundSource, SpawnBody, SpawnReason};

use super::package::{contents_of, is_package};
use crate::compat::adapter::Adapter;
use crate::compat::events::{stack_new, stack_old};
use crate::compat::{
    AttachmentCodec, AttachmentError, AttachmentType, BlockEntityDraw, Compound, Holder, Hooks, Host, ItemStack, NativeItemEntity,
    NetFromClientEvent, StandaloneModelsEvent, Tag,
};
use crate::util;

struct Packages;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Packages)
}

impl Hooks for Packages {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        super::package::want_models(event);
    }

    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != PICK_CHANNEL {
            return;
        }
        let Ok(package) = event.data.try_into().map(u32::from_le_bytes) else { return };
        let mut asked = lock(&PICKED);
        if asked.iter().filter(|(player, _)| *player == event.player).count() < 4 {
            asked.push((event.player, package));
        }
    }
}

/// A client asks for the package it middle-clicked: the game has no item to pick for a mod's mob, and only the server
/// knows what is in the box.
const PICK_CHANNEL: &str = "create:pick_package";
/// The packages asked for and by whom.
static PICKED: Mutex<Vec<(u128, u32)>> = Mutex::new(Vec::new());

/// The box a package shows, for the clients that draw it: they aren't told what a mob holds.
static LOOK: AttachmentType<String> = AttachmentType {
    namespace: "create",
    name: "package_look",
    default: String::new,
    codec: Some(AttachmentCodec {
        encode: |item| Ok(Compound::from([("Item".into(), Tag::String(item.as_str().into()))])),
        decode: |tag| match tag.get(&"Item".into()) {
            Some(Tag::String(item)) => Ok(item.to_string_lossy()),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: true,
};

/// What the server knows of a package in a loaded chunk.
#[derive(Clone)]
struct Live {
    dimension: String,
    stack: ItemStack,
    size: [f32; 3],
    settling: Settling,
    /// Its feet a tick ago.
    was: f64,
    /// Whether it lies on something.
    grounded: bool,
    /// `tossedBy`.
    tosser: Option<u128>,
}

impl Live {
    fn bounds(&self) -> [[f64; 3]; 2] {
        rules::bounds(self.settling.position, self.size)
    }
}

/// What the game told of a package where nothing could be done about it.
enum Told {
    Hit { kind: String, by: Option<u32> },
    Fell,
}

static LIVE: Mutex<BTreeMap<u32, Live>> = Mutex::new(BTreeMap::new());
/// How many there are, so that a world without packages pays nothing.
static COUNT: AtomicUsize = AtomicUsize::new(0);
static TOLD: Mutex<Vec<(u32, Told)>> = Mutex::new(Vec::new());
/// Item entities holding a package that joined a level (`Item.hasCustomEntity`).
static DROPPED: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());

/// The packages in this client's view: those drawn since its last tick, and the box each shows.
static VIEW: Mutex<(BTreeSet<u32>, BTreeMap<u32, String>)> = Mutex::new((BTreeSet::new(), BTreeMap::new()));

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with_live<T>(change: impl FnOnce(&mut BTreeMap<u32, Live>) -> T) -> T {
    let mut live = lock(&LIVE);
    let out = change(&mut live);
    COUNT.store(live.len(), Ordering::Relaxed);
    out
}

/// A world opens: nothing of the last one is left.
pub(crate) fn forget() {
    with_live(BTreeMap::clear);
    lock(&TOLD).clear();
    lock(&DROPPED).clear();
}

// --- making them ------------------------------------------------------------------------------

/// The hand the trader has the box in: the game draws what one has in its main hand, over a named package too.
const KEPT_IN: EquipmentSlot = EquipmentSlot::OffHand;

/// The package `entity` is, as a stack. One saved by an older version, or summoned as for Create, has it in the main hand.
fn box_of(host: &dyn ServerHost, entity: EntityRef) -> Option<mod_api::ItemStack> {
    let living = host.living(entity)?;
    living.equipment(host, KEPT_IN).or_else(|| living.equipment(host, EquipmentSlot::MainHand))
}

const POSES: [mod_api::Pose; 4] = [mod_api::Pose::Standing, mod_api::Pose::Croaking, mod_api::Pose::UsingTongue, mod_api::Pose::Sitting];

/// A package with `stack` in it at `at`. It faces anywhere, or along the blocks if `aligned`.
fn spawn(host: &mut dyn ServerHost, at: [f64; 3], stack: &ItemStack, velocity: [f64; 3], aligned: bool, tosser: Option<u128>) -> Option<u32> {
    let level = host.level(host.dimension())?;
    let held = stack_new(&*host, stack)?;
    let mut yaw = util::random_unit() * 360.0;
    if aligned {
        yaw = rules::quarter(yaw);
    }
    let mut new = EntitySpawn::new(SpawnBody::Living { reason: SpawnReason::MobSummoned });
    new.velocity = velocity;
    new.rotation = Some([yaw, 0.0]);
    let entity = level.spawn_entity(host, ENTITY, at, &new)?;
    let kept = host.living(entity).is_some_and(|living| living.set_equipment(host, KEPT_IN, Some(held)).unwrap_or(false));
    if !kept {
        entity.discard(host);
        return None;
    }
    let live = Live {
        dimension: host.dimension().to_owned(),
        stack: stack.clone(),
        size: rules::size(rules::size_index(&stack.item)),
        settling: Settling { position: at, velocity, yaw, delay: rules::DELAY },
        was: at[1],
        grounded: false,
        tosser,
    };
    settle_in(host, entity, &live);
    with_live(|all| all.insert(entity.id(), live));
    Some(entity.id())
}

/// A young mob grows up in 24000 ticks: it is made young again well before.
const STAYS_YOUNG: i64 = 12000;

/// What a package needs each time it is made or loaded: it never despawns, does nothing and has the size of its box.
fn settle_in(host: &mut dyn ServerHost, entity: EntityRef, live: &Live) {
    if let Some(mob) = host.mob(entity) {
        mob.set_persistence_required(host);
        mob.set_baby(host, true);
        for goal in mob.goals(&*host).unwrap_or_default() {
            mob.remove_goal(host, &goal.id);
        }
        for goal in mob.target_goals(&*host).unwrap_or_default() {
            mob.remove_target_goal(host, &goal.id);
        }
    }
    entity.set_pose(host, POSES[rules::size_index(&live.stack.item)], true);
    let _ = LOOK.set(host, Holder::Entity(entity.id()), live.stack.item.to_string());
}

/// `PackageEntity.fromItemStack`, and a box set down or thrown (`tosser`): it goes exactly as told.
pub(super) fn place(host: &mut dyn Host, at: [f64; 3], stack: &ItemStack, velocity: [f64; 3], tosser: Option<u128>) -> Option<u32> {
    spawn(host.new_server(), at, stack, velocity, false, tosser)
}

/// `PackageEntity.fromDroppedItem`: what an item entity with a package in it becomes.
pub(crate) fn dropped(host: &mut dyn Host, at: [f64; 3], stack: &ItemStack, velocity: [f64; 3]) -> Option<u32> {
    let cell = [at[0], at[1] + 0.5, at[2]].map(|c| c.floor() as i32);
    let aligned = matches!(&*host.block(cell), "create:chute" | "create:smart_chute");
    spawn(host.new_server(), at, stack, velocity.map(|v| v * 1.5), aligned, None)
}

/// Hears of every entity that joins a level; an item entity with a package in it is changed at the end of the tick.
pub(crate) fn entity_join_level(host: &dyn mod_api::Host, event: &mod_api::EntityJoinLevelEvent<'_>) {
    if event.kind != "minecraft:item" {
        return;
    }
    let boxed = host
        .entity(event.entity)
        .and_then(|entity| host.item_entity(entity)?.stack(host))
        .and_then(|stack| stack_old(host, &stack))
        .is_some_and(|stack| is_package(&stack));
    if boxed {
        lock(&DROPPED).push((event.dimension.to_owned(), event.entity));
    }
}

pub(crate) fn entity_leave_level(event: &mod_api::EntityLeaveLevelEvent<'_>) {
    if event.kind == ENTITY {
        with_live(|all| all.remove(&event.entity));
    }
}

/// `GiveCommand` shows what it gave as an item that can't be picked up: no package comes of it (`verifyInitialEntity`).
const FAKE: i32 = 32767;

pub(crate) fn level_tick(host: &mut dyn ServerHost) {
    pick_all(host);
    let dimension = host.dimension().to_owned();
    let mine: Vec<u32> = {
        let mut dropped = lock(&DROPPED);
        if dropped.is_empty() {
            return;
        }
        let (mine, rest) = dropped.drain(..).partition(|(level, _)| *level == dimension);
        *dropped = rest;
        let mine: Vec<(String, u32)> = mine;
        mine.into_iter().map(|(_, id)| id).collect()
    };
    for id in mine {
        let Some(entity) = host.entity(id) else { continue };
        let Some(item) = host.item_entity(entity) else { continue };
        if item.pickup_delay(&*host) == Some(FAKE) {
            continue;
        }
        let (Some(at), Some(velocity)) = (entity.position(&*host), entity.velocity(&*host)) else { continue };
        let Some(stack) = item.stack(&*host).and_then(|stack| stack_old(&*host, &stack)).filter(is_package) else { continue };
        if dropped(&mut Adapter::Server(&mut *host), at, &stack, velocity).is_some() {
            entity.discard(host);
        }
    }
}

// --- its tick ---------------------------------------------------------------------------------

/// The entity type's own tick, after the game's.
pub(crate) struct PackagePart;

#[mod_api::horizon_part]
impl mod_api::EntityPart for PackagePart {
    fn general_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::GeneralEntityTickEvent<'_>) {
        tick(host, event.entity);
    }
}

/// The package `entity` as it is now, with what was known of it.
fn read(host: &mut dyn ServerHost, entity: EntityRef) -> Option<Live> {
    let kept = box_of(&*host, entity)?;
    let stack = stack_old(&*host, &kept).filter(is_package)?;
    let living = host.living(entity)?;
    if living.equipment(&*host, KEPT_IN).is_none() && living.set_equipment(host, KEPT_IN, Some(kept)).unwrap_or(false) {
        let _ = living.set_equipment(host, EquipmentSlot::MainHand, None);
    }
    let position = entity.position(&*host)?;
    let known = with_live(|all| all.get(&entity.id()).cloned());
    let new = known.is_none();
    let mut live = known.unwrap_or_else(|| Live {
        dimension: host.dimension().to_owned(),
        size: rules::size(rules::size_index(&stack.item)),
        stack: stack.clone(),
        settling: Settling { position, velocity: [0.0; 3], yaw: 0.0, delay: rules::DELAY },
        was: position[1],
        grounded: false,
        tosser: None,
    });
    live.settling = Settling {
        position,
        velocity: entity.velocity(&*host)?,
        yaw: entity.rotation(&*host)?[0],
        delay: rules::waits(live.settling.delay),
    };
    live.grounded = entity.on_ground(&*host).unwrap_or(false);
    if new {
        settle_in(host, entity, &live);
    }
    Some(live)
}

fn tick(host: &mut dyn ServerHost, entity: EntityRef) {
    let id = entity.id();
    let told: Vec<Told> = {
        let mut all = lock(&TOLD);
        let (mine, rest) = std::mem::take(&mut *all).into_iter().partition(|(of, _)| *of == id);
        *all = rest;
        let mine: Vec<(u32, Told)> = mine;
        mine.into_iter().map(|(_, told)| told).collect()
    };
    // `if (!PackageItem.isPackage(box)) discard();`
    let Some(mut live) = read(host, entity) else {
        gone(host, entity);
        return;
    };
    for told in told {
        match told {
            Told::Fell => {
                entity.play_sound(host, "minecraft:block.chiseled_bookshelf.fall", 1.0, 1.0);
            }
            Told::Hit { kind, by } => {
                if hit(host, entity, &live, &kind, by) {
                    return;
                }
            }
        }
    }
    // `onInsideBlock`: water, or a block with water in it.
    if entity.is_in_water(&*host) == Some(true) {
        burst(host, entity, &live);
        return;
    }
    let now = host.level(host.dimension()).and_then(|level| level.game_time(&*host)).unwrap_or(0);
    if (now + i64::from(id)).rem_euclid(STAYS_YOUNG) == 0
        && let Some(mob) = host.mob(entity)
    {
        mob.set_baby(host, true);
    }
    stand(host, entity, &mut live);
    if live.tosser.is_some() && nudged(host, entity, &live) {
        live.tosser = None;
    }
    with_live(|all| all.insert(id, live));
}

/// `PackageEntity.push`: whoever walks into a thrown package takes the throw from its thrower.
fn nudged(host: &mut dyn ServerHost, me: EntityRef, live: &Live) -> bool {
    let own = live.bounds();
    let Some(level) = host.level(&live.dimension) else { return false };
    let near = level
        .entities_in(&*host, own[0].map(|c| c - 1.0), own[1].map(|c| c + 1.0))
        .unwrap_or_default();
    near.into_iter().any(|other| {
        other.id() != me.id()
            && host.living(other).is_some()
            && !with_live(|all| all.contains_key(&other.id()))
            && other.bounding_box(&*host).is_some_and(|theirs| rules::meets(own, theirs))
    })
}

/// A package on another one: held up a hair above it, so that the two don't push each other aside.
fn stand(host: &mut dyn ServerHost, entity: EntityRef, live: &mut Live) {
    let [x, y, z] = live.settling.position;
    let was = std::mem::replace(&mut live.was, y);
    let top = if live.settling.velocity[1] > 0.0 || entity.is_passenger(&*host) == Some(true) {
        None
    } else {
        with_live(|all| {
            let others = all.iter().filter(|(id, other)| **id != entity.id() && other.dimension == live.dimension);
            rules::stands_on(was, live.bounds(), others.map(|(_, other)| other.bounds()))
        })
    };
    let floating = entity.no_gravity(&*host) == Some(true);
    if floating != top.is_some() {
        entity.set_no_gravity(host, top.is_some());
    }
    let Some(top) = top else { return };
    let rise = top + rules::GAP - y;
    if rise.abs() > 1e-6 {
        entity.move_self(host, [0.0, rise, 0.0]);
    }
    let [vx, _, vz] = live.settling.velocity;
    // The ground's friction (0.6), which a body in the air doesn't have.
    entity.set_velocity(host, [vx * 0.6, 0.0, vz * 0.6]);
    entity.reset_fall_distance(host);
    live.settling.position = [x, top + rules::GAP, z];
    live.was = top + rules::GAP;
    live.grounded = true;
}

fn gone(host: &mut dyn ServerHost, entity: EntityRef) {
    with_live(|all| all.remove(&entity.id()));
    entity.discard(host);
}

/// `PackageEntity.hurt`. True when the package is no more.
fn hit(host: &mut dyn ServerHost, entity: EntityRef, live: &Live, kind: &str, by: Option<u32>) -> bool {
    let player = by.and_then(|id| host.entity(id)).and_then(|by| by.uuid(host)).and_then(|uuid| host.player(uuid));
    let struck = Struck {
        riding: entity.is_passenger(&*host) == Some(true),
        delay: live.settling.delay,
        on_fire: entity.is_on_fire(&*host) == Some(true),
        fire_proof: live.stack.data().is_some_and(|data| data.other("minecraft:damage_resistant").is_some()),
        by_visitor: player.is_some_and(|player| player.may_build(&*host) == Some(false)),
    };
    match rules::blow(kind, struck) {
        Blow::Nothing => false,
        Blow::Remove => {
            gone(host, entity);
            true
        }
        Blow::Destroy => {
            burst(host, entity, live);
            true
        }
        Blow::Ignite => {
            entity.set_remaining_fire_ticks(host, rules::FIRE_TICKS);
            false
        }
        Blow::Burn => {
            let Some(living) = host.living(entity) else { return false };
            match rules::burn(living.health(&*host).unwrap_or(0.0)) {
                Some(health) => {
                    living.set_health(host, health);
                    false
                }
                None => {
                    burst(host, entity, live);
                    true
                }
            }
        }
    }
}

/// `destroy` and `dropAllDeathLoot`: the box is gone and what was in it lies there; a spawn egg's mob stands there.
fn burst(host: &mut dyn ServerHost, entity: EntityRef, live: &Live) {
    gone(host, entity);
    let [low, high] = live.bounds();
    let middle = std::array::from_fn(|i| (low[i] + high[i]) / 2.0);
    let at = live.settling.position;
    let mut host = Adapter::Server(host);
    util::crumbs_of(&mut host, middle, &live.stack, 1);
    util::create_sound_at(&mut host, "package_pop", at.map(|c| c.floor() as i32), 1.0, 1.0);
    for stack in contents_of(&live.stack) {
        let Some(stack) = hatch(&mut host, at, stack) else { continue };
        // `new ItemEntity(level, x, y, z, stack)` hops up a little.
        let motion = [f64::from(util::random_unit()) * 0.2 - 0.1, 0.2, f64::from(util::random_unit()) * 0.2 - 0.1];
        util::spawn_item(&mut host, at, &stack, motion, 0);
    }
}

/// A spawn egg in a package lets its mob out (`SpawnEggItem`, `MobSpawnType.SPAWN_EGG`): what is left of the stack.
pub(super) fn hatch(host: &mut dyn Host, at: [f64; 3], mut stack: ItemStack) -> Option<ItemStack> {
    if let Some(kind) = rules::mob_of_egg(&stack.item) {
        let middle = [at[0].floor() + 0.5, at[1].floor(), at[2].floor() + 0.5];
        let server = host.new_server();
        let level = server.level(server.dimension());
        if level.and_then(|level| level.spawn_mob(server, kind, middle, SpawnReason::SpawnItemUse)).is_some() {
            stack.count -= 1;
        }
    }
    (stack.count > 0).then_some(stack)
}

// --- what players do --------------------------------------------------------------------------

/// `PackageEntity.interact`: an empty hand takes the package.
pub(crate) fn entity_interact(host: &mut HostSide<'_>, event: &mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.kind != ENTITY {
        return None;
    }
    let mut slot = match event.hand {
        mod_api::Hand::Main => EquipmentSlot::MainHand,
        mod_api::Hand::Off => EquipmentSlot::OffHand,
    };
    if let Some(stack) = event.stack {
        let held = match host {
            HostSide::Server(host) => stack_old(&**host, stack),
            HostSide::Client(host) => stack_old(&**host, stack),
        }?;
        if rules::game_uses(&held.item) {
            return None;
        }
        // A client takes any item held at a trader for a trade and doesn't get to the off hand: that hand's turn is here.
        slot = EquipmentSlot::OffHand;
    }
    let HostSide::Server(host) = host else {
        return event.stack.is_none().then_some(InteractionResult::Success);
    };
    let host = &mut **host;
    let entity = host.entity(u32::try_from(event.entity).ok()?)?;
    let stack = box_of(&*host, entity)?;
    let taker = host.players().acting_player()?.entity();
    if host.living(taker)?.equipment(&*host, slot).is_some() {
        // Nothing free to take it with, and a lead isn't tied to it.
        return Some(InteractionResult::Consume);
    }
    if !host.living(taker)?.set_equipment(host, slot, Some(stack)).unwrap_or(false) {
        return None;
    }
    let at = entity.position(&*host)?;
    if let Some(level) = host.level(host.dimension()) {
        level.play_sound(host, "minecraft:entity.item.pickup", at, SoundSource::Players, 0.2, 0.75 + util::random_unit());
    }
    gone(host, entity);
    Some(InteractionResult::Success)
}

/// A middle click on a client: whether it was on a package, which the server is asked for.
pub(crate) fn client_pick(host: &mut dyn mod_api::ClientHost, event: &mod_api::ClientPickEvent<'_>) -> bool {
    let Some(entity) = event.entity.filter(|entity| is_one(&*host, *entity)) else { return false };
    let _ = Adapter::ClientMut(host).net_send_to_server(PICK_CHANNEL, &entity.id().to_le_bytes());
    true
}

/// Answers the middle clicks on packages of the level that ticks; the others wait for their own.
fn pick_all(host: &mut dyn ServerHost) {
    if lock(&PICKED).is_empty() {
        return;
    }
    let dimension = host.level(host.dimension()).map(|level| level.dimension());
    let mut here = Vec::new();
    for (id, package) in std::mem::take(&mut *lock(&PICKED)) {
        let Some(player) = host.player(id) else { continue };
        if player.level(&*host).map(|level| level.dimension()) == dimension {
            here.push((player, package));
        } else {
            lock(&PICKED).push((id, package));
        }
    }
    for (player, package) in here {
        if let Some(entity) = host.entity(package) {
            pick(host, player, entity);
        }
    }
}

/// `getPickResult`: a middle click picks the box itself (`Inventory.setPickedItem`, or a copy of it in creative mode).
fn pick(host: &mut dyn ServerHost, player: mod_api::PlayerRef, entity: EntityRef) -> Option<()> {
    if !is_one(&*host, entity) || player.game_mode(&*host) == Some(mod_api::GameMode::Spectator) {
        return None;
    }
    let (from, to) = (player.entity().position(&*host)?, entity.position(&*host)?);
    if (0..3).map(|i| (from[i] - to[i]).powi(2)).sum::<f64>() > rules::PICK_REACH.powi(2) {
        return None;
    }
    let stack = box_of(&*host, entity)?;
    let selected = player.selected_slot(&*host)?;
    let mut slots: Vec<Option<mod_api::ItemStack>> = vec![None; 36];
    for (slot, held) in player.inventory_slots(&*host).unwrap_or_default() {
        if let Some(place) = slots.get_mut(slot as usize) {
            *place = Some(held);
        }
    }
    let same = slots.iter().position(|held| held.as_ref().is_some_and(|held| held.is_stackable_with(&stack)));
    if let Some(slot) = same.filter(|slot| *slot < 9) {
        player.set_selected_slot(host, slot);
        return None;
    }
    let creative = player.game_mode(&*host) == Some(mod_api::GameMode::Creative);
    if same.is_none() && !creative {
        return None;
    }
    let hotbar = std::array::from_fn(|i| {
        let held = slots[i].as_ref();
        (held.is_some(), held.is_some_and(|held| !held.enchantments().is_empty()))
    });
    let to = rules::hotbar_slot(selected, hotbar);
    // What was there goes to the place of the box picked, or to the first free one.
    let away = same.or_else(|| slots.iter().position(Option::is_none));
    let put = same.map_or(stack, |slot| slots[slot].clone().expect("the slot of the box found"));
    if let Some(away) = away.filter(|away| *away != to) {
        let _ = player.set_inventory_slot(host, away as u32, slots[to].clone());
    }
    let _ = player.set_inventory_slot(host, to as u32, Some(put));
    player.set_selected_slot(host, to);
    Some(())
}

/// No hit hurts a package as it would a mob: it is told of it in its own tick.
pub(crate) fn living_incoming_damage(event: &mod_api::LivingIncomingDamageEvent<'_>) -> bool {
    if event.kind != ENTITY {
        return false;
    }
    if let Ok(id) = u32::try_from(event.entity) {
        let by = u32::try_from(event.source.causing).ok().filter(|by| *by != 0);
        lock(&TOLD).push((id, Told::Hit { kind: event.source.damage_type.to_owned(), by }));
    }
    true
}

/// `getFallSounds`; a fall doesn't harm it.
pub(crate) fn living_fall(event: &mod_api::LivingFallEvent<'_>) -> bool {
    if event.kind != ENTITY {
        return false;
    }
    if rules::lands_loudly(event.distance, event.multiplier) {
        lock(&TOLD).push((event.entity, Told::Fell));
    }
    true
}

pub(crate) fn entity_size(host: &dyn mod_api::Host, event: &mut mod_api::EntitySizeEvent<'_>) {
    if is_one(host, event.entity) {
        *event.size = rules::size(POSES.iter().position(|pose| *pose == event.pose).unwrap_or(0));
    }
}

/// `isAffectedByPotions`.
pub(crate) fn mob_effect_applicable(host: &dyn mod_api::Host, event: &mod_api::MobEffectApplicableEvent) -> Option<mod_api::EffectApplicable> {
    is_one(host, event.entity.entity()).then_some(mod_api::EffectApplicable::Deny)
}

fn is_one(host: &dyn mod_api::Host, entity: EntityRef) -> bool {
    entity.kind(host).is_some_and(|kind| kind.id(host) == ENTITY)
}

/// The game takes a package for a trader, for it is made after one: zombies and illagers don't go for it.
pub(crate) fn living_change_target(host: &dyn mod_api::Host, event: &mod_api::LivingChangeTargetEvent<'_>) -> bool {
    event.new_target.is_some_and(|target| is_one(host, target.entity()))
}

// --- what machines do -------------------------------------------------------------------------

/// `ItemHelper.fromItemEntity` of all there is in a box: the item entities, and the packages whose own box reaches in.
pub(crate) fn goods(host: &dyn Host, dimension: &str, min: [f64; 3], max: [f64; 3]) -> Vec<NativeItemEntity> {
    let mut found = host.item_entities(dimension, min, max);
    if COUNT.load(Ordering::Relaxed) > 0 {
        with_live(|all| {
            found.extend(
                all.iter()
                    .filter(|(_, live)| live.dimension == dimension && rules::meets(live.bounds(), [min, max]))
                    .map(|(id, live)| NativeItemEntity { id: *id, position: live.settling.position, stack: live.stack.clone(), pickup_delay: 0 }),
            );
        });
    }
    found
}

/// Whether a package reaches into the block `pos` (or the one above it), so that a machine that looks now and then looks now.
pub(crate) fn waits_at(dimension: &str, pos: [i32; 3]) -> bool {
    if COUNT.load(Ordering::Relaxed) == 0 {
        return false;
    }
    let min = pos.map(f64::from);
    let max = [min[0] + 1.0, min[1] + 2.0, min[2] + 1.0];
    with_live(|all| all.values().any(|live| live.dimension == dimension && rules::meets(live.bounds(), [min, max])))
}

/// `PackageEntity.centerPackage`: draws the package `id` towards `target`; true when it may go in, as anything that isn't
/// a package may at once.
pub(crate) fn settle(host: &mut dyn Host, id: u32, target: [f64; 3]) -> bool {
    let Some(settling) = with_live(|all| all.get(&id).map(|live| live.settling)) else { return true };
    let (next, ready) = rules::settle(settling, target);
    with_live(|all| {
        if let Some(live) = all.get_mut(&id) {
            live.settling = next;
            live.was = next.position[1];
        }
    });
    if let Some(entity) = host.entity(id) {
        host.entity_teleport_to(entity, next.position, Some([next.yaw, 0.0]));
        host.entity_set_velocity(entity, next.velocity);
    }
    ready
}

/// Whether `id` is a package.
pub(crate) fn is_live(id: u32) -> bool {
    COUNT.load(Ordering::Relaxed) > 0 && with_live(|all| all.contains_key(&id))
}

/// Whether the item entity or package `id` lies on something.
pub(crate) fn rests(host: &dyn Host, id: u32) -> bool {
    with_live(|all| all.get(&id).map(|live| live.grounded))
        .unwrap_or_else(|| host.entity(id).and_then(|entity| host.entity_on_ground(entity)).unwrap_or(false))
}

/// The blocks `found` is in: an item its own, a package first the one below its middle, then those its corners reach.
pub(crate) fn cells(found: &NativeItemEntity) -> Vec<[i32; 3]> {
    let [x, y, z] = found.position;
    let mut cells = vec![[x, y, z].map(|c| c.floor() as i32)];
    if let Some(half) = with_live(|all| all.get(&found.id).map(|live| f64::from(live.size[0]) / 2.0)) {
        for (dx, dz) in [(-half, -half), (-half, half), (half, -half), (half, half)] {
            cells.push([x + dx, y, z + dz].map(|c| c.floor() as i32));
        }
    }
    cells
}

/// Whether a package reaches into the box.
pub(super) fn any_in(dimension: &str, bounds: [[f64; 3]; 2]) -> bool {
    with_live(|all| all.values().any(|live| live.dimension == dimension && rules::meets(live.bounds(), bounds)))
}

/// A machine took of the item entity or package `id` all but `rest`.
pub(crate) fn taken(host: &mut dyn Host, dimension: &str, id: u32, rest: ItemStack) {
    if with_live(|all| all.contains_key(&id)) {
        if rest.count == 0 {
            with_live(|all| all.remove(&id));
            host.remove_entity(dimension, id);
        }
        return;
    }
    host.set_item_entity(dimension, id, rest);
}

/// `tossedBy`: whoever threw the package `id`, when nobody has touched it since.
pub(crate) fn tossed_by(id: u32) -> Option<u128> {
    with_live(|all| all.get(&id).and_then(|live| live.tosser))
}

// --- drawing ----------------------------------------------------------------------------------

/// Reads the boxes of the packages in view, which a frame can't.
pub(crate) fn client_tick(host: &mut dyn mod_api::ClientHost) {
    let drawn = std::mem::take(&mut lock(&VIEW).0);
    // No frame since the last tick: what is known still holds.
    if drawn.is_empty() {
        return;
    }
    let shown = drawn
        .into_iter()
        .filter_map(|id| Some((id, LOOK.get_existing(&mut *host, Holder::Entity(id)).ok()??)))
        .collect();
    lock(&VIEW).1 = shown;
}

/// What the trader's model is made of (a young one may have the last).
const TRADER: [&str; 6] = ["head", "body", "arms", "right_leg", "left_leg", "bb_main"];

/// `PackageRenderer`: the box in place of the trader; true when nothing of the game's own is to be drawn. The pose stands at the package's feet and is turned with its body.
pub(crate) fn render_living_pre(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderLivingPreEvent<'_>) -> bool {
    if event.entity.kind != ENTITY {
        return false;
    }
    let boxed = {
        let mut view = lock(&VIEW);
        view.0.insert(event.entity.id);
        view.1.get(&event.entity.id).cloned()
    };
    let Some(boxed) = boxed else { return true };
    // SAFETY: `draw` is dropped before this function returns, inside the borrow of `event.draw`.
    let mut draw = unsafe { BlockEntityDraw::new(&mut *event.draw) };
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], -event.entity.head_yaw - 90.0, [0.0; 3]);
    draw.translate([-0.5, 0.0, -0.5]);
    super::package::draw(&Adapter::Client(host), &mut draw, &boxed, None);
    draw.pop();
    // The game draws the name of a mob it draws, so a named one is only stripped.
    event.entity.custom_name.is_none() || TRADER.iter().any(|part| event.hidden.hide_named(part).is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_size_has_its_own_pose() {
        for (at, pose) in POSES.iter().enumerate() {
            assert_eq!(POSES.iter().position(|other| other == pose), Some(at));
        }
    }
}
