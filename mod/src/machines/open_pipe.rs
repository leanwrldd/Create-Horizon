//! Open pipe ends (`OpenEndedPipe`): the block in front of a pipe that ends in the open, read and changed for
//! the pump that works there. What it gives, what pouring does and what the poured fluid does to who stands in
//! it are `create_kinetics::rules::open_pipe`; `pump.rs` calls this for the ends its network reaches.
//!
//! Known differences from Create: see `rules/open_pipe.rs`. Also, the bucket's worth an end holds is kept by the
//! pump that uses it (Create keeps it in the pipe), so two pumps on one open end each have their own; the drops
//! are the game's block particles of the fluid (coloured dust for one without a block), sent by the server.

use std::collections::BTreeMap;

use create_kinetics::rules::advancements::{HONEY_DRAIN, WATER_SUPPLY};
use create_kinetics::Dir;
use create_kinetics::rules::contraption::{State, replaceable};
use create_kinetics::rules::hose_pulley::{Cell, Level};
use create_kinetics::rules::open_pipe::{self as rules, Effect, Exposure, Instant, Left, Pour, Space, Tank, Target};
use create_kinetics::rules::pump::{Endpoint, Faces};
use create_kinetics::rules::fluids as fluid_rules;

use super::advancements;
use super::hose_pulley::World;
use crate::compat::{Compound, Hooks, Host, NativeEffect, Tag};
use crate::util;

type Pos = [i32; 3];

/// Where the pump saves what its open ends hold.
const ENDS: &str = "OpenEnds";
/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;

struct OpenPipe;

/// The module has no block of its own to hook in; the pump calls it.
pub fn hooks() -> Box<dyn Hooks> {
    Box::new(OpenPipe)
}

impl Hooks for OpenPipe {}

/// What each open end of a pump holds, by the block in front and its face the pipe is against.
pub type Tanks = BTreeMap<(Pos, Dir), Tank>;

/// The block at `pos` as the rules see it.
fn space(host: &dyn Host, dimension: &str, pos: Pos) -> Space {
    let name = host.block(pos);
    let number = |key| host.block_property(pos, key).and_then(|v| v.parse::<i32>().ok());
    let target = match name.as_str() {
        "minecraft:cauldron" => Some(Target::Cauldron),
        "minecraft:lava_cauldron" => Some(Target::LavaCauldron),
        "minecraft:water_cauldron" => Some(Target::WaterCauldron { full: number("level") == Some(3) }),
        _ => number("honey_level").map(Target::Hive),
    };
    let cell = World { host, dimension }.cell(pos);
    Space {
        target,
        waterlogged: host.block_property(pos, "waterlogged").map(|v| v == "true"),
        replaceable: replaceable(&State::new(&name)) || matches!(cell, Cell::Liquid { .. }),
        fluid: cell.fluid_state().map(|(fluid, source)| (fluid.to_owned(), source)),
    }
}

/// The faces of the block at `pos` a pipe's end is open against (`FluidPropagator.isOpenEnd`), for a block that
/// is no pipe, pump or tank.
pub fn open_faces(host: &dyn Host, pos: Pos) -> Faces {
    let dimension = host.dimension();
    let space = space(host, dimension, pos);
    let name = host.block(pos);
    let tagged = |tag| host.block_name_in_tag(&name, tag).unwrap_or(false);
    // `hasBlockSolidSide` takes no leaves.
    let passes = tagged("create:fan_transparent") || tagged("minecraft:leaves");
    rules::open_faces(&space, |face| !passes && crate::belt::face_full(host, pos, face))
}

fn loaded(host: &dyn Host, pos: Pos) -> bool {
    host.chunk_is_loaded(host.dimension(), [pos[0] >> 4, pos[2] >> 4])
}

/// The fluid the end at `at` gives and how much of it.
pub fn offer(host: &dyn Host, tanks: &Tanks, at: &Endpoint) -> Option<(String, i32)> {
    if !loaded(host, at.handler) {
        return None;
    }
    let space = space(host, host.dimension(), at.handler);
    tanks.get(&(at.handler, at.face)).unwrap_or(&Tank::default()).offer(&space)
}

/// Whether the source at `pos` would be one again on its next tick (`FlowingFluid.getNewLiquid`).
fn refills(host: &dyn Host, dimension: &str, pos: Pos, fluid: &str) -> bool {
    let converts = match fluid {
        fluid_rules::WATER => host.game_rule_bool("water_source_conversion").unwrap_or(true),
        fluid_rules::LAVA => host.game_rule_bool("lava_source_conversion").unwrap_or(false),
        _ => false,
    };
    if !converts {
        return false;
    }
    let world = World { host, dimension };
    let is_source = |at: Pos| world.cell(at).fluid_state() == Some((fluid, true));
    let beside = |d: Dir| util::add(pos, d.normal());
    let sources = [Dir::North, Dir::South, Dir::West, Dir::East].into_iter().filter(|d| is_source(beside(*d))).count();
    let below = beside(Dir::Down);
    rules::refills(sources, is_source(below) || !host.block_collision(below).is_empty(), converts)
}

/// Takes `amount` of what [`offer`] said out of the end at `at`.
pub fn draw(host: &mut dyn Host, tanks: &mut Tanks, at: &Endpoint, amount: i32) -> Option<(String, i32)> {
    let dimension = host.dimension();
    let pos = at.handler;
    let space = space(&*host, dimension, pos);
    let (fluid, taken, left) = tanks.entry((pos, at.face)).or_default().draw(&space, amount)?;
    let pipe = util::add(pos, at.face.normal());
    if fluid == "minecraft:water" && matches!(left, Some(Left::Unwaterlogged | Left::RunningOff)) {
        advancements::award(host, pipe, WATER_SUPPLY);
    }
    match left {
        Some(Left::EmptyHive) => {
            advancements::award(host, pipe, HONEY_DRAIN);
            host.set_block_property(pos, "honey_level", "0");
        }
        Some(Left::EmptyCauldron) => place(host, pos, "minecraft:cauldron"),
        Some(Left::Unwaterlogged) => {
            host.set_block_property(pos, "waterlogged", "false");
        }
        Some(Left::RunningOff) if !refills(&*host, dimension, pos, &fluid) => {
            if host.block(pos) != fluid {
                place(host, pos, &fluid);
            }
            host.set_block_property(pos, "level", &rules::DRAINED_LEVEL.to_string());
        }
        _ => {}
    }
    Some((fluid, taken))
}

/// What no tank ahead took goes back into the end.
pub fn give_back(tanks: &mut Tanks, at: &Endpoint, fluid: &str, amount: i32) {
    tanks.entry((at.handler, at.face)).or_default().give_back(fluid, amount);
}

fn place(host: &mut dyn Host, pos: Pos, block: &str) {
    let dimension = host.dimension();
    if let Some(state) = host.default_state(block) {
        host.set_block(dimension, pos, state, util::UPDATE_ALL);
    }
}

fn outcome(host: &dyn Host, pos: Pos, fluid: &str) -> Pour {
    let dimension = host.dimension();
    rules::pour(&space(host, dimension, pos), fluid, World { host, dimension }.ultra_warm())
}

/// A bucket of `fluid` is emptied into the block at `pos` (`BucketItem.emptyContents`): whether it was.
pub fn empty_bucket(host: &mut dyn Host, pos: Pos, fluid: &str) -> bool {
    let outcome = outcome(&*host, pos, fluid);
    let sound = if fluid == "minecraft:lava" { "minecraft:item.bucket.empty_lava" } else { "minecraft:item.bucket.empty" };
    match outcome {
        Pour::Refused | Pour::Reacts(_) | Pour::Spills => return false,
        Pour::Evaporates => {}
        Pour::Places | Pour::Waterlogs => {
            host.play_sound(sound, util::centre(pos), BLOCKS, 1.0, 1.0);
        }
    }
    settle(host, pos, fluid, outcome);
    true
}

/// The block at `pos` after a bucket's worth of `fluid` went into it.
fn settle(host: &mut dyn Host, pos: Pos, fluid: &str, outcome: Pour) {
    match outcome {
        Pour::Places => place(host, pos, fluid),
        Pour::Waterlogs => {
            host.set_block_property(pos, "waterlogged", "true");
        }
        Pour::Evaporates => {
            let pitch = 2.6 + (util::random_unit() - util::random_unit()) * 0.8;
            host.play_sound("minecraft:block.fire.extinguish", pos.map(f64::from), BLOCKS, 0.5, pitch);
        }
        _ => {}
    }
}

/// How much of `fluid` the end at `at` takes now. Where it meets another fluid the two make their block
/// (`handlePipeSpillCollision`) and nothing is poured.
pub fn room(host: &mut dyn Host, tanks: &Tanks, at: &Endpoint, fluid: &str) -> i32 {
    if !loaded(&*host, at.handler) {
        return 0;
    }
    let outcome = outcome(&*host, at.handler, fluid);
    if let Pour::Reacts(block) = outcome {
        place(host, at.handler, block);
    }
    tanks.get(&(at.handler, at.face)).unwrap_or(&Tank::default()).room(fluid, outcome)
}

/// Pours `amount` of `fluid`, no more than [`room`] said, out of the end at `at`; how much went.
pub fn pour(host: &mut dyn Host, tanks: &mut Tanks, at: &Endpoint, fluid: &str, amount: i32) -> i32 {
    let pos = at.handler;
    let outcome = outcome(&*host, pos, fluid);
    let poured = tanks.entry((pos, at.face)).or_default().pour(fluid, amount, outcome);
    if poured.taken > 0 {
        expose(host, at, fluid);
    }
    if poured.done {
        settle(host, pos, fluid, outcome);
    }
    poured.taken
}

// --- who stands in it --------------------------------------------------------------------------------------

fn expose(host: &mut dyn Host, at: &Endpoint, fluid: &str) {
    let now = util::game_time(&*host);
    if !rules::acts(fluid, now) {
        return;
    }
    let Some(exposure) = rules::exposure(fluid) else { return };
    let points = at.face.opposite();
    let (min, max) = rules::reach(at.handler, points);
    let dimension = host.dimension();
    // `entities_in` looks at feet: reach for those whose box comes up into it.
    let lo = [min[0] - 2.0, min[1] - 4.0, min[2] - 2.0];
    let hi = [max[0] + 2.0, max[1], max[2] + 2.0];
    let mut ids = host.entities_in(dimension, lo, hi);
    if matches!(exposure, Exposure::Douses | Exposure::Ignites(_)) {
        ids.extend(host.item_entities(dimension, lo, hi).iter().map(|item| item.id));
        ids.sort_unstable();
        ids.dedup();
    }
    for id in ids {
        let Some(entity) = host.entity(id) else { continue };
        if !host.entity_bounding_box(entity).is_some_and(|b| super::fan::meets(b, min, max)) {
            continue;
        }
        match &exposure {
            Exposure::Douses => {
                entity.clear_fire(host.new_server());
            }
            Exposure::Ignites(ticks) => {
                if host.entity_fire_immune(entity) != Some(true)
                    && host.entity_fire_ticks(entity).unwrap_or(0) < *ticks
                {
                    host.entity_set_fire(entity, *ticks);
                }
            }
            Exposure::Cures => {
                if let Some(living) = host.living(entity) {
                    living.remove_all_effects(host.new_server());
                }
            }
            Exposure::Gives(effects) => {
                for effect in effects {
                    give(host, dimension, id, effect);
                }
            }
        }
    }
    if exposure == Exposure::Douses {
        for pos in rules::doused(at.handler, points) {
            douse(host, pos);
        }
    }
}

/// Gives the entity `id` the effect; an instant one heals or hurts it.
pub(super) fn give(host: &mut dyn Host, dimension: &str, id: u32, effect: &Effect) {
    let Some(entity) = host.entity(id) else { return };
    let Some(living) = host.living(entity) else { return };
    if !effect.instant {
        host.add_effect(
            u128::from(id),
            &NativeEffect {
                id: effect.id.clone(),
                amplifier: effect.amplifier,
                duration: effect.duration,
                ambient: false,
                particles: effect.visible,
            },
        );
        return;
    }
    let undead = host.entity_kind(entity).is_some_and(|kind| rules::is_undead(&kind));
    match rules::instant(&effect.id, effect.amplifier, undead) {
        Some(Instant::Heals(amount)) => {
            living.heal(host.new_server(), amount as f32);
        }
        Some(Instant::Hurts(amount)) => {
            host.hurt_entity(dimension, id, amount as f32, "minecraft:magic", None);
        }
        None => {}
    }
}

/// `WaterEffectHandler.dowseFire`.
fn douse(host: &mut dyn Host, pos: Pos) {
    let name = host.block(pos);
    if host.block_name_in_tag(&name, "minecraft:fire").unwrap_or(false) {
        place(host, pos, "minecraft:air");
        return;
    }
    if host.block_property(pos, "lit").as_deref() != Some("true") {
        return;
    }
    let tagged = |tag| host.block_name_in_tag(&name, tag).unwrap_or(false);
    let sound = if tagged("minecraft:candles") || tagged("minecraft:candle_cakes") {
        ("minecraft:block.candle.extinguish", 1.0, 1.0)
    } else if tagged("minecraft:campfires") {
        ("minecraft:block.fire.extinguish", 0.5, 2.6)
    } else {
        return;
    };
    host.set_block_property(pos, "lit", "false");
    host.play_sound(sound.0, util::centre(pos), BLOCKS, sound.1, sound.2);
}

// --- the saved state ---------------------------------------------------------------------------------------

pub fn load(nbt: &Compound) -> Tanks {
    let Some(Tag::List(list)) = util::get(nbt, ENDS) else { return Tanks::new() };
    list.iter().filter_map(end_of).collect()
}

fn end_of(tag: &Tag) -> Option<((Pos, Dir), Tank)> {
    let Tag::Compound(end) = tag else { return None };
    let text = |key| match util::get(end, key) {
        Some(Tag::String(value)) => Some(value.to_string_lossy().to_string()),
        _ => None,
    };
    let Some(Tag::IntArray(pos)) = util::get(end, "Pos") else { return None };
    let Some(Tag::Int(amount)) = util::get(end, "Amount") else { return None };
    let pos: Pos = pos.as_slice().try_into().ok()?;
    let tank = Tank { fluid: Some(text("Fluid")?), amount: (*amount).clamp(0, rules::CAPACITY) };
    Some(((pos, Dir::from_name(&text("Face")?)?), tank))
}

/// Writes what the ends hold, when it changed; the empty ones are left out.
pub fn save(nbt: &mut Compound, tanks: &Tanks) {
    let list: Vec<Tag> = tanks
        .iter()
        .filter(|(_, tank)| tank.amount > 0)
        .filter_map(|((pos, face), tank)| {
            let mut end = Compound::new();
            end.insert("Pos".into(), Tag::IntArray(pos.to_vec()));
            end.insert("Face".into(), Tag::String(face.name().into()));
            end.insert("Fluid".into(), Tag::String(tank.fluid.as_deref()?.into()));
            end.insert("Amount".into(), Tag::Int(tank.amount));
            Some(Tag::Compound(end))
        })
        .collect();
    if list.is_empty() {
        if util::has(nbt, ENDS) {
            util::remove(nbt, ENDS);
        }
        return;
    }
    let tag = Tag::List(list);
    if util::differs(nbt, ENDS, &tag) {
        nbt.insert(ENDS.into(), tag);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_ends_hold_is_read_back_as_it_was_written() {
        let mut nbt = Compound::new();
        let mut tanks = Tanks::new();
        tanks.insert(([1, -2, 3], Dir::Up), Tank { fluid: Some("minecraft:lava".to_owned()), amount: 700 });
        tanks.insert(([1, 0, 3], Dir::West), Tank::default());
        save(&mut nbt, &tanks);
        tanks.remove(&([1, 0, 3], Dir::West));
        assert_eq!(load(&nbt), tanks);
        save(&mut nbt, &Tanks::new());
        assert!(nbt.is_empty() && load(&nbt).is_empty());
    }
}
