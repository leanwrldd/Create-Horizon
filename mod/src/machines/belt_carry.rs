//! Players, mobs and other entities riding the Mechanical Belt (`BeltBlock.entityInside`,
//! `BeltMovementHandler.transportEntity`). The rules are `create_kinetics::rules::belt_carry`; this
//! reads the world, asks them how far Create would move the entity this tick, and moves it.
//!
//! - **A player** is moved by their own client, as in Create, right after their own move ([`client_tick`]). The server
//!   only keeps the way down a slope from counting as a fall.
//! - **Everything else** is moved by the server after its own tick (`EntityRef::displace`).
//!
//! Known differences from Create, for the README:
//! - What has a rider (a boat, a minecart, a saddled horse) can't be moved so: it is pushed, and eases up to the belt's speed.
//! - Whether a mob walks isn't told: one that moves by itself is taken to, and isn't pulled towards the belt's line.
//! - Item entities and packages join the belt as items instead. Experience orbs stay where they are: the game doesn't tell of
//!   their ticks.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::sync::atomic::{AtomicBool, Ordering};

use create_kinetics::Pos;
use create_kinetics::rules::belt_carry::{self, Carry, GROUND_FRICTION, Riding};
use mod_api::{EntityRef, MoveCause};

use crate::belt;
use crate::compat::{
    Adapter, EntityTickListenedEvent, EntityTickPostEvent, Hooks, Host, MovementInputEvent, PlayerTickEvent,
    ServerTickEvent, ServerTickPhase,
};

const STEP_HEIGHT: &str = "minecraft:step_height";
/// A mob slower than this by itself stands.
const STANDS: f64 = 0.003;

/// What rides a belt on the server, by entity id, and the server tick it was last seen in.
static RIDERS: Mutex<Option<HashMap<u32, (Riding, u64)>>> = Mutex::new(None);
/// The client's own player on a belt.
static OWN: Mutex<Option<Riding>> = Mutex::new(None);
/// Whether the client's player is walking (`xxa`, `zza`).
static WALKING: AtomicBool = AtomicBool::new(false);

struct BeltCarry;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(BeltCarry)
}

/// The belt block an entity touches, if any, and the one that carries it (`BeltBlockEntity.passengers`).
fn ride(
    host: &dyn Host,
    now: Option<Riding>,
    feet: [f64; 3],
    [min, max]: [[f64; 3]; 2],
    on_ground: bool,
) -> Option<Riding> {
    let touched = belt_carry::cells_touched(feet, min, max, on_ground)
        .into_iter()
        .find(|&cell| belt::surface(host, cell).is_some());
    Riding::tick(now, touched, |pos| belt::surface(host, pos).map(|belt| belt.slope))
}

/// The move the belt at `pos` makes this tick (`transportEntity`), or none where it leaves the entity alone.
fn carry(host: &dyn Host, pos: Pos, feet: [f64; 3], standing: bool) -> Option<Carry> {
    // "Don't fight other Belts".
    let own = belt_carry::feet_cell(feet);
    if own != pos && host.block(own) == belt::ID {
        return None;
    }
    belt_carry::carry(&belt::surface(host, pos)?, feet, standing)
}

/// Whether something stands right ahead (`transportEntity`'s "Entity Collisions").
fn blocked(host: &dyn mod_api::Host, entity: EntityRef, carry: &Carry, [min, max]: [[f64; 3]; 2]) -> bool {
    let Some([min, max]) = belt_carry::ahead(carry, min, max) else {
        return false;
    };
    let Some(others) = host.level(host.dimension()).and_then(|level| level.entities_in(host, min, max)) else {
        return false;
    };
    others.into_iter().any(|other| {
        other != entity
            && other.root_vehicle(host) != Some(entity)
            && other.kind(host).is_some_and(|kind| belt_carry::in_the_way(&kind.id(host).to_string()))
    })
}

/// Whether the entity is still over a belt (`movedPastEndingSlope`).
fn over_belt(host: &dyn Host, feet: [f64; 3]) -> bool {
    let at = belt_carry::feet_cell(feet);
    host.block(at) == belt::ID || host.block([at[0], at[1] - 1, at[2]]) == belt::ID
}

/// `DivingBootsItem.isWornBy`: heavy enough to stay put.
fn wears_diving_boots(host: &dyn mod_api::Host, entity: EntityRef) -> bool {
    let boots = host.living(entity).and_then(|living| living.equipment(host, mod_api::EquipmentSlot::Feet));
    boots.is_some_and(|boots| create_kinetics::rules::diving::is_diving_boots(&boots.item().id(host).to_string()))
}

/// The client's player, after its own move, which left it on the ground or not.
pub(crate) fn client_tick(host: &mut dyn mod_api::ClientHost, player: mod_api::PlayerRef, on_ground: bool) {
    if host.local_player() != Some(player) {
        return;
    }
    let before = *OWN.lock().unwrap_or_else(PoisonError::into_inner);
    let after = carry_player(host, player, on_ground, before);
    *OWN.lock().unwrap_or_else(PoisonError::into_inner) = after;
}

fn carry_player(
    host: &mut dyn mod_api::ClientHost,
    player: mod_api::PlayerRef,
    on_ground: bool,
    now: Option<Riding>,
) -> Option<Riding> {
    let entity = player.entity();
    let feet = entity.position(&*host)?;
    let bounds = entity.bounding_box(&*host)?;
    let riding = ride(&Adapter::Client(&*host), now, feet, bounds, on_ground)?;
    let sneaking = entity.is_shift_key_down(&*host).unwrap_or(false) && !super::cardboard_armor::hidden(&*host, player);
    let flying = player.abilities(&*host).is_some_and(|abilities| abilities.flying);
    if player.is_spectator(&*host)?
        || entity.vehicle(&*host).is_some()
        || !belt_carry::can_ride(sneaking, flying)
        || wears_diving_boots(&*host, entity)
    {
        return None;
    }
    let Some(carry) = carry(&Adapter::Client(&*host), riding.pos, feet, !WALKING.load(Ordering::Relaxed)) else {
        return Some(riding);
    };
    if blocked(&*host, entity, &carry, bounds) {
        host.set_local_player_velocity([0.0; 3]);
        return Some(riding.held());
    }
    let velocity = entity.velocity(&*host)?;
    for step in belt_carry::steps(&carry) {
        let _ = host.move_local_player_by(step);
    }
    let over = carry.on_slope
        && entity.position(&*host).is_some_and(|feet| over_belt(&Adapter::Client(&*host), feet));
    if over {
        let _ = host.move_local_player_by([0.0, belt_carry::lift(&carry), 0.0]);
    }
    host.set_local_player_velocity(if over { carry.movement } else { velocity });
    host.set_local_player_on_ground(true);
    Some(riding)
}

/// An entity of the server's, after its own tick.
fn carry_entity(host: &mut dyn Host, entity: EntityRef, now: Option<Riding>) -> Option<Riding> {
    let server = host.new_host();
    let feet = entity.position(server)?;
    let bounds = entity.bounding_box(server)?;
    let on_ground = entity.on_ground(server).unwrap_or(false);
    let riding = ride(&*host, now, feet, bounds, on_ground)?;
    let server = host.new_host();
    if entity.is_passenger(server).unwrap_or(false)
        || !belt_carry::can_ride(entity.is_shift_key_down(server).unwrap_or(false), false)
        || wears_diving_boots(server, entity)
    {
        return None;
    }
    let velocity = entity.velocity(server).unwrap_or([0.0; 3]);
    let ridden = entity.passengers(server).is_some_and(|riders| !riders.is_empty());
    let standing = velocity[0].hypot(velocity[2]) < STANDS;
    let Some(carry) = carry(&*host, riding.pos, feet, standing) else {
        return Some(riding);
    };
    let server = host.new_server();
    if let Some(living) = server.living(entity)
        && let Some(slowness) = server.effect_key("minecraft:slowness")
    {
        // "Lock entities in place".
        living.add_effect(server, &mod_api::ActiveEffect::new(slowness, 10, 1, false, false, false));
    }
    if blocked(&*server, entity, &carry, bounds) {
        entity.set_velocity(server, [0.0; 3]);
        return Some(riding.held());
    }
    entity.reset_fall_distance(server);
    if ridden {
        host.entity_push(entity, belt_carry::push(&carry, GROUND_FRICTION));
        return Some(riding);
    }
    for step in belt_carry::steps(&carry) {
        step_by(server, entity, step);
    }
    let after = entity.position(&*server);
    if carry.on_slope && after.is_some_and(|feet| over_belt(&*host, feet)) {
        let server = host.new_server();
        let lift = belt_carry::lift(&carry);
        if lift != 0.0 {
            entity.displace(server, [0.0, lift, 0.0], MoveCause::SelfMovement);
        }
        entity.set_velocity(server, carry.movement);
    }
    Some(riding)
}

/// One `Entity.move` with a step height of a block, which Create gives a mob for it. Only asked for where the mob's own
/// didn't do: each change of an attribute is sent to everyone near.
fn step_by(server: &mut dyn mod_api::ServerHost, entity: EntityRef, step: [f64; 3]) {
    let Some(moved) = entity.displace(server, step, MoveCause::SelfMovement) else {
        return;
    };
    let rest = [step[0] - moved[0], 0.0, step[2] - moved[2]];
    if rest[0].abs().max(rest[2].abs()) < 1.0e-5 {
        return;
    }
    if let Some(living) = server.living(entity)
        && let Some(height) = living.attribute_base(&*server, STEP_HEIGHT)
        && height < 1.0
        && living.set_attribute_base(server, STEP_HEIGHT, 1.0)
    {
        entity.displace(server, rest, MoveCause::SelfMovement);
        living.set_attribute_base(server, STEP_HEIGHT, height);
    }
}

impl Hooks for BeltCarry {
    /// Counts server ticks, for what only matters while a belt moves (`belt::recently_moving`), and forgets who is gone.
    fn server_tick(&self, _: &mut dyn Host, event: &mut ServerTickEvent<'_>) {
        if let ServerTickPhase::ServerTickStart { world_running: true } = event.phase {
            let now = belt::next_tick();
            if let Some(riders) = &mut *RIDERS.lock().unwrap_or_else(PoisonError::into_inner) {
                riders.retain(|_, (_, seen)| now.saturating_sub(*seen) < 5);
            }
        }
    }

    /// Mobs are told of only while a belt that carries things has turned lately: the game keeps no
    /// list of ticking entities otherwise.
    fn entity_tick_listened(&self, _: &mut dyn Host, event: &mut EntityTickListenedEvent) {
        if belt::recently_moving() {
            event.listened = true;
        }
    }

    /// An entity that ticked: a belt under it moves it (an item or a package goes onto it instead).
    fn entity_tick_post(&self, host: &mut dyn Host, event: &mut EntityTickPostEvent<'_>) {
        if !belt::recently_moving()
            || matches!(event.kind, "minecraft:item" | "minecraft:player" | create_kinetics::rules::package_entity::ENTITY)
        {
            return;
        }
        let Some(entity) = host.entity(event.entity) else {
            return;
        };
        let now = {
            let mut riders = RIDERS.lock().unwrap_or_else(PoisonError::into_inner);
            riders.as_mut().and_then(|riders| riders.remove(&event.entity)).map(|(riding, _)| riding)
        };
        if let Some(riding) = carry_entity(host, entity, now) {
            let mut riders = RIDERS.lock().unwrap_or_else(PoisonError::into_inner);
            riders.get_or_insert_default().insert(event.entity, (riding, belt::tick_now()));
        }
    }

    /// The server's half of a player on a belt: what it takes them down is no fall (`entityIn.fallDistance = 0`).
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        if !belt::recently_moving() {
            return;
        }
        let Some(player) = host.acting_player() else {
            return;
        };
        let own = belt_carry::feet_cell(player.position);
        let carried = |at: Pos| carry(&*host, at, player.position, false).is_some();
        // In the air over a belt it is still falling.
        if player.sneaking || player.flying || !(carried(own) || player.on_ground && carried([own[0], own[1] - 1, own[2]])) {
            return;
        }
        let server = host.new_server();
        let Some(me) = server.player(player.uuid).map(|player| player.entity()) else {
            return;
        };
        let rode = {
            let mut riders = RIDERS.lock().unwrap_or_else(PoisonError::into_inner);
            let now = (Riding { pos: own, ticks: 0 }, belt::tick_now());
            riders.get_or_insert_default().insert(me.id(), now).is_some()
        };
        // Not in the tick it lands in: the game is yet to hurt it for that fall.
        if rode {
            me.reset_fall_distance(server);
        }
    }

    /// Whether the client's player walks, which the pull towards the belt's line gives way to.
    fn movement_input(&self, _: &dyn Host, event: &mut MovementInputEvent) {
        WALKING.store(event.forward != 0.0 || event.strafe != 0.0, Ordering::Relaxed);
    }
}
