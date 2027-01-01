//! The Chain Conveyor (`create:chain_conveyor`) (`ChainConveyorBlock`, `ChainConveyorBlockEntity`,
//! `ChainConveyorRenderer`, `ChainConveyorConnectionHandler`, `ChainConveyorConnectionPacket`):
//! a kinetic wheel on a shaft along Y. Chains join two conveyors, which then turn together, and
//! carry packages between their wheels. A Frogport (`frogport.rs`) puts packages on a conveyor
//! and takes the ones for its address off. The rules (geometry, a package's journey, routing,
//! joining) are `create_kinetics::rules::chain_conveyor`; the kinetics core gets the chains as
//! links (`Kind::chain_conveyor`, `solve_with_links`).
//!
//! How it works here:
//! - Click a conveyor with iron chains (Create's `Items.CHAIN`, `minecraft:iron_chain` in this
//!   game version), then a second one: if the rules allow (32 blocks at most, 2.5 at least, not
//!   too steep, 4 chains at most for each, not joined yet) they are joined, costing one chain for
//!   each 2.5 blocks (free in Creative). Until then the first is outlined, and looking at another shows
//!   whether a chain can go up and what it takes. Sneaking clears the selection. Sneaking with the
//!   Wrench picks the conveyor up, and the chains it held drop. What a Wrench, a package or a Frogport
//!   does to a chain itself is `chain_interaction.rs`.
//! - The packages on a conveyor are kept in memory while it ticks and saved when something
//!   changes hands (a box put on, taken off, a conveyor reached) and every 20 ticks; a reload
//!   sets a box back to where it was last saved. A client draws each box at the position its
//!   saved position and the speed say it has reached.
//!
//! Known differences from Create:
//! - A conveyor can't be placed within one block (sideways) of another: when it is, it goes
//!   straight back to the player (a placement hook can't read neighbours).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::chain_conveyor::{
    self as rules, Candidate, Conveyor, Env, Package, Port, Stats, Target,
};
use create_kinetics::rules::chain_interaction::nearest_package;
use create_kinetics::rules::item_strip::{Shown, Strip, decode_look, encode_look};
use create_kinetics::rules::package_dangle::{self as dangle, Dangle};
use create_kinetics::rules::trains::track_preview::Bar;
use create_kinetics::{Kind, Node, Pos};
use crate::compat::{
    BlockEntityEvent, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, Compound, DestroyBlockEvent, Flow, Hooks,
    EquipmentSlot, Host, ItemStack, NetFromServerEvent, PlaceBlockEvent, StandaloneModelsEvent, Tag, Text, TextExt, UseItemEvent,
    UseItemOnEvent, WorldPrimitivesEvent,
};

use crate::{kinetic, util};

pub const ID: &str = "create:chain_conveyor";
/// Create's `Items.CHAIN`, `iron_chain` in this game version.
pub const CHAIN: &str = "minecraft:iron_chain";

const SHAFT: &str = "create:block/chain_conveyor/shaft";
const WHEEL: &str = "create:block/chain_conveyor/wheel";
const GUARD: &str = "create:block/chain_conveyor/guard";

const CONNECTIONS: &str = "Connections";
const TRAVELLING: &str = "TravellingPackages";
const LOOPING: &str = "LoopingPackages";
const NET_ID: &str = "NetID";
/// This port's own: the game time the saved positions are those of.
const SINCE: &str = "Since";

/// The block atlas's key for the chain texture: vanilla's sprites are keyed without the namespace
/// (`block/iron_chain`); `minecraft:block/iron_chain` is unknown to `draw_quad`, which then draws
/// nothing (the in-game report: no chains between the wheels).
const SPRITE: &str = "block/iron_chain";

struct Conveyors;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Conveyors)
}

// --- what runs while the conveyor ticks --------------------------------------------------------

/// A conveyor's packages and ports as the server holds them.
struct Runtime {
    conveyor: Conveyor<ItemStack>,
    /// The game time of the last tick, for pruning.
    last_tick: i64,
    /// When each port (by its offset) last registered.
    ports_seen: BTreeMap<Pos, i64>,
    /// Something changed that the saved form doesn't have yet.
    dirty: bool,
    /// The game time the saved positions are those of.
    saved_at: i64,
}

type Key = (String, Pos);

static STATE: Mutex<Option<HashMap<Key, Runtime>>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<HashMap<Key, Runtime>>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
thread_local! {
    /// The game time a test sets.
    static CLOCK: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// The game time of the level (a test sets its own).
fn game_time(host: &dyn Host) -> i64 {
    #[cfg(test)]
    {
        let _ = host;
        CLOCK.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    util::game_time(host)
}

fn with_map<R>(f: impl FnOnce(&mut HashMap<Key, Runtime>) -> R) -> R {
    let mut guard = state();
    f(guard.get_or_insert_with(HashMap::new))
}

// --- saved form ---------------------------------------------------------------------------------

fn pos_tag(pos: Pos) -> Tag {
    Tag::IntArray(pos.to_vec())
}

fn pos_of(tag: &Tag) -> Option<Pos> {
    match tag {
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

fn float_of(tag: Option<&Tag>) -> f32 {
    match tag {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        _ => 0.0,
    }
}

fn package_tag(boxed: &Package<ItemStack>) -> Tag {
    let mut tag = Compound::new();
    tag.insert("Position".into(), Tag::Float(boxed.position.to_bits()));
    tag.insert("Item".into(), util::stack_tag(&boxed.item));
    if boxed.net_id != 0 {
        tag.insert(NET_ID.into(), Tag::Int(boxed.net_id));
    }
    Tag::Compound(tag)
}

fn package_of(tag: &Tag) -> Option<Package<ItemStack>> {
    let item = util::stack_of(tag.get("Item")?)?;
    Some(Package {
        position: float_of(tag.get("Position")),
        address: super::package::address(&item),
        item,
        just_flipped: false,
        net_id: match tag.get(NET_ID) {
            Some(Tag::Int(id)) => *id,
            _ => 0,
        },
    })
}

/// `ChainConveyorBlockEntity.read`.
/// The conveyors one at `pos` is joined to, and where the chains between them fall when it goes (`chainDestroyed`), one
/// item each.
pub(super) fn loose_chains(pos: Pos, nbt: &Compound) -> Vec<(Pos, Vec<[f64; 3]>)> {
    let reversed = matches!(util::get(nbt, kinetic::SPEED), Some(Tag::Float(bits)) if f32::from_bits(*bits) < 0.0);
    connections_of(nbt)
        .into_iter()
        .map(|connection| {
            let points = rules::chain_points(connection, reversed, rules::chain_cost(connection));
            (offset_pos(pos, connection), points.into_iter().map(|at| [0, 1, 2].map(|i| at[i] + f64::from(pos[i]))).collect())
        })
        .collect()
}

/// A chain falls: its items, and `other` lets go of the conveyor at `pos`.
pub(super) fn drop_chain(host: &mut dyn Host, pos: Pos, other: Pos, points: &[[f64; 3]]) {
    for at in points {
        util::spawn_item(host, *at, &ItemStack::new(CHAIN, 1), [0.0; 3], 0);
    }
    remove_connection_at(host, other, [0, 1, 2].map(|i| pos[i] - other[i]));
}

pub fn read(nbt: &Compound) -> Conveyor<ItemStack> {
    let mut conveyor = Conveyor::default();
    if let Some(Tag::List(list)) = util::get(nbt, CONNECTIONS) {
        conveyor.connections = list.iter().filter_map(pos_of).collect();
    }
    if let Some(Tag::List(list)) = util::get(nbt, TRAVELLING) {
        for entry in list {
            let (Some(target), Some(Tag::List(boxes))) = (entry.get("Target").and_then(pos_of), entry.get("Packages")) else {
                continue;
            };
            conveyor.travelling.insert(target, boxes.iter().filter_map(package_of).collect());
        }
    }
    if let Some(Tag::List(list)) = util::get(nbt, LOOPING) {
        conveyor.looping = list.iter().filter_map(package_of).collect();
    }
    conveyor
}

/// The connections of the conveyor in a block entity's data.
pub fn connections_of(nbt: &Compound) -> BTreeSet<Pos> {
    match util::get(nbt, CONNECTIONS) {
        Some(Tag::List(list)) => list.iter().filter_map(pos_of).collect(),
        _ => BTreeSet::new(),
    }
}

/// `ChainConveyorBlockEntity.write`, as the entries that differ from `nbt`.
fn diff(nbt: &Compound, conveyor: &Conveyor<ItemStack>, now: i64) -> Vec<(&'static str, Tag)> {
    let connections = Tag::List(conveyor.connections.iter().map(|c| pos_tag(*c)).collect());
    let travelling = Tag::List(
        conveyor
            .travelling
            .iter()
            .filter(|(_, boxes)| !boxes.is_empty())
            .map(|(target, boxes)| {
                let mut entry = Compound::new();
                entry.insert("Target".into(), pos_tag(*target));
                entry.insert("Packages".into(), Tag::List(boxes.iter().map(package_tag).collect()));
                Tag::Compound(entry)
            })
            .collect(),
    );
    let looping = Tag::List(conveyor.looping.iter().map(package_tag).collect());
    let mut wanted = vec![(CONNECTIONS, connections), (TRAVELLING, travelling), (LOOPING, looping)];
    wanted.retain(|(key, value)| util::differs(nbt, key, value));
    if !wanted.is_empty() {
        wanted.push((SINCE, Tag::Long(now)));
    }
    wanted
}

fn store(entity: &mut crate::compat::ModBlockEntity, conveyor: &Conveyor<ItemStack>, now: i64) -> bool {
    let entries = diff(&entity.nbt, conveyor, now);
    if entries.is_empty() {
        return false;
    }
    for (key, value) in entries {
        util::put(&mut entity.nbt, key, value);
    }
    true
}

// --- the world -----------------------------------------------------------------------------------

fn offset_pos(pos: Pos, offset: Pos) -> Pos {
    util::add(pos, offset)
}

/// The speed of a conveyor in RPM (`getSpeed`), from its saved data.
fn speed_at(host: &dyn Host, pos: Pos) -> f32 {
    host.mod_block_entity(pos).map_or(0.0, |entity| kinetic::speed(&entity))
}

/// Brings the conveyor at `pos` into memory when it isn't, from its saved data.
fn ensure(host: &dyn Host, dimension: &str, pos: Pos) -> bool {
    let key = (dimension.to_owned(), pos);
    if with_map(|map| map.contains_key(&key)) {
        return true;
    }
    let Some(entity) = host.mod_block_entity(pos) else {
        return false;
    };
    let conveyor = read(&entity.nbt);
    with_map(|map| {
        map.entry(key).or_insert(Runtime {
            conveyor,
            last_tick: game_time(host),
            ports_seen: BTreeMap::new(),
            dirty: false,
            saved_at: game_time(host),
        });
    });
    true
}

/// The packages going round the conveyor at `pos` (`getLoopingPackages`).
pub(super) fn looping_packages(host: &dyn Host, pos: Pos) -> Vec<ItemStack> {
    with_conveyor(host, pos, |rt| rt.conveyor.looping.iter().map(|boxed| boxed.item.clone()).collect()).unwrap_or_default()
}

/// Runs `f` on the conveyor at `pos`, if there is one.
fn with_conveyor<R>(host: &dyn Host, pos: Pos, f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
    let dimension = host.dimension();
    if host.block(pos) != ID || !ensure(host, dimension, pos) {
        return None;
    }
    with_map(|map| map.get_mut(&(dimension.to_owned(), pos)).map(f))
}

struct World<'a> {
    host: &'a mut dyn Host,
    pos: Pos,
}

impl Env<ItemStack> for World<'_> {
    fn export(&mut self, port: Pos, item: &ItemStack) -> bool {
        super::frogport::catch(self.host, offset_pos(self.pos, port), item)
    }

    fn anticipate(&mut self, port: Pos) {
        super::frogport::anticipate(self.host, offset_pos(self.pos, port));
    }

    fn conveyor_at(&self, connection: Pos) -> bool {
        self.host.block(offset_pos(self.pos, connection)) == ID
    }

    fn accepts_from_other(&self, connection: Pos) -> bool {
        let other = offset_pos(self.pos, connection);
        let dimension = self.host.dimension().to_owned();
        with_map(|map| map.get(&(dimension, other)).is_none_or(|rt| rt.conveyor.can_accept_from_other()))
    }
}

// --- what the frogports ask ----------------------------------------------------------------------

/// `PackagePortTarget.ChainConveyorFrogportTarget.register`: a Frogport at `port_offset` (the
/// port's offset from the conveyor) tells the conveyor its address and where it works.
pub fn register_port(host: &dyn Host, conveyor: Pos, port_offset: Pos, target: &Target, filter: &str) {
    let now = game_time(host);
    with_conveyor(host, conveyor, |rt| {
        rt.conveyor.routing.receive_port_info(filter, target.connection.unwrap_or([0, 0, 0]));
        let port = Port { position: target.chain_pos, connection: target.connection, filter: filter.to_owned() };
        let map = if target.connection.is_none() { &mut rt.conveyor.loop_ports } else { &mut rt.conveyor.travel_ports };
        if map.get(&port_offset) != Some(&port) {
            map.insert(port_offset, port);
        }
        rt.ports_seen.insert(port_offset, now);
    });
}

/// `register`'s jump to the opposite chain when the conveyor turns the other way: the port's new
/// target (the caller saves it), after the old registration is taken off.
pub fn jump_if_reversed(host: &dyn Host, port: Pos, target: &Target, filter: &str) -> Option<Target> {
    let connection = target.connection?;
    let conveyor = offset_pos(port, target.relative_pos);
    let entity = host.mod_block_entity(conveyor)?;
    let reversed = kinetic::speed(&entity) < 0.0;
    let stats = rules::connection_stats(connection, reversed);
    let jumped = rules::jump_target(target, reversed, stats.chain_length, port, conveyor)?;
    if host.block(offset_pos(conveyor, connection)) != ID {
        return None;
    }
    deregister_port(host, conveyor, [-target.relative_pos[0], -target.relative_pos[1], -target.relative_pos[2]], filter);
    Some(jumped)
}

/// `deregister`.
pub fn deregister_port(host: &dyn Host, conveyor: Pos, port_offset: Pos, filter: &str) {
    with_conveyor(host, conveyor, |rt| {
        rt.conveyor.loop_ports.remove(&port_offset);
        rt.conveyor.travel_ports.remove(&port_offset);
        rt.ports_seen.remove(&port_offset);
        rt.conveyor.routing.entries_by_distance.retain(|e| !(e.end_of_route && e.port == filter));
        rt.conveyor.routing.changed = true;
    });
}

/// `ChainConveyorFrogportTarget.export`: puts a box on the conveyor at `target`; with `simulate`
/// only asks whether it would be taken.
pub fn export_from_port(host: &mut dyn Host, conveyor: Pos, target: &Target, item: &ItemStack, simulate: bool) -> bool {
    let rpm = speed_at(&*host, conveyor);
    let boxed = Package {
        position: target.chain_pos,
        address: super::package::address(item),
        item: item.clone(),
        just_flipped: false,
        // Create counts them from one; a saved box keeps its id here, so a new one mustn't meet it.
        net_id: util::random() as i32 | 1,
    };
    let taken = with_conveyor(&*host, conveyor, |rt| {
        let others_accept = |rt: &Runtime, connection: Option<Pos>| match connection {
            None => rt.conveyor.can_accept_more(),
            Some(c) => rt.conveyor.connections.contains(&c),
        };
        if let Some(connection) = target.connection {
            if !rt.conveyor.connections.contains(&connection) {
                return None;
            }
        }
        if simulate {
            return Some(rpm != 0.0 && others_accept(rt, target.connection));
        }
        let added = match target.connection {
            None => {
                rt.conveyor.add_looping(boxed);
                true
            }
            Some(connection) => rt.conveyor.add_travelling(boxed, connection),
        };
        rt.dirty |= added;
        Some(added)
    })
    .flatten()
    .unwrap_or(false);
    // `canAcceptPackagesFor(connection)`: the conveyor the chain leads to must have room too.
    if simulate && taken {
        if let Some(connection) = target.connection {
            let other = offset_pos(conveyor, connection);
            return with_conveyor(&*host, other, |rt| rt.conveyor.can_accept_more()).unwrap_or(false);
        }
    }
    taken
}

/// `ChainPackageInteractionPacket.applySettings`: hangs `item` on the wheel or a chain, if there is room.
pub(super) fn put_package(host: &mut dyn Host, pos: Pos, connection: Option<Pos>, position: f32, item: &ItemStack) -> bool {
    // `canAcceptPackagesFor`: a chain asks the conveyor it leads to.
    let asked = connection.map_or(pos, |connection| offset_pos(pos, connection));
    if !with_conveyor(&*host, asked, |rt| rt.conveyor.can_accept_more()).unwrap_or(false) {
        return false;
    }
    let boxed = Package {
        position,
        address: super::package::address(item),
        item: item.clone(),
        just_flipped: false,
        net_id: util::random() as i32 | 1,
    };
    with_conveyor(&*host, pos, |rt| {
        let added = match connection {
            None => {
                rt.conveyor.add_looping(boxed);
                true
            }
            Some(connection) => rt.conveyor.connections.contains(&connection) && rt.conveyor.add_travelling(boxed, connection),
        };
        rt.dirty |= added;
        added
    })
    .unwrap_or(false)
}

/// The same packet, taking: the package nearest to `position` comes off.
pub(super) fn take_package(host: &mut dyn Host, pos: Pos, connection: Option<Pos>, position: f32) -> Option<ItemStack> {
    with_conveyor(&*host, pos, |rt| {
        let list = match connection {
            None => &mut rt.conveyor.looping,
            Some(connection) => rt.conveyor.travelling.get_mut(&connection)?,
        };
        let index = nearest_package(list.iter().map(|boxed| boxed.position), connection, position)?;
        let boxed = list.remove(index);
        rt.dirty = true;
        Some(boxed.item)
    })
    .flatten()
}

/// On a client: the packages of the conveyor at `pos`, each with its chain, its position there and where it hangs.
pub(super) fn packages_at(host: &dyn Host, pos: Pos) -> Vec<(Option<Pos>, f32, [f64; 3])> {
    let Some(entity) = host.mod_block_entity(pos) else { return Vec::new() };
    let conveyor = read(&entity.nbt);
    let speed = kinetic::speed(&entity) / 360.0;
    let elapsed = (game_time(host) - util::long(&entity.nbt, SINCE)).max(0) as f32;
    let place = |at: [f64; 3]| [f64::from(pos[0]) + at[0], f64::from(pos[1]) + at[1] - 9.0 / 16.0, f64::from(pos[2]) + at[2]];
    let mut out = Vec::new();
    for boxed in &conveyor.looping {
        let degrees = rules::wrap_angle(boxed.position + speed / (std::f32::consts::PI * rules::RADIUS) * 360.0 * elapsed);
        out.push((None, degrees, place(rules::loop_position(degrees))));
    }
    for (connection, boxes) in &conveyor.travelling {
        let stats = rules::connection_stats(*connection, speed < 0.0);
        for boxed in boxes {
            let along = (boxed.position + speed.abs() * elapsed).min(stats.chain_length);
            out.push((Some(*connection), along, place(rules::travel_position(&stats, along))));
        }
    }
    out
}

/// The conveyors near `pos`, as the rules need them, for a Frogport looking for a place to
/// attach (`nearest_target`): offsets are from `pos`.
pub fn candidates_near(host: &dyn Host, pos: Pos) -> Vec<Candidate> {
    let mut out = Vec::new();
    for dx in -6..=6 {
        for dy in -1..=6 {
            for dz in -6..=6 {
                let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if host.block(at) != ID {
                    continue;
                }
                let Some(entity) = host.mod_block_entity(at) else {
                    continue;
                };
                out.push(Candidate {
                    offset: [dx, dy, dz],
                    connections: connections_of(&entity.nbt).into_iter().collect(),
                    reversed: kinetic::speed(&entity) < 0.0,
                });
            }
        }
    }
    out
}

/// Where a Frogport's target is in the world, for its head and tongue: the point on the
/// conveyor `target` names (`getExactTargetLocation`).
pub fn exact_location(host: &dyn Host, port: Pos, target: &Target) -> Option<[f64; 3]> {
    let conveyor = offset_pos(port, target.relative_pos);
    let entity = host.mod_block_entity(conveyor)?;
    let origin = [f64::from(conveyor[0]), f64::from(conveyor[1]), f64::from(conveyor[2])];
    let relative = match target.connection {
        None => rules::loop_position(target.chain_pos),
        Some(connection) => {
            let stats = rules::connection_stats(connection, kinetic::speed(&entity) < 0.0);
            rules::travel_position(&stats, target.chain_pos)
        }
    };
    Some([origin[0] + relative[0], origin[1] + relative[1], origin[2] + relative[2]])
}

// --- the hooks ---------------------------------------------------------------------------------

impl Hooks for Conveyors {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        for model in [SHAFT, WHEEL, GUARD] {
            if !event.models.iter().any(|m| m == model) {
                event.models.push(model.to_owned());
            }
        }
        super::package::want_models(event);
    }

    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        (event.block == ID).then(|| (ID.to_owned(), kinetic::new_entity()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == ID {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != ID {
            return;
        }
        let pos = event.pos;
        let dimension = host.dimension().to_owned();
        let now = game_time(host);
        let key = (dimension.clone(), pos);

        // Into memory, and out of the table for the length of the tick: the world is asked from
        // inside it.
        let mut rt = with_map(|map| map.remove(&key)).unwrap_or_else(|| Runtime {
            conveyor: read(&event.entity.nbt),
            last_tick: now,
            ports_seen: BTreeMap::new(),
            dirty: false,
            saved_at: now,
        });
        rt.last_tick = now;

        // The shaft: a conveyor's chains join its network.
        let links: Vec<Pos> = rt.conveyor.connections.iter().map(|c| offset_pos(pos, *c)).collect();
        let node = Node { impact: 1.0, ..Node::passive(Kind::chain_conveyor()) };
        let Some((rpm, changed)) = kinetic::tick_linked(host, pos, event.entity, node, Some(&links)) else {
            return; // The network jammed and the block broke.
        };

        // `removeInvalidConnections`: a chain whose other end is gone (or doesn't list this one).
        let mut dropped: Vec<Package<ItemStack>> = Vec::new();
        if (now + i64::from(pos[0] + pos[2]).rem_euclid(20)) % 20 == 0 {
            let connections: Vec<Pos> = rt.conveyor.connections.iter().copied().collect();
            for connection in connections {
                let target = offset_pos(pos, connection);
                if !host.chunk_is_loaded(&dimension, [target[0] >> 4, target[2] >> 4]) {
                    continue;
                }
                let valid = host.block(target) == ID
                    && host.mod_block_entity(target).is_some_and(|e| {
                        connections_of(&e.nbt).contains(&[-connection[0], -connection[1], -connection[2]])
                    });
                if !valid {
                    dropped.extend(rt.conveyor.remove_connection(connection).unwrap_or_default());
                    rt.dirty = true;
                }
            }
            // Ports that stopped registering are forgotten.
            let stale: Vec<Pos> = rt.ports_seen.iter().filter(|(_, seen)| now - **seen > 100).map(|(p, _)| *p).collect();
            for port in stale {
                rt.ports_seen.remove(&port);
                rt.conveyor.loop_ports.remove(&port);
                rt.conveyor.travel_ports.remove(&port);
            }
        }

        // Routing: this table ages, and tells its neighbours what it knows.
        rt.conveyor.routing.tick();
        if rt.conveyor.routing.should_advertise() {
            let connections: Vec<Pos> = rt.conveyor.connections.iter().copied().collect();
            for connection in connections {
                let other = offset_pos(pos, connection);
                if host.block(other) != ID || !ensure(&*host, &dimension, other) {
                    continue;
                }
                let table = rt.conveyor.routing.clone();
                with_map(|map| {
                    if let Some(neighbour) = map.get_mut(&(dimension.clone(), other)) {
                        table.advertise_to(connection, &mut neighbour.conveyor.routing);
                    }
                });
            }
            rt.conveyor.routing.changed = false;
            rt.conveyor.routing.last_update = 0;
        }

        // The packages.
        let tick = {
            let mut world = World { host: &mut *host, pos };
            rt.conveyor.tick(rpm, &mut world)
        };
        for (connection, boxed) in tick.handoffs {
            let other = offset_pos(pos, connection);
            with_conveyor(&*host, other, |neighbour| {
                neighbour.conveyor.add_looping(boxed);
                neighbour.dirty = true;
            });
        }
        for (connection, boxed) in tick.flips {
            let other = offset_pos(pos, connection);
            with_conveyor(&*host, other, |neighbour| {
                neighbour.conveyor.add_travelling(boxed, [-connection[0], -connection[1], -connection[2]]);
                neighbour.dirty = true;
            });
        }
        for boxed in dropped {
            util::spawn_item(host, util::centre(pos), &boxed.item, [0.0; 3], 10);
        }

        // Saved when something changed, and now and then while boxes move.
        let moving = !rt.conveyor.looping.is_empty() || rt.conveyor.travelling.values().any(|b| !b.is_empty());
        let due = moving && now - rt.saved_at >= 20;
        let mut saved = false;
        if tick.changed || rt.dirty || due {
            saved = store(event.entity, &rt.conveyor, now);
            rt.saved_at = now;
            if tick.changed || rt.dirty {
                host.block_entity_sync(pos);
            }
            rt.dirty = false;
        }
        if changed && !saved {
            host.block_entity_sync(pos);
        }
        with_map(|map| {
            map.insert(key, rt);
            // Conveyors that stopped ticking (broken, or their chunk unloaded) are forgotten.
            if now % 200 == 0 {
                map.retain(|_, runtime| now - runtime.last_tick < 400);
            }
        });
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        if event.entity.id != ID {
            return None;
        }
        let nbt = &event.entity.nbt;
        let mut tag = kinetic::update_tag(event.entity);
        for key in [CONNECTIONS, TRAVELLING, LOOPING] {
            tag.insert(key.into(), util::get(nbt, key).cloned().unwrap_or_else(|| Tag::List(Vec::new())));
        }
        tag.insert(SINCE.into(), Tag::Long(util::long(nbt, SINCE)));
        Some(tag)
    }

    /// `createRenderBoundingBox`: the block grown by 3, and out to the conveyors it is chained to.
    fn block_entity_render_bounding_box(&self, _: &dyn Host, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        if event.block != ID {
            return;
        }
        let mut bounds = [-3.0f32, -3.0, -3.0, 4.0, 4.0, 4.0];
        for connection in connections_of(&event.entity.nbt) {
            for axis in 0..3 {
                let at = connection[axis] as f32;
                bounds[axis] = bounds[axis].min(at - 3.0);
                bounds[axis + 3] = bounds[axis + 3].max(at + 4.0);
            }
        }
        *event.bounds = bounds;
    }

    /// `ChainConveyorRenderer`: the shaft and wheel, the guards and chains and the boxes.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if event.block != ID {
            return;
        }
        let nbt = &event.entity.nbt;
        let rpm = kinetic::speed(event.entity);
        let conveyor = read(nbt);
        let since = util::long(nbt, SINCE);
        let draw = &mut *event.draw;
        const CENTRE: [f32; 3] = [0.5; 3];
        const UP: [f32; 3] = [0.0, 1.0, 0.0];

        // The shaft turns with the rotation, the wheel at the pace the packages ride it.
        draw.spin(UP, CENTRE, rpm * 0.3, 0.0);
        host.draw_model(draw, SHAFT, 0xFF_FFFF);
        draw.still();
        let speed = rpm / 360.0;
        let degrees_per_tick = speed / (std::f32::consts::PI * rules::RADIUS) * 360.0;
        draw.spin(UP, CENTRE, degrees_per_tick, 0.0);
        host.draw_model(draw, WHEEL, 0xFF_FFFF);
        draw.still();

        let reversed = rpm < 0.0;
        let scroll = rules::chain_scroll(rpm, draw.game_time as f64 + f64::from(draw.partial));
        for connection in &conveyor.connections {
            let stats = rules::connection_stats(*connection, reversed);
            let direction = [stats.end[0] - stats.start[0], stats.end[1] - stats.start[1], stats.end[2] - stats.start[2]];
            let yaw = direction[0].atan2(direction[2]).to_degrees() as f32;
            draw.push();
            draw.rotate_about(UP, yaw, CENTRE);
            host.draw_model(draw, GUARD, 0xFF_FFFF);
            draw.pop();
            draw_chain(host, draw, &stats, scroll);
        }

        // The packages, at where their saved position and the speed have taken them at a tick.
        let elapsed = |tick: i64| (tick - since).max(0) as f32;
        let distance_per_tick = speed.abs();
        let pos = event.pos;
        let place = |at: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| f64::from(pos[i]) + at[i]) };
        for boxed in &conveyor.looping {
            draw_box(host, draw, pos, boxed, reversed, &|tick| {
                let degrees = rules::wrap_angle(boxed.position + degrees_per_tick * elapsed(tick));
                (place(rules::loop_position(degrees)), degrees + if reversed { 180.0 } else { 0.0 })
            });
        }
        for (connection, boxes) in &conveyor.travelling {
            let stats = rules::connection_stats(*connection, reversed);
            let direction = [stats.end[0] - stats.start[0], stats.end[2] - stats.start[2]];
            let yaw = direction[0].atan2(direction[1]).to_degrees() as f32 - 90.0;
            for boxed in boxes {
                draw_box(host, draw, pos, boxed, reversed, &|tick| {
                    let along = (boxed.position + distance_per_tick * elapsed(tick)).min(stats.chain_length);
                    (place(rules::travel_position(&stats, along)), yaw)
                });
            }
        }
    }

    /// `ChainConveyorBlock.getStateForPlacement`: not within one block of another conveyor.
    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        if &*event.stack.item != ID {
            return;
        }
        let pos = event.pos;
        let mut near = Vec::new();
        for x in -1..=1 {
            for z in -1..=1 {
                if (x, z) != (0, 0) && host.block([pos[0] + x, pos[1], pos[2] + z]) == ID {
                    near.push([x, 0, z]);
                }
            }
        }
        if rules::can_place_beside(&near) {
            return;
        }
        let dimension = host.dimension();
        if let Some(air) = host.default_state("minecraft:air") {
            host.set_block(dimension, pos, air, util::UPDATE_ALL);
        }
        if let Some(player) = host.acting_player() {
            if player.game_mode != util::CREATIVE {
                if let Some(rest) = host.give_stack(player.uuid, event.stack.clone()) {
                    util::spawn_item(host, util::centre(pos), &rest, [0.0; 3], 0);
                }
            }
            host.action_bar(player.uuid, Text::literal("Too close to another chain conveyor".to_owned()));
        }
    }

    /// A broken conveyor takes its chains off its neighbours and drops its packages and chains.
    fn destroy_block(&self, host: &mut dyn Host, event: &mut DestroyBlockEvent) -> Flow {
        let pos = event.pos;
        if host.block(pos) != ID {
            return Flow::Continue;
        }
        let dimension = host.dimension().to_owned();
        let creative = host.acting_player().is_some_and(|p| p.game_mode == util::CREATIVE);
        let Some(entity) = host.mod_block_entity(pos) else {
            return Flow::Continue;
        };
        let mut conveyor = with_map(|map| map.remove(&(dimension.clone(), pos))).map_or_else(|| read(&entity.nbt), |rt| rt.conveyor);
        let at = util::centre(pos);
        for boxed in conveyor.looping.drain(..) {
            util::spawn_item(host, at, &boxed.item, [0.0; 3], 10);
        }
        for boxed in conveyor.travelling.values_mut().flat_map(|b| b.drain(..)) {
            util::spawn_item(host, at, &boxed.item, [0.0; 3], 10);
        }
        // They are out: `removed.rs` drops the saved ones where no player broke it.
        host.change_mod_block_entity(pos, &mut |entity| {
            util::remove(&mut entity.nbt, LOOPING);
            util::remove(&mut entity.nbt, TRAVELLING);
            util::remove(&mut entity.nbt, CONNECTIONS);
        });
        // The cost of each connection comes back as chains, spread along it.
        for (other, points) in loose_chains(pos, &entity.nbt) {
            drop_chain(host, pos, other, if creative { &[] } else { &points });
        }
        Flow::Continue
    }

    /// Chains join two conveyors.
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let pos = event.pos;
        if host.block(pos) != ID {
            // `onRightClick`: a click on anything else gives the choice up.
            if &*event.stack.item == CHAIN
                && let Some(player) = host.acting_player()
                && chosen(player.uuid).is_some()
            {
                choose(host, player.uuid, None);
                say(host, player.uuid, "chain_conveyor.selection_cleared", "Selection cleared", None);
                return Flow::Cancel;
            }
            return Flow::Continue;
        }
        let item = &*event.stack.item;
        let is_wrench = item == util::WRENCH;
        if !is_wrench && item != CHAIN {
            // `useItemOn`: a Frogport is placed against it; anything else uses the block normally.
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        if is_wrench && player.sneaking {
            // The conveyor is picked up (`onSneakWrenched`).
            return util::wrench(host, pos, |_| {});
        }
        if is_wrench {
            return Flow::Continue;
        }
        if !util::first_click(host, player.uuid, pos) {
            return Flow::Cancel;
        }
        let dimension = host.dimension().to_owned();
        if player.sneaking {
            choose(host, player.uuid, None);
            say(host, player.uuid, "chain_conveyor.selection_cleared", "Selection cleared", None);
            return Flow::Cancel;
        }
        let full = host.mod_block_entity(pos).is_some_and(|e| connections_of(&e.nbt).len() >= rules::MAX_CONNECTIONS);
        if full {
            let why = rules::Reject::CannotAddMoreConnections;
            say(host, player.uuid, why.key(), why.text(), Some(RED));
            return Flow::Cancel;
        }
        let first = chosen(player.uuid).filter(|(dim, _)| *dim == dimension).map(|(_, pos)| pos);
        let Some(first) = first.filter(|first| host.block(*first) == ID) else {
            choose(host, player.uuid, Some((dimension, pos)));
            say(host, player.uuid, SELECT_SECOND.0, SELECT_SECOND.1, None);
            return Flow::Cancel;
        };
        choose(host, player.uuid, None);
        match connect(host, &player, first, pos) {
            Ok(()) => {
                host.action_bar(player.uuid, Text::literal(String::new()));
            }
            Err(why) => {
                if let Some((key, text)) = why {
                    say(host, player.uuid, key, text, Some(RED));
                }
                util::create_sound(host, "deny", util::centre(pos), 1.0, 1.0);
            }
        }
        Flow::Cancel
    }

    /// `onRightClick`: a sneaking click into the air gives the choice up too.
    fn use_item(&self, host: &mut dyn Host, event: &mut UseItemEvent<'_>) -> Flow {
        if &*event.stack.item == CHAIN
            && let Some(player) = host.acting_player()
            && player.sneaking
            && chosen(player.uuid).is_some()
        {
            choose(host, player.uuid, None);
            say(host, player.uuid, "chain_conveyor.selection_cleared", "Selection cleared", None);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == rules::SELECT_CHANNEL {
            *first_on_client() = std::str::from_utf8(event.data).ok().and_then(decode_look);
        }
    }

    /// `ChainConveyorConnectionHandler.clientTick`: the conveyor chosen, and the chain to the one looked at.
    fn world_primitives(&self, host: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        let Some(first) = *first_on_client() else { return };
        let holds = |slot| host.equipment(slot).is_some_and(|stack| &*stack.item == CHAIN);
        if host.block(first) != ID || !(holds(EquipmentSlot::MainHand) || holds(EquipmentSlot::OffHand)) {
            return;
        }
        let second = host.crosshair_block().map(|hit| hit.pos).filter(|pos| *pos != first && host.block(*pos) == ID);
        let mut lines = rules::highlight(first);
        let mut colour = rules::CHOSEN;
        if let Some(second) = second {
            let joined = host.mod_block_entity(second).map(|e| connections_of(&e.nbt)).unwrap_or_default();
            let valid = rules::validate_connection(first, second, &joined).is_ok() && !super::item_strip::lacks();
            colour = if valid { rules::VALID } else { rules::INVALID };
            lines.extend(rules::highlight(second));
            lines.extend(rules::preview_lines(first, second));
        }
        let faces = lines.into_iter().flat_map(|(from, to)| Bar { from, to, width: rules::LINE_WIDTH }.faces());
        let quads = faces.map(|face| mod_api::WorldQuad::new(face, 0xFF00_0000 | colour, mod_api::WorldDepth::Tested));
        event.primitives.quads.extend(quads);
    }
}

/// `ChatFormatting.RED` and `GREEN`.
const RED: u32 = 0xFF_5555;
const GREEN: u32 = 0x55_FF55;
const SELECT_SECOND: (&str, &str) = ("chain_conveyor.select_second", "Select the second conveyor");

/// `CreateLang.translate(key).sendStatus(player)`.
fn say(host: &mut dyn Host, uuid: u128, key: &str, fallback: &str, colour: Option<u32>) {
    let text = Text::translate_with_fallback(format!("create.{key}"), fallback, vec![]);
    host.action_bar(uuid, match colour {
        Some(rgb) => text.with_color(rgb),
        None => text,
    });
}

/// On a client: the conveyor its player chose first with chains.
fn first_on_client() -> MutexGuard<'static, Option<Pos>> {
    static FIRST: Mutex<Option<Pos>> = Mutex::new(None);
    FIRST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The conveyor a player chose first with chains.
fn chosen(uuid: u128) -> Option<(String, Pos)> {
    selections().get(&uuid).cloned()
}

/// Remembers a player's choice, and tells their client.
fn choose(host: &mut dyn Host, uuid: u128, choice: Option<(String, Pos)>) {
    let shown = choice.as_ref().map(|(_, pos)| *pos);
    match choice {
        Some(choice) => selections().insert(uuid, choice),
        None => selections().remove(&uuid),
    };
    let _ = host.net_send_to_player(uuid, rules::SELECT_CHANNEL, encode_look(shown).as_bytes());
}

/// `validateAndConnect(.., simulate)` for the conveyor at `pos` that `player` looks at: says whether a chain can go up, and
/// gives the chains it takes for the strip over the hotbar.
pub(super) fn strip(host: &mut dyn Host, player: &crate::compat::NativeServerPlayer, pos: Pos) -> Option<Strip> {
    let (dimension, first) = chosen(player.uuid)?;
    let holds = |slot| host.player_equipment(player.uuid, slot).is_some_and(|stack| &*stack.item == CHAIN);
    if !(holds(EquipmentSlot::MainHand) || holds(EquipmentSlot::OffHand)) {
        return None;
    }
    if dimension != host.dimension() || host.block(first) != ID {
        choose(host, player.uuid, None);
        say(host, player.uuid, "chain_conveyor.selection_cleared", "Selection cleared", None);
        return None;
    }
    if first == pos {
        say(host, player.uuid, SELECT_SECOND.0, SELECT_SECOND.1, None);
        return None;
    }
    let joined = connections_of(&host.mod_block_entity(pos)?.nbt);
    if let Err(why) = rules::validate_connection(first, pos, &joined) {
        say(host, player.uuid, why.key(), why.text(), Some(RED));
        return None;
    }
    let mut strip = None;
    let mut enough = true;
    if player.game_mode != util::CREATIVE {
        let cost = rules::chain_cost(std::array::from_fn(|i| pos[i] - first[i])) as u32;
        let stacks = host.player_stacks(player.uuid).unwrap_or_default();
        let carried: u32 = stacks.iter().flatten().filter(|stack| &*stack.item == CHAIN).map(|stack| stack.count).sum();
        enough = carried >= cost;
        strip = Some(Strip {
            ingredients: vec![(Shown { item: CHAIN.to_owned(), count: cost }, enough)],
            no_output: true,
            ..Strip::default()
        });
    }
    if enough {
        say(host, player.uuid, "chain_conveyor.valid_connection", "Can connect", Some(GREEN));
    } else {
        say(host, player.uuid, NOT_ENOUGH.0, NOT_ENOUGH.1, Some(RED));
    }
    strip
}

const NOT_ENOUGH: (&str, &str) = ("chain_conveyor.not_enough_chains", "Not enough chains");

/// The conveyor each player selected first: the dimension, and where.
fn selections() -> MutexGuard<'static, BTreeMap<u128, (String, Pos)>> {
    static SELECTIONS: Mutex<BTreeMap<u128, (String, Pos)>> = Mutex::new(BTreeMap::new());
    SELECTIONS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `validateAndConnect` and `ChainConveyorConnectionPacket.applySettings`: joins `first` and `second`, or says why not (the
/// key and the text without Create's language file; the same conveyor twice says nothing).
fn connect(
    host: &mut dyn Host,
    player: &crate::compat::NativeServerPlayer,
    first: Pos,
    second: Pos,
) -> Result<(), Option<(&'static str, &'static str)>> {
    if first == second {
        return Err(None);
    }
    let invalid = Some(("chain_conveyor.blocks_invalid", "Invalid conveyors"));
    let connections = connections_of(&host.mod_block_entity(second).ok_or(invalid)?.nbt);
    let first_connections = connections_of(&host.mod_block_entity(first).ok_or(invalid)?.nbt);
    let reject = |why: rules::Reject| Some((why.key(), why.text()));
    rules::validate_connection(first, second, &connections).map_err(reject)?;
    if first_connections.len() >= rules::MAX_CONNECTIONS {
        return Err(reject(rules::Reject::CannotAddMoreConnections));
    }
    let offset = [second[0] - first[0], second[1] - first[1], second[2] - first[2]];
    let cost = rules::chain_cost(offset) as u32;
    if player.game_mode != util::CREATIVE {
        let taken = host.take_items(CHAIN, cost);
        if taken < cost {
            if taken > 0 {
                host.give_items(CHAIN, taken);
            }
            return Err(Some(NOT_ENOUGH));
        }
    }
    add_connection(host, first, offset);
    add_connection(host, second, [-offset[0], -offset[1], -offset[2]]);
    host.play_sound("minecraft:block.chain.place", util::centre(second), 4, 1.0, 0.8);
    Ok(())
}

/// `ChainConveyorConnectionPacket.applySettings`: takes the chain between two conveyors off and gives its chains back.
pub(super) fn disconnect(host: &mut dyn Host, player: &crate::compat::NativeServerPlayer, first: Pos, second: Pos) {
    let offset = [second[0] - first[0], second[1] - first[1], second[2] - first[2]];
    let joined = host.mod_block_entity(first).is_some_and(|e| connections_of(&e.nbt).contains(&offset));
    if !joined {
        return;
    }
    if player.game_mode != util::CREATIVE {
        let chains = ItemStack { item: CHAIN.into(), count: rules::chain_cost(offset) as u32, damage: 0, extra: None };
        if let Some(rest) = host.give_stack(player.uuid, chains) {
            util::spawn_item(host, player.position, &rest, [0.0; 3], 0);
        }
    }
    remove_connection_at(host, first, offset);
    remove_connection_at(host, second, [-offset[0], -offset[1], -offset[2]]);
    host.play_sound("minecraft:block.chain.break", util::centre(second), 4, 1.0, 1.0);
}

/// `addConnectionTo`.
fn add_connection(host: &mut dyn Host, pos: Pos, offset: Pos) {
    with_conveyor(&*host, pos, |rt| {
        rt.conveyor.connections.insert(offset);
        rt.dirty = true;
    });
    let now = game_time(&*host);
    host.change_mod_block_entity(pos, &mut |entity| {
        let mut conveyor = read(&entity.nbt);
        conveyor.connections.insert(offset);
        store(entity, &conveyor, now);
    });
    host.block_entity_sync(pos);
}

/// A conveyor put down with its chains by a schematic: each is given to its other end too, which let go of it if it was printed
/// some time before.
pub fn printed(host: &mut dyn Host, pos: Pos) {
    let Some(connections) = host.mod_block_entity(pos).map(|entity| connections_of(&entity.nbt)) else { return };
    for offset in connections {
        let other = offset_pos(pos, offset);
        if host.block(other) == ID {
            add_connection(host, pos, offset);
            add_connection(host, other, offset.map(|v| -v));
        }
    }
}

/// `removeConnectionTo`: the chain goes, and the boxes on it drop.
fn remove_connection_at(host: &mut dyn Host, pos: Pos, offset: Pos) {
    if host.block(pos) != ID {
        return;
    }
    let dropped = with_conveyor(&*host, pos, |rt| {
        rt.dirty = true;
        rt.conveyor.remove_connection(offset)
    })
    .flatten()
    .unwrap_or_default();
    for boxed in dropped {
        util::spawn_item(host, util::centre(pos), &boxed.item, [0.0; 3], 10);
    }
    let now = game_time(&*host);
    host.change_mod_block_entity(pos, &mut |entity| {
        let mut conveyor = read(&entity.nbt);
        conveyor.connections.remove(&offset);
        conveyor.travelling.remove(&offset);
        store(entity, &conveyor, now);
    });
    host.block_entity_sync(pos);
}

// --- drawing -----------------------------------------------------------------------------------------

/// A chain: two crossed strips of the chain texture along `stats`, `scroll` blocks on.
fn draw_chain(host: &dyn Host, draw: &mut crate::compat::BlockEntityDraw, stats: &Stats, scroll: f64) {
    let d = [stats.end[0] - stats.start[0], stats.end[1] - stats.start[1], stats.end[2] - stats.start[2]];
    let norm = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if norm < 1e-6 {
        return;
    }
    let u = [d[0] / norm, d[1] / norm, d[2] / norm];
    // Two directions across the chain: sideways (horizontal) and the third axis.
    let side = {
        let s = [u[2], 0.0, -u[0]];
        let n = (s[0] * s[0] + s[2] * s[2]).sqrt().max(1e-6);
        [s[0] / n, 0.0, s[2] / n]
    };
    let up = [
        u[1] * side[2] - u[2] * side[1],
        u[2] * side[0] - u[0] * side[2],
        u[0] * side[1] - u[1] * side[0],
    ];
    let radius = 1.5 / 16.0;
    // The strips lie halfway between the two, as a chain's do.
    let slant = |sign: f64| -> [f64; 3] { std::array::from_fn(|i| (side[i] + sign * up[i]) * std::f64::consts::FRAC_1_SQRT_2) };
    for [from, to, far, near] in rules::chain_pieces(norm, scroll) {
        let at = |t: f64, across: [f64; 3], offset: f64| -> [f32; 3] {
            std::array::from_fn(|i| (stats.start[i] + u[i] * t + across[i] * offset) as f32)
        };
        for (across, u0) in [(slant(1.0), 0.0f32), (slant(-1.0), 3.0f32)] {
            let uv = [u0, (far * 16.0) as f32, u0 + 3.0, (near * 16.0) as f32];
            let quad = [at(to, across, -radius), at(from, across, -radius), at(from, across, radius), at(to, across, radius)];
            host.draw_quad(draw, SPRITE, quad, uv, 0xFF_FFFF);
            // And the back of it.
            let back = [quad[3], quad[2], quad[1], quad[0]];
            host.draw_quad(draw, SPRITE, back, uv, 0xFF_FFFF);
        }
    }
}

/// The packages this client sees swing, by their `net_id`.
static SWINGING: Mutex<BTreeMap<i32, Dangle>> = Mutex::new(BTreeMap::new());

/// `ChainConveyorRenderer.renderBox`: a package and its ropes on the conveyor at `pos`. `held(tick)` is the point the
/// chain holds it at (in the world) at a tick, and its yaw.
fn draw_box(
    host: &dyn Host,
    draw: &mut crate::compat::BlockEntityDraw,
    pos: Pos,
    boxed: &Package<ItemStack>,
    reversed: bool,
    held: &dyn Fn(i64) -> ([f64; 3], f32),
) {
    let now = draw.game_time;
    let pose = {
        let mut swinging = SWINGING.lock().unwrap_or_else(PoisonError::into_inner);
        swinging.retain(|_, dangle| (now - dangle.tick).abs() <= dangle::EXPIRES);
        let fresh = || {
            let (at, yaw) = held(now);
            Dangle::new(at, yaw, now)
        };
        if boxed.net_id == 0 {
            // Saved before packages had ids: it hangs still.
            fresh().pose(draw.partial)
        } else {
            let dangle = swinging.entry(boxed.net_id).or_insert_with(fresh);
            dangle.advance(now, held);
            dangle.pose(draw.partial)
        }
    };
    let hook = super::package::style_hook(&boxed.item.item);
    let at: [f32; 3] = std::array::from_fn(|i| (pose.at[i] - f64::from(pos[i])) as f32);
    draw.push();
    draw.translate([at[0], at[1] + 10.0 / 16.0, at[2]]);
    draw.rotate_about([0.0, 1.0, 0.0], pose.yaw, [0.0; 3]);
    draw.rotate_about([0.0, 0.0, 1.0], pose.z_rot, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], pose.x_rot, [0.0; 3]);
    draw.translate([-0.5, -0.5 - hook + 7.0 / 16.0, -0.5]);
    super::package::draw(host, draw, &boxed.item.item, Some(reversed));
    draw.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(item: &str) -> ItemStack {
        ItemStack { item: item.into(), count: 1, damage: 0, extra: None }
    }

    #[test]
    fn a_conveyor_survives_being_saved_and_read() {
        let mut conveyor: Conveyor<ItemStack> = Conveyor::default();
        conveyor.connections.insert([10, 0, 0]);
        conveyor.connections.insert([0, 2, -8]);
        let boxed = |position: f32| Package {
            position,
            address: String::new(),
            item: stack("create:cardboard_package_12x12"),
            just_flipped: false,
            net_id: 7,
        };
        conveyor.looping.push(boxed(33.5));
        conveyor.travelling.insert([10, 0, 0], vec![boxed(2.25), boxed(4.0)]);
        let mut nbt = Compound::new();
        for (key, value) in diff(&nbt, &conveyor, 99) {
            util::put(&mut nbt, key, value);
        }
        let back = read(&nbt);
        assert_eq!(back.connections, conveyor.connections);
        assert_eq!(back.looping, conveyor.looping);
        assert_eq!(back.travelling, conveyor.travelling);
        assert_eq!(util::long(&nbt, SINCE), 99);
        // Nothing differs now.
        assert!(diff(&nbt, &back, 100).is_empty());
    }

    #[test]
    fn a_package_keeps_its_address_through_saving() {
        let mut item = stack("create:cardboard_package_12x12");
        item.data_mut().set_other("create:package_address", Some(Tag::String("depot".into())));
        let mut conveyor: Conveyor<ItemStack> = Conveyor::default();
        conveyor.looping.push(Package { position: 10.0, address: "depot".into(), item, just_flipped: false, net_id: 0 });
        let mut nbt = Compound::new();
        for (key, value) in diff(&nbt, &conveyor, 1) {
            util::put(&mut nbt, key, value);
        }
        let back = read(&nbt);
        assert_eq!(back.looping[0].address, "depot");
    }

    #[test]
    fn the_chain_sprite_is_keyed_as_the_atlas_keys_vanilla_sprites() {
        assert!(!SPRITE.contains(':'), "{SPRITE}");
        assert!(SPRITE.starts_with("block/"));
    }

    #[test]
    fn an_empty_entity_reads_as_a_conveyor_with_nothing() {
        let conveyor = read(&Compound::new());
        assert!(conveyor.connections.is_empty() && conveyor.looping.is_empty() && conveyor.travelling.is_empty());
    }

    // --- the glue, run against a world double -------------------------------------------------------

    const GLUE_DIM: &str = "test:chain_glue";

    /// A world of block entities that the conveyor hook and a stand-in Frogport register run in.
    #[derive(Default)]
    struct Glue {
        blocks: HashMap<Pos, String>,
        entities: HashMap<Pos, crate::compat::ModBlockEntity>,
        sounds: Vec<String>,
    }

    impl Host for Glue {
        fn dimension(&self) -> &'static str {
            GLUE_DIM
        }
        fn block(&self, pos: Pos) -> String {
            self.blocks.get(&pos).cloned().unwrap_or_default()
        }
        fn mod_block_entity(&self, pos: Pos) -> Option<crate::compat::ModBlockEntity> {
            self.entities.get(&pos).cloned()
        }
        fn change_mod_block_entity(&mut self, pos: Pos, change: &mut dyn FnMut(&mut crate::compat::ModBlockEntity)) -> bool {
            self.entities.get_mut(&pos).map(|e| change(e)).is_some()
        }
        fn chunk_is_loaded(&self, _: &str, _: [i32; 2]) -> bool {
            true
        }
        fn block_entity_sync(&mut self, _: Pos) {}
        fn play_sound(&mut self, sound: &str, _: [f64; 3], _: usize, _: f32, _: f32) -> bool {
            self.sounds.push(sound.to_owned());
            true
        }
    }

    impl Glue {
        fn conveyor(&mut self, pos: Pos, connection: Pos) {
            let mut conveyor: Conveyor<ItemStack> = Conveyor::default();
            conveyor.connections.insert(connection);
            let mut entity = crate::compat::ModBlockEntity { id: ID.into(), nbt: kinetic::new_entity(), ..Default::default() };
            store(&mut entity, &conveyor, 0);
            self.blocks.insert(pos, ID.into());
            self.entities.insert(pos, entity);
        }

        /// One server tick of the conveyor at `pos`, as the engine runs it: a copy of the entity
        /// ticks and is written back.
        fn tick(&mut self, pos: Pos) {
            // The engine lends the entity to its tick: it is not in the world meanwhile.
            let mut entity = self.entities.remove(&pos).expect("a conveyor");
            Conveyors.block_entity_tick(self, &mut BlockEntityTickEvent { pos, entity: &mut entity });
            self.entities.insert(pos, entity);
        }
    }

    /// Two chained wheels with a Frogport (address `depot`) registering on the far one every 10 ticks,
    /// and a package for `depot` looping on the near one: it must cross and be caught.
    fn glue_run(a_first: bool, a: Pos, link: Pos, rpm: f32, start: f32, clock: i64) {
        let b = [a[0] + link[0], a[1] + link[1], a[2] + link[2]];
        let mut world = Glue::default();
        world.conveyor(a, link);
        world.conveyor(b, [-link[0], -link[1], -link[2]]);
        let port = [b[0] + 2, b[1] - 1, b[2]];
        world.blocks.insert(port, super::super::frogport::ID.into());
        world.entities.insert(
            port,
            crate::compat::ModBlockEntity { id: super::super::frogport::ID.into(), items: vec![None; 18], ..Default::default() },
        );
        let target = Target { relative_pos: [-2, 1, 0], chain_pos: 90.0, connection: None, flipped: false };
        let boxed = Package {
            position: start,
            address: "depot".into(),
            item: stack("create:cardboard_package_12x12"),
            just_flipped: false,
            net_id: 7,
        };
        let motor_at = [a[0], a[1] - 1, a[2]];
        let node = Node { kind: Kind::Motor(create_kinetics::Dir::Up), generated: rpm, capacity: 16384.0, impact: 0.0 };
        for t in 0..4000 {
            CLOCK.with(|c| c.set(clock + t));
            {
                let mut networks = crate::kinetic::networks();
                networks.advance();
                networks.report(GLUE_DIM, motor_at, node);
            }
            if t % 10 == 0 {
                register_port(&world, b, [2, -1, 0], &target, "depot");
            }
            if t == 50 {
                with_conveyor(&world, a, |rt| rt.conveyor.add_looping(boxed.clone())).expect("the conveyor is in memory");
            }
            if a_first {
                world.tick(a);
                world.tick(b);
            } else {
                world.tick(b);
                world.tick(a);
            }
            if world.sounds.iter().any(|s| s == "create:frogport_catch") {
                return;
            }
        }
        let seen = with_map(|map| {
            map.get(&(GLUE_DIM.to_owned(), a)).map(|rt| (rt.conveyor.looping.len(), rt.conveyor.routing.clone(), rt.conveyor.connections.clone()))
        });
        panic!("a first {a_first} link {link:?} rpm {rpm} start {start}: not caught; a: {seen:?}");
    }

    #[test]
    fn the_glue_carries_a_package_to_the_port_on_the_other_wheel() {
        let mut x = 9000;
        for link in [[20, 0, 0], [-14, 3, 9], [0, 0, -12], [7, 5, 7]] {
            for rpm in [16.0, -16.0, 64.0, 256.0] {
                for (first, start) in [(true, 0.0), (false, 200.0)] {
                    x += 100;
                    glue_run(first, [x, 64, 9000], link, rpm, start, i64::from(x) * 7 + i64::from(first));
                }
            }
        }
    }
}
