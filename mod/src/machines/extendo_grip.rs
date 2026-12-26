//! The Extendo Grip (`ExtendoGripItem`): held in a hand it adds 3 blocks to the player's reach, 5 with one in each hand; attacks
//! with it knock back 2 more; each block broken, block placed or hit given wears it, unless a worn Backtank pays for the use. The
//! numbers are `create_kinetics::rules::extendo_grip`; how it looks is `held_tools.rs`.
//!
//! Known differences from Create, for the README:
//! - Entities are in reach as far as Create lets a click on nothing find them, through the player's own
//!   `entity_interaction_range`; so one that stands before a block is reached too, where Create takes the block.

use std::collections::BTreeSet;
use std::sync::Mutex;

use create_kinetics::rules::advancements::{EXTENDO_GRIP as EXTENDO_GRIP_AWARD, EXTENDO_GRIP_DUAL};
use create_kinetics::rules::backtank as tank;
use create_kinetics::rules::extendo_grip as rules;
use super::advancements;
use crate::compat::{
    DestroyBlockEvent, EquipmentSlot, Flow, Hooks, Host, ItemBarEvent, ItemStack, LivingIncomingDamageV3Event,
    LivingKnockbackEvent, PlayerTickEvent,
};

use super::diving;
use crate::util;

struct Extendo;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Extendo)
}

/// Entity ids of the players holding a grip.
static HOLDING: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
/// Players who hit something since their last tick, once for each hit.
static HITS: Mutex<Vec<u128>> = Mutex::new(Vec::new());

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn is_grip(stack: &ItemStack) -> bool {
    &*stack.item == rules::EXTENDO_GRIP
}

fn holds(host: &dyn Host, uuid: u128, slot: EquipmentSlot) -> bool {
    host.player_equipment(uuid, slot).is_some_and(|stack| is_grip(&stack))
}

/// `findAndDamageExtendoGrip`: a use of the grip in the player's main hand, else of the one in the other.
fn use_up(host: &dyn Host, uuid: u128) {
    let Some(slot) = [EquipmentSlot::MainHand, EquipmentSlot::OffHand].into_iter().find(|slot| holds(host, uuid, *slot)) else {
        return;
    };
    if let Some(cost) = rules::backtank_cost(tank::AIR_IN_BACKTANK, rules::MAX_ACTIONS) {
        diving::use_tool(uuid, rules::EXTENDO_GRIP, slot, cost);
    }
}

/// `consumeDurabilityOnPlace` (`BlockEvent.EntityPlaceEvent`, any mod's block or the game's).
pub(crate) fn placed(host: &mut dyn mod_api::ServerHost, event: &mod_api::EntityPlaceEvent) {
    let player = event.placer.and_then(|placer| host.living(placer)).and_then(|living| living.player(&*host));
    if let Some(uuid) = player.map(|player| player.uuid()) {
        use_up(&crate::compat::Adapter::Server(host), uuid);
    }
}

/// Puts the grips' modifiers on the player, or takes them off.
fn set_reach(host: &mut dyn Host, uuid: u128, grips: u8, creative: bool) {
    let server = host.new_server();
    let Some(living) = server.player(uuid).and_then(|player| server.living(player.entity())) else { return };
    for reach in rules::reach(grips, creative) {
        let Some(on) = living.attribute_modifiers(&*server, reach.attribute) else { continue };
        let now = on.iter().find(|modifier| modifier.id.to_string() == reach.id).map(|modifier| modifier.amount);
        if now == reach.adds {
            continue;
        }
        let Ok(id) = mod_api::Identifier::parse(reach.id) else { continue };
        match reach.adds {
            Some(adds) => {
                let modifier = mod_api::AttributeModifier::new(id, adds, mod_api::AttributeOperation::AddValue);
                living.replace_attribute_modifier(server, reach.attribute, modifier, mod_api::ModifierLifetime::Transient);
            }
            None => {
                living.remove_attribute_modifier(server, reach.attribute, &id);
            }
        }
    }
    if living.attribute_base(&*server, rules::BLOCK_REACH).is_some_and(rules::left_behind) {
        living.set_attribute_base(server, rules::BLOCK_REACH, rules::BASE_REACH);
    }
}

impl Hooks for Extendo {
    /// `holdingExtendoGripIncreasesRange`.
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let Some(player) = host.acting_player() else {
            return;
        };
        let uuid = player.uuid;
        let grips = rules::grips(holds(&*host, uuid, EquipmentSlot::MainHand), holds(&*host, uuid, EquipmentSlot::OffHand));
        {
            let mut holding = lock(&HOLDING);
            if grips > 0 {
                holding.insert(player.entity_id as u32);
            } else {
                holding.remove(&(player.entity_id as u32));
            }
        }
        match grips {
            0 => {}
            1 => advancements::award_player(host, uuid, EXTENDO_GRIP_AWARD),
            _ => advancements::award_player(host, uuid, EXTENDO_GRIP_DUAL),
        }
        set_reach(host, uuid, grips, player.game_mode == util::CREATIVE);
        let hits = {
            let mut hits = lock(&HITS);
            let all = hits.len();
            hits.retain(|who| *who != uuid);
            all - hits.len()
        };
        for _ in 0..hits {
            use_up(&*host, uuid);
        }
    }

    /// `consumeDurabilityOnBlockBreak`.
    fn destroy_block(&self, host: &mut dyn Host, _: &mut DestroyBlockEvent) -> Flow {
        if let Some(player) = host.acting_player() {
            use_up(&*host, player.uuid);
        }
        Flow::Continue
    }

    /// `bufferLivingAttackEvent`: a hit by a player with a grip wears it, at their next tick.
    fn living_incoming_damage_v3(&self, event: &mut LivingIncomingDamageV3Event<'_>) -> Flow {
        if let Some(uuid) = event.attacker_uuid
            && event.attacker.is_some_and(|id| lock(&HOLDING).contains(&id))
        {
            lock(&HITS).push(uuid);
        }
        Flow::Continue
    }

    /// `attacksByExtendoGripHaveMoreKnockback`.
    fn living_knockback(&self, event: &mut LivingKnockbackEvent<'_>) -> Flow {
        if event.direct > 0 && lock(&HOLDING).contains(&(event.direct as u32)) {
            event.strength += rules::EXTRA_KNOCKBACK;
        }
        Flow::Continue
    }

    /// `ExtendoGripItem.getBarWidth`: a worn tank's air instead of the wear.
    fn item_bar(&self, host: &dyn Host, event: &mut ItemBarEvent<'_>) {
        if is_grip(event.stack)
            && let Some(bar) = diving::tank_bar(host)
        {
            *event.bar = Some(bar);
        }
    }
}
