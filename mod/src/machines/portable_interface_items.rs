//! How hoppers and other mods reach a structure through a stationary Portable Storage Interface: its `ITEMS` capability
//! (`PortableItemInterfaceBlockEntity.registerCapabilities`, `InterfaceItemHandler`). Create's own funnels and chutes go
//! through `portable_interface.rs` directly.
//!
//! - A hopper tries a move and undoes it when it comes to nothing. The controller's saved structure is put back with the
//!   transaction, but nothing tells the engine's cached copy: until the tick is over that copy isn't used
//!   (`contraption::doubt`).
//! - For the same reason the link learns of a transfer at the end of the tick, and only if the structure's items did
//!   change ([`MOVED`]): a full hopper asking again and again doesn't hold the structure. A Creative Crate never changes, so
//!   what goes through one counts as it is.
//! - A hopper asks slot by slot, so what the structure holds is read once and kept while nothing is written ([`Shown`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::portable_interface::{self as rules, Inventory};
use mod_api::{BlockSide, ItemResource, ResourceHandler, ServerHost, Transaction};

use crate::compat::events::{stack_new, stack_old};
use crate::compat::{Adapter, Hooks, Host, ItemStack, LevelTickPostEvent};
use crate::util;

use super::portable_interface_storage::{self as storage, Items};
use super::{contraption, portable_interface as interface, trains};

struct Shared;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// What the interfaces that something was moved through this tick reached before that; none where a Creative Crate gave or
/// swallowed it.
type Moved = BTreeMap<(&'static str, Pos), Option<Inventory>>;
static MOVED: Mutex<Moved> = Mutex::new(BTreeMap::new());

fn moved() -> MutexGuard<'static, Moved> {
    MOVED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The structure's items as read at `tick`, after `writes` writes to any structure; none with no structure linked.
struct Shown {
    tick: i64,
    writes: u64,
    items: Option<Items>,
}

/// `InterfaceItemHandler`: the linked structure's inventories as one, the same from every side.
pub(crate) struct InterfaceItems {
    at: BlockSide,
    shown: RefCell<Option<Shown>>,
}

impl InterfaceItems {
    pub fn new(at: BlockSide) -> Self {
        Self { at, shown: RefCell::new(None) }
    }

    /// The links are kept by the level being ticked, which is the one a hopper asks in.
    fn is_here(&self, host: &dyn mod_api::Host) -> bool {
        host.level(host.dimension()) == Some(self.at.level)
    }

    fn read<R>(&self, host: &dyn mod_api::Host, read: impl FnOnce(&Items) -> Option<R>) -> Option<R> {
        let adapter = Adapter::Base(host);
        let (tick, writes) = (util::game_time(&adapter), storage::writes());
        let mut shown = self.shown.borrow_mut();
        if !shown.as_ref().is_some_and(|shown| shown.tick == tick && shown.writes == writes) {
            let linked = self.is_here(host).then(|| interface::connected(&adapter, self.at.pos)).flatten();
            let items = linked.map(|(_, moving)| storage::items_of(&adapter, &moving));
            *shown = Some(Shown { tick, writes, items });
        }
        read(shown.as_ref()?.items.as_ref()?)
    }

    fn slot(&self, host: &dyn mod_api::Host, index: usize) -> Option<mod_api::ItemStack> {
        self.read(host, |items| stack_new(host, &items.to_stack(items.inventory.slots.get(index)?.stack.as_ref()?)?))
    }

    /// Runs `change` on the structure's items and saves them: how many moved.
    fn change(&self, host: &mut dyn ServerHost, change: impl FnOnce(&dyn Host, &mut Items) -> i32) -> u32 {
        if !self.is_here(&*host) {
            return 0;
        }
        let mut adapter = Adapter::Server(host);
        let Some((controller, mut moving)) = interface::connected(&adapter, self.at.pos) else { return 0 };
        let mut items = storage::items_of(&adapter, &moving);
        let before = items.inventory.clone();
        let count = u32::try_from(change(&adapter, &mut items)).unwrap_or(0);
        if count == 0 {
            return 0;
        }
        if items.inventory == before {
            moved().insert((adapter.dimension(), self.at.pos), None);
            return count;
        }
        storage::apply_items(&mut moving, &items);
        if !storage::save_in_doubt(&mut adapter, controller, &moving) {
            return 0;
        }
        moved().entry((adapter.dimension(), self.at.pos)).or_insert(Some(before));
        count
    }
}

/// `resource` as `count` of the old API's stack.
fn stack_of(host: &dyn mod_api::Host, resource: &ItemResource, count: u32) -> Option<ItemStack> {
    let mut stack = stack_old(host, &resource.to_stack(1)?)?;
    stack.count = count;
    Some(stack)
}

impl ResourceHandler<ItemResource> for InterfaceItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.read(&*host, |items| Some(items.inventory.slots.len())).unwrap_or(0)
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.slot(&*host, index).map(|stack| ItemResource::of(&stack))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.slot(&*host, index).map_or(0, |stack| stack.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, _index: usize, resource: &ItemResource) -> u32 {
        host.max_stack_size(resource.item()).unwrap_or(64).min(rules::SLOT_LIMIT as u32)
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        let Some(stack) = stack_of(&*host, resource, 1) else { return false };
        let max = host.max_stack_size(resource.item()).unwrap_or(64) as i32;
        let offered = rules::Stack { key: storage::key_of(&stack), count: 1, max };
        self.read(&*host, |items| Some(items.inventory.may_hold(index, &offered))).unwrap_or(false)
    }

    fn insert(&self, host: &mut dyn ServerHost, _tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        let Some(stack) = stack_of(&*host, resource, amount) else { return 0 };
        self.change(host, |host, items| {
            let offered = items.from_stack(host, &stack);
            offered.count - items.inventory.insert_at(index, &offered)
        })
    }

    /// What a hopper does: every slot in turn, with the structure read and written once.
    fn insert_any(&self, host: &mut dyn ServerHost, _tx: &Transaction, resource: &ItemResource, amount: u32) -> u32 {
        let Some(stack) = stack_of(&*host, resource, amount) else { return 0 };
        self.change(host, |host, items| {
            let offered = items.from_stack(host, &stack);
            offered.count - items.inventory.insert_in_order(&offered)
        })
    }

    fn extract(&self, host: &mut dyn ServerHost, _tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if amount == 0 || !self.slot(&*host, index).is_some_and(|held| resource.matches(&held)) {
            return 0;
        }
        let amount = i32::try_from(amount).unwrap_or(i32::MAX);
        self.change(host, |_, items| items.inventory.extract(index, amount, false).map_or(0, |taken| taken.count))
    }
}

impl Hooks for Shared {
    /// The hoppers are done: what they left is what holds, and the links that carried something wait again
    /// (`onContentTransferred`).
    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        let dimension = host.dimension();
        contraption::settle_doubts(dimension);
        let carried: Vec<(Pos, Option<Inventory>)> = {
            let mut moved = moved();
            let mine: Vec<_> = moved.keys().filter(|(of, _)| *of == dimension).copied().collect();
            mine.into_iter().filter_map(|key| Some((key.1, moved.remove(&key)?))).collect()
        };
        for (pos, before) in carried {
            let Some((controller, moving)) = interface::connected(&*host, pos) else { continue };
            if before.is_none_or(|before| storage::items_of(&*host, &moving).inventory != before) {
                let anchor = trains::anchor_of(dimension, controller);
                if let Some(anchor) = anchor {
                    trains::keep_structure(dimension, anchor, &moving);
                }
                if !storage::shown(&moving).is_empty() {
                    host.block_entity_sync(anchor.unwrap_or(controller));
                }
                interface::transferred(host, pos);
            }
        }
    }
}
