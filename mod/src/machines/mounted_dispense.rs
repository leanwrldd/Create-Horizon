//! What a Dispenser on a moving structure does with an item (`AllMountedDispenseItemBehaviors`, `DispenserBehaviorConverter`), done
//! in the world. The choices and numbers are `rules::mounted_dispense`; `actor_more.rs` picks the stack and puts back what is left.
//!
//! Known differences from Create:
//! - An empty bucket over a flowing fluid stays in the Dispenser (Create loses it).
//! - A tool that did nothing clicks like an empty Dispenser. Create plays the dispensing sound over that.
//! - A bottle or shears empty a full hive without letting its bees out.
//! - Still thrown out as items: buckets with an animal in them, shulker boxes, chests for donkeys, carved pumpkins and skulls,
//!   glowstone for a respawn anchor, honeycomb, brushes. Potatoes and the like never had a behaviour.

use create_kinetics::rules::actor::Vec3;
use create_kinetics::rules::actor_misc as misc;
use create_kinetics::rules::deployer as tools;
use create_kinetics::rules::mounted_dispense::{self as rules, Act, Worn};
use create_kinetics::{Dir, Pos};
use mod_api::HostTransaction as _;

use super::actor_more::Dice;
use crate::compat::{Compound, EquipmentSlot, Hooks, Host, ItemStack, Tag};
use crate::util;

struct Shared;

impl Hooks for Shared {}

/// A module of shared code: no hooks of its own.
pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;
const AIR: &str = "minecraft:air";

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
            Some(None) => Done { rest: stack, gained: None, event: rules::FAILED },
            None => throw(host, stack, at),
        },
        Act::Pour(fluid) => {
            let server = host.new_server();
            let (level, key) = (server.level(dimension), server.fluid_key(fluid));
            let placed = level.zip(key).is_some_and(|(level, key)| {
                let put = server.transaction(|server, tx| {
                    if level.place_fluid(server, front, key, None, false, tx) { Ok(()) } else { Err(()) }
                });
                put.is_ok()
            });
            if placed { emptied(stack) } else { throw(host, stack, at) }
        }
        Act::PowderSnow => {
            if host.block(front) == AIR && place(host, front, "minecraft:powder_snow") {
                host.play_sound("minecraft:item.bucket.empty_powder_snow", util::centre(front), BLOCKS, 1.0, 1.0);
                emptied(stack)
            } else {
                throw(host, stack, at)
            }
        }
        Act::Bottle => {
            let filled = if full_hive(host, front) {
                host.set_block_property(front, "honey_level", "0");
                ItemStack::new("minecraft:honey_bottle", 1)
            } else if holds_water(host, front) {
                let mut water = ItemStack::new("minecraft:potion", 1);
                let contents = Compound::from([("potion".into(), Tag::String("minecraft:water".into()))]);
                water.data_mut().patch.insert("minecraft:potion_contents".into(), Tag::Compound(contents));
                water
            } else {
                return Done { rest: stack, gained: None, event: rules::FAILED };
            };
            Done { gained: Some(filled), ..one_less(stack, rules::DISPENSED) }
        }
        Act::Ignite => {
            if !ignite(host, front) {
                return Done { rest: stack, gained: None, event: rules::FAILED };
            }
            let pitch = util::random_unit() * 0.4 + 0.8;
            host.play_sound("minecraft:item.flintandsteel.use", util::centre(front), BLOCKS, 1.0, pitch);
            worn(host, stack, at.cell)
        }
        Act::BoneMeal => {
            let server = host.new_server();
            let grown = server.level(dimension).is_some_and(|level| level.bone_meal(server, front));
            if grown { one_less(stack, rules::DISPENSED) } else { Done { rest: stack, gained: None, event: rules::FAILED } }
        }
        Act::Shear => {
            if shear(host, front) { worn(host, stack, at.cell) } else { Done { rest: stack, gained: None, event: rules::FAILED } }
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
        Act::Throw => throw(host, stack, at),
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

/// A filled bucket becomes an empty one: in its place, or beside the rest of the stack.
fn emptied(stack: ItemStack) -> Done {
    let bucket = ItemStack::new("minecraft:bucket", 1);
    if stack.count <= 1 {
        return Done { rest: bucket, gained: None, event: rules::DISPENSED };
    }
    Done { gained: Some(bucket), ..one_less(stack, rules::DISPENSED) }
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

/// `stack.hurtAndBreak(1)`.
fn worn(host: &mut dyn Host, mut stack: ItemStack, cell: Pos) -> Done {
    let unbreaking = super::deployer_use::enchanted(&stack, "minecraft:unbreaking");
    let amount = tools::wear_left(1, unbreaking, |n| (util::random() % u64::from(n)) as u32);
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
