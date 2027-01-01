//! What a block entity of Create's holds that the game doesn't know of, dropped when the block goes, however it goes
//! (`SmartBlockEntity.destroy` and each behaviour's `destroy`): the Filter in a value box, an Arm's item, a Basin's overflow, the
//! package a Packager is sending off, a tunnel's stack, the gauges of a Factory Gauge beyond the first. A container's own slots are the game's to drop.
//!
//! How it works here:
//! - The game tells of a block entity it is removing from inside the level's own write (`pre_remove_side_effects`), where no item
//!   can be made and no block or entity touched: what it held waits in [`WAITING`] and drops at the end of the level's tick.
//! - That call names no level, so the last one that ticked or that a player acted in ([`note_dimension`]) is taken, and one of the
//!   wrong height is not.
//! - A block that takes itself down in its own tick isn't in the world then, and drops what it holds with [`by_itself`].
//! - The items of a Clipboard, a Toolbox and a Table Cloth that is a shop take its data along, but the game rolls a block's loot once its block entity is
//!   gone when a player (or their Wrench) broke it: [`data_of`] still has it then.
//! - A structure picks its blocks up, and a funnel turns into a belt funnel, with `UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::value_box::Slot;
use create_kinetics::rules::value_box_blocks as table;
use create_kinetics::{Dir, Pos};
use crate::compat::{Compound, Hooks, Host, ItemStack, LevelTickPostEvent, Tag, events};

use super::{
    arm, backtank, basin, bracket, chain_conveyor, clipboard, copycat, crafter_world, factory_gauge, filter, frogport, item_drain,
    lectern_controller, packager, placard, schematic_cannon, table_cloth, toolbox, tunnel_world, value_box,
};
use crate::util;

/// `Block.UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS`: the block entity goes without dropping anything.
pub const SKIP_DROPS: i32 = 256;
/// `ItemEntity.setDefaultPickUpDelay`.
const PICKUP_DELAY: i16 = 10;
const OVERWORLD: &str = "minecraft:overworld";
const NETHER: &str = "minecraft:the_nether";

struct Removed;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Removed)
}

/// What fell out of a block that is gone, until its level's tick ends.
struct Waiting {
    dimension: String,
    pos: Pos,
    stacks: Vec<ItemStack>,
    /// The chains of a Chain Conveyor: the other end, and where their items fall.
    chains: Vec<(Pos, Vec<[f64; 3]>)>,
    /// A Factory Gauge's data: its panels are taken off the others they are connected to.
    gauge: Option<Compound>,
}

/// The data of a block entity that is gone, how many level ticks ago, for the loot of its block.
struct Last {
    pos: Pos,
    block: String,
    nbt: Compound,
    age: u8,
}

static LAST: Mutex<Vec<Last>> = Mutex::new(Vec::new());
/// Every level ticks once a tick: long enough for the loot, too short for another block to stand there.
const LAST_KEPT: u8 = 8;

/// The blocks whose item carries what the block held.
fn is_carried(block: &str) -> bool {
    block == clipboard::ID || table_cloth::is_cloth(block) || create_kinetics::rules::toolbox::is_toolbox(block)
}

/// The data of the `block` at `pos`, or of the one that has just gone from there.
pub fn data_of(host: &dyn Host, pos: Pos, block: &str) -> Option<Compound> {
    if let Some(entity) = host.mod_block_entity(pos)
        && entity.id == block
    {
        return Some(entity.nbt);
    }
    lock(&LAST).iter().rfind(|last| last.pos == pos && last.block == block).map(|last| last.nbt.clone())
}

static WAITING: Mutex<Vec<Waiting>> = Mutex::new(Vec::new());
static DIMENSION: Mutex<String> = Mutex::new(String::new());

fn lock<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The level that ticks next, or that a player is about to break a block in.
pub fn note_dimension(dimension: &str) {
    let mut noted = lock(&DIMENSION);
    if *noted != dimension {
        dimension.clone_into(&mut noted);
    }
}

/// The level a block went from: the one last `noted`, unless its lowest block isn't at `min_y`.
fn level_of(noted: &str, min_y: i32) -> String {
    let overworld = noted == OVERWORLD || noted.is_empty();
    match (min_y < 0, overworld) {
        (true, false) if noted.starts_with("minecraft:") => OVERWORLD.to_owned(),
        (false, true) => NETHER.to_owned(),
        (_, true) => OVERWORLD.to_owned(),
        _ => noted.to_owned(),
    }
}

/// Everything the block entity of `block` holds in its data that drops with it.
fn inside(block: &str, nbt: &Compound) -> Vec<ItemStack> {
    let mut out = Vec::new();
    // `FilteringBehaviour.destroy` and `SidedFilteringBehaviour.destroy`: a Filter; any other item in a box is only shown.
    for def in table::boxes(block).iter().filter(|def| def.is_filter() && !matches!(def.slot, Slot::Panel(_))) {
        let sides: &[Dir] = if def.slot == Slot::BrassTunnelFilter { &Dir::ALL } else { &[Dir::North] };
        out.extend(
            sides
                .iter()
                .filter_map(|side| value_box::filter_item(nbt, def, *side))
                .filter(|item| filter::is_filter_item(&item.item))
                .map(|item| ItemStack { count: 1, ..item }),
        );
    }
    match block {
        arm::ID => out.extend(util::get(nbt, arm::HELD).and_then(util::stack_of)),
        basin::ID => out.extend(util::stacks_of(nbt, basin::OVERFLOW)),
        chain_conveyor::ID => {
            let conveyor = chain_conveyor::read(nbt);
            out.extend(conveyor.looping.into_iter().chain(conveyor.travelling.into_values().flatten()).map(|boxed| boxed.item));
        }
        crafter_world::ID => out.extend(util::boolean(nbt, crafter_world::COVERED).then(|| ItemStack::new(crafter_world::COVER, 1))),
        frogport::ID => out.extend(frogport::animated(nbt)),
        item_drain::ID => out.extend(item_drain::held(nbt)),
        factory_gauge::ID => out.extend(factory_gauge::spares(nbt)),
        placard::ID => out.extend(placard::held(nbt)),
        tunnel_world::BRASS => out.extend(util::get(nbt, tunnel_world::STACK).and_then(util::stack_of)),
        _ if table_cloth::is_cloth(block) => out.extend(table_cloth::laid_out(nbt)),
        _ if packager::is_ours(block) => out.extend(packager::on_the_way(nbt)),
        _ => {}
    }
    out
}

/// `BlockEntity.preRemoveSideEffects` of one of Create's blocks, from the block entity's Part.
pub fn removed(block: &str, pos: Pos, nbt: &Compound, min_y: i32) {
    let stacks = inside(block, nbt);
    let chains = if block == chain_conveyor::ID { chain_conveyor::loose_chains(pos, nbt) } else { Vec::new() };
    if is_carried(block) {
        let mut last = lock(&LAST);
        last.retain(|last| last.pos != pos);
        last.push(Last { pos, block: block.to_owned(), nbt: nbt.clone(), age: 0 });
    }
    let gauge = (block == factory_gauge::ID).then(|| nbt.clone());
    if !stacks.is_empty() || !chains.is_empty() || gauge.is_some() {
        let dimension = level_of(&lock(&DIMENSION), min_y);
        lock(&WAITING).push(Waiting { dimension, pos, stacks, chains, gauge });
    }
}

/// `BlockDropsEvent` of a block the level breaks itself (its support went, a piston or water took it): the game asks nobody
/// about the loot then, so the item is given its data here, and what else the block held waits like the rest.
pub fn block_drops(level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) {
    if event.breaker.is_some() || event.breaker_entity.is_some() {
        return;
    }
    let (Some(entity), Some(block)) = (event.block_entity, level.state_block(event.state)) else {
        return;
    };
    let Some(nbt) = level.block_entity_data(entity).filter(|_| block.starts_with("create:")) else {
        return;
    };
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let components = item_components(block, pos, &nbt);
    if !components.is_empty() {
        for drop in event.drops.iter_mut().filter(|drop| events::item_id(drop.stack.item()) == Some(block)) {
            let mut patch = drop.stack.components().map(|patch| patch.as_nbt().clone()).unwrap_or_default();
            patch.extend(components.iter().map(|(id, value)| (id.as_str().into(), value.clone())));
            let _ = drop.stack.set_components(patch);
        }
    }
    let stacks: Vec<ItemStack> =
        [bracket::held(block, &nbt), copycat::held(block, &nbt), lectern_controller::held(block, &nbt)].into_iter().flatten().collect();
    if !stacks.is_empty() {
        let dimension = level_of(&lock(&DIMENSION), level.min_y());
        lock(&WAITING).push(Waiting { dimension, pos, stacks, chains: Vec::new(), gauge: None });
    }
}

/// What the item of a block takes along of what the block held.
fn item_components(block: &str, pos: Pos, nbt: &Compound) -> Vec<(String, Tag)> {
    let named = |(id, value): (&'static str, Tag)| (id.to_owned(), value);
    match block {
        clipboard::ID => clipboard::item_components(nbt).into_iter().map(named).collect(),
        schematic_cannon::ID => {
            schematic_cannon::carried_options(pos, util::get(nbt, "Options").cloned()).map(named).into_iter().collect()
        }
        _ if create_kinetics::rules::toolbox::is_toolbox(block) => toolbox::item_components(nbt).into_iter().map(named).collect(),
        _ if table_cloth::is_cloth(block) => table_cloth::item_components(pos, nbt).map(named).into_iter().collect(),
        _ if create_kinetics::rules::backtank::is_backtank(block) => backtank::item_components(nbt),
        _ => Vec::new(),
    }
}

/// The same for a block that is about to take itself down in its own tick.
pub fn by_itself(host: &mut dyn Host, block: &str, pos: Pos, nbt: &Compound) {
    drop_all(host, pos, &inside(block, nbt));
}

fn drop_all(host: &mut dyn Host, pos: Pos, stacks: &[ItemStack]) {
    for stack in stacks {
        util::spawn_item(host, util::centre(pos), stack, [0.0; 3], PICKUP_DELAY);
    }
}

impl Hooks for Removed {
    fn level_tick_post(&self, host: &mut dyn Host, event: &mut LevelTickPostEvent<'_>) {
        {
            let mut last = lock(&LAST);
            last.retain_mut(|last| {
                last.age += 1;
                last.age <= LAST_KEPT
            });
        }
        let here: Vec<Waiting> = {
            let mut waiting = lock(&WAITING);
            if waiting.is_empty() {
                return;
            }
            waiting.extract_if(.., |gone| gone.dimension == event.dimension).collect()
        };
        // Two conveyors gone at once drop the chain between them once.
        let mut fallen: Vec<[Pos; 2]> = Vec::new();
        for gone in here {
            drop_all(host, gone.pos, &gone.stacks);
            if let Some(nbt) = &gone.gauge {
                factory_gauge::let_go(host, gone.pos, nbt);
            }
            for (other, points) in gone.chains {
                if !fallen.contains(&[other, gone.pos]) {
                    chain_conveyor::drop_chain(host, gone.pos, other, &points);
                    fallen.push([gone.pos, other]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_block_held_goes_along_when_the_level_breaks_it() {
        let nbt = |key: &str, value: Tag| Compound::from([(key.into(), value)]);
        let pages = Tag::Compound(nbt("type", Tag::String("WRITTEN".into())));
        let carried = item_components(clipboard::ID, [0; 3], &nbt("Content", pages.clone()));
        assert_eq!(carried, [("create:clipboard_content".to_owned(), pages)]);

        let empty = nbt("Items", Tag::List(Vec::new()));
        assert!(item_components("create:red_toolbox", [0; 3], &nbt("Inventory", Tag::Compound(empty))).is_empty());
        let full = Tag::Compound(nbt("Items", Tag::List(vec![util::stack_tag(&ItemStack::new("minecraft:apple", 3))])));
        assert_eq!(item_components("create:red_toolbox", [0; 3], &nbt("Inventory", full)).len(), 1);

        assert_eq!(item_components("create:copper_backtank", [0; 3], &nbt("Air", Tag::Int(400))), [(create_kinetics::rules::backtank::COMPONENT.to_owned(), Tag::Int(400))]);
        assert!(item_components("create:copper_backtank", [0; 3], &Compound::new()).is_empty());
    }
    use crate::machines::chute_inv::{Filter, write_filter};

    fn with_filter(item: &str) -> Compound {
        let mut nbt = Compound::new();
        write_filter(&mut nbt, &Filter { item: Some(ItemStack::new(item, 1)), amount: Default::default() });
        nbt
    }

    #[test]
    fn a_filter_drops_and_the_picture_of_an_item_does_not() {
        let dropped = inside("create:item_hatch", &with_filter("create:filter"));
        assert_eq!(dropped, [ItemStack::new("create:filter", 1)]);
        assert!(inside("create:item_hatch", &with_filter("minecraft:stone")).is_empty());
        assert!(inside("create:shaft", &with_filter("create:filter")).is_empty());
    }

    #[test]
    fn a_tunnel_drops_the_filters_of_its_sides_and_its_stack() {
        let mut nbt = Compound::new();
        let filter = ItemStack::new("create:filter", 1);
        tunnel_world::set_filter(&mut nbt, Dir::North, Some(&filter));
        tunnel_world::set_filter(&mut nbt, Dir::East, Some(&filter));
        nbt.insert(tunnel_world::STACK.into(), util::stack_tag(&ItemStack::new("minecraft:dirt", 7)));
        let dropped = inside(tunnel_world::BRASS, &nbt);
        assert_eq!(dropped, [filter.clone(), filter, ItemStack::new("minecraft:dirt", 7)]);
    }

    #[test]
    fn the_level_is_the_last_one_unless_its_height_is_wrong() {
        assert_eq!(level_of(OVERWORLD, -64), OVERWORLD);
        assert_eq!(level_of("", -64), OVERWORLD);
        assert_eq!(level_of("minecraft:the_end", 0), "minecraft:the_end");
        // A command in the Overworld after the End ticked.
        assert_eq!(level_of("minecraft:the_end", -64), OVERWORLD);
        assert_eq!(level_of(OVERWORLD, 0), NETHER);
        assert_eq!(level_of("some:sky", -64), "some:sky");
    }
}
