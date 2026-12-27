//! The Item Hatch (`create:item_hatch`) (`ItemHatchBlock`, `ItemHatchBlockEntity`, `ItemHatchHandler`, `AllShapes.ITEM_HATCH`): a hatch
//! in a wall that puts what a player hands it into the inventory behind it. The decision is `rules::item_hatch::offers`; this
//! reads the player and moves the items.
//!
//! How it works here:
//! - Right-click it with an item: the whole stack goes into the inventory it faces, as much as fits. Right-click it sneaking
//!   (a wrench aside): everything in the main inventory outside the hotbar goes in. Shulker boxes stay with the player; packages go in.
//! - The hatch opens for ten ticks (`level.scheduleTick(pos, this, 10)`) and the chat line says what was deposited.
//! - It can't be placed on the top or bottom of a block, and faces the block it was put against.
//!
//! - The filter slot under the lid (a value box, `machines/value_box.rs`) lets only what passes it in.
//!
//! Known differences from Create:
//! - The Wrench only picks it up.

use create_kinetics::Pos;
use create_kinetics::rules::item_hatch as rules;
use create_kinetics::rules::toolbox::fits_inside_containers;
use crate::compat::{
    BlockEntityEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockStateId, Compound, Flow, Hooks, Host, ItemStack, LevelHost,
    NativeInventoryKind, RightClickBlockEvent, StateForPlacementEvent, Tag, Text, UseItemOnEvent,
};

use super::chute_inv::{self as inv, Filter};
use super::package as items;
use crate::util;

pub const ID: &str = "create:item_hatch";
/// The game time the hatch opened at (this port's own: Create schedules a block tick).
const OPENED_AT: &str = "OpenedAt";

struct Hatches;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Hatches)
}

/// Takes `count` of `stack` out of the player's slot `slot`.
fn take(host: &mut dyn Host, uuid: u128, slot: usize, stack: &ItemStack, count: u32) {
    let rest = (stack.count > count).then(|| ItemStack { count: stack.count - count, ..stack.clone() });
    let _ = host.set_inventory_slot_typed(uuid, NativeInventoryKind::Player, slot, Some(stack), rest);
}

/// `ItemHatchBlock.useItemOn`, on the server.
fn deposit(host: &mut dyn Host, pos: Pos, uuid: u128, sneaking: bool) -> Flow {
    let Some(facing) = util::facing(&*host, pos, "facing") else {
        return Flow::Continue;
    };
    let target = util::add(pos, facing.normal());
    // `ItemInteractionResult.FAIL`: no inventory behind it.
    if !inv::is_inventory(host, target) {
        return Flow::Cancel;
    }
    let filter = host.mod_block_entity(pos).map(|entity| inv::filter_of(&entity.nbt)).unwrap_or(Filter { item: None, amount: Default::default() });
    let stacks = host.player_stacks(uuid).unwrap_or_default();
    // `inventory.selected`: the hotbar slot that holds what the hand holds.
    let selected = host
        .held_stack(uuid)
        .and_then(|hand| stacks.iter().take(rules::HOTBAR_SLOTS).position(|slot| slot.as_ref() == Some(&hand)))
        .unwrap_or(usize::MAX);
    let fits = |stack: &ItemStack| fits_inside_containers(&stack.item) || items::is_package(stack);
    let offered = rules::offers(&stacks, selected, sneaking, &fits, &|stack| filter.test(&*host, stack));
    let mut inserted_any = false;
    for slot in offered {
        let Some(Some(stack)) = stacks.get(slot) else { continue };
        let rest = inv::insert(host, target, facing.opposite(), stack, false).map_or(stack.count, |rest| rest.count.min(stack.count));
        if rest < stack.count {
            inserted_any = true;
            take(host, uuid, slot, stack, stack.count - rest);
        }
    }
    if !inserted_any {
        return Flow::Cancel;
    }
    let now = util::game_time(&*host);
    util::create_sound_at(host, "item_hatch", pos, 1.0, 1.0);
    host.set_block_property(pos, "open", "true");
    host.change_mod_block_entity(pos, &mut |entity| {
        util::put(&mut entity.nbt, OPENED_AT, Tag::Long(now));
    });
    let (key, english) = rules::message(sneaking);
    host.action_bar(uuid, Text::translate_with_fallback(key.to_owned(), english.to_owned(), vec![]));
    Flow::Cancel
}

impl Hooks for Hatches {
    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        (event.block == ID).then(|| {
            let mut nbt = Compound::new();
            inv::write_filter(&mut nbt, &Filter { item: None, amount: Default::default() });
            (ID.to_owned(), nbt)
        })
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == ID {
            event.ticks = true;
        }
    }

    /// `ItemHatchBlock.getStateForPlacement`: not on the top or bottom of a block; it faces the block it is put against.
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockStateId>> {
        let context = event.context;
        if &*context.item != ID {
            return None;
        }
        let clicked = util::dir(context.face);
        let Some(facing) = rules::placement_facing(clicked) else {
            return Some(None);
        };
        let state = level.state_with_property(event.state, "facing", facing.name())?;
        Some(level.state_with_property(state, "open", "false"))
    }

    /// `ItemHatchBlock.tick`: after ten ticks the hatch closes.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != ID {
            return;
        }
        let pos = event.pos;
        if host.block_property(pos, "open").as_deref() != Some("true") {
            return;
        }
        let now = util::game_time(&*host);
        if now - util::long(&event.entity.nbt, OPENED_AT) >= rules::CLOSE_DELAY {
            host.set_block_property(pos, "open", "false");
        }
    }

    /// `ItemHatchHandler.useOnItemHatchIgnoresSneak`: the hatch hears a sneaking player's click whatever they hold, before the item
    /// is used, and an empty hand's.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        if host.block(pos) != ID {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        // `ItemInteractionResult.SUCCESS`: a Deployer's click is taken and does nothing.
        if player.fake {
            return Flow::Cancel;
        }
        let held = host.held_stack(player.uuid);
        let wrench = held.as_ref().is_some_and(|stack| &*stack.item == util::WRENCH);
        if player.game_mode == util::SPECTATOR || wrench || (held.is_some() && !player.sneaking) {
            return Flow::Continue;
        }
        if !util::first_click(&*host, player.uuid, pos) {
            return Flow::Cancel;
        }
        deposit(host, pos, player.uuid, player.sneaking)
    }

    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let pos = event.pos;
        if host.block(pos) != ID {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        if player.sneaking && &*event.stack.item == util::WRENCH {
            return util::wrench(host, pos, |_| {});
        }
        if !util::first_click(&*host, player.uuid, pos) {
            return Flow::Cancel;
        }
        deposit(host, pos, player.uuid, player.sneaking)
    }
}
