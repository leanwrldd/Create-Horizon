//! Reaching for the chains of Chain Conveyors with a Wrench, a package or a Frogport in hand, taking packages off them, and
//! hanging from them (`ChainConveyorInteractionHandler`, `ChainPackageInteractionHandler`, `ChainConveyorRidingHandler`,
//! `PackagePortTargetSelectionHandler`, `ServerChainConveyorHandler`, `PlayerSkyhookRenderer`). A chain is no block, so the client
//! works out what the look meets and tells the server. The rules are `create_kinetics::rules::chain_interaction`.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::chain_conveyor::{self as chain, Target};
use create_kinetics::rules::chain_interaction::{self as rules, Aim, Click, Conveyor, Ride, Rider};
use create_kinetics::rules::client_motion::Standing;
use create_kinetics::rules::nixie_tube::look_vector;
use create_kinetics::rules::trains::track_preview::Bar;
use mod_api::HostBlockStates;

use crate::compat::{
    self, Adapter, EquipmentSlot, Hooks, Host, LevelTickPostEvent, NativeInventoryKind, NativeServerPlayer,
    NetFromClientEvent, NetFromServerEvent, ParticleOptions, Text, TextExt, WorldPrimitivesEvent,
};
use crate::util;

use super::{chain_conveyor, frogport, package};

/// Server to client: the Frogport is placed, its place chosen before is spent.
const SPENT_CHANNEL: &str = "create_rs:chain_port_spent";
/// Client ticks a conveyor that stopped ticking is remembered.
const FORGET: i64 = 5;
/// `Attributes.BLOCK_INTERACTION_RANGE`.
const REACH_ATTRIBUTE: &str = "minecraft:block_interaction_range";
const REACH: f64 = 4.5;
/// `PackagePortTargetSelectionHandler`'s two colours.
const FITS: u32 = 0x9E_DE73;
const MISFIT: u32 = 0xFF_7171;
const HIT: &str = "minecraft:block.chain.hit";

struct Interaction;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Interaction)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- the client ---------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Client {
    ticks: i64,
    /// The conveyors that tick, and when they last did (`loadedChains`).
    seen: Option<HashMap<Pos, i64>>,
    aim: Option<Aim>,
    outline: Vec<([f64; 3], [f64; 3])>,
    /// The spots drawn this tick: where, how wide and in what colour.
    spots: Vec<([f64; 3], f64, u32)>,
    /// Where the Frogport in hand would stand.
    stand: Option<(Pos, u32)>,
    /// The place chosen for it, and that in the world.
    port: Option<Aim>,
    ride: Option<Ride>,
    /// Everyone who hangs from a chain, by uuid.
    hanging: Vec<u128>,
}

static CLIENT: Mutex<Client> = Mutex::new(Client {
    ticks: 0,
    seen: None,
    aim: None,
    outline: Vec::new(),
    spots: Vec::new(),
    stand: None,
    port: None,
    ride: None,
    hanging: Vec::new(),
});

/// A block entity's client tick.
pub(crate) fn observe(event: &mod_api::BlockEntityClientTickEvent<'_>) {
    if event.entity.id() == chain_conveyor::ID {
        let mut client = lock(&CLIENT);
        let now = client.ticks;
        client.seen.get_or_insert_default().insert(event.pos, now);
    }
}

fn conveyor_at(host: &dyn mod_api::ClientHost, pos: Pos) -> Option<Conveyor> {
    let entity = Adapter::Client(host).mod_block_entity(pos)?;
    (entity.id == chain_conveyor::ID).then(|| Conveyor {
        pos,
        connections: chain_conveyor::connections_of(&entity.nbt),
        rpm: crate::kinetic::speed(&entity),
    })
}

/// What the player holds that has to do with chains.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Wrench,
    Package,
    Frogport,
    Other,
}

fn held(host: &dyn mod_api::ClientHost) -> Held {
    let host = Adapter::Client(host);
    let main = host.equipment(EquipmentSlot::MainHand);
    let wrench = |stack: &compat::ItemStack| &*stack.item == util::WRENCH;
    if main.as_ref().is_some_and(wrench) || host.equipment(EquipmentSlot::OffHand).as_ref().is_some_and(wrench) {
        return Held::Wrench;
    }
    match main {
        Some(stack) if package::is_package(&stack) => Held::Package,
        Some(stack) if &*stack.item == frogport::ID => Held::Frogport,
        _ => Held::Other,
    }
}

/// The player's eye and where their reach ends (a block further than for blocks).
fn sight(host: &dyn mod_api::ClientHost) -> Option<([f64; 3], [f64; 3])> {
    let camera = host.camera()?;
    let eye = compat::player_eye(host)?;
    let reach = attribute(host, REACH_ATTRIBUTE).unwrap_or(REACH) + 1.0;
    let look = look_vector(camera.yaw, camera.pitch);
    Some((eye, std::array::from_fn(|i| eye[i] + look[i] * reach)))
}

fn attribute(host: &dyn mod_api::ClientHost, name: &str) -> Option<f64> {
    let living = host.living(host.camera_entity()?)?;
    living.attribute_value(host, name).filter(|value| value.is_finite() && *value > 0.0)
}

fn sneaking(host: &dyn mod_api::ClientHost) -> bool {
    host.camera_entity().and_then(|entity| entity.is_shift_key_down(host)).unwrap_or(false)
}

fn send(host: &mut dyn mod_api::ClientHost, channel: &str, text: &str) {
    let _ = Adapter::ClientMut(host).net_send_to_server(channel, text.as_bytes());
}

fn chain_sound(host: &dyn mod_api::ClientHost, pitch: f32, volume: f32) {
    host.play_local_sound(&mod_api::SoundPlay::ui(HIT).with_volume(volume).with_pitch(pitch), 0);
}

pub(crate) fn client_tick(host: &mut dyn mod_api::ClientHost) {
    if host.is_paused() {
        return;
    }
    let seen: Vec<Pos> = {
        let mut client = lock(&CLIENT);
        client.ticks += 1;
        let now = client.ticks;
        let seen = client.seen.get_or_insert_default();
        seen.retain(|_, tick| now - *tick <= FORGET);
        seen.keys().copied().collect()
    };
    ride(host);
    let holds = held(&*host);
    let aim = if seen.is_empty() || holds == Held::Other { None } else { aim_at(&*host, &seen, holds) };
    let outline = aim.as_ref().and_then(|aim| Some(rules::outline(aim, &conveyor_at(&*host, aim.conveyor)?)));
    {
        let mut client = lock(&CLIENT);
        client.spots.clear();
        client.stand = None;
        // `ChainPointSelection`.
        if let Some(aim) = aim.as_ref().filter(|_| holds != Held::Wrench) {
            client.spots.push((aim.at, 1.0 / 6.0, 0xFF_FFFF));
        }
        client.aim = aim;
        client.outline = outline.unwrap_or_default();
    }
    if holds == Held::Frogport {
        preview_port(host);
    }
}

fn aim_at(host: &dyn mod_api::ClientHost, seen: &[Pos], holds: Held) -> Option<Aim> {
    let (eye, to) = sight(host)?;
    let conveyors: Vec<Conveyor> = seen.iter().filter_map(|pos| conveyor_at(host, *pos)).collect();
    let hit = match host.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { hit, .. }) => Some(hit.point),
        Some(mod_api::CrosshairTarget::Entity { point, .. }) => Some(point),
        _ => None,
    };
    let nearest = hit.map_or(f64::MAX, |at| (0..3).map(|i| (at[i] - eye[i]).powi(2)).sum());
    rules::aim(&conveyors, eye, to, nearest, holds == Held::Wrench && sneaking(host))
}

/// `PackagePortTargetSelectionHandler.tick` with a Frogport in hand and a place chosen for it.
fn preview_port(host: &mut dyn mod_api::ClientHost) {
    let Some(at) = lock(&CLIENT).port.as_ref().map(|aim| aim.at) else { return };
    let Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) = host.crosshair_target() else {
        lock(&CLIENT).spots.push((at, 1.0 / 5.0, FITS));
        return;
    };
    let free = |pos: Pos| {
        let state = host.level(host.dimension()).and_then(|level| level.block_state(&*host, pos));
        state.is_none_or(|state| host.block_states().replaceable(state).unwrap_or(false))
    };
    let pos: Pos = [pos.x, pos.y, pos.z];
    let pos: Pos = if free(pos) { pos } else { std::array::from_fn(|i| pos[i] + hit.face[i]) };
    let free = free(pos);
    let (colour, key, text) = match rules::reaches(at, pos) {
        Ok(()) => (FITS, "package_port.valid", "It can work here"),
        Err((key, text)) => (MISFIT, key, text),
    };
    let line = Text::translate_with_fallback(format!("create.{key}"), text, vec![]).with_color(colour);
    let _ = host.show_action_bar(line);
    {
        let mut client = lock(&CLIENT);
        client.spots.push((at, 1.0 / 5.0, colour));
        if !free {
            return;
        }
        client.stand = Some((pos, colour));
    }
    connection_dust(host, pos, at, colour);
}

/// `animateConnection`: dust that runs from the port's foot to its place on the chain.
fn connection_dust(host: &mut dyn mod_api::ClientHost, port: Pos, at: [f64; 3], colour: u32) {
    const SEGMENTS: i32 = 4;
    const APART: f64 = 10.0 / SEGMENTS as f64;
    let time = lock(&CLIENT).ticks as f64;
    let rgb = [16, 8, 0].map(|shift| (colour >> shift & 0xFF) as f32 / 255.0);
    let from = [f64::from(port[0]) + 0.5, f64::from(port[1]), f64::from(port[2]) + 0.5];
    for i in 0..SEGMENTS {
        let along = ((time / 3.0) % APART + f64::from(i) * APART) / 10.0;
        let place = std::array::from_fn(|i| from[i] + (at[i] - from[i]) * along);
        compat::add_client_options(host, &ParticleOptions::dust(rgb, 1.0), place, [0.0; 3]);
    }
}

/// `InputEvents.onClickInput`: a use that a chain, or a package on one, takes.
pub(crate) fn interaction_key(host: &mut dyn mod_api::ClientHost, event: &mod_api::InteractionKeyMappingTriggeredEvent) -> mod_api::Flow {
    if event.key != mod_api::InteractionKey::Use || event.hand != mod_api::Hand::Main {
        return mod_api::Flow::Continue;
    }
    let pressed = event.attempt == mod_api::InteractionAttempt::Press;
    let holds = held(&*host);
    let aim = lock(&CLIENT).aim.clone();
    let click = match (aim, holds) {
        (Some(aim), Held::Wrench) if sneaking(&*host) => {
            aim.connection.map(|connection| Click::Dismantle { conveyor: aim.conveyor, connection })
        }
        (Some(aim), Held::Wrench) => {
            if pressed {
                embark(host, &aim);
            }
            return mod_api::Flow::Cancel;
        }
        (Some(Aim { conveyor, connection, position, .. }), Held::Package) => Some(Click::Put { conveyor, connection, position }),
        (Some(aim), Held::Frogport) => {
            let Aim { conveyor, connection, position, .. } = aim;
            lock(&CLIENT).port = Some(aim);
            Some(Click::Port { conveyor, connection, position })
        }
        (_, Held::Wrench | Held::Frogport) => None,
        _ if Adapter::Client(&*host).equipment(EquipmentSlot::MainHand).is_some_and(|stack| &*stack.item == "minecraft:iron_chain") => None,
        _ => package_met(&*host),
    };
    let Some(click) = click else { return mod_api::Flow::Continue };
    if pressed {
        send(host, rules::CLICK_CHANNEL, &click.encode());
    }
    mod_api::Flow::Cancel
}

/// `ChainPackageInteractionHandler.onUse`: the package on a chain that the look meets.
fn package_met(host: &dyn mod_api::ClientHost) -> Option<Click> {
    let seen: Vec<Pos> = lock(&CLIENT).seen.as_ref().map(|seen| seen.keys().copied().collect()).unwrap_or_default();
    if seen.is_empty() {
        return None;
    }
    let (eye, to) = sight(host)?;
    let host = Adapter::Client(host);
    seen.into_iter().find_map(|conveyor| {
        let boxes = chain_conveyor::packages_at(&host, conveyor);
        let (connection, position, _) = boxes.into_iter().find(|(_, _, at)| rules::meets_package(*at, eye, to))?;
        Some(Click::Take { conveyor, connection, position })
    })
}

/// `ChainConveyorRidingHandler.embark`.
fn embark(host: &mut dyn mod_api::ClientHost, aim: &Aim) {
    let Some(conveyor) = conveyor_at(&*host, aim.conveyor) else { return };
    lock(&CLIENT).ride = Some(Ride::new(aim, conveyor.rpm));
    let key = host.mapping("key.sneak").ok().flatten().map_or_else(|| Text::literal("Shift".to_owned()), |mapping| mapping.label);
    let _ = host.show_action_bar(Text::translate("mount.onboard", vec![key]));
    chain_sound(&*host, 1.0, 0.5);
}

/// `ChainConveyorRidingHandler.clientTick`.
fn ride(host: &mut dyn mod_api::ClientHost) {
    let Some(mut ride) = lock(&CLIENT).ride.clone() else { return };
    let before = ride.conveyor;
    let motion = (|| {
        if held(&*host) != Held::Wrench || sneaking(&*host) {
            return None;
        }
        let entity = host.camera_entity()?;
        let [low, high] = entity.bounding_box(&*host)?;
        let camera = host.camera()?;
        let rider = Rider {
            feet: entity.position(&*host)?,
            height: high[1] - low[1],
            scale: attribute(&*host, "minecraft:scale").unwrap_or(1.0),
            motion: entity.velocity(&*host)?,
            look: look_vector(camera.yaw, camera.pitch),
        };
        ride.tick(&rider, &|pos| conveyor_at(&*host, pos))
    })();
    let ticks = lock(&CLIENT).ticks;
    match motion {
        Some(motion) => {
            host.set_local_player_velocity(motion);
            if ticks % rules::HANGING_EVERY == 0 || before != ride.conveyor {
                send(host, rules::RIDING_CHANNEL, &rules::encode_riding(ride.conveyor, false));
            }
            lock(&CLIENT).ride = Some(ride);
        }
        None => {
            lock(&CLIENT).ride = None;
            send(host, rules::RIDING_CHANNEL, &rules::encode_riding(before, true));
            chain_sound(&*host, 0.75, 0.35);
        }
    }
}

/// Whether the local player hangs from a chain.
pub(crate) fn riding() -> bool {
    lock(&CLIENT).ride.is_some()
}

/// `hideVanillaBlockSelection`.
pub(crate) fn hides_block_outline() -> bool {
    lock(&CLIENT).aim.is_some()
}

/// `PlayerSkyhookRenderer.afterSetupAnim`.
pub(crate) fn set_player_pose(host: &dyn mod_api::ClientHost, event: &mut mod_api::SetPlayerPoseEvent<'_>) {
    use mod_api::HumanoidPart::{Body, Head, LeftArm, LeftLeg, RightArm, RightLeg};
    if !lock(&CLIENT).hanging.contains(&event.player_ref.uuid()) {
        return;
    }
    let entity = event.player_ref.entity();
    let wrench = host
        .living(entity)
        .and_then(|living| living.equipment(host, EquipmentSlot::MainHand))
        .is_some_and(|stack| stack.item().id(host).to_string() == util::WRENCH);
    let left = entity.main_arm(host) == Some(mod_api::MainHand::Left);
    let numbers = |pose: mod_api::PartPose| [pose.x, pose.y, pose.z, pose.x_rot, pose.y_rot, pose.z_rot];
    const PARTS: [mod_api::HumanoidPart; 6] = [Head, Body, RightArm, LeftArm, RightLeg, LeftLeg];
    let mut parts = [[0.0; 6]; 6];
    for (part, out) in PARTS.into_iter().zip(&mut parts) {
        let pose = if part == Head { event.pose.vanilla(part) } else { event.pose.at_rest(part) };
        let Some(pose) = pose else { return };
        *out = numbers(pose);
    }
    let parts = rules::hanging_pose(parts, left != !wrench, event.player.age);
    for (part, [x, y, z, x_rot, y_rot, z_rot]) in PARTS.into_iter().zip(parts) {
        if let Some(mut pose) = event.pose.at_rest(part) {
            (pose.x, pose.y, pose.z, pose.x_rot, pose.y_rot, pose.z_rot) = (x, y, z, x_rot, y_rot, z_rot);
            let _ = event.pose.set(part, pose);
        }
    }
}

// ---- the server ---------------------------------------------------------------------------------------------------

/// Clicks to do with the level's next tick (a player's slots can't be written from a message of theirs).
static CLICKS: Mutex<Vec<(u128, Click)>> = Mutex::new(Vec::new());
/// The place each player chose for the Frogport in hand: the dimension and the click.
static PORTS: Mutex<BTreeMap<u128, (String, Click)>> = Mutex::new(BTreeMap::new());
/// `ServerChainConveyorHandler.hangingPlayers`: who hangs from a chain, and when they last said so.
static HANGING: Mutex<BTreeMap<u128, i64>> = Mutex::new(BTreeMap::new());

fn tell_hanging(host: &mut dyn Host) {
    let text = rules::encode_hanging(&lock(&HANGING).keys().copied().collect::<Vec<_>>());
    for player in host.server_players() {
        let _ = host.net_send_to_player(player.uuid, rules::HANGING_CHANNEL, text.as_bytes());
    }
}

/// The ground a hanging player's movement reports are given, so the server neither counts a fall nor calls it flying.
pub(crate) fn footing(player: u128, now: i64) -> Option<Standing> {
    let since = lock(&HANGING).get(&player).copied()?;
    (now - since <= rules::HANGING_FOR).then_some(Standing { ceiling: f64::MAX, since })
}

fn within(player: &NativeServerPlayer, pos: Pos, range: f64) -> bool {
    let at = util::centre(pos);
    (0..3).map(|i| (at[i] - player.position[i]).powi(2)).sum::<f64>() <= range * range
}

fn hear_riding(host: &mut dyn Host, uuid: u128, data: &[u8]) {
    let Some((pos, stop)) = std::str::from_utf8(data).ok().and_then(rules::decode_riding) else { return };
    let Some(player) = host.server_players().into_iter().find(|player| player.uuid == uuid) else { return };
    let real = host.block(pos) == chain_conveyor::ID && within(&player, pos, chain::MAX_LENGTH * 2.0);
    let changed = if stop || !real {
        lock(&HANGING).remove(&uuid).is_some()
    } else {
        lock(&HANGING).insert(uuid, util::game_time(&*host)).is_none()
    };
    if real {
        let server = host.new_server();
        if let Some(player) = server.player(uuid) {
            player.entity().reset_fall_distance(server);
        }
    }
    if changed {
        tell_hanging(host);
    }
}

/// `ChainPackageInteractionPacket.applySettings` and `ChainConveyorConnectionPacket.applySettings` for a chain taken down.
fn run(host: &mut dyn Host, player: &NativeServerPlayer, click: Click) {
    let slot = usize::from(player.selected_slot);
    let stacks = host.player_stacks(player.uuid).unwrap_or_default();
    let in_hand = stacks.get(slot).cloned().flatten();
    match click {
        Click::Dismantle { conveyor, connection } => {
            let holds = |slot| host.player_equipment(player.uuid, slot).is_some_and(|stack| &*stack.item == util::WRENCH);
            if holds(EquipmentSlot::MainHand) || holds(EquipmentSlot::OffHand) {
                chain_conveyor::disconnect(host, player, conveyor, std::array::from_fn(|i| conveyor[i] + connection[i]));
            }
        }
        Click::Put { conveyor, connection, position } => {
            let Some(stack) = in_hand.filter(package::is_package) else { return };
            let one = compat::ItemStack { count: 1, ..stack.clone() };
            if !chain_conveyor::put_package(host, conveyor, connection, position, &one) || player.game_mode == util::CREATIVE {
                return;
            }
            let rest = (stack.count > 1).then(|| compat::ItemStack { count: stack.count - 1, ..stack.clone() });
            let _ = host.set_inventory_slot_typed(player.uuid, NativeInventoryKind::Player, slot, Some(&stack), rest);
        }
        Click::Take { conveyor, connection, position } => {
            let Some(stack) = chain_conveyor::take_package(host, conveyor, connection, position) else { return };
            let to_hand = in_hand.is_none()
                && host
                    .set_inventory_slot_typed(player.uuid, NativeInventoryKind::Player, slot, None, Some(stack.clone()))
                    .is_ok();
            if !to_hand && let Some(rest) = host.give_stack(player.uuid, stack) {
                util::spawn_item(host, player.position, &rest, [0.0; 3], 0);
            }
        }
        Click::Port { .. } => {
            lock(&PORTS).insert(player.uuid, (player.dimension.to_string(), click));
        }
    }
}

/// `flushSettings`: the place `uuid` chose for the Frogport they now placed at `port`, when it can work there.
pub(super) fn chosen_target(host: &mut dyn Host, uuid: u128, port: Pos) -> Option<Target> {
    let (dimension, click) = lock(&PORTS).remove(&uuid)?;
    let _ = host.net_send_to_player(uuid, SPENT_CHANNEL, &[]);
    let Click::Port { conveyor, connection, position } = click else { return None };
    if dimension != host.dimension() || host.block(conveyor) != chain_conveyor::ID {
        return None;
    }
    let target = Target {
        relative_pos: std::array::from_fn(|i| conveyor[i] - port[i]),
        chain_pos: position,
        connection,
        flipped: crate::kinetic::speed(&host.mod_block_entity(conveyor)?) < 0.0,
    };
    let at = chain_conveyor::exact_location(&*host, port, &target)?;
    rules::reaches(at, port).is_ok().then_some(target)
}

impl Hooks for Interaction {
    fn net_from_client(&self, host: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel == rules::RIDING_CHANNEL {
            hear_riding(host, event.player, event.data);
        } else if event.channel == rules::CLICK_CHANNEL
            && let Some(click) = std::str::from_utf8(event.data).ok().and_then(Click::decode)
        {
            lock(&CLICKS).push((event.player, click));
        }
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        if host.dimension() == "minecraft:overworld" && !lock(&HANGING).is_empty() {
            let now = util::game_time(&*host);
            let lapsed = {
                let mut hanging = lock(&HANGING);
                let before = hanging.len();
                hanging.retain(|_, since| (0..=rules::HANGING_FOR).contains(&(now - *since)));
                hanging.len() != before
            };
            if lapsed || now % rules::HANGING_EVERY == 0 {
                tell_hanging(host);
            }
        }
        if lock(&CLICKS).is_empty() {
            return;
        }
        let dimension = host.dimension();
        for player in host.server_players().into_iter().filter(|player| player.dimension == dimension) {
            let due: Vec<_> = lock(&CLICKS).extract_if(.., |(uuid, _)| *uuid == player.uuid).collect();
            for (_, click) in due {
                let near = within(&player, click.conveyor(), chain::MAX_LENGTH + 16.0);
                if near && player.game_mode != util::SPECTATOR && host.block(click.conveyor()) == chain_conveyor::ID {
                    run(host, &player, click);
                }
            }
        }
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == SPENT_CHANNEL {
            lock(&CLIENT).port = None;
        } else if event.channel == rules::HANGING_CHANNEL
            && let Ok(text) = std::str::from_utf8(event.data)
        {
            lock(&CLIENT).hanging = rules::decode_hanging(text);
        }
    }

    fn world_primitives(&self, _: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        let client = lock(&CLIENT);
        for (from, to) in &client.outline {
            event.primitives.line(*from, *to, 0x66_000000, 2.0);
        }
        let mut quads = |from: [f64; 3], to: [f64; 3], width: f64, colour: u32| {
            let faces = Bar { from, to, width }.faces();
            event.primitives.quads.extend(
                faces.into_iter().map(|face| mod_api::WorldQuad::new(face, 0xFF00_0000 | colour, mod_api::WorldDepth::Tested)),
            );
        };
        for (at, wide, colour) in &client.spots {
            quads([at[0] - wide / 2.0, at[1], at[2]], [at[0] + wide / 2.0, at[1], at[2]], *wide, *colour);
        }
        // `TargetedFrogPos`: the foot of the block, an eighth in.
        if let Some(([x, y, z], colour)) = client.stand {
            let [x, y, z] = [x, y, z].map(f64::from);
            let corner = |i: i32| [x + if i == 0 || i == 3 { 0.125 } else { 0.875 }, y, z + if i < 2 { 0.125 } else { 0.875 }];
            for i in 0..4 {
                quads(corner(i), corner((i + 1) % 4), 1.0 / 16.0, colour);
            }
        }
    }
}
