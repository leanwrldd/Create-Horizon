//! Seats (`SeatBlock`, `SeatEntity`): sixteen coloured cushions a player sits on; a dye recolours one.
//! The rules are `create_kinetics::rules::seat`; this reads the world and applies what they say.
//!
//! How a player sits: Create makes a `SeatEntity` and `startRiding`s it. Horizon has no entity for
//! a mod, but `/ride` seats a player on a `minecraft:marker` (an entity it keeps as data, with no
//! size and no model), so a click queues a request, and the level's tick summons the marker where
//! `SeatEntity.setPos` stands and runs `ride <player> mount <marker>` (a command can't run inside
//! a player's hook). The marker goes when the rider gets off, as `SeatEntity.tick` discards the
//! entity. Type-checked and unit-tested only: not yet played.
//!
//! Known differences from Create, for the README:
//! - A mob on a free seat sits down (`updateEntityAfterFallOn`: [`step_on`]) a tick after it stood there. Tamed animals
//!   don't take their sitting pose. A player's click seats the player, or a mob they lead (`SeatBlock.getLeashed`:
//!   [`leashed_by`]).
//! - A dropped item doesn't bounce off a seat; a mob does off a taken one (`bounce.rs`). A player doesn't in Create, nor is
//!   their fall softened: they stand 3/16 up, and the game asks the block 0.2 below their feet, which is
//!   the one under the seat.
//! - A mob seated on a moving structure sits without `getCustomEntitySeatOffset`.
//! - A rider is taken off a seat that was broken or recoloured to nothing within a few ticks; a
//!   seat whose rider the server can't see (a player missing from `server_players`) keeps its marker
//!   until the next click on that seat replaces it. A marker is saved with the world while someone sits
//!   there, as Create's `SeatEntity`; when it loads ([`entity_join_level`]) it is put back on its seat, or on
//!   the seat of the structure that has one there, and goes if nobody sits on it ([`take_back`]).
//! - A rider gets off by sneaking, as Create's; they land on the seat, not 0.5 above it.
//! - Clicking a seat that is part of a structure is `structure_click.rs`.
//!
//! # Riders on moving structures
//!
//! `Contraption.getSeats` / `AbstractContraptionEntity.addSittingPassenger`: a player sitting on a
//! seat that a piston, bearing, pulley, gantry or elevator picks up stays seated and goes with it.
//! The marker the rider sits on is kept (not discarded when its block vanishes) and each tick of
//! the controller's actors (`actor::tick`, which calls [`carry`]) it is teleported to where the
//! seat block is (the structure's pose, turned), the rider following it as a passenger. When the
//! structure is set down (`actor::stop` calls [`release`]) the marker is put on the nearest free
//! seat block that now stands there (`rules::settle_cell`) and the rider stays sitting; with none
//! the rider is dismounted. Differences: the rider moves in 20 Hz steps (the marker is teleported
//! each tick; the structure is drawn smoothly) and stays upright on a turning structure. A structure assembled from under a seated player is
//! matched by the seat's cell (`anchor + local`). Not played.
//! - The seat's shape: its outline is Create's 8/16, its collision 6/16, and 3/16 for a player
//!   (`AllShapes.SEAT*`).

use std::sync::{Mutex, OnceLock};

use create_kinetics::rules::seat::{self as rules, Click, Rider};
use create_kinetics::rules::trains::train_passengers::{
    Candidate, LeashCandidate, can_be_picked_up, first_leashed, leash_search_box,
};
use create_kinetics::Pos;
use crate::compat::{Compound, Flow, Hooks, Host, LevelTickPostEvent, RightClickBlockEvent, Tag};

use crate::machines::encased;
use super::contraption::Moving;
use super::portable_interface_motion::Pose;
use crate::util;

/// What the rider sits on: see [`rules::SEAT_ENTITY`] (a `minecraft:marker` can't be ridden).
const MARKER: &str = rules::SEAT_ENTITY;
/// How often the riders are looked at, in ticks.
const SWEEP: i64 = 5;

struct Seats;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Seats)
}

struct Request {
    dimension: String,
    pos: Pos,
    /// Who rides: a player's uuid, or a mob's (`mob` is then its entity id).
    player: u128,
    /// A mob seated by a carriage (`SeatInteractionBehaviour.handleEntityCollision`), by entity id.
    mob: Option<u32>,
    /// A seat of a moving structure (`controller`, `local`) and where its marker goes now.
    moving: Option<(Pos, Pos, [f64; 3])>,
}

struct Seat {
    dimension: String,
    pos: Pos,
    player: u128,
    /// The rider is a mob, by entity id.
    mob: Option<u32>,
    id: u32,
    made: i64,
    carry: Carry,
    /// Where the marker was last put while carried.
    last: [f64; 3],
    /// Where the rider sat down (`ContraptionMountLocation`); from the save on, where the seat was when it loaded.
    mounted: [f64; 3],
    /// Since when the seat's block isn't there (0: it is).
    missing: i64,
}

/// What carries a seat's marker.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Carry {
    /// The seat block stands in the world.
    No,
    /// The seat is part of the structure of this controller, at this local position.
    Moving { controller: Pos, local: Pos },
    /// The structure this was `of` (controller and local position) was set down at the game time `since` (-1: not
    /// stamped yet); the marker looks for the seat block it landed on.
    Released { since: i64, of: (Pos, Pos) },
}

/// A seat whose block went (a structure picked it up) keeps its marker this long to be claimed.
const MISSING_TICKS: i64 = 40;
/// How long a released marker looks for its seat block.
const SETTLE_TICKS: i64 = 20;

#[derive(Default)]
struct Book {
    pending: Vec<Request>,
    seats: Vec<Seat>,
    /// Armor stands that joined a level since the last tick (dimension, entity id): seat markers among them are taken back.
    joined: Vec<(String, u32)>,
    /// Markers that loaded with the world and have no seat yet.
    returned: Vec<Returned>,
    /// The mobs that stood on a seat since the last tick: dimension, seat, entity id.
    landed: Vec<(String, Pos, u32)>,
}

/// A marker that loaded with the world: its dimension, entity id and the game time it was seen.
#[derive(Clone)]
struct Returned {
    dimension: String,
    id: u32,
    since: i64,
}

static BOOK: Mutex<Book> = Mutex::new(Book {
    pending: Vec::new(),
    seats: Vec::new(),
    joined: Vec::new(),
    returned: Vec::new(),
    landed: Vec::new(),
});

/// Notes the armor stands that load with the world ([`take_back`] looks at them in the level's tick).
pub(crate) fn entity_join_level(event: &mod_api::EntityJoinLevelEvent<'_>) {
    if event.kind == MARKER
        && let Ok(mut book) = BOOK.lock()
    {
        book.joined.push((event.dimension.to_owned(), event.entity));
    }
}

/// Who sits on a marker: their uuid, and their entity id when it is a mob.
fn rider_of(host: &mut dyn Host, marker: u32) -> Option<(u128, Option<u32>)> {
    let entity = host.entity(marker)?;
    let passenger = entity.passengers(host.new_host())?.into_iter().next()?;
    let player = host.entity_kind(passenger).as_deref() == Some("minecraft:player");
    let uuid = host.entity_uuid(passenger)?;
    Some((uuid, (!player).then(|| passenger.id())))
}

/// The markers saved with the world find their seats again (`SeatEntity` is saved and goes on where it was): one on a
/// seat block is that block's, one on a structure waits for it ([`carry_points`]), an empty one goes.
fn take_back(host: &mut dyn Host, dimension: &str, now: i64) {
    let joined: Vec<u32> = match BOOK.lock() {
        Ok(mut book) => {
            if book.joined.is_empty() && book.returned.is_empty() {
                return;
            }
            let (mine, rest): (Vec<_>, Vec<_>) = book.joined.drain(..).partition(|(d, _)| d == dimension);
            book.joined = rest;
            // The ones this session made are in the book.
            mine.into_iter().map(|(_, id)| id).filter(|id| book.seats.iter().all(|s| s.id != *id)).collect()
        }
        Err(_) => return,
    };
    for id in joined {
        let tagged = host
            .entity(id)
            .and_then(|e| e.tags(host.new_host()))
            .is_some_and(|tags| tags.iter().any(|t| t == rules::MARKER_TAG));
        if tagged && let Ok(mut book) = BOOK.lock() {
            book.returned.retain(|r| r.id != id);
            book.returned.push(Returned { dimension: dimension.to_owned(), id, since: now });
        }
    }
    let waiting: Vec<Returned> = BOOK
        .lock()
        .map(|book| book.returned.iter().filter(|r| r.dimension == dimension).cloned().collect())
        .unwrap_or_default();
    for marker in waiting {
        let at = host.entity(marker.id).and_then(|e| host.entity_position(e));
        let Some(at) = at else {
            // Unloaded again: it comes back as a new one.
            forget_returned(marker.id);
            continue;
        };
        let pos = at.map(|c| c.floor() as i32);
        let who = rider_of(host, marker.id);
        let seat = rules::colour_of_block(&host.block(pos)).is_some();
        let taken = seats_at(dimension, pos).iter().any(|s| s.carry == Carry::No);
        match rules::returned(now - marker.since, who.is_some(), seat, taken) {
            rules::Return::Wait => {}
            rules::Return::Block => {
                if let Some(who) = who {
                    adopt(dimension, marker.id, who, pos, Carry::No, at, now);
                }
            }
            rules::Return::Discard => {
                forget_returned(marker.id);
                let passenger = host.entity(marker.id).and_then(|e| e.passengers(host.new_host()));
                for passenger in passenger.into_iter().flatten() {
                    host.dismount(passenger.id());
                }
                host.remove_entity(dimension, marker.id);
            }
        }
    }
}

fn forget_returned(id: u32) {
    if let Ok(mut book) = BOOK.lock() {
        book.returned.retain(|r| r.id != id);
    }
}

/// A loaded marker is a seat's again.
fn adopt(dimension: &str, id: u32, who: (u128, Option<u32>), pos: Pos, carry: Carry, at: [f64; 3], now: i64) {
    if let Ok(mut book) = BOOK.lock() {
        book.returned.retain(|r| r.id != id);
        book.seats.push(Seat {
            dimension: dimension.to_owned(),
            pos,
            player: who.0,
            mob: who.1,
            id,
            made: now,
            carry,
            last: at,
            mounted: at,
            missing: 0,
        });
    }
}

/// The markers that loaded with the world where this structure has free seats become theirs.
fn reclaim(host: &mut dyn Host, dimension: &str, controller: Pos, points: &[(Pos, [f64; 3])]) {
    let (waiting, taken): (Vec<u32>, Vec<Pos>) = match BOOK.lock() {
        Ok(book) => {
            let waiting: Vec<u32> = book.returned.iter().filter(|r| r.dimension == dimension).map(|r| r.id).collect();
            if waiting.is_empty() {
                return;
            }
            let taken = book.seats.iter().filter(|s| s.dimension == dimension);
            let taken = taken.filter_map(|s| match s.carry {
                Carry::Moving { controller: c, local } if c == controller => Some(local),
                _ => None,
            });
            (waiting, taken.collect())
        }
        Err(_) => return,
    };
    let mut markers = Vec::new();
    for id in waiting {
        let at = host.entity(id).and_then(|e| host.entity_position(e));
        if let Some(at) = at
            && let Some(who) = rider_of(host, id)
        {
            markers.push((id, who, at));
        }
    }
    let free: Vec<&(Pos, [f64; 3])> = points.iter().filter(|(local, _)| !taken.contains(local)).collect();
    let stands: Vec<[f64; 3]> = markers.iter().map(|m| m.2).collect();
    let wanted: Vec<[f64; 3]> = free.iter().map(|p| p.1).collect();
    let now = util::game_time(host);
    for (m, p) in rules::reclaim(&stands, &wanted) {
        let (id, who, at) = markers[m];
        let pos = at.map(|c| c.floor() as i32);
        adopt(dimension, id, who, pos, Carry::Moving { controller, local: free[p].0 }, at, now);
    }
}

/// The seat blocks, noted at registration: [`step_on`] is asked for every step of every entity.
static BLOCKS: OnceLock<Vec<mod_api::BlockKey>> = OnceLock::new();

/// Notes which blocks are seats (from `Hooks::register`).
pub(crate) fn note_blocks(blocks: Vec<mod_api::BlockKey>) {
    let _ = BLOCKS.set(blocks);
}

fn is_seat(state: mod_api::BlockState) -> bool {
    BLOCKS.get().is_some_and(|blocks| blocks.contains(&state.block()))
}

/// `Block.stepOn`: a mob on a seat is remembered for the level's tick, which has a host to seat it with.
pub(crate) fn step_on(event: &mod_api::BlockStepOnEvent<'_>) {
    if !is_seat(event.state) || matches!(event.kind, "minecraft:player" | "minecraft:item") {
        return;
    }
    let Ok(id) = u32::try_from(event.entity) else { return };
    if let Ok(mut book) = BOOK.lock()
        && !book.landed.iter().any(|(_, _, other)| *other == id)
    {
        book.landed.push((event.dimension.to_owned(), event.position, id));
    }
}

/// `SeatBlock.getBlockPathType`: mobs keep off seats on their way elsewhere, as they do off rails.
pub(crate) fn path_type(event: &mod_api::BlockPathTypeEvent) -> Option<mod_api::PathType> {
    is_seat(event.state).then_some(mod_api::PathType::Rail)
}

/// `SeatBlock.fallOn`.
pub(crate) fn fall_on(event: &mut mod_api::FallOnEvent<'_>) {
    if is_seat(event.state) {
        event.damage = rules::fall_damage(event.distance, event.damage);
    }
}

/// `SeatBlock.updateEntityAfterFallOn` for the mobs that stood on a seat: a free one takes the first of them.
fn seat_landed(host: &mut dyn Host, dimension: &str) {
    let landed: Vec<(Pos, u32)> = match BOOK.lock() {
        Ok(mut book) => {
            let (mine, rest): (Vec<_>, Vec<_>) = book.landed.drain(..).partition(|(d, _, _)| d == dimension);
            book.landed = rest;
            mine.into_iter().map(|(_, pos, id)| (pos, id)).collect()
        }
        Err(_) => return,
    };
    for (pos, id) in landed {
        // `isSeatOccupied`: any seat entity there, whoever is on it.
        if rules::colour_of_block(&host.block(pos)).is_none() || !seats_at(dimension, pos).is_empty() {
            continue;
        }
        let Some(entity) = host.entity(id) else { continue };
        let Some(kind) = host.entity_kind(entity) else { continue };
        let candidate =
            Candidate { kind: &kind, player: false, living: host.living(entity).is_some(), ignored: false };
        if !can_be_picked_up(&candidate) || host.vehicle_of(id).is_some() {
            continue;
        }
        let Some(uuid) = host.entity_uuid(entity) else { continue };
        if let Ok(mut book) = BOOK.lock()
            && !book.pending.iter().any(|r| r.player == uuid || (r.dimension == dimension && r.pos == pos))
        {
            book.pending.push(Request { dimension: dimension.to_owned(), pos, player: uuid, mob: Some(id), moving: None });
        }
    }
}

/// `updateEntityAfterFallOn`: whether a mob of `kind` that lands on the seat at `pos` is thrown back, since someone sits
/// there (`isSeatOccupied`) or no seat takes one of its kind. The question names no dimension: a taken seat at the same
/// place in another counts.
pub(crate) fn turns_away(pos: Pos, kind: &str) -> bool {
    let candidate = Candidate { kind, player: kind == "minecraft:player", living: true, ignored: false };
    !can_be_picked_up(&candidate) || BOOK.lock().is_ok_and(|book| book.seats.iter().any(|seat| seat.pos == pos))
}

/// Where the marker of a rider stands on the seat block at `pos`; `mob` is the rider's entity id if it is one.
fn marker_at(host: &dyn Host, pos: Pos, mob: Option<u32>) -> [f64; 3] {
    let mut at = rules::marker_position(pos);
    if let Some(kind) = mob.and_then(|id| host.entity(id)).and_then(|entity| host.entity_kind(entity)) {
        at[1] += rules::custom_offset(&kind);
    }
    at
}

/// Whether the player of `seat` still rides its marker.
fn rider(host: &dyn Host, seat: &Seat) -> Rider {
    if let Some(mob) = seat.mob {
        // A mob that is gone (killed, unloaded) rides nothing.
        return match host.vehicle_of(mob) {
            Some(vehicle) if vehicle == seat.id => Rider::Riding,
            _ => Rider::Off,
        };
    }
    let players = host.server_players();
    let Some(player) = players.iter().find(|p| p.uuid == seat.player) else {
        return Rider::Unknown;
    };
    match u32::try_from(player.entity_id).ok().and_then(|id| host.vehicle_of(id)) {
        Some(vehicle) if vehicle == seat.id => Rider::Riding,
        _ => Rider::Off,
    }
}

/// The rider's entity id: a mob's, or the player's.
fn rider_entity(host: &dyn Host, seat: &Seat) -> Option<u32> {
    seat.mob.or_else(|| {
        host.server_players().iter().find(|p| p.uuid == seat.player).and_then(|p| u32::try_from(p.entity_id).ok())
    })
}

impl Seat {
    fn copy(&self) -> Seat {
        Seat { dimension: self.dimension.clone(), ..*self }
    }
}

/// The markers made for the seat block at `pos`.
fn seats_at(dimension: &str, pos: Pos) -> Vec<Seat> {
    BOOK.lock()
        .map(|book| book.seats.iter().filter(|s| s.dimension == dimension && s.pos == pos).map(Seat::copy).collect())
        .unwrap_or_default()
}

/// The players now riding the seat block at `pos`, for the Entity Name display source
/// (`EntityNameDisplaySource`).
pub(super) fn riders_at(host: &dyn Host, dimension: &str, pos: Pos) -> Vec<u128> {
    seats_at(dimension, pos)
        .iter()
        .filter(|seat| rider(host, seat) == Rider::Riding)
        .map(|seat| seat.player)
        .collect()
}

/// Everyone riding a seat block that stands in the level, by entity id.
pub(super) fn sitting(host: &dyn Host, dimension: &str) -> Vec<u32> {
    let seats: Vec<Seat> = BOOK
        .lock()
        .map(|book| book.seats.iter().filter(|s| s.dimension == dimension && s.carry == Carry::No).map(Seat::copy).collect())
        .unwrap_or_default();
    seats.iter().filter(|seat| rider(host, seat) == Rider::Riding).filter_map(|seat| rider_entity(host, seat)).collect()
}

/// `SeatBlock.getLeashed`: the first mob within ten blocks of the player that is on the player's lead and can be picked
/// up, as its entity id and uuid. `player_entity` is the player's entity id.
pub(super) fn leashed_by(host: &mut dyn Host, player: u128, player_entity: i32) -> Option<(u32, u128)> {
    let _ = player;
    let me = u32::try_from(player_entity).ok()?;
    let player_ref = host.entity(me)?;
    let [lo, hi] = leash_search_box(host.entity_bounding_box(player_ref)?);
    let dimension = host.dimension().to_owned();
    let mut found: Vec<(u32, String, bool, bool)> = Vec::new();
    for id in host.entities_in(&dimension, lo, hi) {
        let Some(entity) = host.entity(id) else { continue };
        let Some(kind) = host.entity_kind(entity) else { continue };
        // `mob.getLeashHolder() == player`: the holder is read from the game's own lead.
        let led = matches!(entity.leash_holder(host.new_host()), Some(mod_api::LeashHolder::Entity(holder)) if holder.id() == me);
        found.push((id, kind.clone(), led, host.living(entity).is_some()));
    }
    let candidates: Vec<LeashCandidate<'_>> = found
        .iter()
        .map(|(_, kind, led, living)| LeashCandidate {
            // `instanceof Mob`: a boat takes a lead too but is not living, and a player or armor stand is never led.
            mob: *living && kind != "minecraft:player" && kind != "minecraft:armor_stand",
            led_by_player: *led,
            candidate: Candidate { kind, player: kind == "minecraft:player", living: *living, ignored: false },
        })
        .collect();
    let index = first_leashed(&candidates)?;
    let id = found[index].0;
    let uuid = host.entity(id).and_then(|e| host.entity_uuid(e))?;
    Some((id, uuid))
}

impl Hooks for Seats {
    /// `SeatBlock.useItemOn`.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        let block = host.block(pos);
        let Some(colour) = rules::colour_of_block(&block) else {
            return Flow::Continue;
        };
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.fake || player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        let held = host.held_stack(player.uuid).map(|stack| stack.item.to_string());
        let dimension = host.dimension();
        // Only a marker with a player confirmed on it makes the seat taken: a mob is put off (`ejectPassengers`).
        let seats = seats_at(dimension, pos);
        let occupied = seats.iter().any(|s| s.mob.is_none() && rider(host, s) == Rider::Riding);
        let mob_there = seats.iter().any(|s| s.mob.is_some() && rider(host, s) == Rider::Riding);
        match rules::click(player.sneaking, held.as_deref(), colour, occupied) {
            Click::Pass | Click::Occupied => Flow::Continue,
            Click::Recolour(new) => {
                encased::switch_block(host, pos, &new, &[]);
                Flow::Cancel
            }
            Click::Sit => {
                // `sitDown(level, pos, getLeashed(level, player).or(player))`: a mob on the player's lead sits instead,
                // but not in place of a mob that sits there (`player.startRiding(seatEntity)`).
                let led = if mob_there { None } else { leashed_by(host, player.uuid, player.entity_id) };
                let who = led.map_or((player.uuid, None), |(id, uuid)| (uuid, Some(id)));
                if let Ok(mut book) = BOOK.lock()
                    && !book.pending.iter().any(|r| r.player == who.0 && r.pos == pos)
                {
                    book.pending.push(Request { dimension: dimension.to_owned(), pos, player: who.0, mob: who.1, moving: None });
                }
                Flow::Cancel
            }
        }
    }

    /// `SeatBlock.sitDown` (the marker and the ride), `SeatEntity.tick` (taking it away).
    fn level_tick_post(&self, host: &mut dyn Host, event: &mut LevelTickPostEvent<'_>) {
        let dimension = event.dimension;
        let now = util::game_time(host);
        seat_landed(host, dimension);
        // New riders.
        let requests: Vec<Request> = match BOOK.lock() {
            Ok(mut book) => {
                let (mine, rest): (Vec<_>, Vec<_>) = book.pending.drain(..).partition(|r| r.dimension == dimension);
                book.pending = rest;
                mine
            }
            Err(_) => return,
        };
        for request in requests {
            sit(host, dimension, &request, now);
        }
        take_back(host, dimension, now);
        settle_released(host, dimension, now);
        if now % SWEEP != 0 {
            return;
        }
        // Old seats.
        let seats: Vec<Seat> = match BOOK.lock() {
            Ok(book) => book.seats.iter().filter(|s| s.dimension == dimension).map(Seat::copy).collect(),
            Err(_) => return,
        };
        for seat in seats {
            let mut block_is_seat = rules::colour_of_block(&host.block(seat.pos)).is_some();
            if matches!(seat.carry, Carry::Moving { .. } | Carry::Released { .. }) {
                // On a structure: its block isn't in the world (a released one is judged by
                // `settle_released`).
                block_is_seat = true;
            } else if block_is_seat {
                if seat.missing != 0 {
                    update(seat.id, |s| s.missing = 0);
                }
            } else {
                // A structure may be about to claim it (`carry`).
                let since = if seat.missing == 0 {
                    update(seat.id, |s| s.missing = now);
                    now
                } else {
                    seat.missing
                };
                block_is_seat = now - since < MISSING_TICKS;
            }
            let rider = rider(host, &seat);
            if rules::keep(now - seat.made, block_is_seat, rider) {
                continue;
            }
            // `getDismountLocationForPassenger`: a player who got off far from where they got on.
            if seat.mob.is_none() && seat.carry != Carry::No && rules::is_a_long_way(seat.mounted, seat.last) {
                super::advancements::award_player(host, seat.player, create_kinetics::rules::advancements::LONG_TRAVEL);
            }
            if rider == Rider::Riding
                && let Some(entity) = rider_entity(host, &seat)
            {
                host.dismount(entity);
            }
            host.remove_entity(dimension, seat.id);
            if let Ok(mut book) = BOOK.lock() {
                book.seats.retain(|s| s.id != seat.id);
            }
        }
    }
}

/// Makes the seat entity and puts the player on it, replacing one already on that block.
fn sit(host: &mut dyn Host, dimension: &str, request: &Request, now: i64) {
    if request.moving.is_none() && rules::colour_of_block(&host.block(request.pos)).is_none() {
        return;
    }
    // `seatEntity.ejectPassengers()` then the new rider: an old marker on this block goes.
    let old: Vec<u32> = match request.moving {
        Some((controller, local, _)) => BOOK
            .lock()
            .map(|book| {
                book.seats
                    .iter()
                    .filter(|s| s.dimension == dimension && s.carry == Carry::Moving { controller, local })
                    .map(|s| s.id)
                    .collect()
            })
            .unwrap_or_default(),
        None => seats_at(dimension, request.pos).iter().map(|s| s.id).collect(),
    };
    for id in old {
        host.remove_entity(dimension, id);
        if let Ok(mut book) = BOOK.lock() {
            book.seats.retain(|s| s.id != id);
        }
    }
    let uuid = rules::marker_uuid(util::random());
    let at = request.moving.map_or_else(|| marker_at(&*host, request.pos, request.mob), |(_, _, at)| at);
    let mut nbt = Compound::new();
    nbt.insert("Tags".into(), Tag::List(vec![Tag::String(rules::MARKER_TAG.into())]));
    for flag in rules::SEAT_ENTITY_FLAGS {
        nbt.insert(flag.into(), Tag::Byte(1));
    }
    let Some(id) = host.summon_with_uuid(dimension, MARKER, at, nbt, uuid) else {
        return;
    };
    if !host.run_command(&rules::ride_command(dimension, request.player, uuid)) {
        host.remove_entity(dimension, id);
        return;
    }
    if let Ok(mut book) = BOOK.lock() {
        book.seats.push(Seat {
            dimension: dimension.to_owned(),
            pos: request.pos,
            player: request.player,
            mob: request.mob,
            id,
            made: now,
            carry: request.moving.map_or(Carry::No, |(controller, local, _)| Carry::Moving { controller, local }),
            last: at,
            mounted: at,
            missing: 0,
        });
    }
}

fn update(id: u32, f: impl FnOnce(&mut Seat)) {
    if let Ok(mut book) = BOOK.lock()
        && let Some(seat) = book.seats.iter_mut().find(|s| s.id == id)
    {
        f(seat);
    }
}

/// A structure's tick (`AbstractContraptionEntity.positionRider`): the seats among its blocks
/// (`seats`, local positions) have their riders' markers put where the blocks are at game time `now`.
pub(super) fn carry(host: &mut dyn Host, controller: Pos, moving: &Moving, seats: &[Pos], pose: &Pose<'_>, now: i64) {
    let points: Vec<(Pos, [f64; 3])> = seats
        .iter()
        .map(|local| {
            let pose = pose.of(&moving.hung, *local);
            let centre = pose.centre(now as f64, *local);
            let lift = pose.rotate(now as f64, rules::carried_lift());
            (*local, [centre[0] + lift[0], centre[1] + lift[1], centre[2] + lift[2]])
        })
        .collect();
    carry_points(host, controller, Some(moving.anchor), &points);
}

/// Puts the riders' markers of the seats of the structure known as `controller` (`points`: each seat's local position
/// and where its marker goes). A seat a player sat on before the structure was assembled is found by its cell
/// (`anchor` plus local) when `anchor` is given. Trains key their carriages by `trains::seat_key`, not a block.
pub(super) fn carry_points(host: &mut dyn Host, controller: Pos, anchor: Option<Pos>, points: &[(Pos, [f64; 3])]) {
    let dimension = host.dimension().to_owned();
    reclaim(host, &dimension, controller, points);
    for (local, at) in points {
        let cell = anchor.map(|a| [a[0] + local[0], a[1] + local[1], a[2] + local[2]]);
        let found = BOOK.lock().ok().and_then(|book| {
            book.seats
                .iter()
                .find(|s| {
                    s.dimension == dimension
                        && (s.carry == Carry::Moving { controller, local: *local }
                            || (s.carry == Carry::No && Some(s.pos) == cell))
                })
                .map(|s| s.id)
        });
        let Some(id) = found else { continue };
        let at = *at;
        update(id, |s| {
            s.carry = Carry::Moving { controller, local: *local };
            s.last = at;
            s.missing = 0;
        });
        if let Some(entity) = host.entity(id) {
            host.entity_teleport_to(entity, at, None);
        }
    }
}

/// The structure of `controller` is being set down: its riders' markers go looking for the seat
/// blocks it places (`settle_released`, from the level tick).
pub(super) fn release(host: &dyn Host, controller: Pos) {
    let dimension = host.dimension();
    if let Ok(mut book) = BOOK.lock() {
        for seat in book.seats.iter_mut().filter(|s| s.dimension == dimension) {
            if let Carry::Moving { controller: c, local } = seat.carry
                && c == controller
            {
                seat.carry = Carry::Released { since: -1, of: (c, local) };
            }
        }
    }
}

/// The structure of `controller` was set down, its block at a local position in the cell `cell_of` says: its riders look
/// for their seats there, wherever they were (a clock's hands and a windmill go back unturned).
pub(crate) fn landed(dimension: &str, controller: Pos, cell_of: &dyn Fn(Pos) -> Pos) {
    if let Ok(mut book) = BOOK.lock() {
        for seat in book.seats.iter_mut().filter(|s| s.dimension == dimension) {
            if let Carry::Released { of: (c, local), .. } = seat.carry
                && c == controller
            {
                seat.last = rules::marker_position(cell_of(local));
            }
        }
    }
}

/// Puts the markers of a structure that was set down on the seat blocks it left, or takes their
/// riders off.
fn settle_released(host: &mut dyn Host, dimension: &str, now: i64) {
    let released: Vec<Seat> = match BOOK.lock() {
        Ok(book) => book
            .seats
            .iter()
            .filter(|s| s.dimension == dimension && matches!(s.carry, Carry::Released { .. }))
            .map(Seat::copy)
            .collect(),
        Err(_) => return,
    };
    for seat in released {
        let Carry::Released { since, of } = seat.carry else { continue };
        if since < 0 {
            update(seat.id, |s| s.carry = Carry::Released { since: now, of });
            continue; // The controller places the blocks in its tick; look from the next tick.
        }
        let taken: Vec<Pos> = BOOK
            .lock()
            .map(|book| {
                book.seats.iter().filter(|s| s.dimension == dimension && s.carry == Carry::No).map(|s| s.pos).collect()
            })
            .unwrap_or_default();
        let base = seat.last.map(|c| c.floor() as i32);
        let mut cells = Vec::new();
        for dx in -2..=2 {
            for dy in -2..=2 {
                for dz in -2..=2 {
                    let cell = [base[0] + dx, base[1] + dy, base[2] + dz];
                    if !taken.contains(&cell) && rules::colour_of_block(&host.block(cell)).is_some() {
                        cells.push(cell);
                    }
                }
            }
        }
        if let Some(cell) = rules::settle_cell(seat.last, &cells) {
            update(seat.id, |s| {
                s.carry = Carry::No;
                s.pos = cell;
                s.missing = 0;
                s.made = now;
            });
            let at = marker_at(&*host, cell, seat.mob);
            if let Some(entity) = host.entity(seat.id) {
                host.entity_teleport_to(entity, at, None);
            }
        } else if now - since >= SETTLE_TICKS {
            // Nowhere to sit: `Contraption.removePassengers`.
            if let Some(entity) = rider_entity(host, &seat) {
                host.dismount(entity);
            }
            host.remove_entity(dimension, seat.id);
            if let Ok(mut book) = BOOK.lock() {
                book.seats.retain(|s| s.id != seat.id);
            }
        }
    }
}

/// `AbstractContraptionEntity.handlePlayerInteraction` for a seat: the player sits on the seat at
/// `local` of the structure of `controller`, whose cell was `cell` (anchor plus local) when it was
/// assembled and whose marker goes to `at`. False when the seat has a player on it already, or the
/// player rides something (`player.isPassenger()`).
pub(super) fn sit_on_structure(
    host: &dyn Host,
    dimension: &str,
    controller: Pos,
    local: Pos,
    cell: Pos,
    player: u128,
    at: [f64; 3],
) -> bool {
    let players = host.server_players();
    let Some(me) = players.iter().find(|p| p.uuid == player) else { return false };
    if u32::try_from(me.entity_id).ok().and_then(|id| host.vehicle_of(id)).is_some() {
        return false;
    }
    let seats: Vec<Seat> = BOOK
        .lock()
        .map(|book| {
            book.seats
                .iter()
                .filter(|s| s.dimension == dimension && s.carry == Carry::Moving { controller, local })
                .map(Seat::copy)
                .collect()
        })
        .unwrap_or_default();
    // A player on the seat keeps it; a mob gives way to a player (`addSittingPassenger`: `entity.stopRiding()`).
    if seats.iter().any(|s| s.mob.is_none() && rider(host, s) == Rider::Riding) {
        return false;
    }
    if let Ok(mut book) = BOOK.lock() {
        book.pending.retain(|r| r.player != player);
        book.pending.push(Request { dimension: dimension.to_owned(), pos: cell, player, mob: None, moving: Some((controller, local, at)) });
    }
    true
}

/// Who sits on the seats of the structure known as `controller` (a carriage: `trains::seat_key`) now: the seat's local
/// position, the rider's uuid and whether it is a player (`AbstractContraptionEntity.getPassengers` with
/// `getSeatOf`).
pub(super) fn passengers_of(host: &dyn Host, dimension: &str, controller: Pos) -> Vec<(Pos, u128, bool)> {
    let seats: Vec<Seat> = BOOK
        .lock()
        .map(|book| {
            book.seats
                .iter()
                .filter(|s| s.dimension == dimension && matches!(s.carry, Carry::Moving { controller: c, .. } if c == controller))
                .map(Seat::copy)
                .collect()
        })
        .unwrap_or_default();
    seats
        .iter()
        .filter(|s| rider(host, s) == Rider::Riding)
        .filter_map(|s| match s.carry {
            Carry::Moving { local, .. } => Some((local, s.player, s.mob.is_none())),
            _ => None,
        })
        .collect()
}

/// [`passengers_of`] with the riders' entity ids instead of uuids: the seat's local position, the entity id and whether it is a
/// player (the Train Hat goes to the clients by entity id).
pub(super) fn riders_with_ids(host: &dyn Host, dimension: &str, controller: Pos) -> Vec<(Pos, u32, bool)> {
    let seats: Vec<Seat> = BOOK
        .lock()
        .map(|book| {
            book.seats
                .iter()
                .filter(|s| s.dimension == dimension && matches!(s.carry, Carry::Moving { controller: c, .. } if c == controller))
                .map(Seat::copy)
                .collect()
        })
        .unwrap_or_default();
    seats
        .iter()
        .filter(|s| rider(host, s) == Rider::Riding)
        .filter_map(|s| match s.carry {
            Carry::Moving { local, .. } => Some((local, rider_entity(host, s)?, s.mob.is_none())),
            _ => None,
        })
        .collect()
}

/// `AbstractContraptionEntity.addSittingPassenger` for a mob: `mob` (entity id and uuid) sits on the seat at `local`

/// of the structure of `controller`, whose marker goes to `at`. A mob already on that seat is not replaced, a player
/// on it is not either (`rules::trains::train_passengers::add_sitting_passenger`); a mob that rides something is left
/// alone. False when nothing was done.
#[allow(clippy::too_many_arguments)]
pub(super) fn sit_mob_on_structure(
    host: &dyn Host,
    dimension: &str,
    controller: Pos,
    local: Pos,
    cell: Pos,
    mob: u32,
    mob_uuid: u128,
    at: [f64; 3],
) -> bool {
    sit_mob_inner(host, dimension, controller, local, cell, mob, mob_uuid, at, false)
}

/// `AbstractContraptionEntity.handlePlayerInteraction` with a mob on the player's lead (`SeatBlock.getLeashed`): the click ejects
/// a mob that sits there (`toDismount.stopRiding()`), and only a player on the seat refuses. The new marker replaces the old.
#[allow(clippy::too_many_arguments)]
pub(super) fn sit_led_on_structure(
    host: &dyn Host,
    dimension: &str,
    controller: Pos,
    local: Pos,
    cell: Pos,
    mob: u32,
    mob_uuid: u128,
    at: [f64; 3],
) -> bool {
    sit_mob_inner(host, dimension, controller, local, cell, mob, mob_uuid, at, true)
}

#[allow(clippy::too_many_arguments)]
fn sit_mob_inner(
    host: &dyn Host,
    dimension: &str,
    controller: Pos,
    local: Pos,
    cell: Pos,
    mob: u32,
    mob_uuid: u128,
    at: [f64; 3],
    by_click: bool,
) -> bool {
    if host.vehicle_of(mob).is_some() {
        return false;
    }
    let occupant = passengers_of(host, dimension, controller).into_iter().find(|(l, _, _)| *l == local).map(|(_, _, player)| player);
    // A mob never takes a seat from anyone on its own: only a player replaces a mob, and that is the player's own click.
    // A click with a lead puts the mob there as the player's own act, so the mob that sat there goes first.
    let seating = create_kinetics::rules::trains::train_passengers::add_sitting_passenger(occupant, by_click);
    let allowed = if by_click {
        matches!(seating, create_kinetics::rules::trains::train_passengers::Seating::Sit { .. })
    } else {
        seating == (create_kinetics::rules::trains::train_passengers::Seating::Sit { eject: false })
    };
    if !allowed {
        return false;
    }
    if let Ok(mut book) = BOOK.lock() {
        if book.pending.iter().any(|r| r.mob == Some(mob) || matches!(r.moving, Some((c, l, _)) if c == controller && l == local)) {
            return false;
        }
        book.pending.push(Request { dimension: dimension.to_owned(), pos: cell, player: mob_uuid, mob: Some(mob), moving: Some((controller, local, at)) });
    }
    true
}
