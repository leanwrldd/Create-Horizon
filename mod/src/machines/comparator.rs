//! Comparators beside Create's machines (`hasAnalogOutputSignal`, `getAnalogOutputSignal`): Backtank, Basin, Blaze Burners, Depot,
//! Weighted Ejector, Fluid Tank, Frogport, Postbox, Speedometer and Stressometer, Item Drain, Spout, Packager and Repackager. The
//! numbers are `create_kinetics::rules::comparator`.
//!
//! The hook that asks has only the level, which can't read a block entity: [`observe`] looks at each machine after its tick, keeps
//! the reading in [`READINGS`] and tells the comparators when it changed (as `BlockEntity.setChanged` does), so a reading is at
//! most a tick old. A burner's is in its block state.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::basin::HeatLevel;
use create_kinetics::rules::comparator as rules;
use create_kinetics::rules::{backtank as air, frogport as port, item_vault};

use super::{backtank, basin, burner, diodes_signal as signal, fluid_tank, frogport, gauges, item_drain, packager, postbox};
use super::{spout, spout_fill, weighted_ejector};
use crate::compat::{
    AnalogOutputEvent, HasAnalogOutputEvent, Hooks, Host, ItemStack, LevelHost, ModBlockEntity, ServerTickEvent, ServerTickPhase,
};
use crate::{depot, util};

/// Ticks a reading is kept for a machine that no longer ticks.
const MAX_AGE: i64 = 40;

struct Comparator;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Comparator)
}

/// What each machine reads, and when it was last looked at.
static READINGS: LazyLock<Mutex<HashMap<(u8, Pos), (i32, i64)>>> = LazyLock::new(Mutex::default);
static NOW: AtomicI64 = AtomicI64::new(0);

fn readings() -> MutexGuard<'static, HashMap<(u8, Pos), (i32, i64)>> {
    READINGS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the reading of `block` comes out of [`READINGS`].
fn is_read(block: &str) -> bool {
    matches!(
        block,
        depot::ID | basin::ID | weighted_ejector::ID | frogport::ID | item_drain::ID | spout::ID | packager::PACKAGER | packager::REPACKAGER
    ) || backtank::is_block(block)
        || fluid_tank::is_tank(block)
        || gauges::IDS.contains(&block)
        || postbox::is_postbox(block)
}

/// `ItemHelper.calcRedstoneFromInventory` of slots that hold a stack each.
fn slots(host: &dyn Host, items: &[Option<ItemStack>]) -> i32 {
    let stacks = || items.iter().flatten().filter(|stack| stack.count > 0);
    let fullness = stacks().map(|stack| stack.count as f32 / host.max_stack_size(&stack.item).unwrap_or(64).clamp(1, 64) as f32).sum();
    item_vault::comparator_signal(fullness, stacks().count(), items.len())
}

fn reading(host: &dyn Host, level: u8, pos: Pos, entity: &ModBlockEntity) -> Option<i32> {
    let nbt = &entity.nbt;
    let present = || entity.items.iter().flatten().map(|stack| stack.count).sum::<u32>();
    Some(match &*entity.id {
        // The nine input slots only.
        basin::ID => slots(host, entity.items.get(..9)?),
        depot::ID => {
            let held = entity.items.first().and_then(Option::as_ref);
            rules::depot(present(), held.map_or(64, |stack| host.max_stack_size(&stack.item).unwrap_or(64) as u32))
        }
        weighted_ejector::ID => rules::depot(present(), util::int(nbt, weighted_ejector::SCROLL).max(0) as u32),
        spout::ID => rules::level_of(spout_fill::tank_of(nbt).1, 1000),
        item_drain::ID => rules::level_of(spout_fill::tank_of(nbt).1, 1500),
        packager::PACKAGER | packager::REPACKAGER => i32::from(packager::read(nbt).analog_output(util::game_time(host))),
        id if id == frogport::ID || postbox::is_postbox(id) => {
            i32::from(port::comparator(entity.items.iter().flatten().filter(|stack| stack.count > 0).count()))
        }
        id if backtank::is_block(id) => rules::level_of(util::int(nbt, backtank::AIR), air::max_air(util::int(nbt, backtank::CAPACITY))),
        id if gauges::IDS.contains(&id) => rules::dial(util::float(nbt, gauges::VALUE).unwrap_or(0.0)),
        id if fluid_tank::is_tank(id) => {
            let (controller, amount, capacity) = fluid_tank::fill_of(nbt, pos, id);
            if controller == pos {
                rules::level_of(amount, capacity)
            } else {
                // The rest of a tank reads what its controller does.
                readings().get(&(level, controller))?.0
            }
        }
        _ => return None,
    })
}

/// Called after every tick of one of Create's block entities, on the server.
pub(crate) fn observe(host: &mut dyn Host, pos: Pos, entity: &ModBlockEntity) {
    if !is_read(&entity.id) {
        return;
    }
    let level = signal::host_level(&*host);
    let Some(now) = reading(&*host, level, pos, entity) else { return };
    let before = readings().insert((level, pos), (now, NOW.load(Ordering::Relaxed)));
    if before.map(|(reading, _)| reading) != Some(now) {
        let dimension = host.dimension();
        host.update_output_neighbors(dimension, pos);
    }
}

/// The reading that is in the state of a Blaze Burner.
fn of_state(level: &dyn LevelHost, event: &AnalogOutputEvent) -> Option<i32> {
    match event.block {
        burner::ID => {
            let heat = signal::choice(level, event.state, "blaze", &HeatLevel::ALL.map(HeatLevel::name))?;
            Some(i32::from(HeatLevel::from_name(heat)?.analog_output()))
        }
        burner::LIT => Some(rules::lit_burner(signal::choice(level, event.state, "flame_type", &["soul"]).is_some())),
        _ => None,
    }
}

impl Hooks for Comparator {
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        if is_read(event.block) || matches!(event.block, burner::ID | burner::LIT) {
            event.output = true;
        }
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        if let Some(reading) = of_state(level, event) {
            event.output = reading;
        } else if is_read(event.block) {
            let place = (signal::level_index(event.dimension), [event.pos.x, event.pos.y, event.pos.z]);
            event.output = readings().get(&place).map_or(0, |(reading, _)| *reading);
        }
    }

    /// Forgets the machines that stopped ticking.
    fn server_tick(&self, _: &mut dyn Host, event: &mut ServerTickEvent<'_>) {
        if let ServerTickPhase::ServerTickStart { world_running: true } = event.phase {
            let now = NOW.fetch_add(1, Ordering::Relaxed) + 1;
            if now % MAX_AGE == 0 {
                readings().retain(|_, (_, seen)| now - *seen < MAX_AGE);
            }
        }
    }
}
