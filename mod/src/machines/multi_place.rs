//! One click with a Fluid Tank or an Item Vault on the end of a wide one places the whole layer
//! (`FluidTankItem.tryMultiPlace`, `ItemVaultItem.tryMultiPlace`). The rules are
//! `create_kinetics::rules::multi_place`.
//!
//! Known differences from Create:
//! - The rest of the layer comes at the end of the tick, not at once: the game takes the clicked block's item from the
//!   hand only after this mod has heard of the block.
//! - A Deployer places the one block it was told to.

use std::sync::{LazyLock, Mutex, PoisonError};

use create_kinetics::rules::multi_place::{self as rules, Cell, Whole};
use create_kinetics::{Dir, Pos};

use mod_api::HostBlockStates;

use super::{fluid_tank, item_vault, symmetry_wand};
use crate::compat::{Adapter, Hooks, Host};

/// The module list wants a `Hooks` of every file; this one is called from `compat/world.rs` and `lib.rs`.
struct Shared;
impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

fn side(face: mod_api::BlockFace) -> Dir {
    match face {
        mod_api::BlockFace::Down => Dir::Down,
        mod_api::BlockFace::Up => Dir::Up,
        mod_api::BlockFace::North => Dir::North,
        mod_api::BlockFace::South => Dir::South,
        mod_api::BlockFace::West => Dir::West,
        _ => Dir::East,
    }
}

/// A layer waiting for the end of the tick.
struct Layer {
    player: mod_api::PlayerRef,
    dimension: &'static str,
    stack: mod_api::ItemStack,
    state: mod_api::BlockState,
    cells: Vec<Pos>,
}

static LAYERS: LazyLock<Mutex<Vec<Layer>>> = LazyLock::new(Default::default);

fn layers() -> std::sync::MutexGuard<'static, Vec<Layer>> {
    LAYERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `block` is one the layer of `item` already has (`FluidTankBlock.isTank`, `ItemVaultBlock.isVault`).
fn same(item: &str, block: &str) -> bool {
    if item == item_vault::ID { block == item_vault::ID } else { fluid_tank::is_tank(block) }
}

/// `ItemPart::on_block_placed_by`: a player placed a block by clicking `event.face` of another.
pub(crate) fn placed(host: &mut dyn mod_api::ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) {
    let Some(player) = event.placer else { return };
    let item = event.stack.item().id(&*host);
    let vault = item == item_vault::ID;
    if !vault && !fluid_tank::is_tank(&item) {
        return;
    }
    if player.is_secondary_use_active(&*host).unwrap_or(false) {
        return;
    }
    let clicked = side(event.face);
    let on = crate::util::add(event.pos, clicked.opposite().normal());
    let old = Adapter::Server(&mut *host);
    let whole: Option<Whole> = if vault { item_vault::whole(&old, on) } else { fluid_tank::whole(&old, &item, on) };
    let Some(whole) = whole else { return };
    let cells = rules::layer(whole, clicked, event.pos);
    if cells.is_empty() || symmetry_wand::in_hotbar(&old, player.uuid()) {
        return;
    }
    let dimension = old.dimension();
    layers().push(Layer { player, dimension, stack: event.stack.clone(), state: event.state, cells });
}

/// The layers of this level, once the hand has paid for the blocks clicked.
pub(crate) fn level_tick(host: &mut dyn mod_api::ServerHost) {
    let dimension = host.dimension();
    let mine: Vec<Layer> = layers().extract_if(.., |layer| layer.dimension == dimension).collect();
    for layer in mine {
        fill(host, &layer);
    }
}

fn fill(host: &mut dyn mod_api::ServerHost, layer: &Layer) -> Option<()> {
    let Layer { player, stack, state, cells, .. } = layer;
    let level = host.level(host.dimension())?;
    let item = stack.item().id(&*host);
    let creative = player.game_mode(&*host) == Some(mod_api::GameMode::Creative);
    // The hand that placed it still holds the rest.
    let living = host.living(player.entity())?;
    let held = |slot| living.equipment(&*host, slot).filter(|held| held.item() == stack.item()).map_or(0, |held| held.count());
    let main = held(mod_api::EquipmentSlot::MainHand);
    let (hand, holds) = match main {
        0 => (mod_api::Hand::Off, held(mod_api::EquipmentSlot::OffHand)),
        main => (mod_api::Hand::Main, main),
    };
    let found: Vec<(Pos, Cell)> = cells
        .iter()
        .map(|&pos| {
            let cell = match level.block_state(&*host, pos) {
                Some(there) if same(&item, &there.block().id(&*host)) => Cell::Same,
                Some(there) if host.block_states().replaceable(there).unwrap_or(false) => Cell::Free,
                _ => Cell::Taken,
            };
            (pos, cell)
        })
        .collect();
    for pos in rules::to_fill(&found, (!creative).then_some(holds)) {
        // `BlockItem.canPlace`: nobody stands in the way.
        if level.is_unobstructed(&*host, pos, *state) != Ok(false) {
            super::cog_placement::place_with(host, hand, stack, *player, pos, *state, Some(rules::QUIET));
        }
    }
    Some(())
}
