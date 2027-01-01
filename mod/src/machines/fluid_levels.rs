//! The levels the fluids in Basins, Spouts, Item Drains and Fluid Tanks were last drawn at, so that they rise and fall
//! instead of jumping. The rules are `create_kinetics::rules::fluid_level`.
//!
//! Known difference from Create: a tank on a moving structure shows its level as it is (it is drawn at its place in the
//! structure, which two structures can share).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::fluid_level::{Kind, Level, follow};

use crate::compat::{BlockEntityDraw, Hooks};

/// The module list wants a `Hooks` of every file; this one is called by the blocks that draw a fluid.
struct Shared;
impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// By whether it is in a Ponder scene, the block's place and the tank's number.
type Key = (bool, Pos, u8);

static LEVELS: LazyLock<Mutex<HashMap<Key, Level>>> = LazyLock::new(Mutex::default);

/// How the tank `tank` of the block at `pos` looks in this draw, when it is `target` full of `fluid`. The draw may only be
/// kept once the level [`settled`](Level::settled).
pub(super) fn level(draw: &BlockEntityDraw, pos: Pos, tank: u8, fluid: Option<&str>, target: f32, kind: Kind) -> Level {
    let now = draw.game_time as f64 + f64::from(draw.partial);
    if draw.carried {
        return follow(None, fluid, target, now, kind);
    }
    let mut levels = LEVELS.lock().unwrap_or_else(PoisonError::into_inner);
    if levels.len() > 2048 {
        levels.retain(|_, level| (now - level.time()).abs() < 200.0);
    }
    let key = (draw.in_scene, pos, tank);
    let level = follow(levels.get(&key), fluid, target, now, kind);
    levels.insert(key, level.clone());
    level
}
