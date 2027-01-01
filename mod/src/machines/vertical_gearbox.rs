//! Vertical Gearbox (`VerticalGearboxItem`): an item that places a `create:gearbox` turned onto
//! its side. Its axis is the one the shaft ends beside it do not use, or, with none, the one
//! across the player's view. The rules are `create_kinetics::rules::vertical_gearbox`.
//!
//! Known differences from Create:
//! - The item has Create's own name and model, and places the plain Gearbox block
//!   (`"place_block": "create:gearbox"`); the crafting recipes are Create's
//!   (`vertical_gearbox` and the two conversions).

use create_kinetics::rules::vertical_gearbox as rules;
use create_kinetics::Dir;
use create_kinetics::rules::line_up::preferred_horizontal;
use crate::compat::{BlockStateId, Hooks, LevelHost, StateForPlacementEvent};
use crate::line_up::Placing;

const ID: &str = "create:vertical_gearbox";

struct VerticalGearbox;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(VerticalGearbox)
}

impl Hooks for VerticalGearbox {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        if context.item != ID {
            return None;
        }
        let it = Placing::of(event);
        let axis = rules::axis(preferred_horizontal(it.shaft()).map(Dir::axis), it.stance.horizontal);
        level
            .state_with_property(event.state, "axis", axis.name())
            .map(Some)
    }
}
