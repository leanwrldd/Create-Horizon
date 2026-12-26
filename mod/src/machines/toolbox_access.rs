//! How everything but a player reaches a Toolbox: hoppers and other mods through the `ITEMS` capability
//! (`ToolboxBlockEntity.registerCapabilities`), comparators (`ToolboxBlock.getAnalogOutputSignal`), Create's own funnels,
//! chutes, arms and packagers (`chute_inv.rs`), and the player's saved data, where the links live (`CreateToolboxData`).
//! The box itself is `toolbox.rs`, the rules are `create_kinetics::rules::toolbox`.
//!
//! - A box keeps its items in its saved data, so the handler reads and writes that; a write is kept by the transaction it
//!   is made in and undone with it.
//! - A comparator asks with no more than the level, which can't read a block entity: it gets the reading of [`SIGNALS`],
//!   brought up to date on the level's tick for every box that changed or was asked about ([`DUE`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::toolbox::{self as rules, Toolbox};
use mod_api::{BlockSide, ItemResource, LevelRef, ResourceHandler, ServerHost, Transaction};

use crate::compat::events::{stack_new, stack_old};
use crate::compat::{
    Adapter, AnalogOutputEvent, AttachmentCodec, AttachmentType, Compound, HasAnalogOutputEvent, Holder, Hooks, Host, ItemStack,
    LevelHost, LevelTickPostEvent, Tag,
};
use crate::util;

use super::diodes_signal as signal;
use super::toolbox::{self as machine, INVENTORY, Link, Palette, Seen};
use super::toolbox_screen;

struct Access;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Access)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Another world opens: nothing remembered of the last one holds.
pub(crate) fn forget() {
    lock(&SIGNALS).clear();
    lock(&DUE).clear();
    lock(&SAVED).clear();
    let mut state = machine::state();
    state.links.clear();
    state.seen.clear();
}

// --- the item handler ---------------------------------------------------------------------------------------------

/// `ToolboxInventory` as the block's item handler, the same from every side.
pub(crate) struct BoxItems {
    pub at: BlockSide,
}

/// The stack saved in slot `index` of the box, without reading the others.
fn saved_slot(nbt: &Compound, index: usize) -> Option<ItemStack> {
    let Some(Tag::Compound(inventory)) = util::get(nbt, INVENTORY) else { return None };
    let Some(Tag::List(items)) = util::get(inventory, "Items") else { return None };
    items
        .iter()
        .find(|tag| matches!(tag.get("Slot"), Some(Tag::Byte(slot)) if usize::try_from(*slot) == Ok(index)))
        .and_then(util::stack_of)
}

/// The number of `level` in the tables here.
fn index_of(host: &dyn mod_api::Host, level: LevelRef) -> u8 {
    [(1, "minecraft:the_nether"), (2, "minecraft:the_end")]
        .into_iter()
        .find(|(_, name)| host.level(name) == Some(level))
        .map_or(0, |(index, _)| index)
}

impl BoxItems {
    fn nbt(&self, host: &dyn mod_api::Host) -> Option<Compound> {
        host.block_entity(self.at.level, self.at.pos)?.data(host)
    }

    fn slot(&self, host: &dyn mod_api::Host, index: usize) -> Option<mod_api::ItemStack> {
        stack_new(host, &saved_slot(&self.nbt(host)?, index)?)
    }

    /// Runs `change` on the box and saves it: what `change` says moved, or 0 if the box can't be written.
    fn change(&self, host: &mut dyn ServerHost, change: impl FnOnce(&dyn Host, &mut Toolbox, &mut Palette) -> u32) -> u32 {
        let Some(mut nbt) = self.nbt(&*host) else { return 0 };
        let adapter = Adapter::Base(&*host);
        let (mut toolbox, mut palette) = machine::load(&adapter, &nbt);
        let moved = change(&adapter, &mut toolbox, &mut palette);
        if moved == 0 {
            return 0;
        }
        nbt.insert(INVENTORY.into(), Tag::Compound(machine::save(&toolbox, &palette)));
        let Some(entity) = host.block_entity(self.at.level, self.at.pos) else { return 0 };
        if !matches!(entity.replace_data(host, nbt), Ok(true)) {
            return 0;
        }
        lock(&DUE).insert((index_of(&*host, self.at.level), self.at.pos));
        moved
    }
}

impl ResourceHandler<ItemResource> for BoxItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        rules::SLOTS
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.slot(&*host, index).map(|stack| ItemResource::of(&stack))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.slot(&*host, index).map_or(0, |stack| stack.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, _index: usize, resource: &ItemResource) -> u32 {
        host.max_stack_size(resource.item()).unwrap_or(64).min(rules::SLOT_LIMIT)
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        let Some(stack) = resource.to_stack(1).and_then(|stack| stack_old(&*host, &stack)) else { return false };
        let Some(nbt) = self.nbt(&*host) else { return false };
        let adapter = Adapter::Base(&*host);
        machine::load(&adapter, &nbt).0.is_item_valid(index, &machine::item_of(&adapter, &stack), false)
    }

    fn insert(&self, host: &mut dyn ServerHost, _tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if amount == 0 || index >= rules::SLOTS {
            return 0;
        }
        let Some(mut stack) = resource.to_stack(1).and_then(|stack| stack_old(&*host, &stack)) else { return 0 };
        stack.count = amount;
        self.change(host, |host, toolbox, palette| {
            let offered = machine::to_rules(host, palette, &stack);
            amount - toolbox.insert_item(index, offered, false, false).map_or(0, |rest| rest.count)
        })
    }

    /// What a hopper does: the box is read and written once, not once a slot.
    fn insert_any(&self, host: &mut dyn ServerHost, _tx: &Transaction, resource: &ItemResource, amount: u32) -> u32 {
        let Some(mut stack) = resource.to_stack(1).and_then(|stack| stack_old(&*host, &stack)) else { return 0 };
        if amount == 0 {
            return 0;
        }
        stack.count = amount;
        self.change(host, |host, toolbox, palette| {
            let mut left = Some(machine::to_rules(host, palette, &stack));
            for index in 0..rules::SLOTS {
                let Some(offered) = left.take() else { break };
                left = toolbox.insert_item(index, offered, false, false);
            }
            amount - left.map_or(0, |rest| rest.count)
        })
    }

    fn extract(&self, host: &mut dyn ServerHost, _tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if amount == 0 || !self.slot(&*host, index).is_some_and(|held| resource.matches(&held)) {
            return 0;
        }
        self.change(host, |_, toolbox, _| toolbox.extract_item(index, amount, false).map_or(0, |taken| taken.count))
    }
}

// --- what Create's own machines ask -------------------------------------------------------------------------------

/// `ItemHandlerHelper.insertItemStacked` into the box at `pos`: what is left of `stack`. A simulation changes nothing.
pub(super) fn insert(host: &mut dyn Host, pos: Pos, stack: &ItemStack, simulate: bool) -> ItemStack {
    let mut rest = stack.clone();
    let Some((mut toolbox, mut palette)) = machine::read_box(&*host, pos) else { return rest };
    let offered = machine::to_rules(&*host, &mut palette, stack);
    let left = toolbox.insert_stacked(offered, false).map_or(0, |rest| rest.count);
    if left != stack.count && (simulate || machine::write_box(host, pos, &toolbox, &palette)) {
        rest.count = left;
    }
    rest
}

/// Whether all of `items` would go into the box at `pos` together.
pub(super) fn fits(host: &dyn Host, pos: Pos, items: &[ItemStack]) -> bool {
    let Some((mut toolbox, mut palette)) = machine::read_box(host, pos) else { return false };
    items.iter().all(|stack| {
        let offered = machine::to_rules(host, &mut palette, stack);
        toolbox.insert_stacked(offered, false).is_none_or(|rest| rest.count == 0)
    })
}

// --- comparators --------------------------------------------------------------------------------------------------

type Place = (u8, Pos);

/// What each box that a comparator asked about reads.
static SIGNALS: Mutex<BTreeMap<Place, u8>> = Mutex::new(BTreeMap::new());
/// The boxes to look at again on their level's next tick.
static DUE: Mutex<BTreeSet<Place>> = Mutex::new(BTreeSet::new());

/// The box at `pos` changed, came or went.
pub(super) fn changed(host: &dyn Host, pos: Pos) {
    lock(&DUE).insert((signal::host_level(host), pos));
}

fn settle_signals(host: &mut dyn Host) {
    let level = signal::host_level(&*host);
    let due: Vec<Pos> = {
        let mut due = lock(&DUE);
        let mine: Vec<Place> = due.iter().filter(|(of, _)| *of == level).copied().collect();
        for place in &mine {
            due.remove(place);
        }
        mine.into_iter().map(|(_, pos)| pos).collect()
    };
    let dimension = host.dimension();
    for pos in due {
        let reads = rules::is_toolbox(&host.block(pos))
            .then(|| machine::read_box(&*host, pos))
            .flatten()
            .map(|(toolbox, _)| toolbox.redstone());
        let before = match reads {
            Some(reads) => lock(&SIGNALS).insert((level, pos), reads),
            None => lock(&SIGNALS).remove(&(level, pos)),
        };
        if reads.is_none() {
            continue;
        }
        if before.unwrap_or(0) != reads.unwrap_or(0) {
            host.update_output_neighbors(dimension, pos);
        }
        // Whoever looks into the box sees what a hopper or a funnel did.
        toolbox_screen::refresh(host, pos);
    }
}

// --- the links in the player's data -------------------------------------------------------------------------------

/// `CreateToolboxData`: by hotbar slot, the box and the compartment. It goes with the player's death, as Create's does.
static LINKS: AttachmentType<Compound> = AttachmentType {
    namespace: "create",
    name: "toolbox_links",
    default: Compound::new,
    codec: Some(AttachmentCodec { encode: |data| Ok(data.clone()), decode: |data| Ok(data.clone()) }),
    copy_on_death: false,
    sync: false,
};

/// Each player's entity and what their data says, as last read or written.
static SAVED: LazyLock<Mutex<BTreeMap<u128, (i32, Compound)>>> = LazyLock::new(Mutex::default);

fn encode_links(links: &BTreeMap<usize, Link>) -> Compound {
    links
        .iter()
        .map(|(hotbar, link)| {
            let mut data = Compound::new();
            data.insert("Dimension".into(), Tag::String(link.dimension.into()));
            data.insert("Pos".into(), Tag::IntArray(link.pos.to_vec()));
            data.insert("Slot".into(), Tag::Int(link.compartment as i32));
            (hotbar.to_string().as_str().into(), Tag::Compound(data))
        })
        .collect()
}

/// The name of a dimension for as long as the game runs.
fn dimension_name(name: &str) -> &'static str {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = lock(&NAMES);
    if let Some(known) = names.get(name) {
        return known;
    }
    let kept: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.insert(kept);
    kept
}

fn decode_links(data: &Compound) -> BTreeMap<usize, Link> {
    (0..rules::HOTBAR)
        .filter_map(|hotbar| {
            let Some(Tag::Compound(link)) = util::get(data, &hotbar.to_string()) else { return None };
            let Some(Tag::IntArray(pos)) = util::get(link, "Pos") else { return None };
            let Some(Tag::String(dimension)) = util::get(link, "Dimension") else { return None };
            let compartment = usize::try_from(util::int(link, "Slot")).ok().filter(|slot| *slot < rules::COMPARTMENTS)?;
            let pos = <[i32; 3]>::try_from(pos.as_slice()).ok()?;
            Some((hotbar, Link { dimension: dimension_name(&dimension.to_string_lossy()), pos, compartment }))
        })
        .collect()
}

/// Reads the links of a player who just came, and saves those of the others when they change.
fn keep_links(host: &mut dyn Host) {
    let dimension = host.dimension();
    let tick = util::game_time(&*host);
    for player in host.server_players() {
        if player.dimension != dimension {
            continue;
        }
        // The player's own data: what is set on them as an entity isn't saved with them.
        let holder = Holder::Player(player.uuid);
        let known = lock(&SAVED).get(&player.uuid).cloned();
        match known {
            Some((id, saved)) if id == player.entity_id => {
                let now = machine::state().links.get(&player.uuid).map(encode_links).unwrap_or_default();
                if now != saved && LINKS.set(host.new_server(), holder, now.clone()).is_ok() {
                    lock(&SAVED).insert(player.uuid, (id, now));
                }
            }
            _ => {
                let saved = LINKS.get_existing(host.new_server(), holder).ok().flatten().unwrap_or_default();
                let links = decode_links(&saved);
                let mut state = machine::state();
                if !links.is_empty() {
                    state.seen.insert(player.uuid, Seen { dimension, position: player.position, tick });
                }
                state.links.insert(player.uuid, links);
                drop(state);
                lock(&SAVED).insert(player.uuid, (player.entity_id, saved));
            }
        }
    }
}

impl Hooks for Access {
    /// `ToolboxBlock.hasAnalogOutputSignal`.
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        if rules::is_toolbox(event.block) {
            event.output = true;
        }
    }

    /// `ToolboxBlock.getAnalogOutputSignal` (`ItemHelper.calcRedstoneFromInventory`).
    fn analog_output(&self, _: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        if !rules::is_toolbox(event.block) {
            return;
        }
        let place = (signal::level_index(event.dimension), [event.pos.x, event.pos.y, event.pos.z]);
        event.output = i32::from(lock(&SIGNALS).get(&place).copied().unwrap_or(0));
        lock(&DUE).insert(place);
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        settle_signals(host);
        keep_links(host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_come_back_from_the_players_data_as_they_went_in() {
        let links = BTreeMap::from([
            (0, Link { dimension: "minecraft:overworld", pos: [10, 64, -3], compartment: 7 }),
            (8, Link { dimension: "minecraft:the_nether", pos: [-1, 5, 0], compartment: 0 }),
        ]);
        let data = encode_links(&links);
        let back = decode_links(&data);
        assert_eq!(back.len(), 2);
        assert_eq!(encode_links(&back), data);
        assert_eq!((back[&0].dimension, back[&0].pos, back[&0].compartment), ("minecraft:overworld", [10, 64, -3], 7));
    }

    #[test]
    fn a_link_to_no_compartment_is_dropped() {
        let mut data = encode_links(&BTreeMap::from([(1, Link { dimension: "minecraft:overworld", pos: [0; 3], compartment: 9 })]));
        assert!(decode_links(&data).is_empty());
        data.clear();
        assert!(decode_links(&data).is_empty());
    }

    #[test]
    fn a_slot_is_read_without_the_rest_of_the_box() {
        let stack = |slot: i8, id: &str, count: i32| {
            let mut tag = Compound::new();
            tag.insert("Slot".into(), Tag::Byte(slot));
            tag.insert("id".into(), Tag::String(id.into()));
            tag.insert("count".into(), Tag::Int(count));
            Tag::Compound(tag)
        };
        let mut inventory = Compound::new();
        inventory.insert("Items".into(), Tag::List(vec![stack(0, "minecraft:stone", 64), stack(5, "minecraft:dirt", 3)]));
        let mut nbt = Compound::new();
        nbt.insert(INVENTORY.into(), Tag::Compound(inventory));
        assert_eq!(saved_slot(&nbt, 5).map(|s| (s.item.to_string(), s.count)), Some(("minecraft:dirt".to_owned(), 3)));
        assert!(saved_slot(&nbt, 1).is_none());
    }
}
