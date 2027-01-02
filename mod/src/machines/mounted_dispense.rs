//! What a Dispenser on a moving structure does with an item (`AllMountedDispenseItemBehaviors`, `DispenserBehaviorConverter`), done
//! in the world. The choices and numbers are `rules::mounted_dispense`; `actor_more.rs` picks the stack and puts back what is left.
//!
//! Known differences from Create:
//! - An empty bucket over a flowing fluid stays in the Dispenser (Create loses it).
//! - A tool that did nothing clicks like an empty Dispenser. Create plays the dispensing sound over that.
//! - A shulker box is set down by the Deployer's fake player, so its sound and events are a player's.
//! - A bucket with a creature in it makes the water bucket's sound beside its own, and the creature doesn't call out.
//! - Newer items do what they do in the game's own Dispenser (harnesses, nautilus armour, a copper golem's head), but for blocks fed to
//!   a sulfur cube.

use create_kinetics::rules::actor::Vec3;
use create_kinetics::rules::actor_misc as misc;
use create_kinetics::rules::deployer as tools;
use create_kinetics::rules::mounted_dispense::{self as rules, Act, Outfit, Worn};
use create_kinetics::{Dir, Pos};
use mod_api::HostTransaction as _;

use super::actor_more::Dice;
use crate::compat::{Compound, EquipmentSlot, Hooks, Host, ItemStack, NativeUseTarget, Tag};
use crate::util;

struct Shared;

impl Hooks for Shared {}

/// A module of shared code: no hooks of its own.
pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;
/// `LevelEvent.PARTICLES_AND_SOUND_WAX_ON`.
const WAXED: i32 = 3003;
/// `SoundSource.NEUTRAL`.
const NEUTRAL: usize = 6;
const AIR: &str = "minecraft:air";
const BUCKET: &str = "minecraft:bucket";

/// The dispenser as it stands in the world: its cell, the way it points and how the structure moves.
#[derive(Clone, Copy)]
pub(super) struct Mount {
    pub cell: Pos,
    pub normal: Vec3,
    pub motion: Vec3,
}

/// What came of it.
pub(super) struct Done {
    /// What is left of the stack.
    pub rest: ItemStack,
    /// What goes into the structure's storage (`placeItemInInventory`).
    pub gained: Option<ItemStack>,
    /// The level event that is its sound.
    pub event: i32,
}

/// One item of `stack` is used up.
fn one_less(mut stack: ItemStack, event: i32) -> Done {
    stack.count = stack.count.saturating_sub(1);
    Done { rest: stack, gained: None, event }
}

fn doubles(values: Vec3) -> Tag {
    Tag::List(values.iter().map(|v| Tag::Double(v.to_bits())).collect())
}

fn floats(values: [f32; 2]) -> Tag {
    Tag::List(values.iter().map(|v| Tag::Float(v.to_bits())).collect())
}

fn flying(motion: Vec3) -> Compound {
    Compound::from([("Motion".into(), doubles(motion)), ("Rotation".into(), floats(rules::rotation(motion)))])
}

/// `DefaultMountedDispenseBehavior.execute`: one item, thrown out in front.
pub(super) fn throw(host: &mut dyn Host, stack: ItemStack, at: Mount) -> Done {
    let (from, speed) = misc::spawn_item(at.cell, at.normal, at.motion, &mut Dice(host));
    util::spawn_item(host, from, &stack.with_count(1), speed, 0);
    one_less(stack, rules::DISPENSED)
}

/// Does with one of `stack` what its kind does.
pub(super) fn run(host: &mut dyn Host, stack: ItemStack, at: Mount) -> Done {
    let dimension = host.dimension();
    let item = stack.item.to_string();
    let front = rules::front(at.cell, at.normal);
    let facing = misc::closest(at.normal);
    // `pos + facing * .7 + .5`.
    let muzzle = misc::tnt_origin(at.cell, at.normal);
    let one = || Tag::Compound(stack.with_count(1).to_tag());
    let summoned = |host: &mut dyn Host, kind: &str, from: Vec3, nbt: Compound| host.summon(dimension, kind, from, nbt).is_some();
    match rules::act(&item) {
        Act::Shoot { entity, key, power, uncertainty } => {
            let mut nbt = flying(rules::shot(at.normal, power, at.motion, uncertainty, &mut Dice(host)));
            nbt.insert(key.into(), one());
            // An arrow out of a dispenser can be picked up.
            nbt.insert("pickup".into(), Tag::Byte(1));
            if item == "minecraft:wind_charge" {
                nbt.insert("acceleration_power".into(), Tag::Double(0.0f64.to_bits()));
            }
            if summoned(host, entity, muzzle, nbt) { one_less(stack, rules::LAUNCHED) } else { throw(host, stack, at) }
        }
        Act::Rocket => {
            let mut nbt = flying(rules::rocket_shot(at.normal, &mut Dice(host)));
            nbt.insert("FireworksItem".into(), one());
            nbt.insert("ShotAtAngle".into(), Tag::Byte(1));
            nbt.insert("LifeTime".into(), Tag::Int(rules::rocket_life(powder(&stack), &mut Dice(host))));
            summoned(host, "minecraft:firework_rocket", muzzle, nbt);
            one_less(stack, rules::ROCKET)
        }
        Act::Fireball => {
            let gaussian = {
                let mut dice = Dice(host);
                std::array::from_fn(|_| misc::gaussian(misc::Rng::unit(&mut dice), misc::Rng::unit(&mut dice)))
            };
            let mut nbt = flying(rules::fireball_shot(at.normal, at.motion, gaussian));
            nbt.insert("acceleration_power".into(), Tag::Double(rules::FIREBALL_POWER.to_bits()));
            nbt.insert("Item".into(), one());
            summoned(host, "minecraft:small_fireball", muzzle, nbt);
            one_less(stack, rules::FIREBALL)
        }
        Act::Tnt => {
            prime(host, muzzle, at.motion);
            one_less(stack, rules::DISPENSED)
        }
        Act::SpawnEgg => {
            // `SPAWN_EGG`: the mob appears at the bottom centre of the block.
            let cell = misc::spawn_egg_cell(at.cell, at.normal);
            let from = [f64::from(cell[0]) + 0.5, f64::from(cell[1]), f64::from(cell[2]) + 0.5];
            let nbt = Compound::from([("Motion".into(), doubles(misc::spawn_egg_motion(at.motion)))]);
            if let Some(mob) = misc::egg_entity(&item) {
                summoned(host, &mob, from, nbt);
            }
            one_less(stack, rules::DISPENSED)
        }
        Act::Scoop => match scoop(host, front) {
            Some(Some(filled)) => Done { gained: Some(ItemStack::new(&filled, 1)), ..one_less(stack, rules::DISPENSED) },
            Some(None) => kept(stack),
            None => throw(host, stack, at),
        },
        Act::Pour(fluid) => {
            if pour(host, front, fluid) { emptied(stack, BUCKET) } else { throw(host, stack, at) }
        }
        Act::PowderSnow => {
            if host.block(front) == AIR && place(host, front, "minecraft:powder_snow") {
                host.play_sound("minecraft:item.bucket.empty_powder_snow", util::centre(front), BLOCKS, 1.0, 1.0);
                emptied(stack, BUCKET)
            } else {
                throw(host, stack, at)
            }
        }
        Act::Bottle => {
            let filled = if full_hive(host, front) {
                host.set_block_property(front, "honey_level", "0");
                let_bees_out(host, front);
                ItemStack::new("minecraft:honey_bottle", 1)
            } else if holds_water(host, front) {
                let mut water = ItemStack::new("minecraft:potion", 1);
                let contents = Compound::from([("potion".into(), Tag::String("minecraft:water".into()))]);
                water.data_mut().patch.insert("minecraft:potion_contents".into(), Tag::Compound(contents));
                water
            } else {
                return kept(stack);
            };
            Done { gained: Some(filled), ..one_less(stack, rules::DISPENSED) }
        }
        Act::Ignite => {
            if !ignite(host, front) {
                return kept(stack);
            }
            let pitch = util::random_unit() * 0.4 + 0.8;
            host.play_sound("minecraft:item.flintandsteel.use", util::centre(front), BLOCKS, 1.0, pitch);
            worn(host, stack, at.cell, 1)
        }
        Act::BoneMeal => {
            let server = host.new_server();
            let grown = server.level(dimension).is_some_and(|level| level.bone_meal(server, front));
            if grown { one_less(stack, rules::DISPENSED) } else { kept(stack) }
        }
        Act::Shear => {
            if shear(host, front) { worn(host, stack, at.cell, 1) } else { kept(stack) }
        }
        Act::Wear(part) => {
            if dress(host, front, part, &stack) { one_less(stack, rules::DISPENSED) } else { throw(host, stack, at) }
        }
        Act::Boat => {
            let over = host.block(front) == AIR && holds_water(host, util::add(front, Dir::Down.normal()));
            let from = rules::boat_at(util::centre(at.cell), facing, holds_water(host, front), over);
            stand(host, stack, at, from, facing, &item)
        }
        Act::Minecart => {
            let here = rail(host, front);
            let below = (here.is_none() && host.block(front) == AIR).then(|| rail(host, util::add(front, Dir::Down.normal()))).flatten();
            let from = rules::cart_at(util::centre(at.cell), facing, here, below);
            stand(host, stack, at, from, facing, &item)
        }
        Act::ArmorStand => {
            let from = [f64::from(front[0]) + 0.5, f64::from(front[1]), f64::from(front[2]) + 0.5];
            let done = stand(host, stack, at, Some(from), facing, &item);
            host.play_sound("minecraft:entity.armor_stand.place", from, BLOCKS, 0.75, 0.8);
            done
        }
        Act::Creature { entity, water, sound } => {
            if water && !pour(host, front, "minecraft:water") {
                return throw(host, stack, at);
            }
            let from = [f64::from(front[0]) + 0.5, f64::from(front[1]), f64::from(front[2]) + 0.5];
            // Made as any new one is, then told what its bucket says.
            if let Some(id) = host.summon(dimension, entity, from, Compound::new()) {
                let nbt = bucketed(entity, &stack);
                let server = host.new_server();
                if let Some(entity) = server.entity(id) {
                    entity.merge_nbt(server, nbt);
                }
            }
            host.play_sound(sound, util::centre(front), BLOCKS, 1.0, 1.0);
            emptied(stack, BUCKET)
        }
        Act::ShulkerBox => {
            if set_down(host, front, facing, &stack) { one_less(stack, rules::DISPENSED) } else { kept(stack) }
        }
        Act::Skull => {
            if dress(host, front, Worn::Head, &stack) { one_less(stack, rules::DISPENSED) } else { kept(stack) }
        }
        Act::WitherSkull => {
            let server = host.new_server();
            let peaceful = server.level(dimension).is_none_or(|level| level.difficulty(server) == Some("peaceful"));
            let skull = format!("{item}[rotation={}]", rules::skull_rotation(facing));
            let done = (!peaceful && waits(host, front, rules::WITHER, |host, block| {
                host.block_name_in_tag(block, "minecraft:wither_summon_base_blocks").unwrap_or(false)
            }) && put_head(host, front, &skull))
                || dress(host, front, Worn::Head, &stack);
            if done { one_less(stack, rules::DISPENSED) } else { kept(stack) }
        }
        Act::Pumpkin => {
            let golem = waits(host, front, rules::SNOW_GOLEM, |_, block| block == "minecraft:snow_block")
                || waits(host, front, rules::IRON_GOLEM, |_, block| block == "minecraft:iron_block")
                || waits(host, front, rules::COPPER_GOLEM, |host, block| {
                    host.block_name_in_tag(block, "minecraft:copper").unwrap_or(false)
                });
            let done = (golem && put_head(host, front, &item)) || dress(host, front, Worn::Head, &stack);
            if done { one_less(stack, rules::DISPENSED) } else { kept(stack) }
        }
        Act::Charge => {
            if host.block(front) != "minecraft:respawn_anchor" {
                return throw(host, stack, at);
            }
            let charges = host.block_property(front, "charges").and_then(|charges| charges.parse().ok()).unwrap_or(0);
            let Some(next) = rules::charged(charges) else { return kept(stack) };
            host.set_block_property(front, "charges", &next.to_string());
            host.play_sound("minecraft:block.respawn_anchor.charge", util::centre(front), BLOCKS, 1.0, 1.0);
            one_less(stack, rules::DISPENSED)
        }
        Act::Wax => {
            if wax(host, front) { one_less(stack, rules::DISPENSED) } else { throw(host, stack, at) }
        }
        Act::Brush => {
            if brush(host, front) { worn(host, stack, at.cell, 16) } else { kept(stack) }
        }
        Act::Chest => {
            if load_chest(host, front) { one_less(stack, rules::DISPENSED) } else { throw(host, stack, at) }
        }
        Act::Outfit(outfit) => {
            if outfit_animal(host, front, outfit, &stack) { one_less(stack, rules::DISPENSED) } else { throw(host, stack, at) }
        }
        Act::Mud => {
            let water = component(&stack, "minecraft:potion_contents").and_then(|contents| text(contents.get("potion")));
            let dirt = host.block_name_in_tag(&host.block(front), "minecraft:convertible_to_mud").unwrap_or(false);
            if water.as_deref() != Some("minecraft:water") || !dirt || !place(host, front, "minecraft:mud") {
                return throw(host, stack, at);
            }
            host.play_sound("minecraft:item.bottle.empty", util::centre(at.cell), BLOCKS, 1.0, 1.0);
            emptied(stack, "minecraft:glass_bottle")
        }
        Act::Throw => throw(host, stack, at),
    }
}

/// Nothing to do with it there: it stays, with the click of an empty Dispenser.
fn kept(stack: ItemStack) -> Done {
    Done { rest: stack, gained: None, event: rules::FAILED }
}

fn component<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.data()?.other(id)
}

fn text(tag: Option<&Tag>) -> Option<String> {
    match tag {
        Some(Tag::String(text)) => text.to_string().ok(),
        _ => None,
    }
}

fn whole(tag: Option<&Tag>) -> i32 {
    match tag {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

/// `BucketItem.emptyContents`.
fn pour(host: &mut dyn Host, pos: Pos, fluid: &str) -> bool {
    let dimension = host.dimension();
    let server = host.new_server();
    let Some((level, key)) = server.level(dimension).zip(server.fluid_key(fluid)) else { return false };
    let put = server.transaction(|server, tx| if level.place_fluid(server, pos, key, None, false, tx) { Ok(()) } else { Err(()) });
    put.is_ok()
}

/// What a bucket's components say of the creature in it (`Bucketable.loadDefaultDataFromBucketTag`, `applyImplicitComponents`), as its
/// saved data.
fn bucketed(entity: &str, stack: &ItemStack) -> Compound {
    let mut nbt = match component(stack, "minecraft:bucket_entity_data") {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    };
    nbt.insert("FromBucket".into(), Tag::Byte(1));
    if let Some(name) = component(stack, "minecraft:custom_name") {
        nbt.insert("CustomName".into(), name.clone());
    }
    let named = |id: &str| text(component(stack, id)).unwrap_or_default();
    let variant = match entity {
        "minecraft:tropical_fish" => rules::tropical_fish(
            &named("minecraft:tropical_fish/pattern"),
            &named("minecraft:tropical_fish/base_color"),
            &named("minecraft:tropical_fish/pattern_color"),
        ),
        "minecraft:axolotl" => rules::axolotl(&named("minecraft:axolotl/variant")),
        _ => None,
    };
    if let Some(variant) = variant {
        nbt.insert("Variant".into(), Tag::Int(variant));
    }
    let size = named("minecraft:salmon/size");
    if !size.is_empty() {
        nbt.insert("type".into(), Tag::String(size.as_str().into()));
    }
    if let Some(body) = component(stack, "minecraft:sulfur_cube_content") {
        nbt.insert("equipment".into(), Tag::Compound(Compound::from([("body".into(), body.clone())])));
    }
    nbt
}

/// `ShulkerBoxDispenseBehavior`: the box goes into the cell, opening the way the dispenser points, or up from a block below.
fn set_down(host: &mut dyn Host, pos: Pos, facing: Dir, stack: &ItemStack) -> bool {
    if !host.block_name_in_tag(&host.block(pos), "minecraft:replaceable").unwrap_or(false) {
        return false;
    }
    let below = host.block(util::add(pos, Dir::Down.normal()));
    let face = if below == AIR { facing } else { Dir::Up };
    let centre = util::centre(pos);
    let normal = facing.normal().map(f64::from);
    let eyes = tools::clear_eyes(facing, [0, 1, 2].map(|i| centre[i] - normal[i] * 0.5));
    let target = NativeUseTarget::Block { pos, face: util::direction(face), point: centre };
    host.use_as_player(stack.with_count(1), eyes, rules::y_rot(facing), 0.0, target, false).is_some_and(|used| used.consumed)
}

/// Whether the empty cell at `pos` is where the head of `figure` goes; `body` says which blocks it is made of.
fn waits(host: &dyn Host, pos: Pos, figure: rules::Figure, body: impl Fn(&dyn Host, &str) -> bool) -> bool {
    host.block(pos) == AIR
        && rules::waits_for_head(figure, pos, &mut |at, key| {
            let block = host.block(at);
            if key == b'#' { body(host, &block) } else { block == AIR }
        })
}

/// Sets a head down; the game builds what it finishes.
fn put_head(host: &mut dyn Host, pos: Pos, head: &str) -> bool {
    let dimension = host.dimension();
    let Some(state) = host.default_state(head).and_then(|state| state.state()) else { return false };
    let server = host.new_server();
    server.level(dimension).is_some_and(|level| level.place_block(server, pos, state, true) == Ok(true))
}

/// The honeycomb's dispenser behaviour: the block at `pos` waxed, its properties as they were.
fn wax(host: &mut dyn Host, pos: Pos) -> bool {
    let dimension = host.dimension();
    let Some(waxed) = rules::waxed(&host.block(pos)) else { return false };
    let state = host.level(dimension).and_then(|level| crate::compat::state_text(&*host, level, pos));
    let properties = state.as_deref().and_then(|text| text.find('[').map(|at| &text[at..])).unwrap_or("");
    let Some(state) = host.default_state(&format!("{waxed}{properties}")) else { return false };
    if !host.set_block(dimension, pos, state, util::UPDATE_ALL) {
        return false;
    }
    let server = host.new_server();
    if let Some(level) = server.level(dimension) {
        level.level_event(server, WAXED, pos, 0);
    }
    true
}

/// The brush's: a scute off the first grown armadillo.
fn brush(host: &mut dyn Host, pos: Pos) -> bool {
    for id in inside(host, pos) {
        let server = host.new_server();
        let Some(entity) = server.entity(id) else { continue };
        let grown = server.living(entity).is_some_and(|living| living.baby(server) == Some(false));
        let Some(at) = entity.position(server).filter(|_| grown) else { continue };
        if host.entity_kind(entity).as_deref() != Some("minecraft:armadillo") {
            continue;
        }
        util::spawn_item(host, at, &ItemStack::new("minecraft:armadillo_scute", 1), [0.0, 0.2, 0.0], 10);
        host.play_sound("minecraft:entity.armadillo.brush", at, NEUTRAL, 1.0, 1.0);
        return true;
    }
    false
}

/// The chest's: a tame donkey, mule or llama with none gets it.
fn load_chest(host: &mut dyn Host, pos: Pos) -> bool {
    for id in inside(host, pos) {
        let server = host.new_server();
        let Some(entity) = server.entity(id) else { continue };
        let tame = server.living(entity).is_some_and(|living| {
            living.alive(server) == Some(true) && living.is_tamed(server) == Some(true)
        });
        let Some(sound) = host.entity_kind(entity).as_deref().and_then(rules::chest_sound).filter(|_| tame) else { continue };
        let server = host.new_server();
        let bare = entity.nbt(server).is_some_and(|nbt| matches!(nbt.get(&"ChestedHorse".into()), None | Some(Tag::Byte(0))));
        if !bare || !entity.merge_nbt(server, Compound::from([("ChestedHorse".into(), Tag::Byte(1))])) {
            continue;
        }
        let pitch = (util::random_unit() - util::random_unit()) * 0.2 + 1.0;
        host.play_sound(sound, util::centre(pos), NEUTRAL, 1.0, pitch);
        return true;
    }
    false
}

/// A saddle's, a horse armour's, a carpet's: the first animal it suits that wears none.
fn outfit_animal(host: &mut dyn Host, pos: Pos, outfit: Outfit, stack: &ItemStack) -> bool {
    let slot = if outfit == Outfit::Saddle { EquipmentSlot::Saddle } else { EquipmentSlot::Body };
    for id in inside(host, pos) {
        let server = host.new_server();
        let Some(entity) = server.entity(id) else { continue };
        let Some(living) = server.living(entity) else { continue };
        let (wild, baby) = (living.is_tamed(server) == Some(false), living.baby(server) == Some(true));
        if living.alive(server) != Some(true) || living.equipment(server, slot).is_some() {
            continue;
        }
        let suits = host.entity_kind(entity).is_some_and(|kind| outfit.suits(&kind, wild, baby));
        if suits && host.living_set_equipment(living, slot, Some(stack.with_count(1))) {
            return true;
        }
    }
    false
}

/// `BeehiveBlock.releaseBeesAndResetHoneyLevel` with `BEE_RELEASED`: by day and in the dry, if the front is free.
fn let_bees_out(host: &mut dyn Host, pos: Pos) {
    let Some(facing) = host.block_property(pos, "facing").as_deref().and_then(Dir::from_name) else { return };
    if !host.block_collision(util::add(pos, facing.normal())).is_empty() {
        return;
    }
    let dimension = host.dimension();
    let server = host.new_server();
    let Some(level) = server.level(dimension) else { return };
    if level.is_raining(server) == Some(true) || level.day_time(server).is_some_and(rules::bees_sleep) {
        return;
    }
    let Some(hive) = server.block_entity(level, pos) else { return };
    let Some(mut data) = hive.data(server) else { return };
    let Some(Tag::List(bees)) = data.insert("bees".into(), Tag::List(Vec::new())) else { return };
    if bees.is_empty() || hive.replace_data(server, data) != Ok(true) {
        return;
    }
    for bee in bees {
        let Some(Tag::Compound(mut nbt)) = bee.get("entity_data").cloned() else { continue };
        let kind = text(nbt.remove(&"id".into()).as_ref()).unwrap_or_else(|| "minecraft:bee".into());
        let age = rules::bee_age(whole(nbt.get(&"Age".into())), whole(bee.get("ticks_in_hive")));
        nbt.insert("Age".into(), Tag::Int(age));
        nbt.insert("NoGravity".into(), Tag::Byte(1));
        nbt.insert("hive_pos".into(), Tag::IntArray(pos.to_vec()));
        host.play_sound("minecraft:block.beehive.exit", util::centre(pos), BLOCKS, 1.0, 1.0);
        host.summon(dimension, &kind, rules::bee_exit(pos, facing), nbt);
    }
}

/// The entity the item is named for, put at `from`; thrown out as an item where it can't be.
fn stand(host: &mut dyn Host, stack: ItemStack, at: Mount, from: Option<Vec3>, facing: Dir, kind: &str) -> Done {
    let Some(from) = from else { return throw(host, stack, at) };
    let mut nbt = Compound::from([("Rotation".into(), floats([rules::y_rot(facing), 0.0]))]);
    // `EntityType.createDefaultStackConfig`: a renamed item's name.
    if let Some(name) = stack.data().and_then(|data| data.patch.get(&"minecraft:custom_name".into())) {
        nbt.insert("CustomName".into(), name.clone());
    }
    match host.summon(host.dimension(), kind, from, nbt) {
        Some(_) => one_less(stack, rules::DISPENSED),
        None => throw(host, stack, at),
    }
}

/// `new PrimedTnt`, its push and its sound.
fn prime(host: &mut dyn Host, from: Vec3, motion: Vec3) {
    let turn = misc::Rng::unit(&mut Dice(host));
    let nbt = Compound::from([("Motion".into(), doubles(rules::tnt_motion(turn, motion))), ("fuse".into(), Tag::Short(80))]);
    host.summon(host.dimension(), "minecraft:tnt", from, nbt);
    host.play_sound(misc::TNT_SOUND.id, from, BLOCKS, misc::TNT_SOUND.volume, misc::TNT_SOUND.pitch);
}

/// A rocket's `flight_duration`.
fn powder(stack: &ItemStack) -> i32 {
    let fireworks = stack.data().and_then(|data| data.patch.get(&"minecraft:fireworks".into()));
    match fireworks.and_then(|tag| tag.get("flight_duration")) {
        Some(Tag::Byte(flight)) => i32::from(*flight),
        Some(Tag::Int(flight)) => *flight,
        _ => 1,
    }
}

/// A filled bucket or bottle becomes an `empty` one: in its place, or beside the rest of the stack.
fn emptied(stack: ItemStack, empty: &str) -> Done {
    let empty = ItemStack::new(empty, 1);
    if stack.count <= 1 {
        return Done { rest: empty, gained: None, event: rules::DISPENSED };
    }
    Done { gained: Some(empty), ..one_less(stack, rules::DISPENSED) }
}

/// `BucketPickup.pickupBlock` of the block at `pos`: the full bucket, `Some(None)` for a fluid that gives none, None for any other
/// block.
fn scoop(host: &mut dyn Host, pos: Pos) -> Option<Option<String>> {
    if host.block(pos) == "minecraft:powder_snow" {
        place(host, pos, AIR);
        host.play_sound("minecraft:item.bucket.fill_powder_snow", util::centre(pos), BLOCKS, 1.0, 1.0);
        return Some(Some("minecraft:powder_snow_bucket".into()));
    }
    let dimension = host.dimension();
    let server = host.new_server();
    let level = server.level(dimension)?;
    let wet = level.fluid_state(server, pos).is_some_and(|state| !state.is_empty());
    let taken = server.transaction(|server, tx| level.pickup_fluid(server, pos, None, tx).ok_or(())).ok();
    match taken {
        Some(fluid) => Some(fluid.key().map(|key| format!("{}_bucket", key.id(server)))),
        None => wet.then_some(None),
    }
}

fn place(host: &mut dyn Host, pos: Pos, block: &str) -> bool {
    let dimension = host.dimension();
    host.default_state(block).is_some_and(|state| host.set_block(dimension, pos, state, util::UPDATE_ALL))
}

fn holds_water(host: &dyn Host, pos: Pos) -> bool {
    host.block(pos) == "minecraft:water" || host.block_property(pos, "waterlogged").as_deref() == Some("true")
}

fn full_hive(host: &dyn Host, pos: Pos) -> bool {
    host.block_name_in_tag(&host.block(pos), "minecraft:beehives").unwrap_or(false)
        && host.block_property(pos, "honey_level").as_deref() == Some("5")
}

/// The rail at `pos`, and whether it slopes.
fn rail(host: &dyn Host, pos: Pos) -> Option<bool> {
    host.block_name_in_tag(&host.block(pos), "minecraft:rails").unwrap_or(false)
        .then(|| host.block_property(pos, "shape").is_some_and(|shape| shape.starts_with("ascending")))
}

/// `FlintAndSteelItem`'s dispenser behaviour at `pos`: fire, a lit campfire or candle, a primed TNT.
fn ignite(host: &mut dyn Host, pos: Pos) -> bool {
    let block = host.block(pos);
    let tagged = |host: &dyn Host, block: &str, tag: &str| host.block_name_in_tag(block, tag).unwrap_or(false);
    if block == AIR {
        let below = host.block(util::add(pos, Dir::Down.normal()));
        let fire = if tagged(host, &below, "minecraft:soul_fire_base_blocks") { "minecraft:soul_fire" } else { "minecraft:fire" };
        let dimension = host.dimension();
        let state = host.default_state(fire).and_then(|state| state.state());
        let server = host.new_server();
        let lasts = server.level(dimension).zip(state).is_some_and(|(level, state)| level.can_survive(server, pos, state) == Ok(true));
        return lasts && place(host, pos, fire);
    }
    let dry = host.block_property(pos, "waterlogged").as_deref() != Some("true");
    let lights = ["minecraft:campfires", "minecraft:candles", "minecraft:candle_cakes"].iter().any(|tag| tagged(host, &block, tag));
    if lights && dry && host.block_property(pos, "lit").as_deref() == Some("false") {
        return host.set_block_property(pos, "lit", "true");
    }
    if block == "minecraft:tnt" && host.game_rule_bool("tnt_explodes").unwrap_or(true) && place(host, pos, AIR) {
        prime(host, [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5], [0.0; 3]);
        return true;
    }
    false
}

/// `stack.hurtAndBreak(amount)`.
fn worn(host: &mut dyn Host, mut stack: ItemStack, cell: Pos, amount: u32) -> Done {
    let unbreaking = super::deployer_use::enchanted(&stack, "minecraft:unbreaking");
    let amount = tools::wear_left(amount, unbreaking, |n| (util::random() % u64::from(n)) as u32);
    match tools::worn(stack.damage, tools::max_damage(&stack.item), amount) {
        Some(damage) => {
            stack.damage = damage;
            Done { rest: stack, gained: None, event: rules::DISPENSED }
        }
        None => {
            let (sound, volume, pitch) = tools::BREAK_SOUND;
            host.play_sound(sound, util::centre(cell), BLOCKS, volume, pitch);
            one_less(stack, rules::DISPENSED)
        }
    }
}

/// The entities whose boxes reach into the block at `pos`.
fn inside(host: &mut dyn Host, pos: Pos) -> Vec<u32> {
    let low = pos.map(f64::from);
    host.entities_in(host.dimension(), low, low.map(|v| v + 1.0))
}

/// `ShearsDispenseItemBehavior`: a full hive's honeycomb, or a mob's wool.
fn shear(host: &mut dyn Host, pos: Pos) -> bool {
    if full_hive(host, pos) {
        host.set_block_property(pos, "honey_level", "0");
        let_bees_out(host, pos);
        host.play_sound("minecraft:block.beehive.shear", util::centre(pos), BLOCKS, 1.0, 1.0);
        util::spawn_item(host, util::centre(pos), &ItemStack::new("minecraft:honeycomb", 3), [0.0, 0.2, 0.0], 10);
        return true;
    }
    inside(host, pos).into_iter().any(|id| {
        let server = host.new_server();
        server.entity(id).and_then(|entity| server.mob(entity)).is_some_and(|mob| mob.shear(server))
    })
}

/// `ArmorItem.dispenseArmor`: the first one in front who can wear it does.
fn dress(host: &mut dyn Host, pos: Pos, part: Worn, stack: &ItemStack) -> bool {
    let slot = match part {
        Worn::Head => EquipmentSlot::Head,
        Worn::Chest => EquipmentSlot::Chest,
        Worn::Legs => EquipmentSlot::Legs,
        Worn::Feet => EquipmentSlot::Feet,
        Worn::OffHand => EquipmentSlot::OffHand,
    };
    for id in inside(host, pos) {
        let server = host.new_server();
        let Some(entity) = server.entity(id) else { continue };
        let Some(living) = server.living(entity) else { continue };
        if living.alive(server) != Some(true) || living.equipment(server, slot).is_some() {
            continue;
        }
        let mob = server.mob(entity);
        // A mob wears only what it would pick up (`Mob.canTakeItem`).
        if mob.is_some_and(|mob| mob.can_pick_up_loot(server) != Some(true)) {
            continue;
        }
        if !host.living_set_equipment(living, slot, Some(stack.with_count(1))) {
            continue;
        }
        if let Some(mob) = mob {
            mob.set_persistence_required(host.new_server());
        }
        return true;
    }
    false
}
