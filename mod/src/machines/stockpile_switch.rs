//! The Threshold Switch (`create:stockpile_switch`: `ThresholdSwitchBlock`,
//! `ThresholdSwitchBlockEntity`, `ThresholdSwitchGenerator`, `DirectedDirectionalBlock`): a block
//! that looks at the inventory or the tank it is attached to, reads how full it is, and gives a
//! redstone signal on every side but the one it looks at: on once the contents reach the upper
//! threshold, off again once they fall to the lower one. The glass shows how full the block is
//! (`level` 0 to 5). The rules are `create_kinetics::rules::stockpile_switch`; the glue it shares
//! with the Smart Observer is `content_observer_target.rs`.
//!
//! Known differences from Create:
//! - A click on the switch opens its screen (`threshold_screen.rs`): the thresholds, items or stacks, and the flip button. The filter
//!   is Create's filter slot (a value box, `machines/value_box.rs`; a bucket of a fluid filters that
//!   fluid). The Wrench turns the switch, as Create's does,
//!   and sneaking with it picks the switch up. The saved keys are Create's (`OnAboveAmount`,
//!   `OffBelowAmount`, `Inverted`, `CurrentAmount`, `CurrentMinAmount`, `CurrentMaxAmount`,
//!   `Powered`, `PoweredAfterDelay`, `InStacks`, `Filter`); the thresholds are saved as ints, not floats.
//! - Not read: the storage mods Create has compatibility with.
//! - It looks at its block every 10 ticks (`setLazyTickRate(10)`) as Create does, and straight
//!   away when it is placed; the signal changes two ticks after the state does
//!   (`scheduleBlockTick`), counted in the block entity's tick, not by the level's scheduler.
//! - What the switch reads, the redstone it gives (a hook can't read a block entity, so a table
//!   the block entity fills) and placing it are as the Smart Observer's; see
//!   `content_observer.rs` and `content_observer_target.rs`. `canConnectRedstone` is not done.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{LazyLock, Mutex};

use create_kinetics::rules::stockpile_switch::{self as rules, Kind, Level};
use create_kinetics::rules::threshold_screen::{Settings, View};
use create_kinetics::{Dir, Pos};
use crate::compat::{
    BlockEntityEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockSignalEvent, BlockStateId,
    Compound, EquipmentSlot, Flow, Hooks, Host, IsSignalSourceEvent, LevelHost, ModBlockEntity,
    PlaceBlockEvent, RightClickBlockEvent, ServerTickEvent, ServerTickPhase,
    StateForPlacementEvent, Tag, UseItemOnEvent,
};

use super::chute_inv::{self as inv, Filter};
use super::content_observer_target::{self as target, SWITCH, Which};
use super::diodes_signal as signal;
use super::{elevator, pulley, threshold_screen};
use crate::{int, util};

const ON_ABOVE: &str = "OnAboveAmount";
const OFF_BELOW: &str = "OffBelowAmount";
const INVERTED: &str = "Inverted";
const IN_STACKS: &str = "InStacks";
const CURRENT: &str = "CurrentAmount";
const CURRENT_MIN: &str = "CurrentMinAmount";
const CURRENT_MAX: &str = "CurrentMaxAmount";
const POWERED: &str = "Powered";
const POWERED_AFTER_DELAY: &str = "PoweredAfterDelay";
/// Not Create's: ticks until `updatePowerAfterDelay` (the level's scheduled tick), and whether the
/// block has yet to look at what it is placed against (`onPlace`).
const POWER_DELAY: &str = "PowerDelay";
const FRESH: &str = "Fresh";
/// Ticks a block may miss before its table entry counts as gone.
const MAX_AGE: i64 = 3;

struct Switches;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Switches)
}

fn flag(value: bool) -> Tag {
    Tag::Byte(i8::from(value))
}

fn new_entity() -> Compound {
    let mut nbt = Compound::new();
    inv::write_filter(&mut nbt, &Filter { item: None, amount: Default::default() });
    nbt.insert(ON_ABOVE.into(), Tag::Int(rules::ON_ABOVE));
    nbt.insert(OFF_BELOW.into(), Tag::Int(rules::OFF_BELOW));
    nbt.insert(INVERTED.into(), flag(false));
    nbt.insert(CURRENT.into(), Tag::Int(-1));
    nbt.insert(CURRENT_MIN.into(), Tag::Int(0));
    nbt.insert(CURRENT_MAX.into(), Tag::Int(0));
    nbt.insert(POWERED.into(), flag(false));
    nbt.insert(POWERED_AFTER_DELAY.into(), flag(false));
    nbt.insert(POWER_DELAY.into(), Tag::Int(0));
    nbt.insert(FRESH.into(), flag(true));
    nbt
}

// --- the signal table ---------------------------------------------------------------------------------

/// What each ticking switch gives (`poweredAfterDelay`) and when it last ticked, by level and
/// position: a signal hook can read only the level's blocks, not a block entity.
static SIGNALS: LazyLock<Mutex<HashMap<(u8, Pos), (bool, i64)>>> = LazyLock::new(Default::default);
/// A server tick counter, for pruning.
static NOW: AtomicI64 = AtomicI64::new(0);

/// Publishes a switch's signal. True when the table had no entry for it (the switch is new, or
/// has just loaded).
fn publish(level: u8, pos: Pos, powered: bool) -> bool {
    let now = NOW.load(Ordering::Relaxed);
    match SIGNALS.lock() {
        Ok(mut table) => table.insert((level, pos), (powered, now)).is_none(),
        Err(_) => false,
    }
}

// --- reading what the switch looks at --------------------------------------------------------------

/// `IItemHandler.getSlotLimit` where it isn't a full stack: a Weighted Ejector's plate holds the stack size it is set to.
fn slot_limit(host: &dyn Host, at: Pos, slot: usize) -> i32 {
    if slot != 0 || host.block(at) != "create:weighted_ejector" {
        return 64;
    }
    host.mod_block_entity(at).map_or(64, |entity| int(&entity.nbt, super::value_box::SCROLL_VALUE))
}

/// What the switch at `pos` looks at holds: `ThresholdSwitchBlockEntity.updateCurrentLevel`'s
/// sums over the slots and tanks, and which kind of block it is. `None` where there is nothing
/// to read.
fn read_level(host: &mut dyn Host, at: Pos, filter: &Filter) -> Option<(Level, Kind)> {
    // `ThresholdSwitchObservable`: a Rope or Elevator Pulley, first.
    if let Some(offset) = pulley::offset_now(&*host, at).or_else(|| elevator::offset_now(&*host, at)) {
        let min = create_kinetics::rules::pulley::min_build_height(host.dimension());
        return Some((Level { min, current: at[1] - offset as i32, max: at[1] }, Kind::Height));
    }
    let slots = target::read_slots(host, at);
    let tanks = target::read_tanks(host, at);
    if slots.is_none() && tanks.is_none() {
        return None;
    }
    let (mut current, mut max) = (0, 0);
    let kind = if slots.is_some() { Kind::Items } else { Kind::Fluids };
    if let Some(slots) = slots {
        for (index, slot) in slots.iter().enumerate() {
            let size = slot.as_ref().map(|s| host.max_stack_size(&s.item).unwrap_or(64));
            let space = rules::slot_space(size, 64).min(slot_limit(&*host, at, index));
            if space == 0 {
                continue;
            }
            max += space;
            if let Some(stack) = slot
                && filter.test(host, stack)
            {
                current += stack.count as i32;
            }
        }
    }
    if let Some(tanks) = tanks {
        for tank in &tanks {
            if tank.capacity == 0 {
                continue;
            }
            max += tank.capacity;
            if let Some(fluid) = &tank.fluid
                && target::passes_fluid(filter, fluid)
            {
                current += tank.amount;
            }
        }
    }
    Some((Level { min: 0, current, max }, kind))
}

// --- the tick -----------------------------------------------------------------------------------------

/// `ThresholdSwitchBlockEntity.updatePowerAfterDelay`.
fn update_power(host: &mut dyn Host, pos: Pos, entity: &mut ModBlockEntity) {
    let powered = rules::should_be_powered(
        util::boolean(&entity.nbt, INVERTED),
        util::boolean(&entity.nbt, POWERED),
    );
    if util::boolean(&entity.nbt, POWERED_AFTER_DELAY) != powered {
        entity.nbt.insert(POWERED_AFTER_DELAY.into(), flag(powered));
    }
    publish(signal::host_level(host), pos, powered);
    host.update_signal_neighbors(host.dimension(), pos);
}

fn schedule(entity: &mut ModBlockEntity) {
    if int(&entity.nbt, POWER_DELAY) == 0 {
        entity.nbt.insert(POWER_DELAY.into(), Tag::Int(rules::POWER_DELAY));
    }
}

/// `ThresholdSwitchBlockEntity.updateCurrentLevel`.
fn update_level(host: &mut dyn Host, pos: Pos, entity: &mut ModBlockEntity) {
    let Some((_, tgt, facing)) = target::view(&*host, pos) else {
        return;
    };
    let (at, _) = target::target_pos(pos, tgt, facing);
    let filter = inv::filter_of(&entity.nbt);
    let previous = int(&entity.nbt, CURRENT);

    let Some((level, _)) = read_level(host, at, &filter) else {
        // No compatible inventory found.
        if int(&entity.nbt, CURRENT_MIN) != -1 {
            entity.nbt.insert(CURRENT_MIN.into(), Tag::Int(-1));
        }
        if int(&entity.nbt, CURRENT_MAX) != -1 {
            entity.nbt.insert(CURRENT_MAX.into(), Tag::Int(-1));
        }
        if previous == -1 {
            return;
        }
        if host.block_property(pos, "level").as_deref() != Some("0") {
            host.set_block_property(pos, "level", "0");
        }
        entity.nbt.insert(CURRENT.into(), Tag::Int(-1));
        entity.nbt.insert(POWERED.into(), flag(false));
        schedule(entity);
        return;
    };

    let current = rules::clamp(level.current, level.min, level.max);
    let level = Level { current, ..level };
    let was = util::boolean(&entity.nbt, POWERED);
    let now = rules::next_state(
        was,
        current,
        int(&entity.nbt, ON_ABOVE),
        int(&entity.nbt, OFF_BELOW),
    );
    for (key, value) in [(CURRENT, current), (CURRENT_MIN, level.min), (CURRENT_MAX, level.max)] {
        if int(&entity.nbt, key) != value || !util::has(&entity.nbt, key) {
            entity.nbt.insert(key.into(), Tag::Int(value));
        }
    }
    if now != was {
        entity.nbt.insert(POWERED.into(), flag(now));
        schedule(entity);
    }
    let shown = rules::display_level(level).to_string();
    if host.block_property(pos, "level").as_deref() != Some(shown.as_str()) {
        host.set_block_property(pos, "level", &shown);
    }
}

fn tick(host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
    let pos = event.pos;
    let level = signal::host_level(host);
    let now = util::game_time(host);
    let powered = util::boolean(&event.entity.nbt, POWERED_AFTER_DELAY);
    // A switch that has just loaded tells its neighbours what it gives.
    if publish(level, pos, powered) && powered {
        host.update_signal_neighbors(host.dimension(), pos);
    }

    // The level's scheduled tick.
    let delay = int(&event.entity.nbt, POWER_DELAY);
    if delay > 0 {
        event.entity.nbt.insert(POWER_DELAY.into(), Tag::Int(delay - 1));
        if delay == 1 {
            update_power(host, pos, event.entity);
        }
    }

    // `onPlace`, then `lazyTick`.
    let salt = i64::from(pos[0] ^ pos[2]) + i64::from(pos[1]);
    let fresh = util::boolean(&event.entity.nbt, FRESH);
    if fresh || (now + salt).rem_euclid(rules::LAZY_TICK) == 0 {
        if fresh {
            event.entity.nbt.insert(FRESH.into(), flag(false));
        }
        update_level(host, pos, event.entity);
    }
}

// --- the screen -----------------------------------------------------------------------------------------

/// What the screen of the switch at `pos` shows: its settings, and what it reads.
pub(super) fn screen_view(host: &mut dyn Host, pos: Pos) -> Option<(Settings, View)> {
    let entity = host.mod_block_entity(pos).filter(|entity| entity.id == SWITCH)?;
    let nbt = &entity.nbt;
    let settings = Settings {
        on_above: int(nbt, ON_ABOVE),
        off_below: int(nbt, OFF_BELOW),
        inverted: util::boolean(nbt, INVERTED),
        stacks: util::boolean(nbt, IN_STACKS),
    };
    let on = util::boolean(nbt, POWERED);
    let (_, tgt, facing) = target::view(&*host, pos)?;
    let (at, _) = target::target_pos(pos, tgt, facing);
    let block = host.block(at);
    let target = if block.ends_with(":air") || block.ends_with("_air") { String::new() } else { block };
    let view = match read_level(host, at, &inv::filter_of(nbt)) {
        Some((level, kind)) => {
            let current = rules::clamp(level.current, level.min, level.max);
            View { kind, current, min: level.min, max: level.max, on, target }
        }
        None => View { kind: Kind::Unsupported, current: 0, min: 0, max: 0, on, target },
    };
    Some((settings, view))
}

/// `ConfigureThresholdSwitchPacket.applySettings`.
pub(super) fn configure(host: &mut dyn Host, pos: Pos, settings: &Settings) {
    let mut flipped = None;
    host.change_mod_block_entity(pos, &mut |entity| {
        if entity.id != SWITCH {
            return;
        }
        util::put(&mut entity.nbt, ON_ABOVE, Tag::Int(settings.on_above));
        util::put(&mut entity.nbt, OFF_BELOW, Tag::Int(settings.off_below));
        util::put(&mut entity.nbt, IN_STACKS, flag(settings.stacks));
        // `setInverted`: the signal turns over at once.
        if util::boolean(&entity.nbt, INVERTED) != settings.inverted {
            util::put(&mut entity.nbt, INVERTED, flag(settings.inverted));
            let powered = rules::should_be_powered(settings.inverted, util::boolean(&entity.nbt, POWERED));
            util::put(&mut entity.nbt, POWERED_AFTER_DELAY, flag(powered));
            flipped = Some(powered);
        }
    });
    if let Some(powered) = flipped {
        publish(signal::host_level(&*host), pos, powered);
        host.update_signal_neighbors(host.dimension(), pos);
    }
}

impl Hooks for Switches {
    fn block_entity(
        &self,
        _: &mut dyn Host,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<(String, Compound)> {
        (event.block == SWITCH).then(|| (SWITCH.to_owned(), new_entity()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == SWITCH {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id == SWITCH {
            tick(host, event);
        }
    }

    /// Prunes the switches that stopped ticking (their chunk unloaded, or the block went).
    fn server_tick(&self, _: &mut dyn Host, event: &mut ServerTickEvent<'_>) {
        if let ServerTickPhase::ServerTickStart { world_running: true } = event.phase {
            let now = NOW.fetch_add(1, Ordering::Relaxed) + 1;
            if let Ok(mut table) = SIGNALS.lock() {
                table.retain(|_, (_, seen)| now - *seen < MAX_AGE);
            }
        }
    }

    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        target::placed_state(level, event, SWITCH)
    }

    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        if &*event.stack.item == SWITCH && host.block(event.pos) == SWITCH {
            target::orient(host, event.pos);
        }
    }

    /// The Wrench turns the switch (`DirectedDirectionalBlock.getRotatedBlockState`).
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let pos = event.pos;
        if &*event.stack.item != util::WRENCH || host.block(pos) != SWITCH {
            return Flow::Continue;
        }
        let clicked = Dir::from_normal(event.face);
        util::wrench(host, pos, |host| {
            if let Some(clicked) = clicked {
                target::wrench_turn(host, pos, clicked);
            }
        })
    }

    /// `ThresholdSwitchBlock.useItemOn`: any item but the Wrench opens the screen.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        if host.block(pos) != SWITCH {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        let held = host.player_equipment(player.uuid, EquipmentSlot::MainHand);
        if held.as_ref().is_some_and(|stack| &*stack.item == util::WRENCH) {
            return Flow::Continue;
        }
        // A click reaches `right_click_block` for each hand.
        if util::first_click(&*host, player.uuid, pos) {
            threshold_screen::open(host, player.uuid, pos);
        }
        Flow::Cancel
    }

    /// `ThresholdSwitchBlock.getSignal`: 15 on every side but the one it looks at, while on
    /// (`poweredAfterDelay`); never a direct (strong) signal.
    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        if let Some(looks) = target::looks(level, event.state)
            && looks.which == Which::Switch
            && !event.direct
        {
            let at = [event.pos.x, event.pos.y, event.pos.z];
            let lit = SIGNALS
                .lock()
                .ok()
                .and_then(|table| {
                    table.get(&(signal::level_index(event.dimension), at)).map(|&(on, _)| on)
                })
                .unwrap_or(false);
            event.signal = create_kinetics::rules::content_observer_target::signal_towards(
                util::dir(event.face),
                looks.direction(),
                lit,
            );
        }
        signal::mask(event);
    }

    /// `ThresholdSwitchBlock.isSignalSource`: always.
    fn is_signal_source(&self, level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        if target::looks(level, event.state).is_some_and(|looks| looks.which == Which::Switch) {
            event.source = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_entry_is_new_once_and_the_signal_is_kept() {
        let pos = [3, 4, 5];
        assert!(publish(7, pos, true));
        assert!(!publish(7, pos, false));
        assert_eq!(SIGNALS.lock().unwrap().get(&(7, pos)).map(|e| e.0), Some(false));
    }
}
