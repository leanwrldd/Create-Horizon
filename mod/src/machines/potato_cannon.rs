//! The Potato Cannon (`PotatoCannonItem`, `PotatoCannonProjectileType`): a right click fires one item of ammunition from the off
//! hand or the inventory, of Create's 24 types. The table and the numbers are `create_kinetics::rules::potato_cannon`; the shot in
//! the world is `potato_projectile.rs`, the cannon's look `held_tools.rs`.
//!
//! Known differences from Create, for the README:
//! - The barrel (`getGunBarrelVec`) is a right-handed player's: the server isn't told the main arm.
//! - The cooldown is kept by the mod (Horizon gives a mod no item cooldown), so the hotbar shows no sweep.
//! - Which of two cannons fires next is kept in memory, not on the item (`SHAPER_SWAP`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use create_kinetics::rules::backtank as tank;
use create_kinetics::rules::held_item;
use create_kinetics::rules::potato_cannon as rules;
use create_kinetics::rules::potato_projectile;
use create_kinetics::rules::sandpaper::view_vector;
use crate::compat::{
    EquipmentSlot, Flow, Hooks, Host, ItemBarEvent, ItemStack, LevelTickPostEvent, RandomSource, Text, TextExt, TooltipEvent, UseItemEvent,
};

use super::{diving, goggles, held_tools, potato_projectile as projectile};
use crate::util;

/// The off hand's slot of the player's inventory.
const OFF_HAND: u32 = 40;
const POWER: &str = "minecraft:power";
const PUNCH: &str = "minecraft:punch";
const RECOVERY: &str = "create:potato_recovery";

/// Stands for a value in a translated line.
const MARK: &str = "\u{1}";

struct Cannon;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Cannon)
}

/// When each player may fire again.
static READY: Mutex<BTreeMap<u128, i64>> = Mutex::new(BTreeMap::new());
/// Who fires the off hand's cannon next (`SHAPER_SWAP`).
static SWAP: Mutex<BTreeSet<u128>> = Mutex::new(BTreeSet::new());

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn is_cannon(stack: &ItemStack) -> bool {
    &*stack.item == rules::POTATO_CANNON
}

fn level_of(stack: &ItemStack, enchantment: &str) -> u32 {
    stack.enchantments().iter().find(|(id, _)| &**id == enchantment).map_or(0, |(_, level)| *level)
}

/// `getAmmo`: the slot of the player's inventory, and what is in it.
fn ammo(host: &dyn Host, uuid: u128) -> Option<(u32, ItemStack, &'static rules::Type)> {
    let mut stacks = vec![host.player_equipment(uuid, EquipmentSlot::OffHand)];
    stacks.extend(host.player_stacks(uuid).unwrap_or_default());
    let ids: Vec<Option<&str>> = stacks.iter().map(|stack| stack.as_ref().map(|stack| &*stack.item)).collect();
    let (place, kind) = rules::find_ammo(&ids)?;
    let slot = if place == 0 { OFF_HAND } else { place as u32 - 1 };
    Some((slot, stacks.swap_remove(place)?, kind))
}

/// `getAmmo` for the window's own player, whose slots a client only knows in their order.
fn own_ammo(host: &dyn Host) -> Option<(ItemStack, &'static rules::Type)> {
    let client = host.new_client()?;
    let mut stacks: Vec<ItemStack> = host.equipment(EquipmentSlot::OffHand).into_iter().collect();
    let inventory = client.local_player()?.inventory(host.new_host())?;
    stacks.extend(inventory.iter().filter_map(|stack| crate::compat::events::stack_old(host.new_host(), stack)));
    let ids: Vec<Option<&str>> = stacks.iter().map(|stack| Some(&*stack.item)).collect();
    let (place, kind) = rules::find_ammo(&ids)?;
    Some((stacks.swap_remove(place), kind))
}

/// A vector of length 1 at `angle` degrees round `axis`, perpendicular to it: the spray's direction.
fn perpendicular(axis: [f64; 3], angle: f32) -> [f64; 3] {
    let up = if axis[1].abs() > 0.99 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let norm = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let right = norm(cross(axis, up));
    let up = norm(cross(right, axis));
    let (s, c) = f64::from(angle).to_radians().sin_cos();
    [0, 1, 2].map(|i| right[i] * c + up[i] * s)
}

impl Hooks for Cannon {
    /// `PotatoCannonItem.use`.
    fn use_item(&self, host: &mut dyn Host, event: &mut UseItemEvent<'_>) -> Flow {
        if !is_cannon(event.stack) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        let uuid = player.uuid;
        let now = util::game_time(&*host);
        // One shot for a click, whichever hand the game tries (`use_item` is heard for each).
        if lock(&READY).get(&uuid).is_some_and(|ready| *ready > now) {
            return Flow::Cancel;
        }
        let hand = |off_hand: bool| if off_hand { EquipmentSlot::OffHand } else { EquipmentSlot::MainHand };
        let off_hand = event.off_hand;
        let two = host.player_equipment(uuid, hand(!off_hand)).is_some_and(|stack| is_cannon(&stack));
        // `shouldSwap`: two cannons take turns.
        if !off_hand && two && lock(&SWAP).contains(&uuid) {
            return Flow::Continue;
        }
        let Some((slot, stack, kind)) = ammo(&*host, uuid) else {
            return Flow::Continue;
        };
        let creative = player.game_mode == util::CREATIVE;
        if !creative && !take_one(host, uuid, slot, &stack) {
            return Flow::Continue;
        }
        if two && !off_hand {
            lock(&SWAP).insert(uuid);
        } else {
            lock(&SWAP).remove(&uuid);
        }

        let dimension = host.dimension();
        let look = view_vector(player.yaw, player.pitch);
        let eye = [player.position[0], player.position[1] + f64::from(player.eye_height), player.position[2]];
        let ahead = held_item::barrel(player.yaw, player.pitch, off_hand, held_item::CANNON_BARREL);
        let barrel = [0, 1, 2].map(|i| eye[i] + ahead[i]);
        let correction = held_item::barrel(player.yaw, player.pitch, off_hand, rules::CORRECTION);
        let motion = potato_projectile::launch(look, correction, rules::muzzle_speed(kind));
        let (base_roll, jitter, pitch_roll) = match host.level_random(dimension) {
            Some(random) => (random.next_float(), (0..kind.split.max(1)).map(|_| random.next_float()).collect::<Vec<_>>(), random.next_float()),
            None => (0.0, vec![0.5; kind.split.max(1) as usize], 0.5),
        };
        let angles = rules::spray_angles(kind.split, base_roll, &jitter);
        let recovery = potato_projectile::recovery_chance(level_of(event.stack, RECOVERY));
        for i in 0..kind.split.max(1) as usize {
            let mut motion = motion;
            if let Some(angle) = angles.get(i) {
                let offset = perpendicular(look, *angle);
                for k in 0..3 {
                    motion[k] += offset[k] * rules::SPRAY_RADIUS;
                }
            }
            // Only the first of a spray can be picked up again.
            projectile::fire(host, &stack, kind, player.entity_id as u32, barrel, motion, if i == 0 { recovery } else { 0.0 });
        }
        util::create_sound(host, "fwoomp", barrel, 1.0, kind.sound_pitch + (pitch_roll - 0.5) / 4.0);
        projectile::muzzle(host, dimension, barrel, look, &stack.item);
        held_tools::shot(host, uuid, held_item::Tool::PotatoCannon, off_hand, barrel, None);
        lock(&READY).insert(uuid, now + i64::from(rules::cooldown(kind, two)));
        diving::use_tool(uuid, rules::POTATO_CANNON, hand(off_hand), rules::backtank_cost(tank::AIR_IN_BACKTANK));
        Flow::Cancel
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        let now = util::game_time(&*host);
        lock(&READY).retain(|_, ready| *ready > now - 200);
    }

    /// `PotatoCannonItem.appendHoverText`: what the next shot does.
    fn tooltip(&self, host: &dyn Host, event: &mut TooltipEvent<'_>) {
        if !is_cannon(event.stack) {
            return;
        }
        let Some((stack, kind)) = own_ammo(host) else { return };
        let lang = goggles::lang(host);
        event.lines.push((Text::literal(String::new()), u32::MAX));
        // `ChatFormatting.GRAY`, `DARK_GREEN`.
        event.lines.push((Text::literal(format!("{}:", lang.item_name(&stack.item))), 0xFFAA_AAAA));
        let (power, punch) = (level_of(event.stack, POWER), level_of(event.stack, PUNCH));
        for (key, value) in rules::ammo_lines(kind, power, punch) {
            // The number stands out where the enchantments raise it (`GREEN` in a `DARK_GREEN` line).
            let raised = (key == rules::ATTACK_DAMAGE && power > 0) || (key == rules::KNOCKBACK && punch > 0);
            let line = format!(" {}", lang.tr(key, &[MARK.to_owned()]));
            let (before, after) = line.split_once(MARK).unwrap_or((&line, ""));
            let text = Text::colored(before, 0x00_AA00)
                .append(Text::colored(value, if raised { 0x55_FF55 } else { 0x00_AA00 }))
                .append(Text::colored(after, 0x00_AA00));
            event.lines.push((text, u32::MAX));
        }
    }

    /// `PotatoCannonItem.getBarWidth`: a worn tank's air instead of the wear.
    fn item_bar(&self, host: &dyn Host, event: &mut ItemBarEvent<'_>) {
        if is_cannon(event.stack)
            && let Some(bar) = diving::tank_bar(host)
        {
            *event.bar = Some(bar);
        }
    }
}

/// `ammoStack.shrink(1)`.
fn take_one(host: &mut dyn Host, uuid: u128, slot: u32, stack: &ItemStack) -> bool {
    let left = ItemStack { count: stack.count - 1, ..stack.clone() };
    let left = (left.count > 0).then_some(left);
    host.set_inventory_slot_typed(uuid, crate::compat::NativeInventoryKind::Player, slot as usize, Some(stack), left).is_ok()
}
