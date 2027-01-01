//! The crumbs, splashes and sparks of the working machines, added by the client as Create's are: a Millstone's and a
//! Crushing Wheel's crumbs of what they grind, what a Mixer stirs up, what a Press and a Saw throw off, a Spout's stream
//! and splash, a Mechanical Crafter's sparks, a gauge's dust and the rope a Frogport tugs at. Where they start and fly is
//! `create_kinetics::rules::crumbs`; the machines' update tags say what is in them.
//!
//! What happens once (a press, a cut, a splash) is stamped into the tag with the game's time ([`stamp`]); a client shows
//! each stamp once, and none that is old.
//!
//! Known differences from Create: a crumb of a block takes the picture of the block's item, without the block's tint, and
//! an item that places a block of another name (seeds, string) gives an item's crumbs.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};

use create_kinetics::press::Mode;
use create_kinetics::rules::crafter as crafter_rules;
use create_kinetics::rules::crafter_grid::Phase;
use create_kinetics::rules::crumbs::{self as rules, Crumb};
use create_kinetics::rules::{fan_particles, gauges as gauge_rules, mixer as mixer_rules, saw as saw_rules};
use create_kinetics::{Dir, Pos};

use super::{basin, chain_conveyor, crafter_world, crushing_wheel, frogport, gauges, millstone, mixer, pipe_flow, saw, spout, spout_fill};
use crate::compat::{self, Adapter, Compound, Hooks, Host, ItemStack, ParticleOptions, ParticleType, Tag, events};
use crate::{kinetic, press, util};

/// A module of shared code: no hooks of its own.
struct Shared;

impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

// --- what the server stamps -----------------------------------------------------------------------------------------------

/// `PressingBehaviour`'s `ParticleItems`, and the Saw's `PlayEvent`: the stacks that burst, and when.
const ITEMS: &str = "ParticleItems";
const ITEMS_AT: &str = "ParticlesAt";

/// Notes that crumbs of `stacks` fly at the game time `now`; the caller sends its block entity.
pub(crate) fn stamp(nbt: &mut Compound, now: i64, stacks: &[ItemStack]) {
    if stacks.is_empty() {
        return;
    }
    nbt.insert(ITEMS.into(), util::stacks_tag(stacks));
    nbt.insert(ITEMS_AT.into(), Tag::Long(now));
}

/// The stamp for an update tag.
pub(crate) fn copy(nbt: &Compound, tag: &mut Compound) {
    for key in [ITEMS, ITEMS_AT] {
        if let Some(value) = util::get(nbt, key) {
            tag.insert(key.into(), value.clone());
        }
    }
}

// --- the client's side ------------------------------------------------------------------------------------------------------

/// How far a stamp may be from the client's clock, which follows the server's loosely.
const FRESH: i64 = 40;

#[derive(Default)]
struct Client {
    /// The last stamp shown at a block.
    shown: HashMap<Pos, i64>,
    /// The crafters whose result has burst out this time.
    crafted: HashSet<Pos>,
    /// Each crafter's phase last tick, and whether its grid held an item.
    phases: HashMap<Pos, (Phase, bool)>,
}

static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Mutex::default);

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Forgets what was seen when no world is open.
pub(crate) fn client_tick(host: &dyn mod_api::ClientHost) {
    if !util::in_world(host) {
        *client() = Client::default();
    }
}

/// Whether the stamp `at` of the block at `pos` is new and was made just now.
fn is_news(pos: Pos, at: i64, now: i64) -> bool {
    client().shown.insert(pos, at) != Some(at) && (now - at).abs() < FRESH
}

/// What a crumb looks like.
enum Look {
    Item(mod_api::ParticleOptions),
    /// A crumb of a block, by its picture.
    Block(String),
}

/// A crumb of `stack`: of the block when it is one and `blocks` asks for it.
fn look_of(host: &dyn mod_api::ClientHost, stack: &ItemStack, blocks: bool) -> Option<Look> {
    let options = events::stack_new(host, stack).and_then(|stack| host.item_particle_options(&stack))?;
    if blocks && Adapter::Client(host).default_state(&stack.item).is_some() {
        return options.item.and_then(|sprites| sprites.into_iter().next()).map(Look::Block);
    }
    Some(Look::Item(options))
}

fn throw(host: &mut dyn mod_api::ClientHost, look: &Look, crumb: Crumb) {
    match look {
        Look::Item(options) => {
            host.add_particle(options, crumb.at, crumb.motion);
        }
        Look::Block(sprite) => {
            compat::add_client_tinted_particle(host, sprite, 0xFFFF_FFFF, crumb.at, crumb.motion);
        }
    }
}

fn drip(host: &mut dyn mod_api::ClientHost, fluid: &str, crumb: Crumb) {
    let (sprite, tint) = pipe_flow::drop_look(fluid);
    compat::add_client_tinted_particle(host, sprite, tint, crumb.at, crumb.motion);
}

/// Whether a block entity of this id ticks on the client for its crumbs.
pub(crate) fn listens(id: &str) -> bool {
    matches!(
        id,
        millstone::ID | crushing_wheel::CONTROLLER | mixer::ID | press::ID | saw::ID | spout::ID | crafter_world::ID | frogport::ID
    )
}

/// The client tick of such a block entity.
pub(crate) fn observe(host: &mut dyn mod_api::ClientHost, event: &mod_api::BlockEntityClientTickEvent<'_>) {
    let (pos, nbt) = (event.pos, &event.entity.nbt);
    match event.entity.id() {
        millstone::ID => mill(host, pos, nbt),
        crushing_wheel::CONTROLLER => crush(host, pos, nbt),
        mixer::ID => stir(host, pos, nbt),
        press::ID => press_down(host, pos, nbt),
        saw::ID => cut(host, pos, nbt),
        spout::ID => pour(host, pos, nbt),
        crafter_world::ID => craft(host, pos, nbt),
        frogport::ID => tug(host, pos, nbt),
        _ => {}
    }
}

fn speed_of(nbt: &Compound) -> f32 {
    util::float(nbt, kinetic::SPEED).unwrap_or(0.0)
}

fn now(host: &dyn mod_api::ClientHost) -> i64 {
    util::game_time(&Adapter::Client(host))
}

fn mill(host: &mut dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) {
    let rpm = speed_of(nbt);
    if rpm == 0.0 || util::int(nbt, millstone::TIMER) <= 0 || util::boolean(nbt, millstone::FULL) {
        return;
    }
    let Some(look) = util::stacks_of(nbt, millstone::INPUT).first().and_then(|stack| look_of(&*host, stack, false)) else { return };
    throw(host, &look, rules::milled(util::centre(pos), rpm, &mut util::random_unit));
}

fn crush(host: &mut dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) {
    if util::float(nbt, crushing_wheel::SPEED).unwrap_or(0.0) == 0.0 {
        return;
    }
    let Some(look) = util::stacks_of(nbt, crushing_wheel::INPUT).first().and_then(|stack| look_of(&*host, stack, true)) else { return };
    for _ in 0..rules::CRUSHED {
        let at = rules::somewhere_in(pos, &mut util::random_unit);
        throw(host, &look, Crumb { at, motion: [0.0; 3] });
    }
}

fn stir(host: &mut dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) {
    let rpm = speed_of(nbt);
    if !util::boolean(nbt, mixer::RUNNING) {
        return;
    }
    let ticks = mixer_rules::client_ticks(util::int(nbt, mixer::TICKS), util::long(nbt, mixer::SINCE), now(&*host) as f64);
    if ticks as i32 != mixer_rules::BOTTOM {
        return;
    }
    let below = [pos[0], pos[1] - 2, pos[2]];
    let Some((stacks, fluids)) = basin::shown(&Adapter::Client(&*host), below) else { return };
    let centre = util::centre(pos);
    for stack in &stacks {
        if let Some(look) = look_of(&*host, stack, false) {
            throw(host, &look, rules::stirred(centre, rpm, &mut util::random_unit));
        }
    }
    for fluid in &fluids {
        drip(host, fluid, rules::stirred(centre, rpm, &mut util::random_unit));
    }
}

/// The stacks of a stamp that is news.
fn burst(host: &dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) -> Vec<ItemStack> {
    if util::has(nbt, ITEMS_AT) && is_news(pos, util::long(nbt, ITEMS_AT), now(host)) {
        util::stacks_of(nbt, ITEMS)
    } else {
        Vec::new()
    }
}

fn press_down(host: &mut dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) {
    let mode = Mode::from_id(util::int(nbt, press::MODE));
    for stack in burst(&*host, pos, nbt) {
        let Some(look) = look_of(&*host, &stack, false) else { continue };
        for crumb in rules::pressed(util::centre(pos), mode, &mut util::random_unit) {
            throw(host, &look, crumb);
        }
    }
}

fn cut(host: &mut dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) {
    for stack in burst(&*host, pos, nbt) {
        let Some(look) = look_of(&*host, &stack, true) else { continue };
        for crumb in rules::cut_through(util::centre(pos), &mut util::random_unit) {
            throw(host, &look, crumb);
        }
    }
    let rpm = speed_of(nbt);
    let started = util::float(nbt, saw::PROCESSING_TIME).unwrap_or(-1.0);
    if rpm == 0.0 || started <= 0.0 {
        return;
    }
    let remaining = started - saw_rules::processing_speed(rpm) * (now(&*host) - util::long(nbt, saw::SINCE)).max(0) as f32;
    if remaining <= 0.0 {
        return;
    }
    let Some(look) = util::stacks_of(nbt, saw::INPUT).first().and_then(|stack| look_of(&*host, stack, true)) else { return };
    let along_first = Adapter::Client(&*host).block_property(pos, "axis_along_first").as_deref() == Some("true");
    let crumb = rules::sawn(
        util::centre(pos),
        saw_rules::item_movement(along_first, rpm),
        remaining,
        util::float(nbt, saw::RECIPE_TIME).unwrap_or(0.0),
        util::boolean(nbt, saw::APPLIED),
        matches!(look, Look::Block(_)),
        &mut util::random_unit,
    );
    throw(host, &look, crumb);
}

fn pour(host: &mut dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) {
    if util::int(nbt, spout::TICKS) >= rules::POURS_FROM
        && let (Some(fluid), _) = spout_fill::tank_of(nbt)
    {
        drip(host, &fluid, rules::poured(util::centre(pos)));
    }
    if util::has(nbt, spout::SPLASH_AT)
        && is_news(pos, util::long(nbt, spout::SPLASH_AT), now(&*host))
        && let Some(Tag::String(fluid)) = util::get(nbt, spout::SPLASH_FLUID)
    {
        let fluid = fluid.to_string_lossy();
        for crumb in rules::splash(util::centre(pos), &mut util::random_unit) {
            drip(host, &fluid, crumb);
        }
    }
}

fn craft(host: &mut dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) {
    let phase = match util::get(nbt, crafter_world::PHASE) {
        Some(Tag::String(name)) => Phase::from_name(&name.to_string_lossy()),
        _ => Phase::Idle,
    };
    if phase == Phase::Idle {
        let mut client = client();
        client.phases.remove(&pos);
        client.crafted.remove(&pos);
        return;
    }
    let grid = crafter_world::read_grid(nbt, crafter_world::GROUPED);
    let holds = grid.cells.values().any(Option::is_some);
    let before = client().phases.insert(pos, (phase, holds));
    let (facing, pointing) = {
        let old = Adapter::Client(&*host);
        let pointing = old.block_property(pos, "pointing").as_deref().and_then(crafter_rules::Pointing::from_name);
        match (util::facing(&old, pos, "facing"), pointing) {
            (Some(facing), Some(pointing)) => (facing, pointing),
            _ => return,
        }
    };
    let centre = util::centre(pos);
    if before == Some((Phase::Exporting, true)) && phase == Phase::Waiting {
        let at = rules::handed_on(centre, facing, crafter_rules::target_direction(facing, pointing));
        compat::add_client_particle(host, ParticleType::Crit, at, [0.0; 3]);
    }
    if phase != Phase::Crafting {
        client().crafted.remove(&pos);
        return;
    }
    let elapsed = (now(&*host) - util::long(nbt, crafter_world::SINCE)) as f32;
    let speed = crafter_rules::count_down_speed(speed_of(nbt));
    let count_down = crafter_rules::estimated_count_down(util::int(nbt, crafter_world::ANCHOR), speed, elapsed);
    if let Some(at) = rules::crafting_spark(centre, facing, count_down, &mut util::random_unit) {
        compat::add_client_particle(host, ParticleType::Crit, at, [0.0; 3]);
    } else if client().crafted.insert(pos)
        && let Some(look) = grid.cells.get(&(0, 0)).and_then(Option::as_ref).and_then(|stack| look_of(&*host, stack, false))
    {
        for crumb in rules::crafted(centre, facing, &mut util::random_unit) {
            throw(host, &look, crumb);
        }
    }
}

fn tug(host: &mut dyn mod_api::ClientHost, pos: Pos, nbt: &Compound) {
    let start = util::long(nbt, frogport::START);
    if !util::has(nbt, frogport::START) || start < 0 || util::boolean(nbt, frogport::DEPOSIT) || !is_news(pos, start, now(&*host)) {
        return;
    }
    let Some(target) = frogport::target_of(nbt) else { return };
    let Some(hook) = chain_conveyor::exact_location(&Adapter::Client(&*host), pos, &target) else { return };
    for at in rules::rope_crumbs(hook, &mut util::random_unit) {
        compat::add_client_block_particle(host, "create:block/pulley_rope", at);
    }
}

// --- the blocks' own ticks near the player (`Block.animateTick`) ------------------------------------------------------------

/// The blocks that have one here. The game asks for over a thousand blocks a tick, so they are told apart by their keys.
static ANIMATED: OnceLock<Vec<(mod_api::BlockKey, &'static str)>> = OnceLock::new();

pub(crate) fn animate(host: &mut dyn mod_api::ClientHost, event: &mod_api::BlockAnimateTickEvent<'_>) {
    let animated = ANIMATED.get_or_init(|| {
        [gauges::SPEEDOMETER, gauges::STRESSOMETER, crushing_wheel::CONTROLLER]
            .into_iter()
            .filter_map(|id| Some((host.block_state_id(id)?.block(), id)))
            .collect()
    });
    let key = event.state.block();
    let Some(&(_, id)) = animated.iter().find(|(animated, _)| *animated == key) else { return };
    let pos = event.pos;
    if id == crushing_wheel::CONTROLLER {
        if Adapter::Client(&*host).block_property(pos, "valid").as_deref() == Some("true") {
            let at = rules::somewhere_in(pos, &mut util::random_unit);
            compat::add_client_particle(host, ParticleType::Crit, at, [0.0; 3]);
        }
        return;
    }
    let (faces, dial, rpm) = {
        let old = Adapter::Client(&*host);
        let (Some(facing), Some(entity)) = (util::facing(&old, pos, "facing"), old.mod_block_entity(pos)) else { return };
        let along_first = old.block_property(pos, "axis_along_first").as_deref() == Some("true");
        let dial = util::float(&entity.nbt, gauges::VALUE).unwrap_or(0.0);
        (gauge_rules::head_faces(facing, along_first), dial, speed_of(&entity.nbt))
    };
    let colour = if id == gauges::SPEEDOMETER { rules::speed_colour(rpm) } else { rules::stress_colour(dial) };
    let dust = ParticleOptions::dust(fan_particles::rgb(colour), 1.0);
    for face in faces {
        dust_at(host, &dust, util::centre(pos), face, dial);
    }
}

fn dust_at(host: &mut dyn mod_api::ClientHost, dust: &ParticleOptions, centre: [f64; 3], face: Dir, dial: f32) {
    for crumb in rules::gauge_dust(centre, face, dial, &mut util::random_unit) {
        compat::add_client_options(host, dust, crumb.at, crumb.motion);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_reaches_the_client_whole() {
        let mut nbt = Compound::new();
        stamp(&mut nbt, 7, &[]);
        assert!(nbt.is_empty());
        stamp(&mut nbt, 7, &[ItemStack::new("minecraft:iron_ingot", 3)]);
        let mut tag = Compound::new();
        copy(&nbt, &mut tag);
        assert_eq!(util::long(&tag, ITEMS_AT), 7);
        assert_eq!(&*util::stacks_of(&tag, ITEMS)[0].item, "minecraft:iron_ingot");
    }

    #[test]
    fn a_stamp_is_shown_once_and_only_while_it_is_new() {
        let pos = [1_000_001, 0, 3];
        assert!(is_news(pos, 500, 502));
        assert!(!is_news(pos, 500, 503));
        // The client's clock may lag behind the server's.
        assert!(is_news(pos, 510, 505));
        // A block that comes into view long after it worked.
        assert!(!is_news(pos, 600, 900));
    }
}
