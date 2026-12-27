//! A Deployer feeding the player in front of it (`DeployerHandler.activateInner`: `FOOD` and
//! `create:deployable_drink` on a `Player`, `ItemStack.finishUsingItem` for them): the item's effects, its food, its sound
//! and the bowl, bottle or bucket it leaves. What each item gives is `rules::player_foods`.
//!
//! Known differences from Create:
//! - A suspicious stew's own effects and a potion's custom ones aren't given (a vanilla potion's are).
//! - The `consume_item` criterion isn't triggered.

use create_kinetics::rules::deployer as rules;
use create_kinetics::rules::open_pipe::effects_of;
use create_kinetics::rules::potion_fluid::POTION_CONTENTS;

use super::deployer_use::Items;
use crate::compat::events::stack_new;
use crate::compat::{Hooks, Host, ItemStack, Tag};
use crate::util;

/// `SoundSource.PLAYERS` and `NEUTRAL`.
const NEUTRAL: usize = 6;
const PLAYERS: usize = 7;

/// A module of shared code: no hooks of its own.
struct Shared;

impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// What came of offering the held item to the entity `id`.
pub(super) struct Fed {
    /// The item, for its crumbs.
    pub eaten: ItemStack,
    /// What it left while the hand still holds more of it.
    pub left: Option<ItemStack>,
}

/// Feeds the player `id` one of the hand's stack; `None` when they aren't a player, can't eat, or it isn't food or drink.
pub(super) fn feed(host: &mut dyn Host, items: &mut Items, id: u32) -> Option<Fed> {
    let held = items.first().cloned().flatten()?;
    let entity = host.entity(id)?;
    if host.entity_kind(entity)? != "minecraft:player" {
        return None;
    }
    let at = host.entity_position(entity)?;
    let (food, creative) = {
        let reads = host.new_host();
        let player = reads.player(entity.known_uuid(reads)?)?;
        let food = rules::feeds(&held.item, |always| player.can_eat(reads, always).unwrap_or(false))?;
        (food, player.is_creative(reads).unwrap_or(false))
    };

    // `ConsumableListener.onConsume`: the potion's effects, then the item's own (a golden apple's, milk's).
    let potion = match held.data().and_then(|data| data.other(POTION_CONTENTS)) {
        Some(Tag::String(potion)) => Some(potion.to_string_lossy()),
        Some(Tag::Compound(contents)) => match contents.get(&"potion".into()) {
            Some(Tag::String(potion)) => Some(potion.to_string_lossy()),
            _ => None,
        },
        _ => None,
    };
    if let Some(potion) = potion {
        let dimension = host.dimension();
        for effect in effects_of(&potion) {
            super::open_pipe::give(host, dimension, id, &effect);
        }
    }
    if let (Some(living), Some(stack)) = (host.living(entity), stack_new(host.new_host(), &held)) {
        let mut index = 0;
        while let Ok(Some(_)) = living.apply_consume_effect(host.new_server(), &stack, index) {
            index += 1;
        }
    }

    let random = util::random_unit;
    host.play_sound(food.sound, at, NEUTRAL, 1.0, 1.0 + (random() - random()) * 0.4);
    if food.nutrition > 0 {
        let server = host.new_server();
        if let Some(player) = entity.known_uuid(&*server).and_then(|uuid| server.player(uuid))
            && let Some(before) = player.food(&*server)
        {
            let (level, saturation) = rules::eaten(food, before.level, before.saturation);
            player.set_food_level(server, level);
            player.set_saturation(server, saturation);
        }
        host.play_sound("minecraft:entity.player.burp", at, PLAYERS, 0.5, 0.9 + random() * 0.1);
    }

    // `ItemStack.consume(1, player)` and `UseRemainder`: a player in creative eats for nothing.
    let mut left = None;
    if !creative {
        let remainder = food.leaves.map(|item| ItemStack::new(item, 1));
        if held.count > 1 {
            let mut rest = held.clone();
            rest.count -= 1;
            items[0] = Some(rest);
            left = remainder;
        } else {
            items[0] = remainder;
        }
    }
    Some(Fed { eaten: held, left })
}
