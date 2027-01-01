//! What a Copycat takes from its material besides its look (`CopycatBlock`'s "Wrapped properties"): light, sounds, friction,
//! digging, the harvest check, blast resistance, falls, pick-block, crumbs, an enchanting table's power and what a dragon or
//! a wither may break. Each is a question the game asks of the block (`parts.rs`); this reads the material out of the block
//! entity and answers with the material's own facts. What isn't one number is in `create_kinetics::rules::copycat_material`.
//! A Copycat without a material answers nothing: its own declaration has the Copycat Base's numbers.
//!
//! Known differences from Create:
//! - Picking the block while sneaking gives the material too (Create gives the Copycat): Horizon doesn't say who picks.
//! - A sneaking player's fall onto slime doesn't hurt either: the fall is told without the entity's pose.
//! - Friction, sounds and falls are asked without the block entity or without the game's tables, so what they need is kept by
//!   position (`KEPT`), whatever the dimension.
//! - Crumbs of a sprint or a landing are the Copycat's own.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use create_kinetics::rules::copycat::{Material, PANEL, STEP};
use create_kinetics::rules::copycat_material::{self as rules, Dig};
use create_kinetics::rules::deployer::mining_speed;
use create_kinetics::Pos;
use mod_api::{
    BlockSoundType, BlockState, Compound, EquipmentSlot, Flow, Host, HostBlockStates, HostSide, LevelHost, LevelSide, LoopSide, ServerHost,
    SoundPlay, SoundSource,
};

use super::copycat::material_of;
use crate::compat::Hooks;

struct Props;

impl Hooks for Props {}

/// Asked by the blocks' part (`parts.rs`): no hooks of its own.
pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Props)
}

fn is_mine(block: Option<&str>) -> bool {
    matches!(block, Some(STEP | PANEL))
}

/// The material as `block[key=value,..]`, which the game's tables are asked by.
pub(super) fn name_of(material: &Material) -> String {
    let props: Vec<String> = material.props.iter().map(|(key, value)| format!("{key}={value}")).collect();
    format!("{}[{}]", material.block, props.join(","))
}

fn custom(data: Option<Compound>) -> Option<Material> {
    Some(material_of(&data?)).filter(Material::is_custom)
}

/// The material of the Copycat of `state` at `pos`, and its state.
fn in_level(level: &dyn LevelHost, state: BlockState, pos: Pos) -> Option<(Material, BlockState)> {
    if !is_mine(level.state_block(state)) {
        return None;
    }
    let material = custom(level.block_entity_data_at(pos))?;
    let state = level.block_state_id(&name_of(&material))?;
    Some((material, state))
}

/// [`in_level`] for a hook with a whole host, which is told of the level it runs in.
fn in_world(host: &dyn Host, state: BlockState, pos: Pos) -> Option<(Material, BlockState)> {
    let block = host.block_state_string(state)?;
    if !is_mine(block.split('[').next()) {
        return None;
    }
    let level = host.level(host.dimension())?;
    let material = custom(host.block_entity(level, pos)?.data(host))?;
    let state = host.block_state_id(&name_of(&material))?;
    Some((material, state))
}

// --- light ----------------------------------------------------------------------------------------

/// What a Copycat's material answers where the game asks without the means to read it.
struct Kept {
    material: Material,
    light: u8,
    friction: Option<f32>,
    sound: Option<BlockSoundType>,
}

/// The Copycats with a material, by side (true for the client) and place.
static KEPT: LazyLock<Mutex<HashMap<(bool, Pos), Kept>>> = LazyLock::new(Mutex::default);

fn kept<T>(client: bool, pos: Pos, read: impl FnOnce(&Kept) -> T) -> Option<T> {
    KEPT.lock().ok()?.get(&(client, pos)).map(read)
}

/// Keeps what the Copycat at `pos` answers with `material`, none for one without.
fn keep(host: &dyn Host, client: bool, pos: Pos, material: Option<&Material>) {
    if kept(client, pos, |kept| Some(&kept.material) == material).unwrap_or(material.is_none()) {
        return;
    }
    let found = material.and_then(|material| {
        let (state, states) = (host.block_state_id(&name_of(material))?, host.block_states());
        let light = states.light_emission(state).unwrap_or(0);
        Some(Kept { material: material.clone(), light, friction: states.friction(state), sound: states.sound(state) })
    });
    let Ok(mut all) = KEPT.lock() else { return };
    match found {
        Some(found) => all.insert((client, pos), found),
        None => all.remove(&(client, pos)),
    };
}

/// `getLightEmission`. Asked on both sides as the chunk comes in and whenever the block or its light is looked at anew, which
/// is when the rest is kept too. A Fluid Tank answers by itself: this is the one place the blocks' part asks.
pub(crate) fn light_emission(host: &dyn Host, event: &mut mod_api::LightEmissionEvent) -> Option<u8> {
    if let Some(light) = super::fluid_tank::light_emission(host, event) {
        return Some(light);
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let found = in_world(host, event.state, pos).map(|(material, _)| material);
    // Only a server has handles of chunks.
    let client = host.level(host.dimension())?.chunk_ref(host, [pos[0] >> 4, pos[2] >> 4]).is_none();
    keep(host, client, pos, found.as_ref());
    kept(client, pos, |kept| kept.light)
}

/// The client draws the Copycat with a (new) material (`copycat.rs`).
pub(super) fn drawn(host: &dyn Host, pos: Pos, material: &Material) {
    keep(host, true, pos, Some(material).filter(|material| material.is_custom()));
}

/// `updateLight`: the Copycat at `pos` has another material. The check makes the server ask again. The clients work light out
/// themselves and aren't told of it, nor do they ask about a block sent again in the same state: only a chunk that comes in
/// is asked about, so it's sent again when the light is another ([`level_tick`]).
pub(crate) fn relight(host: &mut dyn ServerHost, dimension: &str, pos: Pos) {
    let Some(level) = host.level(dimension) else { return };
    let before = kept(false, pos, |kept| kept.light).unwrap_or(0);
    let material = host.block_entity(level, pos).and_then(|entity| custom(entity.data(host)));
    keep(host, false, pos, material.as_ref());
    level.check_light(host, pos);
    if kept(false, pos, |kept| kept.light).unwrap_or(0) != before
        && let Ok(mut late) = LATE.lock()
    {
        late.insert((dimension.to_owned(), [pos[0] >> 4, pos[2] >> 4]), RESEND_AFTER);
    }
}

/// The blocks at `places` give another light, which their block entities already say: the server looks at them again, and
/// their chunks go to the clients again once it has (see [`relight`]).
pub(super) fn relight_blocks(host: &mut dyn ServerHost, dimension: &str, places: &[Pos]) {
    let Some(level) = host.level(dimension) else { return };
    for pos in places {
        level.check_light(host, *pos);
    }
    if let Ok(mut late) = LATE.lock() {
        late.extend(places.iter().map(|pos| ((dimension.to_owned(), [pos[0] >> 4, pos[2] >> 4]), RESEND_AFTER)));
    }
}

/// The chunks to send again, by dimension, with the ticks left. A chunk is sent with the light it has, and the server works
/// the new one out only after the tick of the change.
static LATE: LazyLock<Mutex<HashMap<(String, [i32; 2]), u8>>> = LazyLock::new(Mutex::default);
const RESEND_AFTER: u8 = 2;

/// The end of a level's tick on the server.
pub(crate) fn level_tick(host: &mut dyn ServerHost, level: mod_api::LevelRef) {
    let due: Vec<[i32; 2]> = {
        let Ok(mut late) = LATE.lock() else { return };
        if late.is_empty() {
            return;
        }
        let dimension = host.dimension();
        let mut due = Vec::new();
        late.retain(|(of, chunk), left| {
            if of != dimension {
                return true;
            }
            if *left == 0 {
                due.push(*chunk);
                return false;
            }
            *left -= 1;
            true
        });
        due
    };
    for chunk in due {
        if let Some(chunk) = level.chunk_ref(&*host, chunk) {
            let _ = chunk.resend(host);
        }
    }
}

/// Whether `data`, written into some block entity, is a Copycat's.
pub(crate) fn has_material(data: &Compound) -> bool {
    material_of(data).is_custom()
}

/// `getFriction`.
pub(crate) fn friction(context: &dyn mod_api::LoopContext, event: &mut mod_api::FrictionEvent<'_>) {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let client = matches!(context.side(), LoopSide::Client);
    if let Some(friction) = kept(client, pos, |kept| kept.friction).flatten() {
        event.friction = friction;
    }
}

// --- sounds and crumbs ----------------------------------------------------------------------------

/// `getSoundType`.
pub(crate) fn sound_type(level: &LevelSide<'_>, event: &mut mod_api::SoundTypeV2Event<'_>) {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if let Some(sound) = kept(matches!(level, LevelSide::Client(_)), pos, |kept| kept.sound.clone()).flatten() {
        *event.sound = sound;
    }
}

/// `getSoundType` for the sound of each stroke, which the game asks for by itself (`continueDestroyBlock`'s volume and pitch).
pub(crate) fn hit_sound(host: &mut dyn mod_api::ClientHost, event: &mod_api::PlayHitSoundEvent) -> Flow {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let Some(sound) = in_world(&*host, event.state, pos).and_then(|(_, state)| host.block_states().sound(state)) else {
        return Flow::Continue;
    };
    let play = SoundPlay::at(&sound.hit, SoundSource::Blocks, pos.map(|v| f64::from(v) + 0.5))
        .with_volume((sound.volume + 1.0) / 8.0)
        .with_pitch(sound.pitch * 0.5);
    host.play_local_sound(&play, 0);
    Flow::Cancel
}

/// `SoundType.getPlaceSound` of a material being set.
pub(super) fn place_sound(host: &dyn Host, material: &Material) -> Option<String> {
    let state = host.block_state_id(&name_of(material))?;
    Some(host.block_states().sound(state)?.place.to_string())
}

/// `CopycatModel.getParticleIcon`: what flies off is the material's.
pub(crate) fn crumbs(host: &dyn Host, state: BlockState, pos: mod_api::BlockPos, look: &mut Option<(String, u32)>) {
    let Some((material, _)) = in_world(host, state, [pos.x, pos.y, pos.z]) else { return };
    if let Some((sprite, tint)) = rules::crumb(&material.block) {
        *look = Some((sprite.to_owned(), tint.unwrap_or(0xFF_FFFF)));
    }
}

// --- breaking -------------------------------------------------------------------------------------

fn base<'a>(host: &'a HostSide<'_>) -> &'a dyn Host {
    match host {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

/// `getDestroyProgress`.
pub(crate) fn destroy_progress(host: &HostSide<'_>, event: &mod_api::DestroyProgressEvent) -> Option<f32> {
    let host = base(host);
    let (_, material) = in_world(host, event.state, event.pos)?;
    let player = host.living(host.entity(event.player)?)?;
    let held = player.equipment(host, EquipmentSlot::MainHand).and_then(|stack| crate::compat::events::stack_old(host, &stack));
    let held = held.as_ref().map(|stack| &*stack.item);
    let efficiency = player.enchantment_level(host, EquipmentSlot::MainHand, "minecraft:efficiency").unwrap_or(0);
    let dig = |state: BlockState| {
        let name = host.block_state_string(state)?;
        let block = name.split('[').next().unwrap_or_default();
        Some(Dig {
            hardness: host.block_states().destroy_speed(state)?,
            speed: mining_speed(held, block, |tag| host.block_in_tag(state.block(), tag).unwrap_or(false)),
        })
    };
    Some(rules::dig_progress(event.vanilla, dig(event.state)?, dig(material)?, efficiency))
}

/// `canHarvestBlock`.
pub(crate) fn can_harvest(host: &HostSide<'_>, event: &mut mod_api::CanHarvestBlockEvent) {
    let host = base(host);
    let Some((_, material)) = in_world(host, event.state, event.pos) else { return };
    let held = host.entity(event.player).and_then(|id| host.living(id)?.equipment(host, EquipmentSlot::MainHand));
    let correct = |stack: &mod_api::ItemStack| host.block_states().is_correct_tool_for_drops(material, stack);
    event.can_harvest =
        host.block_states().requires_correct_tool(material) == Some(false) || held.as_ref().and_then(correct).unwrap_or(false);
}

/// `getExplosionResistance`.
pub(crate) fn explosion_resistance(level: &dyn LevelHost, event: &mod_api::ExplosionResistanceEvent<'_>) -> Option<f32> {
    let (_, material) = in_level(level, event.state, [event.pos.x, event.pos.y, event.pos.z])?;
    level.block_states().explosion_resistance(material)
}

/// `canEntityDestroy`.
pub(crate) fn can_entity_destroy(host: &dyn Host, event: &mod_api::CanEntityDestroyEvent) -> Option<bool> {
    let (_, material) = in_world(host, event.state, [event.pos.x, event.pos.y, event.pos.z])?;
    let tag = rules::immune_tag(&event.entity.kind(host)?.id(host))?;
    Some(!host.block_in_tag(material.block(), tag)?)
}

// --- the rest -------------------------------------------------------------------------------------

/// `fallOn`.
pub(crate) fn fall_on(event: &mut mod_api::FallOnEvent<'_>) {
    if let Some(share) = kept(false, [event.pos.x, event.pos.y, event.pos.z], |kept| rules::fall_share(&kept.material.block, false)) {
        event.damage *= share;
    }
}

/// `getEnchantPowerBonus`. The game doesn't answer for another state in the middle of this question, so the tag is read.
pub(crate) fn enchant_power(host: &dyn Host, event: &mut mod_api::EnchantPowerBonusEvent) {
    let found = in_world(host, event.state, [event.pos.x, event.pos.y, event.pos.z]);
    if found.and_then(|(_, state)| host.block_in_tag(state.block(), "minecraft:enchantment_power_provider")) == Some(true) {
        event.power = 1.0;
    }
}

/// `getCloneItemStack`: the material's item.
pub(crate) fn clone_item_stack(host: &dyn Host, event: &mod_api::CloneItemStackEvent<'_>) -> Option<mod_api::ItemStack> {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let (material, _) = in_world(host, event.state, pos)?;
    crate::compat::events::stack_new(host, &crate::compat::ItemStack::new(&material.block, 1))
}
