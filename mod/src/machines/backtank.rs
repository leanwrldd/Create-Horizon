//! The Copper and Netherite Backtanks (`BacktankItem`, `BacktankBlock`, `BacktankBlockEntity`,
//! `BacktankUtil`): a chestplate that holds air, and the same item placed as a block that fills with
//! air from rotation. The air is the item component `create:backtank_air`; what a worn tank does with
//! it is `diving.rs`. The numbers are `create_kinetics::rules::backtank`; this is the glue.
//!
//! Known differences from Create, for the README:
//! - No air particles or fill effect.
//! - A placed tank keeps its air in its block entity (`Air`, `Timer`) and gives it back as the
//!   component when broken by a player, an explosion or a piston: the drop gets the air from the block
//!   entity (untried when the block is broken by something other than a player).
//! - Create's separate `copper_backtank_placeable` item doesn't exist: the worn item itself places
//!   the block when used on a block (the content item's `place_block`), and equips when used in
//!   the air, as `BacktankItem.useOn` does.

use create_kinetics::rules::backtank::{self as rules, Fill};
use create_kinetics::{Dir, Kind, Node};
use crate::compat::{
    BlockEntityEvent, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockStateId, ComponentTypesEvent, Compound, Hooks, Host, ItemBarEvent,
    EquipmentSlot, Flow, ItemStack, LevelHost, LootDropsEvent, NativeInventoryKind, PlaceBlockEvent, RightClickBlockEvent,
    StandaloneModelsEvent, StateForPlacementEvent, Tag,
};

use crate::{kinetic, util};

pub(super) const AIR: &str = "Air";
/// Whether the tank is full, for the client (not Create's: its client counts the air itself).
const FULL: &str = "Full";
/// `Inventory`'s slot of the chestplate.
const CHEST_SLOT: usize = 38;
/// `SoundSource.PLAYERS`.
const PLAYERS: usize = 7;

/// `CapacityEnchantment`: the level of Capacity the item had.
pub(super) const CAPACITY: &str = "CapacityEnchantment";
/// The item the tank was placed from, for its name and enchantments.
const ITEM: &str = "Item";

/// The air of each placed tank as its tick and its placing last saw it, and the item it was placed from, by dimension and position: the loot hook
/// that gives the drop its air may find the block entity already gone.
static REMEMBERED: std::sync::Mutex<std::collections::BTreeMap<(String, [i32; 3]), (i32, Option<Compound>)>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn remember(dimension: &str, pos: [i32; 3], air: i32, item: Option<Compound>) {
    let mut table = REMEMBERED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    table.insert((dimension.to_owned(), pos), (air, item));
}

/// The item a placed tank came from.
fn placed_from(nbt: &Compound) -> Option<Compound> {
    match util::get(nbt, ITEM) {
        Some(Tag::Compound(item)) => Some(item.clone()),
        _ => None,
    }
}
const TIMER: &str = "Timer";

/// The components of the item of a tank with this saved data: those it was placed with, and its air.
pub(super) fn item_components(nbt: &Compound) -> Vec<(String, Tag)> {
    let placed = placed_from(nbt).and_then(|item| match util::get(&item, "components") {
        Some(Tag::Compound(components)) => Some(components.clone()),
        _ => None,
    });
    let placed = placed.unwrap_or_default().into_iter().map(|(id, value)| (id.to_string_lossy(), value));
    let air = rules::drop_air(Some(util::int(nbt, AIR)), None);
    placed.filter(|(id, _)| id != rules::COMPONENT).chain(air.map(|air| (rules::COMPONENT.to_owned(), Tag::Int(air)))).collect()
}

struct Backtanks;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Backtanks)
}

fn capacity(stack: &ItemStack) -> i32 {
    stack.enchantments().iter().find(|(id, _)| &**id == rules::CAPACITY).map_or(0, |(_, level)| *level as i32)
}

/// `BacktankUtil.maxAir` of a stack.
pub(crate) fn max_of(stack: &ItemStack) -> i32 {
    rules::max_air(capacity(stack))
}

/// `BacktankUtil.getAir` of a stack.
pub(crate) fn air_of(stack: &ItemStack) -> i32 {
    match stack.data().and_then(|d| d.other(rules::COMPONENT)) {
        Some(Tag::Int(air)) => rules::air_of(*air, max_of(stack)),
        _ => 0,
    }
}

/// Whether the tank at `pos` takes air in, as a client sees it (`BacktankBlockEntity.tick`).
pub(super) fn filling(host: &dyn Host, pos: [i32; 3], nbt: &Compound) -> bool {
    crate::float(nbt, kinetic::SPEED).unwrap_or(0.0) != 0.0
        && !util::boolean(nbt, FULL)
        && host.block_property(pos, "waterlogged").as_deref() != Some("true")
}

pub(super) fn is_block(id: &str) -> bool {
    rules::is_backtank(id)
}

fn cogs(block: &str) -> String {
    format!("create:block/{}/block_cogs", block.trim_start_matches("create:"))
}

fn shaft(block: &str) -> String {
    format!("create:block/{}/block_shaft_input", block.trim_start_matches("create:"))
}

/// A state's facing as the rotation (counterclockwise about +y) that the model's block state gives.
fn turn(facing: &str) -> f32 {
    match facing {
        "east" => 270.0,
        "south" => 180.0,
        "west" => 90.0,
        _ => 0.0,
    }
}

impl Hooks for Backtanks {
    /// `AllDataComponents.BACKTANK_AIR`.
    fn component_types(&self, event: &mut ComponentTypesEvent<'_>) {
        if !event.types.iter().any(|t| t == rules::COMPONENT) {
            event.types.push(rules::COMPONENT.to_owned());
        }
    }

    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        for block in [rules::COPPER, rules::NETHERITE] {
            event.models.push(format!("create:block/{}/block", block.trim_start_matches("create:")));
            event.models.push(cogs(block));
            event.models.push(shaft(block));
        }
    }

    /// `BacktankItem.getBarWidth` and `getBarColor`: always shown.
    fn item_bar(&self, _: &dyn Host, event: &mut ItemBarEvent<'_>) {
        if !rules::is_backtank(&event.stack.item) {
            return;
        }
        *event.bar = Some((rules::bar_width(air_of(event.stack), max_of(event.stack)), rules::BAR_COLOR));
    }

    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        is_block(event.block).then(|| {
            let mut nbt = kinetic::new_entity();
            nbt.insert(AIR.into(), Tag::Int(0));
            nbt.insert(TIMER.into(), Tag::Int(0));
            (event.block.to_owned(), nbt)
        })
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if is_block(event.block) {
            event.ticks = true;
        }
    }

    /// `BacktankBlockEntity.tick`: air in while the shaft turns.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if !is_block(&event.entity.id) {
            return;
        }
        let pos = event.pos;
        // `hasShaftTowards`: the shaft comes out of the top.
        let node = Node { impact: rules::IMPACT, ..Node::passive(Kind::shafts(&[Dir::Up])) };
        let Some((rpm, changed)) = kinetic::tick(host, pos, event.entity, node) else {
            return; // The network jammed and the block broke.
        };
        if changed {
            if rpm != 0.0 {
                super::advancements::award(host, pos, create_kinetics::rules::advancements::BACKTANK);
            }
            host.block_entity_sync(pos);
        }
        let air = util::int(&event.entity.nbt, AIR);
        let timer = util::int(&event.entity.nbt, TIMER);
        remember(host.dimension(), pos, air, placed_from(&event.entity.nbt));
        let max = rules::max_air(util::int(&event.entity.nbt, CAPACITY));
        // `BacktankBlockEntity.tick`: a tank standing in water takes no air.
        let wet = host.block_property(pos, "waterlogged").as_deref() == Some("true");
        let Fill { air: new_air, timer: new_timer } =
            if wet { Fill { air, timer } } else { rules::fill_tick(rpm, air, timer, max) };
        if new_air != air || new_timer != timer {
            event.entity.nbt.insert(AIR.into(), Tag::Int(new_air));
            event.entity.nbt.insert(TIMER.into(), Tag::Int(new_timer));
        }
        // The client draws the air going in until the tank is full.
        let full = new_air >= max;
        if full != util::boolean(&event.entity.nbt, FULL) {
            event.entity.nbt.insert(FULL.into(), Tag::Byte(i8::from(full)));
            host.block_entity_sync(pos);
        }
        // `playFilledEffect`.
        if new_air != air && full {
            util::create_sound_at(host, "confirm", pos, 0.4, 1.0);
            super::fx::show(host, super::fx::Shown::TankFull, pos);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        is_block(&event.entity.id).then(|| {
            let mut tag = kinetic::update_tag(event.entity);
            tag.insert(FULL.into(), Tag::Byte(i8::from(util::boolean(&event.entity.nbt, FULL))));
            tag
        })
    }

    /// `BacktankRenderer.renderSafe`: the shaft out of the top and the cogs turning at a quarter of the speed.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if !is_block(event.block) {
            return;
        }
        let Some(facing) = host.block_state_property(event.state, "facing") else {
            return;
        };
        let rpm = kinetic::speed(event.entity);
        let draw = &mut *event.draw;
        kinetic::draw_shaft_half(host, draw, Dir::Up, rpm, event.pos);
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], turn(facing), [0.5; 3]);
        // `spin` ignores the pose, so its axis and pivot come turned with the tank (else the cogs circle the tank).
        let (axis, pivot) = create_kinetics::rules::backtank::cog_spin(turn(facing));
        draw.spin(axis, pivot, rpm / 4.0, 0.0);
        host.draw_model(draw, &cogs(event.block), 0xFF_FFFF);
        draw.still();
        draw.pop();
        // Not kept: the cogs turn by the game time.
    }

    /// `HorizontalKineticBlock.getStateForPlacement`: the tank faces the player.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        if !is_block(&event.context.item) {
            return None;
        }
        let facing = create_kinetics::looking(event.context.yaw, 0.0).opposite();
        level.state_with_property(event.state, "facing", facing.name()).map(Some)
    }

    /// `BacktankBlock.setPlacedBy`: the air of the item goes into the block.
    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        if !rules::is_backtank(&event.stack.item) {
            return;
        }
        let air = air_of(event.stack);
        let item = match util::stack_tag(&ItemStack { count: 1, ..event.stack.clone() }) {
            Tag::Compound(item) => item,
            _ => return,
        };
        host.change_mod_block_entity(event.pos, &mut |entity| {
            entity.nbt.insert(AIR.into(), Tag::Int(air));
            entity.nbt.insert(CAPACITY.into(), Tag::Int(capacity(event.stack)));
            entity.nbt.insert(ITEM.into(), Tag::Compound(item.clone()));
        });
        remember(host.dimension(), event.pos, air, Some(item));
    }

    /// `BacktankBlock.useItemOn`: a click with no block in hand and nothing worn on the chest puts the tank on.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        let block = host.block(pos);
        if !is_block(&block) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let held = host.held_stack(player.uuid);
        if player.fake
            || player.sneaking
            || player.game_mode == util::SPECTATOR
            || held.is_some_and(|stack| &*stack.item == util::WRENCH || host.default_state(&stack.item).is_some())
            || host.player_equipment(player.uuid, EquipmentSlot::Chest).is_some()
        {
            return Flow::Continue;
        }
        let Some(entity) = host.mod_block_entity(pos) else {
            return Flow::Continue;
        };
        if !util::first_click(&*host, player.uuid, pos) {
            return Flow::Cancel;
        }
        // `getCloneItemStack`: the tank with what it was placed with, and its air.
        let mut tank = ItemStack::new(&*block, 1);
        for (id, value) in item_components(&entity.nbt) {
            let _ = host.set_component(&mut tank, &id, value);
        }
        if host.set_inventory_slot_typed(player.uuid, NativeInventoryKind::Player, CHEST_SLOT, None, Some(tank)).is_err() {
            return Flow::Continue;
        }
        host.play_sound("minecraft:entity.item.pickup", util::centre(pos), PLAYERS, 0.75, 1.0);
        // `level.destroyBlock(pos, false)`: the drops come back here and are left.
        let _ = host.destroy_block(pos, None, true);
        Flow::Cancel
    }

    /// The loot table's `copy_components` of the air: the drop carries what the block held.
    fn loot_drops(&self, host: &mut dyn Host, event: &mut LootDropsEvent<'_>) {
        let Some((pos, _)) = event.context.block else {
            return;
        };
        for drop in event.drops.iter_mut() {
            if !rules::is_backtank(&drop.item) {
                continue;
            }
            let live = host.mod_block_entity(pos).filter(|entity| is_block(&entity.id)).map(|entity| (util::int(&entity.nbt, AIR), placed_from(&entity.nbt)));
            let remembered = REMEMBERED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&(event.context.dimension.to_owned(), pos))
                .cloned();
            let air = rules::drop_air(live.as_ref().map(|(air, _)| *air), remembered.as_ref().map(|(air, _)| *air));
            let known = live.or(remembered);
            // `setComponentPatch`: the name and enchantments it was placed with.
            if let Some(from) = known.as_ref().and_then(|(_, item)| util::stack_of(&Tag::Compound(item.clone()?)))
                && from.item == drop.item
            {
                *drop = ItemStack { count: drop.count, ..from };
            }
            if let Some(air) = air {
                let _ = host.set_component(drop, rules::COMPONENT, Tag::Int(air));
            }
        }
    }
}
