//! How a moving structure draws one of its blocks (`ClientContraption`, `ContraptionEntityRenderer`).
//!
//! Create draws the block's model and then its block entity, made anew from the update tag it had when the structure
//! was assembled, with a kinetic one's speed set to 0. A block whose `MovementBehaviour` says
//! `disableBlockEntityRendering` has a renderer of its own for a structure instead.

use super::trains::train_doors::is_sliding_door;

/// Whether the block's own block entity renderer draws it on a structure.
pub fn draws_entity(name: &str) -> bool {
    let Some(path) = name.strip_prefix("create:") else { return false };
    // A sliding door's moving renderer is `sliding_door.rs`.
    if is_sliding_door(name) {
        return false;
    }
    !matches!(
        path,
        // `disableBlockEntityRendering`. (A Deployer has it too, but its moving renderer isn't ported: at rest it is
        // drawn by its block entity.)
        "mechanical_drill"
            | "mechanical_saw"
            | "mechanical_harvester"
            | "mechanical_roller"
            | "portable_storage_interface"
            | "portable_fluid_interface"
            | "blaze_burner"
            // Drawn by the carriage (`CarriageContraption.readBlockEntity`, `ControlsRenderer`).
            | "small_bogey"
            | "large_bogey"
            | "controls"
    )
}

/// Whether clients are sent the block entity's data with the structure: the ones it draws, and the Blaze Burner's
/// (its goggles).
pub fn sends_data(name: &str) -> bool {
    draws_entity(name) || name == "create:blaze_burner"
}

/// Whether the block entity draws all of the block, its model with it (this port's `ENTITYBLOCK_ANIMATED` blocks):
/// then the model isn't drawn a second time.
pub fn entity_is_whole(name: &str) -> bool {
    let Some(path) = name.strip_prefix("create:") else { return false };
    path.ends_with("_valve_handle")
        || matches!(
            path,
            "belt"
                | "carriage_anchor"
                | "cogwheel"
                | "copycat_panel"
                | "copycat_step"
                | "creative_motor"
                | "crushing_wheel"
                | "flywheel"
                | "gantry_shaft"
                | "hand_crank"
                | "item_vault"
                | "large_cogwheel"
                | "large_water_wheel"
                | "powered_shaft"
                | "shaft"
                | "turntable"
                | "water_wheel"
        )
}

/// Whether the block has a part that turns while the structure moves (a Drill's head, a Harvester's blade, a Roller's
/// wheel): its geometry can't be kept from frame to frame.
pub fn has_turning_part(name: &str) -> bool {
    matches!(name, "create:mechanical_drill" | "create:mechanical_harvester" | "create:mechanical_roller")
}

/// An angle in degrees, `rate` a tick for `ticks` ticks from `start`, within a turn. Worked out in f64: the clocks run
/// into the millions, where an f32 has no tenths of a degree left.
pub fn turned(start: f64, rate: f64, ticks: f64) -> f32 {
    (start + rate * ticks).rem_euclid(360.0) as f32
}

/// The phase for a part the game turns by its animation clock (`degrees = rate * animation + phase`), when it stood at
/// `angle` at the game time `since` and it is the game time `now` on the frame whose animation clock reads `animation`.
pub fn spin_phase(angle: f64, rate: f64, since: i64, now: f64, animation: f64) -> f32 {
    turned(angle, rate, now - since as f64 - animation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actors_have_renderers_of_their_own() {
        for name in ["create:mechanical_drill", "create:train_door", "create:mechanical_saw", "create:blaze_burner", "minecraft:chest"] {
            assert!(!draws_entity(name), "{name}");
        }
        for name in ["create:fluid_tank", "create:analog_lever", "create:copycat_step", "create:shaft"] {
            assert!(draws_entity(name), "{name}");
        }
        assert!(sends_data("create:blaze_burner"));
        assert!(!sends_data("create:mechanical_drill"));
    }

    #[test]
    fn a_tanks_model_is_drawn_and_a_shafts_is_not() {
        assert!(!entity_is_whole("create:fluid_tank"));
        assert!(entity_is_whole("create:shaft"));
        assert!(entity_is_whole("create:red_valve_handle"));
        assert!(!entity_is_whole("minecraft:shaft"));
    }

    #[test]
    fn the_phase_puts_a_part_where_the_game_time_says() {
        // 2.4 degrees a tick from 30 degrees at tick 304000; the client's own clock started much later.
        let (rate, since, animation) = (2.4, 304_000, 812.25);
        let phase = spin_phase(30.0, rate, since, 304_010.5, animation);
        let shown = turned(f64::from(phase), rate, animation);
        assert!((shown - (30.0 + 2.4 * 10.5)).abs() < 1e-3, "{shown}");
        // And it holds on later frames, whatever the clocks started at.
        let later = turned(f64::from(phase), rate, animation + 100.0);
        assert!((later - (30.0 + 2.4 * 110.5)).abs() < 1e-3, "{later}");
    }
}
