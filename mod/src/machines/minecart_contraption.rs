//! Minecart contraptions (`MountedContraption`, `OrientedContraptionEntity`, `MinecartContraptionItem`): a
//! structure that rides a vanilla minecart. The Cart Assembler (`cart_assembler.rs`) builds one with
//! [`assemble`] and sets it down with [`disassemble`]; a Wrench on the cart picks it up into a
//! `*_minecart_contraption` item, and the item puts it back on a rail.
//!
//! # Design
//!
//! Horizon has no entity type for a mod, so Create's `OrientedContraptionEntity` is stood in for by a
//! **carrier**: an inert chicken (`NoAI`, silent, invulnerable) that rides the cart as its passenger. A
//! chicken is a mob the game draws and tells `render_living_pre` about, and a passenger follows its
//! vehicle every frame, so the structure moves with the cart without a packet per tick. Like Create's
//! entity it is the cart's passenger, so a cart with a structure counts as occupied.
//!
//! - **Stored** on the carrier as two attachments: [`DATA`] (server only) holds Create's own layout under
//!   `Contraption` (`Moving::to_nbt`, blocks' data included) with the `InitialYaw`, the `Mode` and the
//!   `StartYaw`, and [`VIEW`] (synced to clients) the same without the blocks' data. Both are saved with the
//!   chicken, so the cart and its structure survive a reload.
//! - **Drawn** by `minecart_view.rs` from `render_living_pre`, turned to the heading the client works out
//!   from the cart's movement.
//! - **Set down** at the assembler by [`disassemble`], at the carrier's cell if the cart is destroyed
//!   (`entity_tick_post`: the carrier has no vehicle for a few ticks), or on a picked-up cart never.
//!
//! # Known differences from Create
//!
//! - The structure is not solid: nothing rides on it, stands on it or is pushed by it (the solid collider
//!   of `mod/src/solid` serves controllers that are block entities).
//! - Actors don't act on a cart's structure, and its storage isn't shared with the cart (a chest cart's
//!   chest holds what it did, and `addExtraInventories` and the furnace cart's fuel from storage are not
//!   ported). Seats don't carry riders; its blocks' own animations don't run.
//! - A structure whose carrier is hit by an `/kill @e` or a command is lost, as Create's if its entity is.
//! - A cart is picked up only by the Wrench, not by a Deployer or a dispenser, and a dispenser doesn't place
//!   the item. The data stays in the item whatever the config's pickup limit says: a structure over
//!   `PICKUP_LIMIT` bytes is refused.
//! - The carrier's hitbox is a chicken's, so a click on the structure's blocks away from the cart misses it.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use create_kinetics::rules::cart_assembler::{self as rules, Mode};
use create_kinetics::rules::contraption::{self as search, Config, Fail, State, Transform};
use create_kinetics::rules::seat;
use create_kinetics::{Axis, Dir, Pos};
use crate::compat::TextExt;
use crate::compat::{
    AttachmentCodec, AttachmentType, ComponentTypesEvent, Compound, EntityTickListenedEvent,
    EntityTickPostEvent, Flow, Holder, Hooks, Host, InteractEntityEvent, ItemStack, PlayerTickEvent, Tag, Text,
    UseItemOnEvent,
};

use super::contraption::{self as engine, HostWorld, Moving};
use crate::util;

/// The entity that rides the cart and holds the structure.
pub const CARRIER: &str = "minecraft:chicken";
/// The tag the carrier is summoned with.
pub const CARRIER_TAG: &str = "create:cart_contraption";
/// `AllDataComponents.MINECRAFT_CONTRAPTION_DATA`.
pub const COMPONENT: &str = "create:minecart_contraption_data";
const ANCHOR: &str = "create:minecart_anchor";

macro_rules! carried_type {
    ($name:ident, $key:literal, $sync:literal) => {
        pub static $name: AttachmentType<Compound> = AttachmentType {
            namespace: "create",
            name: $key,
            default: Compound::new,
            codec: Some(AttachmentCodec {
                encode: |data| Ok(data.clone()),
                decode: |data| Ok(data.clone()),
            }),
            copy_on_death: false,
            sync: $sync,
        };
    };
}

carried_type!(DATA, "cart_contraption", false);
carried_type!(VIEW, "cart_contraption_view", true);

/// A carrier has been made or seen this session: only then does the game tell this module about every
/// entity's tick.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// How many ticks each carrier has been seen with no vehicle.
static LOOSE: LazyLock<Mutex<HashMap<u32, u32>>> = LazyLock::new(Default::default);
/// Ticks without a vehicle before a carrier's structure is set down where it stands.
const LOOSE_TICKS: u32 = 10;
/// How often a player's surroundings are looked at for carriers that loaded with the world.
const DISCOVERY_EVERY: u64 = 100;
static TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct Carts;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Carts)
}

// --- what a carrier holds ---------------------------------------------------------------------------

/// A structure on a cart, as saved.
pub struct Carried {
    pub moving: Moving,
    /// `OrientedContraptionEntity.getInitialYaw`: the facing the structure was assembled at, in degrees.
    pub initial_yaw: i32,
    pub mode: Mode,
    /// The facing it starts at when it was put on a cart by its item (`createAtYaw`), none for `initial_yaw`.
    pub start_yaw: Option<i32>,
}

fn int(nbt: &Compound, key: &str) -> Option<i32> {
    match util::get(nbt, key)? {
        Tag::Int(v) => Some(*v),
        _ => None,
    }
}

/// The attachment's compound for a structure: `for_client` leaves the blocks' own data out.
pub fn write(carried: &Carried, for_client: bool) -> Compound {
    let mut nbt = Compound::new();
    nbt.insert("Contraption".into(), Tag::Compound(carried.moving.to_nbt(for_client)));
    nbt.insert("InitialYaw".into(), Tag::Int(carried.initial_yaw));
    nbt.insert("Mode".into(), Tag::Int(carried.mode.index()));
    if let Some(start) = carried.start_yaw {
        nbt.insert("StartYaw".into(), Tag::Int(start));
    }
    nbt
}

pub fn read(nbt: &Compound) -> Option<Carried> {
    let Some(Tag::Compound(contraption)) = util::get(nbt, "Contraption") else {
        return None;
    };
    Some(Carried {
        moving: Moving::from_nbt(contraption)?,
        initial_yaw: int(nbt, "InitialYaw").unwrap_or(0),
        mode: Mode::from_index(int(nbt, "Mode").unwrap_or(0)),
        start_yaw: int(nbt, "StartYaw"),
    })
}

fn carried_by(host: &mut dyn Host, carrier: u32) -> Option<Carried> {
    let nbt = DATA.get_existing(host.new_server(), Holder::Entity(carrier)).ok().flatten()?;
    read(&nbt)
}

fn store(host: &mut dyn Host, carrier: u32, carried: &Carried) -> bool {
    let data = write(carried, false);
    let view = write(carried, true);
    let server = host.new_server();
    DATA.set(&mut *server, Holder::Entity(carrier), data).is_ok()
        && VIEW.set(&mut *server, Holder::Entity(carrier), view).is_ok()
}

// --- finding things ---------------------------------------------------------------------------------

fn is_minecart(kind: &str) -> bool {
    kind.starts_with("minecraft:") && kind.ends_with("minecart")
}

fn kind_of(host: &mut dyn Host, id: u32) -> Option<String> {
    let entity = host.entity(id)?;
    host.entity_kind(entity)
}

fn position_of(host: &mut dyn Host, id: u32) -> Option<[f64; 3]> {
    let entity = host.entity(id)?;
    host.entity_position(entity)
}

fn near(host: &mut dyn Host, at: [f64; 3], radius: f64) -> Vec<u32> {
    let dimension = host.dimension();
    host.entities_in(
        dimension,
        [at[0] - radius, at[1] - radius, at[2] - radius],
        [at[0] + radius, at[1] + radius, at[2] + radius],
    )
}

/// Everything that rides `cart` (`getPassengers`).
pub fn passengers(host: &mut dyn Host, cart: u32) -> Vec<u32> {
    let Some(at) = position_of(host, cart) else { return Vec::new() };
    near(host, at, 2.0)
        .into_iter()
        .filter(|id| *id != cart && host.vehicle_of(*id) == Some(cart))
        .collect()
}

/// The carrier of `cart`: its passenger that holds a structure.
pub fn carrier_of(host: &mut dyn Host, cart: u32) -> Option<u32> {
    passengers(host, cart).into_iter().find(|id| {
        kind_of(host, *id).as_deref() == Some(CARRIER)
            && DATA.has(host.new_server(), Holder::Entity(*id)).unwrap_or(false)
    })
}

/// The cart a carrier rides, if it holds a structure.
fn cart_of(host: &mut dyn Host, carrier: u32) -> Option<u32> {
    if kind_of(host, carrier).as_deref() != Some(CARRIER)
        || !DATA.has(host.new_server(), Holder::Entity(carrier)).unwrap_or(false)
    {
        return None;
    }
    host.vehicle_of(carrier)
}

// --- assembling -------------------------------------------------------------------------------------

/// `MountedContraption.assemble` and the entity `CartAssemblerBlockEntity.assemble` puts on the cart: the
/// blocks above the assembler at `anchor` that hang together leave the world and ride `cart`. `Ok(false)`
/// when there is nothing to carry or the cart can't take it, `Err` carries what `AssemblyException` says.
pub fn assemble(
    host: &mut dyn Host,
    anchor: Pos,
    cart: u32,
    shape: &str,
    backwards: bool,
    mode: Mode,
) -> Result<bool, Fail> {
    engine::prepare(host);
    let found = {
        let Some(world) = HostWorld::new(&*host) else { return Ok(false) };
        let config = Config {
            forced: None,
            anchoring: &|p| p == anchor,
            // `addToInitialFrontier`: the search starts above the assembler.
            frontier: vec![util::add(anchor, [0, 1, 0])],
            preexisting: 0,
            known: HashSet::new(),
        };
        search::search(&world, &config)?
    };
    if found.blocks.is_empty() {
        return Ok(false);
    }
    // `capture`: the assembler itself becomes a Minecart Anchor on the rail's axis.
    let anchor_state = State::new(ANCHOR).with("axis", rules::anchor_axis(shape).name());
    let local_of = |p: Pos| [p[0] - anchor[0], p[1] - anchor[1], p[2] - anchor[2]];
    let moving = engine::capture(host, anchor, &found.blocks, &[(anchor, anchor_state)], &local_of);

    let dimension = host.dimension();
    let initial = rules::horizontal_direction(shape, backwards);
    let carried = Carried { moving, initial_yaw: rules::yaw_of(initial) as i32, mode, start_yaw: None };

    // The carrier first: if it can't ride, nothing has left the world.
    let Some(cart_uuid) = host.entity(cart).and_then(|e| host.entity_uuid(e)) else { return Ok(false) };
    let at = position_of(host, cart).unwrap_or(util::centre(anchor));
    let Some(carrier) = summon_carrier(host, at, cart_uuid) else { return Ok(false) };
    if !store(host, carrier, &carried) {
        host.remove_entity(dimension, carrier);
        return Ok(false);
    }
    // `removeBlocksFromWorld`: the anchor's cell stays (it is the assembler).
    engine::remove_from_world(host, &carried.moving, &|local| util::add(local, anchor), &mut |_, at, _| at == anchor);
    ACTIVE.store(true, Ordering::Relaxed);
    // `AllSoundEvents.CONTRAPTION_ASSEMBLE`.
    util::create_sound_at(host, "contraption_assemble", anchor, 1.0, 1.0);
    Ok(true)
}

/// Summons a carrier at `at` and sets it on the cart with `uuid`. None when the game refused.
fn summon_carrier(host: &mut dyn Host, at: [f64; 3], cart_uuid: u128) -> Option<u32> {
    let dimension = host.dimension();
    let mut nbt = Compound::new();
    nbt.insert("Tags".into(), Tag::List(vec![Tag::String(CARRIER_TAG.into())]));
    for flag in ["NoAI", "Silent", "Invulnerable", "PersistenceRequired", "NoGravity"] {
        nbt.insert(flag.into(), Tag::Byte(1));
    }
    // A chicken that never lays an egg.
    nbt.insert("EggLayTime".into(), Tag::Int(i32::MAX));
    let id = host.summon(dimension, CARRIER, at, nbt)?;
    let uuid = host.entity(id).and_then(|e| host.entity_uuid(e));
    let riding = uuid.is_some_and(|uuid| host.run_command(&seat::ride_command(dimension, uuid, cart_uuid)));
    if !riding {
        host.remove_entity(dimension, id);
        return None;
    }
    Some(id)
}

/// `CartAssemblerBlockEntity.disassemble` and `OrientedContraptionEntity.disassemble`: the structure on `cart`
/// is set down turned to the assembler at `at` (`direction` its way), its anchor on the assembler's cell, and the
/// cart is left empty. False when the cart carries nothing.
pub fn disassemble(host: &mut dyn Host, at: Pos, cart: u32, direction: Dir) -> bool {
    let Some(carrier) = carrier_of(host, cart) else { return false };
    let Some(carried) = carried_by(host, carrier) else { return false };
    let angle = rules::set_down_angle(carried.initial_yaw as f32, direction);
    set_down(host, carrier, &carried, Transform::from_angle(at, Axis::Y, angle));
    true
}

/// Puts the structure of `carrier` into the world with `transform` and removes the carrier.
fn set_down(host: &mut dyn Host, carrier: u32, carried: &Carried, transform: Transform) {
    let dimension = host.dimension();
    // `customBlockPlacement`: the Minecart Anchor is not placed, its cell is the assembler.
    engine::place_in_world(host, &carried.moving, &transform, &mut |_, _, state| state.is(ANCHOR));
    host.dismount(carrier);
    host.remove_entity(dimension, carrier);
    lock(&LOOSE).remove(&carrier);
    util::create_sound_at(host, "contraption_disassemble", transform.offset, 1.0, 1.0);
}

// --- picking a cart up and putting it back ------------------------------------------------------------

/// The saved size of a tag, for `ContraptionPickupLimiting`: a count of its bytes.
fn approximate_size(tag: &Tag) -> usize {
    match tag {
        Tag::Compound(c) => c.iter().map(|(k, v)| k.to_string_lossy().len() + 3 + approximate_size(v)).sum::<usize>() + 1,
        Tag::List(l) => l.iter().map(approximate_size).sum::<usize>() + 5,
        Tag::String(s) => s.to_string_lossy().len() + 2,
        Tag::ByteArray(b) => b.len() + 4,
        Tag::IntArray(i) => i.len() * 4 + 4,
        Tag::LongArray(l) => l.len() * 8 + 4,
        _ => 8,
    }
}

fn say(host: &mut dyn Host, player: u128, key: &str, fallback: &str) {
    host.action_bar(player, Text::translate_with_fallback(key, fallback, &[]).with_color(0xFF5555));
}

/// `MinecartContraptionItem.wrenchCanBeUsedToPickUpMinecartContraptions`.
fn pick_up(host: &mut dyn Host, player: u128, creative: bool, cart: u32, carrier: u32) -> Flow {
    let Some(kind) = kind_of(host, cart) else { return Flow::Continue };
    let Some(item) = rules::item_for_cart(&kind) else { return Flow::Continue };
    let Some(carried) = carried_by(host, carrier) else { return Flow::Continue };
    let stored = {
        let mut nbt = write(&carried, false);
        nbt.insert("InitialOrientation".into(), Tag::Int(carried.initial_yaw));
        nbt
    };
    if approximate_size(&Tag::Compound(stored.clone())) > rules::PICKUP_LIMIT {
        say(host, player, "create.contraption.minecart_contraption_too_big",
            "This Minecart Contraption is too big to be picked up");
        return Flow::Cancel;
    }
    let mut id = Compound::new();
    id.insert("id".into(), Tag::String(item.into()));
    id.insert("count".into(), Tag::Int(1));
    let Some(mut stack) = util::stack_of(&Tag::Compound(id)) else { return Flow::Continue };
    if host.set_component(&mut stack, COMPONENT, Tag::Compound(stored)).is_err() {
        return Flow::Continue;
    }
    let _ = creative;
    // `placeItemBackInInventory`.
    if let Some(left) = host.give_stack(player, stack) {
        if let Some(at) = position_of(host, cart) {
            util::spawn_item(host, at, &left, [0.0; 3], 10);
        }
    }
    let dimension = host.dimension();
    host.dismount(carrier);
    host.remove_entity(dimension, carrier);
    host.remove_entity(dimension, cart);
    lock(&LOOSE).remove(&carrier);
    Flow::Cancel
}

/// `MinecartContraptionItem.addContraptionToMinecart`: puts the structure the item holds on a new `cart`.
fn add_to_cart(host: &mut dyn Host, cart: u32, stored: &Compound, new_facing: Option<Dir>) -> bool {
    let Some(mut carried) = read(stored) else { return false };
    if let Some(initial) = int(stored, "InitialOrientation") {
        carried.initial_yaw = initial;
    }
    carried.start_yaw = new_facing.map(|d| rules::yaw_of(d) as i32);
    let Some(cart_uuid) = host.entity(cart).and_then(|e| host.entity_uuid(e)) else { return false };
    let at = position_of(host, cart).unwrap_or([0.0; 3]);
    let Some(carrier) = summon_carrier(host, at, cart_uuid) else { return false };
    if !store(host, carrier, &carried) {
        let dimension = host.dimension();
        host.remove_entity(dimension, carrier);
        return false;
    }
    ACTIVE.store(true, Ordering::Relaxed);
    true
}

fn stored_of(stack: &ItemStack) -> Option<Compound> {
    match stack.data()?.other(COMPONENT)? {
        Tag::Compound(c) => Some(c.clone()),
        _ => None,
    }
}

fn is_rail(block: &str) -> bool {
    matches!(
        block,
        "minecraft:rail"
            | "minecraft:powered_rail"
            | "minecraft:detector_rail"
            | "minecraft:activator_rail"
            | "create:controller_rail"
            | "create:cart_assembler"
    )
}

impl Hooks for Carts {
    /// `AllDataComponents.MINECRAFT_CONTRAPTION_DATA`.
    fn component_types(&self, event: &mut ComponentTypesEvent<'_>) {
        if !event.types.iter().any(|t| t == COMPONENT) {
            event.types.push(COMPONENT.to_owned());
        }
    }

    /// `MinecartContraptionItem.useOn`: the item puts a cart with its structure on the rail clicked.
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let Some(cart_kind) = rules::cart_for_item(&event.stack.item) else {
            return Flow::Continue;
        };
        let pos = event.pos;
        let block = host.block(pos);
        if !is_rail(&block) {
            // `InteractionResult.FAIL`.
            return Flow::Cancel;
        }
        let Some(stored) = stored_of(event.stack) else { return Flow::Cancel };
        let Some(player) = host.acting_player() else { return Flow::Cancel };
        if util::click_repeated_anywhere(host, player.uuid) {
            return Flow::Cancel;
        }
        util::click_taken(host, player.uuid, pos);
        let ascending = host.block_property(pos, "shape").is_some_and(|s| s.starts_with("ascending"));
        let height = rules::cart_height(ascending);
        let dimension = host.dimension();
        let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + height, f64::from(pos[2]) + 0.5];
        let Some(cart) = host.summon(dimension, cart_kind, at, Compound::new()) else {
            return Flow::Cancel;
        };
        let facing = rules::dir_of_yaw(player.yaw);
        if !add_to_cart(host, cart, &stored, Some(facing)) {
            host.remove_entity(dimension, cart);
            return Flow::Cancel;
        }
        if player.game_mode != util::CREATIVE {
            host.take_items(&event.stack.item, 1);
        }
        Flow::Cancel
    }

    /// The Wrench on a cart that carries a structure, or on the structure's carrier.
    fn interact_entity(&self, host: &mut dyn Host, event: &mut InteractEntityEvent<'_>) -> Flow {
        let Some(stack) = event.stack else { return Flow::Continue };
        if &*stack.item != util::WRENCH || !event.main_hand {
            return Flow::Continue;
        }
        let Ok(id) = u32::try_from(event.entity) else { return Flow::Continue };
        let (cart, carrier) = if event.kind == CARRIER {
            let Some(cart) = cart_of(host, id) else { return Flow::Continue };
            (cart, id)
        } else if is_minecart(event.kind) {
            let Some(carrier) = carrier_of(host, id) else { return Flow::Continue };
            (id, carrier)
        } else {
            return Flow::Continue;
        };
        let Some(player) = host.acting_player() else { return Flow::Continue };
        if util::click_repeated_anywhere(host, player.uuid) {
            return Flow::Cancel;
        }
        util::click_taken(host, player.uuid, [0, 0, 0]);
        pick_up(host, player.uuid, player.game_mode == util::CREATIVE, cart, carrier)
    }

    fn entity_tick_listened(&self, _: &mut dyn Host, event: &mut EntityTickListenedEvent) {
        if ACTIVE.load(Ordering::Relaxed) {
            event.listened = true;
        }
    }

    /// A carrier whose cart is gone (broken, killed, unloaded away) sets its structure down where it stands, as
    /// `OrientedContraptionEntity.stopRiding` disassembles it.
    fn entity_tick_post(&self, host: &mut dyn Host, event: &mut EntityTickPostEvent<'_>) {
        if event.kind != CARRIER {
            return;
        }
        let id = event.entity;
        if !DATA.has(host.new_server(), Holder::Entity(id)).unwrap_or(false) {
            return;
        }
        if host.vehicle_of(id).is_some() {
            lock(&LOOSE).remove(&id);
            return;
        }
        let waited = {
            let mut loose = lock(&LOOSE);
            let n = loose.entry(id).or_insert(0);
            *n += 1;
            *n
        };
        if waited < LOOSE_TICKS {
            return;
        }
        let Some(carried) = carried_by(host, id) else { return };
        let Some(at) = position_of(host, id) else { return };
        let cell = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        set_down(host, id, &carried, Transform::translation(cell));
    }

    /// Carriers that loaded with the world switch the entity tick on (`ACTIVE`).
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        if ACTIVE.load(Ordering::Relaxed) {
            return;
        }
        let n = TICKS.fetch_add(1, Ordering::Relaxed);
        if n % DISCOVERY_EVERY != 0 {
            return;
        }
        let Some(player) = host.acting_player() else { return };
        let found = near(host, player.position, 48.0).into_iter().any(|id| {
            kind_of(host, id).as_deref() == Some(CARRIER)
                && DATA.has(host.new_server(), Holder::Entity(id)).unwrap_or(false)
        });
        if found {
            ACTIVE.store(true, Ordering::Relaxed);
        }
    }
}
