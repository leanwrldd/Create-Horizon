//! Create's own particles and the effects that go with them (`AirParticle`, `AirFlowParticle`, `RotationIndicatorParticle`,
//! `SteamJetParticle`, `WiFiParticle`, `KineticEffectHandler`, `WiFiEffectPacket`): the air at fans, chutes and Backtanks, a
//! Nozzle's puffs, the steam of engines and whistles, the waves and the bulb of the stock blocks, the rings of a block that
//! was placed or changed its speed (with goggles on), and the smoke of a network that is asked for too much. The rules are
//! `create_kinetics::rules::fx` and `rules::fan_particles`; the pictures and models are named by `tools/content/fx.py`.
//!
//! The air and the rings are particle types of the mod: Horizon hands each of them to its provider here once a tick, with no
//! way to look at the world, so what they need (a fan's current, whether goggles are worn) is kept in statics by the client's
//! tick. The steam and the waves are models: such a particle always faces the camera, and these stand by themselves.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::display_link::bulb_glow;
use create_kinetics::rules::fan::Wind;
use create_kinetics::rules::trains::sounds::Loop;
use create_kinetics::rules::fan_particles::{self as flow, AIR_FLOW, Emit};
use create_kinetics::rules::fx::{self as rules, Jet, Mote, Wave};
use create_kinetics::rules::ponder_particles::Rng;
use create_kinetics::{Dir, Pos};

use super::{backtank, chute, fan, fan_nozzle, logistics, steam_engine, steam_engine_whistle, train_sounds};
use crate::compat::{
    self, Adapter, EquipmentSlot, Hooks, Host, NetFromServerEvent, ParticleOptions, ParticleType, PlaceBlockEvent,
    StandaloneModelsEvent, WorldPrimitivesEvent,
};
use crate::{kinetic, util};

const CHANNEL: &str = "create:fx";
/// `sendToClientsAround(level, pos, 32, ..)`.
const SEEN_FROM: f64 = 32.0;
/// How long a block that was just placed may take to get its speed from its network.
const PATIENCE: i64 = 3;

struct Fx;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Fx)
}

// --- what the server tells -------------------------------------------------------------------------------------------------

/// What one message shows at a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    /// `WiFiEffectPacket` and a requester's success.
    Wave,
    /// `RedstoneRequesterEffectPacket` when the request failed.
    Refused,
    /// `BacktankBlockEntity.playFilledEffect`.
    TankFull,
    /// `GlueEffectPacket`: glue on this side of the block.
    Glue(Dir),
}

impl Shown {
    const PLAIN: [Shown; 3] = [Shown::Wave, Shown::Refused, Shown::TankFull];

    fn every() -> impl Iterator<Item = Shown> {
        Self::PLAIN.into_iter().chain(Dir::ALL.into_iter().map(Shown::Glue))
    }

    fn code(self) -> Option<u8> {
        Self::every().position(|shown| shown == self).map(|i| i as u8)
    }

    /// How near a player must be to be told.
    fn seen_from(self) -> f64 {
        if matches!(self, Shown::Glue(_)) { 100.0 } else { SEEN_FROM }
    }
}

fn encode(shown: Shown, at: Pos) -> Vec<u8> {
    shown.code().into_iter().chain(at.iter().flat_map(|n| n.to_le_bytes())).collect()
}

fn decode(data: &[u8]) -> Option<(Shown, Pos)> {
    let (&kind, rest) = data.split_first()?;
    let shown = Shown::every().nth(usize::from(kind))?;
    if rest.len() != 12 {
        return None;
    }
    Some((shown, std::array::from_fn(|i| i32::from_le_bytes([rest[i * 4], rest[i * 4 + 1], rest[i * 4 + 2], rest[i * 4 + 3]]))))
}

/// Shows `shown` at the block `at` to every player near.
pub(super) fn show(host: &mut dyn Host, shown: Shown, at: Pos) {
    let data = encode(shown, at);
    let dimension = host.dimension();
    for player in host.server_players() {
        let away = (0..3).map(|i| (player.position[i] - f64::from(at[i])).powi(2)).sum::<f64>();
        if player.dimension == dimension && away < shown.seen_from().powi(2) {
            let _ = host.net_send_to_player(player.uuid, CHANNEL, &data);
        }
    }
}

/// Shows it to one player.
pub(super) fn show_to(host: &mut dyn Host, player: u128, shown: Shown, at: Pos) {
    let _ = host.net_send_to_player(player, CHANNEL, &encode(shown, at));
}

/// `KineticEffectHandler`'s countdowns on the server: when, by dimension and block.
#[derive(Default)]
struct Queue {
    rings: BTreeMap<(&'static str, Pos), i64>,
    stress: BTreeMap<(&'static str, Pos), (i64, bool)>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue { rings: BTreeMap::new(), stress: BTreeMap::new() });

fn queue() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `queueRotationIndicators`.
fn queue_rings(host: &dyn Host, pos: Pos) {
    let due = util::game_time(host) + i64::from(rules::WAIT);
    queue().rings.insert((host.dimension(), pos), due);
}

/// A kinetic block's tick: a source whose own speed changed its level shows its rings, and a block whose network got
/// overstressed or recovered puffs.
pub(crate) fn note_kinetic(host: &dyn Host, pos: Pos, generated: f32, speed: (f32, f32), over: (bool, bool), theory: f32) {
    let (before, now) = speed;
    // `!hasSource()`: it turns at what it makes itself.
    if before != now && generated != 0.0 && (generated - now).abs() < 1e-3 && rules::shows_rings(before, now) {
        queue_rings(host, pos);
    }
    if over.0 != over.1 && theory != 0.0 {
        let due = util::game_time(host) + i64::from(rules::WAIT);
        queue().stress.insert((host.dimension(), pos), (due, over.1));
    }
}

/// `KineticEffectHandler.tick` for every block of the level whose countdown is over.
pub(crate) fn level_tick(host: &mut dyn mod_api::ServerHost) {
    let host = &mut Adapter::Server(host);
    let dimension = host.dimension();
    let now = util::game_time(host);
    let (rings, puffs) = {
        let mut queue = queue();
        if queue.rings.is_empty() && queue.stress.is_empty() {
            return;
        }
        // A clock that was turned back must not hold them for ever.
        let due = |at: i64| at <= now || at > now + 100;
        let rings: Vec<(Pos, i64)> = queue.rings.iter().filter(|((d, _), at)| *d == dimension && due(**at)).map(|((_, pos), at)| (*pos, *at)).collect();
        let puffs: Vec<(Pos, bool)> = queue.stress.iter().filter(|((d, _), (at, _))| *d == dimension && due(*at)).map(|((_, pos), (_, over))| (*pos, *over)).collect();
        for (pos, _) in &puffs {
            queue.stress.remove(&(dimension, *pos));
        }
        (rings, puffs)
    };
    for (pos, due) in rings {
        let (kind, rpm) = {
            let networks = kinetic::networks();
            (networks.kind_at(dimension, pos), networks.speed_at(dimension, pos).unwrap_or(0.0))
        };
        if (kind.is_none() || rpm == 0.0) && now >= due && now < due + PATIENCE {
            continue;
        }
        queue().rings.remove(&(dimension, pos));
        let block = host.block(pos);
        let data = kind.and_then(rules::ring_axis).and_then(|axis| rules::ring_data(rpm, axis, rules::radii(&block), now));
        let (Some(data), Some(options)) = (data, compat::own_particle(rules::INDICATOR)) else { continue };
        if let Some(level) = host.level(dimension) {
            level.send_particles_data(host.new_server(), &options, data, util::centre(pos), [0.0; 3], 0.0, rules::RINGS);
        }
    }
    for (pos, over) in puffs {
        let (count, fastest) = rules::stress_puffs(over);
        let options = ParticleOptions::simple(if over { ParticleType::Smoke } else { ParticleType::Cloud });
        // The server's spread of speeds is a bell curve, not a box: a third of the box holds nearly all of it.
        host.send_particles(&options, None, util::centre(pos), [0.0; 3], fastest / 3.0_f64.sqrt(), count);
    }
}

// --- the particles the mod moves (`ParticleProvider`) --------------------------------------------------------------------------

/// Whether the player wears goggles (`RotationIndicatorParticle.Factory`).
static GOGGLES: AtomicBool = AtomicBool::new(false);

/// A fan's current as the client last worked it out.
struct Air {
    built: i64,
    speed: f32,
    facing: Dir,
    air: Option<fan::Air>,
}

static FANS: LazyLock<Mutex<HashMap<Pos, Air>>> = LazyLock::new(Mutex::default);
/// What flow particles threw since the client's last tick.
static THROWN: Mutex<Vec<Emit>> = Mutex::new(Vec::new());

fn fans() -> MutexGuard<'static, HashMap<Pos, Air>> {
    FANS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `tick` on the game's particle as a [`Mote`].
fn moved(particle: &mut mod_api::ModParticle, tick: impl FnOnce(&mut Mote)) {
    let mut mote = Mote {
        at: particle.position,
        motion: particle.velocity,
        age: particle.age,
        lifetime: particle.lifetime,
        size: particle.size,
        rgba: particle.rgba,
        frame: particle.frame,
        gone: false,
        kept: particle.state,
    };
    let born = mote.age <= 1;
    tick(&mut mote);
    // The first tick puts the particle in its place: it doesn't fly there from where it was added.
    if born {
        particle.previous = mote.at;
    }
    particle.position = mote.at;
    particle.velocity = mote.motion;
    particle.lifetime = mote.lifetime;
    particle.size = mote.size;
    particle.rgba = mote.rgba;
    particle.frame = mote.frame;
    particle.state = mote.kept;
    particle.removed |= mote.gone;
}

struct Drifts;

impl mod_api::ParticleProvider for Drifts {
    fn tick(&self, particle: &mut mod_api::ModParticle) {
        moved(particle, rules::drift_tick);
    }
}

struct Rings;

impl mod_api::ParticleProvider for Rings {
    fn tick(&self, particle: &mut mod_api::ModParticle) {
        moved(particle, |mote| rules::ring_tick(mote, GOGGLES.load(Ordering::Relaxed)));
    }
}

struct Flows;

impl mod_api::ParticleProvider for Flows {
    /// `AirFlowParticle.tick`: its four numbers are the fan it belongs to and its dice.
    fn tick(&self, particle: &mut mod_api::ModParticle) {
        let [x, y, z, seed] = particle.state;
        let at = [x, y, z].map(|v| v as i32);
        let mut dice = Rng::seeded(&[(seed * 1e6) as u64, particle.age as u64]);
        let step = {
            let fans = fans();
            fans.get(&at).and_then(|fan| fan.air.as_ref()).and_then(|air| {
                flow::flow_tick(&air.current(at), particle.position, particle.velocity, &mut || dice.float() as f32)
            })
        };
        let Some(step) = step else {
            particle.removed = true;
            return;
        };
        if particle.age <= 1 {
            particle.lifetime = flow::LIFETIME;
            particle.size = rules::quad_size(seed);
        }
        particle.velocity = step.motion;
        particle.position = rules::add(particle.position, step.motion);
        let [r, g, b] = flow::rgb(step.colour);
        particle.rgba = [r, g, b, step.alpha];
        particle.frame = step.picture;
        if !step.extras.is_empty() {
            THROWN.lock().unwrap_or_else(PoisonError::into_inner).extend(step.extras);
        }
    }
}

pub(crate) fn register_providers(event: &mut mod_api::RegisterParticleProvidersEvent<'_>) {
    event.providers.register(rules::AIR.into(), Arc::new(Drifts));
    event.providers.register(rules::INDICATOR.into(), Arc::new(Rings));
    event.providers.register(AIR_FLOW.into(), Arc::new(Flows));
}

// --- the client's side ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Client {
    jets: Vec<Jet>,
    waves: Vec<Wave>,
    /// `SteamEngineBlockEntity.prevAngle`.
    strokes: HashMap<Pos, f32>,
    /// The whistles that sounded last tick.
    sounding: HashSet<Pos>,
    /// `LinkWithBulbBlockEntity.pulse`: when a Stock Link last flashed.
    pulses: HashMap<Pos, i64>,
    /// The wind of the fans the player is in, and its loop.
    wind: Wind,
    gust: Option<train_sounds::Playing>,
    /// Messages that wait for the client's tick, which may add particles.
    told: Vec<(Shown, Pos)>,
}

static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Mutex::default);

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How brightly the bulb of the Stock Link at `pos` glows (`getGlow`), 0 to 200.
pub(super) fn bulb(pos: Pos, now: i64, partial: f32) -> Option<u8> {
    let pulse = *client().pulses.get(&pos)?;
    bulb_glow(now.saturating_sub(pulse) as f32 + partial)
}

/// Whether a block entity of this id ticks on the client for an effect here.
pub(crate) fn listens(id: &str) -> bool {
    matches!(id, fan::ID | fan_nozzle::ID | chute::CHUTE | chute::SMART_CHUTE | steam_engine::ENGINE | steam_engine_whistle::WHISTLE)
        || backtank::is_block(id)
}

pub(super) fn add_drift(host: &mut dyn mod_api::ClientHost, drift: rules::Drift) {
    if let Some(options) = compat::own_particle(rules::AIR) {
        host.add_particle_data(&options, drift.data, drift.at, drift.way);
    }
}

/// The client tick of such a block entity.
pub(crate) fn observe(host: &mut dyn mod_api::ClientHost, event: &mod_api::BlockEntityClientTickEvent<'_>) {
    let (pos, nbt) = (event.pos, &event.entity.nbt);
    let roll = &mut util::random_unit;
    match event.entity.id() {
        fan::ID => blow(host, pos, crate::float(nbt, kinetic::SPEED).unwrap_or(0.0)),
        fan_nozzle::ID => {
            let Some((range, pushing)) = fan_nozzle::reach(&Adapter::Client(&*host), pos) else { return };
            let limit = create_kinetics::rules::fan::PUSH_DISTANCE as i32;
            if let Some((at, motion)) = rules::nozzle_puff(util::centre(pos), range, pushing, limit, roll) {
                compat::add_client_particle(host, ParticleType::Poof, at, motion);
            }
        }
        chute::CHUTE | chute::SMART_CHUTE => {
            let Some(air) = chute::air(&Adapter::Client(&*host), pos, nbt) else { return };
            for drift in rules::chute_air(pos, &air, roll) {
                add_drift(host, drift);
            }
        }
        steam_engine::ENGINE => {
            let Some((facing, target)) = steam_engine::stroke(&Adapter::Client(&*host), pos) else { return };
            let mut client = client();
            let before = client.strokes.get(&pos).copied().unwrap_or(0.0);
            let (angle, puffs) = rules::stroke(before, target);
            client.strokes.insert(pos, angle);
            if puffs {
                client.jets.push(rules::engine_jet(util::centre(pos), facing, roll));
            }
        }
        steam_engine_whistle::WHISTLE => {
            let Some((facing, size)) = steam_engine_whistle::sounding(&Adapter::Client(&*host), pos, nbt) else {
                client().sounding.remove(&pos);
                return;
            };
            let now = util::game_time(&Adapter::Client(&*host));
            let mut client = client();
            if client.sounding.insert(pos) || now % 8 == 0 {
                client.jets.push(rules::whistle_jet(util::centre(pos), facing, size, roll()));
            }
        }
        id if backtank::is_block(id) => {
            if backtank::filling(&Adapter::Client(&*host), pos, nbt) {
                add_drift(host, rules::tank_air(util::centre(pos), roll));
            }
        }
        _ => {}
    }
}

/// `AirCurrent.tick` on the client: the fan's current looked up now and then, and maybe a particle in it.
fn blow(host: &mut dyn mod_api::ClientHost, pos: Pos, speed: f32) {
    if speed == 0.0 {
        fans().remove(&pos);
        return;
    }
    let old = Adapter::Client(&*host);
    let Some(facing) = util::facing(&old, pos, "facing") else { return };
    let now = util::game_time(&old);
    let known = fans().get(&pos).is_some_and(|fan| {
        fan.speed == speed && fan.facing == facing && (0..i64::from(create_kinetics::rules::fan::BLOCK_CHECK_RATE)).contains(&(now - fan.built))
    });
    if !known {
        let air = fan::client_air(&old, pos, facing, speed);
        fans().insert(pos, Air { built: now, speed, facing, air });
    }
    if fans().get(&pos).and_then(|fan| fan.air.as_ref()).is_some_and(|air| felt(&*host, air)) {
        let motion = host.camera_entity().and_then(|entity| entity.velocity(&*host)).unwrap_or_default();
        client().wind.blow(speed, motion.iter().map(|v| v * v).sum::<f64>().sqrt());
    }
    let born = {
        let fans = fans();
        fans.get(&pos).and_then(|fan| fan.air.as_ref()).and_then(|air| flow::born(&air.current(pos), &mut util::random_unit))
    };
    if let (Some(at), Some(options)) = (born, compat::own_particle(AIR_FLOW)) {
        let [x, y, z] = pos.map(|v| v as f32);
        host.add_particle_data(&options, [x, y, z, util::random_unit()], at, [0.0; 3]);
    }
}

/// Whether the player feels a fan's air: in it, and neither a spectator nor flying in creative.
fn felt(host: &dyn mod_api::ClientHost, air: &fan::Air) -> bool {
    let Some(bounds) = host.camera_entity().and_then(|entity| entity.bounding_box(host)) else { return false };
    let free = || {
        host.local_player().is_some_and(|player| match player.game_mode(host).map(|mode| mode as i32) {
            Some(util::SPECTATOR) => true,
            Some(util::CREATIVE) => player.abilities(host).is_some_and(|abilities| abilities.flying),
            _ => false,
        })
    };
    air.touches(bounds) && !free()
}

/// The loop of the wind, brought to what the fans made of it this tick.
fn howl(host: &dyn mod_api::ClientHost) {
    let (target, mut gust) = {
        let mut client = client();
        (client.wind.tick(), client.gust.take())
    };
    if target.is_some() || gust.is_some() {
        let at = host.camera_entity().and_then(|entity| entity.position(host)).unwrap_or_default();
        let target = target.map(|(volume, pitch)| Loop { volume, pitch, at });
        train_sounds::sync_loop(host, &mut gust, ("minecraft:item.elytra.flying", mod_api::SoundSource::Blocks), target, true, false, 0.0, at);
    }
    client().gust = gust;
}

/// The particles' own ticks (`ParticleEngine.tick`), and what the server and the flows asked for.
pub(crate) fn client_tick(host: &mut dyn mod_api::ClientHost) {
    if !util::in_world(host) {
        *client() = Client::default();
        fans().clear();
        THROWN.lock().unwrap_or_else(PoisonError::into_inner).clear();
        return;
    }
    if host.is_paused() {
        return;
    }
    howl(&*host);
    let (now, told) = {
        let old = Adapter::Client(&*host);
        let wearing = old.equipment(EquipmentSlot::Head).is_some_and(|stack| &*stack.item == super::goggles::GOGGLES);
        GOGGLES.store(wearing, Ordering::Relaxed);
        let now = util::game_time(&old);
        let mut client = client();
        client.jets.retain_mut(Jet::tick);
        client.waves.retain_mut(Wave::tick);
        client.pulses.retain(|_, pulse| (0..20).contains(&(now - *pulse)));
        (now, std::mem::take(&mut client.told))
    };
    for (shown, at) in told {
        match shown {
            Shown::Wave => {
                let old = Adapter::Client(&*host);
                let wave = if old.block(at) == logistics::STOCK_LINK {
                    let face = old.block_property(at, "face").unwrap_or_default();
                    let facing = util::facing(&old, at, "facing").unwrap_or(Dir::South);
                    client().pulses.insert(at, now);
                    let (at, down) = rules::link_wave(util::centre(at), &face, facing);
                    Wave::new(at, down)
                } else {
                    Wave::new(util::centre(at), false)
                };
                client().waves.push(wave);
            }
            Shown::Refused => {
                compat::add_client_particle(host, ParticleType::EnchantedHit, rules::add(util::centre(at), [0.0, 1.0, 0.0]), [0.0; 3]);
            }
            Shown::Glue(side) => {
                let slime = compat::ItemStack::new("minecraft:slime_ball", 1);
                let Some(options) = compat::events::stack_new(&*host, &slime).and_then(|stack| host.item_particle_options(&stack)) else { continue };
                for (at, motion) in rules::glue_sparks(at, side, &mut util::random_unit) {
                    host.add_particle(&options, at, motion);
                }
            }
            Shown::TankFull => {
                for (at, motion) in rules::tank_full(util::centre(at)) {
                    compat::add_client_particle(host, ParticleType::Spit, at, motion);
                }
            }
        }
    }
    let thrown = std::mem::take(&mut *THROWN.lock().unwrap_or_else(PoisonError::into_inner));
    for emit in thrown {
        let (ty, lava) = fan::particle_type(emit.particle);
        if lava {
            compat::add_client_tinted_particle(host, "block/lava_still", 0xFFFF_FFFF, emit.at, emit.velocity);
        } else {
            compat::add_client_particle(host, ty, emit.at, emit.velocity);
        }
    }
}

impl Hooks for Fx {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend((0..rules::JET_PICTURES as u32).map(rules::jet_model));
        event.models.extend((0..rules::WAVE_PICTURES as u32).map(rules::wave_model));
    }

    /// `KineticBlock.setPlacedBy`: the block's rings, once its network has given it a speed.
    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        if event.stack.item.starts_with("create:") {
            queue_rings(host, event.pos);
        }
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == CHANNEL && let Some(told) = decode(&event.data) {
            client().told.push(told);
        }
    }

    fn world_primitives(&self, host: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        let client = client();
        if client.jets.is_empty() && client.waves.is_empty() {
            return;
        }
        let yaw = host.new_client().and_then(|client| client.camera()).map_or(0.0, |camera| camera.yaw);
        let light = |at: [f64; 3]| host.light(at.map(|v| v.floor() as i32));
        // The models turn about the middle of their block.
        let corner = |at: [f64; 3]| at.map(|v| v - 0.5);
        for jet in &client.jets {
            event.primitives.model_lit(jet.model(), corner(jet.at), jet.pose(), 0xFFFF_FFFF, light(jet.at));
        }
        for wave in &client.waves {
            event.primitives.model_lit(wave.model(), corner(wave.at), wave.pose(yaw), 0xFFFF_FFFF, light(wave.at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_read_back_as_it_was_sent() {
        for shown in Shown::every() {
            assert_eq!(decode(&encode(shown, [3, -64, 700_000])), Some((shown, [3, -64, 700_000])));
        }
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[9; 13]), None);
        assert_eq!(decode(&[0, 1, 2]), None);
    }

    #[test]
    fn a_particles_first_tick_does_not_fly_from_where_it_was_added() {
        let mut particle = mod_api::ModParticle {
            position: [1.0; 3],
            previous: [1.0; 3],
            velocity: [0.0; 3],
            age: 1,
            lifetime: 60,
            size: 0.1,
            rgba: [1.0; 4],
            frame: 0,
            removed: false,
            state: [0.0; 4],
        };
        moved(&mut particle, |mote| mote.at = [2.0; 3]);
        assert_eq!((particle.previous, particle.position), ([2.0; 3], [2.0; 3]));
        particle.age = 2;
        particle.previous = [2.0; 3];
        moved(&mut particle, |mote| mote.at = [3.0; 3]);
        assert_eq!((particle.previous, particle.position), ([2.0; 3], [3.0; 3]));
    }
}
