//! The Creative Crate (`CreativeCrateBlock`, `CreativeCrateBlockEntity`, `BottomlessItemHandler`,
//! `WrenchableDirectionalBlock`): an endless supply of the item set in its filter. Anything
//! taking from it (a hopper, a chute, a funnel) gets full stacks without end, and anything put in
//! is voided. The rules are `create_kinetics::rules::creative_crate`; this is the glue.
//!
//! Horizon moves items only between real slots, so the crate keeps two (`rules::SLOTS`): the
//! first holds a full stack of the filter item and is topped up every tick, and the second takes
//! anything and is emptied every tick (a hopper pushing an item at it sees it vanish).
//!
//! Known differences from Create:
//! - The crate's contents are real slots, so a comparator beside it reads them as it reads any
//!   container (Create's crate gives no signal), a hopper takes from the top slot as one item
//!   at a time like any other, and a crate broken by anything but a player (an explosion)
//!   drops a stack of its item. A player breaking it empties it first.
//! - No tooltip text, and no advancement.

use create_kinetics::rules::chute::Amount;
use create_kinetics::rules::creative_crate as rules;
use create_kinetics::{Dir, looking};
use crate::compat::{
    BlockEntityContainerEvent, BlockEntityEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockStateId, Compound, DestroyBlockEvent, Flow, Hooks, Host,
    ItemStack, LevelHost, ModContainer, StateForPlacementEvent, UseItemOnEvent,
};

use super::chute_inv::{self as inv, Filter};
use crate::util;

pub const ID: &str = "create:creative_crate";

struct Crates;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Crates)
}

/// Both slots reachable from every side; hoppers put only into the void slot and take only from
/// the supply (`BottomlessItemHandler.insertItem` and `extractItem`).
fn container() -> ModContainer {
    let both: Vec<usize> = (0..rules::SLOTS).collect();
    ModContainer {
        slots: rules::SLOTS,
        faces: [(); 6].map(|()| both.clone()),
        inputs: vec![rules::VOID],
        outputs: vec![rules::SUPPLY],
        menu: None,
    }
}

/// The two slots the crate should hold now: a full stack of the filter item, and nothing.
fn wanted(host: &dyn Host, filter: &Filter) -> Vec<Option<ItemStack>> {
    let supply = filter.item.as_ref().and_then(|item| {
        let max = host.max_stack_size(&item.item).unwrap_or(64);
        let count = rules::shown(rules::SUPPLY, true, max)?;
        let mut stack = item.clone();
        stack.count = count;
        Some(stack)
    });
    vec![supply, None]
}

fn new_entity() -> Compound {
    let mut nbt = Compound::new();
    inv::write_filter(&mut nbt, &Filter { item: None, amount: Amount::default() });
    nbt
}

impl Hooks for Crates {
    fn block_entity(
        &self,
        _: &mut dyn Host,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<(String, Compound)> {
        (event.block == ID).then(|| (ID.to_owned(), new_entity()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == ID {
            event.ticks = true;
        }
    }

    fn block_entity_container(
        &self,
        _: &dyn Host,
        event: &mut BlockEntityContainerEvent<'_>,
    ) -> Option<ModContainer> {
        (event.block == ID).then(container)
    }

    /// The filter slot (`machines/value_box.rs`) sets the item; its keys go to clients through `value_box::decorate`.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        (event.entity.id == ID).then(Compound::new)
    }

    /// Keeps the supply a full stack and the void slot empty.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != ID {
            return;
        }
        let filter = inv::filter_of(&event.entity.nbt);
        let mut items = wanted(&*host, &filter);
        let mut have = event.entity.items.clone();
        have.resize(rules::SLOTS, None);
        if have != items {
            std::mem::swap(&mut event.entity.items, &mut items);
        }
    }

    /// `CrateBlock` is a block that can be taken by a player: its supply must not drop.
    fn destroy_block(&self, host: &mut dyn Host, event: &mut DestroyBlockEvent) -> Flow {
        let pos = event.pos;
        if host.block(pos) == ID {
            host.change_mod_block_entity(pos, &mut |e| {
                if e.items.iter().any(Option::is_some) {
                    e.items = vec![None; rules::SLOTS];
                }
            });
        }
        Flow::Continue
    }

    /// `WrenchableDirectionalBlock.getRotatedBlockState`.
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let pos = event.pos;
        if &*event.stack.item != util::WRENCH || host.block(pos) != ID {
            return Flow::Continue;
        }
        let clicked = Dir::from_normal(event.face).map(Dir::axis);
        util::wrench(host, pos, |host| {
            let (Some(facing), Some(clicked)) = (util::facing(&*host, pos, "facing"), clicked) else {
                return;
            };
            let next = rules::wrenched(facing, clicked);
            if next != facing {
                host.set_block_property(pos, "facing", next.name());
            }
        })
    }

    /// `WrenchableDirectionalBlock.getStateForPlacement`: facing the way the player looks.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        if &*context.item != ID {
            return None;
        }
        let facing = rules::placement_facing(looking(context.yaw, context.pitch));
        level.state_with_property(event.state, "facing", facing.name()).map(Some)
    }
}
