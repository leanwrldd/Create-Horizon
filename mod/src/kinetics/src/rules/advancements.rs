//! Create's advancements (`AllAdvancements`, `AdvancementBehaviour`): the ones a machine or an act awards (the others are
//! won by holding an item, which the game sees by itself), and the blocks that remember who placed them.
//!
//! The advancements themselves are `tools/content/advancements.py`. A trailing row of noughts in an id is Create's: it moves
//! the advancement on the page.

use crate::{Axis, Pos};

pub const ANDESITE_CASING: &str = "andesite_casing";
pub const PRESS: &str = "mechanical_press";
pub const ENCASED_FAN: &str = "encased_fan";
pub const FAN_PROCESSING: &str = "fan_processing";
pub const SAW_PROCESSING: &str = "saw_processing";
pub const COMPACTING: &str = "compacting";
pub const BELT: &str = "belt";
pub const FUNNEL: &str = "funnel";
pub const CHUTE: &str = "chute";
pub const MIXER: &str = "mechanical_mixer";
pub const WATER_WHEEL: &str = "water_wheel";
pub const WINDMILL: &str = "windmill";
pub const COGS: &str = "shifting_gears";
pub const MILLSTONE: &str = "millstone";
pub const SUPER_GLUE: &str = "super_glue";
pub const CONTRAPTION_ACTORS: &str = "contraption_actors";
pub const PSI: &str = "portable_storage_interface";
pub const STRESSOMETER: &str = "stressometer";
pub const CUCKOO_CLOCK: &str = "cuckoo_clock";
pub const WINDMILL_MAXED: &str = "windmill_maxed";
pub const EJECTOR_MAXED: &str = "ejector_maxed";
pub const PULLEY_MAXED: &str = "pulley_maxed";
pub const CART_PICKUP: &str = "cart_pickup";
pub const ANVIL_PLOUGH: &str = "anvil_plough";
pub const LAVA_WHEEL: &str = "lava_wheel_00000";
pub const HAND_CRANK: &str = "hand_crank_000";
pub const FUNNEL_KISS: &str = "belt_funnel_kiss";
pub const STRESSOMETER_MAXED: &str = "stressometer_maxed";
pub const PACKAGER: &str = "packager";
pub const STOCK_TICKER: &str = "stock_ticker";
pub const FROGPORT: &str = "frogport";
pub const TABLE_CLOTH_SHOP: &str = "table_cloth_shop";
pub const FACTORY_GAUGE: &str = "factory_gauge";
pub const CARDBOARD_ARMOR: &str = "cardboard_armor";
pub const PACKAGE_CHUTE_THROW: &str = "package_chute_throw";
pub const CARDBOARD_ARMOR_TRIM: &str = "cardboard_armor_trim";
pub const COPPER_CASING: &str = "copper_casing";
pub const SPOUT: &str = "spout";
pub const DRAIN: &str = "drain";
pub const STEAM_ENGINE: &str = "steam_engine";
pub const STEAM_WHISTLE: &str = "steam_whistle";
pub const BACKTANK: &str = "backtank";
pub const DIVING_SUIT: &str = "diving_suit";
pub const PUMP: &str = "mechanical_pump_0";
pub const GLASS_PIPE: &str = "glass_pipe";
pub const WATER_SUPPLY: &str = "water_supply";
pub const HOSE_PULLEY: &str = "hose_pulley";
pub const HONEY_DRAIN: &str = "honey_drain";
pub const HOSE_PULLEY_LAVA: &str = "hose_pulley_lava";
pub const STEAM_ENGINE_MAXED: &str = "steam_engine_maxed";
pub const FOODS: &str = "foods";
pub const DIVING_SUIT_LAVA: &str = "diving_suit_lava";
pub const CHAINED_DRAIN: &str = "chained_drain";
pub const CROSS_STREAMS: &str = "cross_streams";
pub const PIPE_ORGAN: &str = "pipe_organ";
pub const BRASS_CASING: &str = "brass_casing";
pub const DEPLOYER: &str = "deployer";
pub const SPEED_CONTROLLER: &str = "speed_controller";
pub const MECHANICAL_ARM: &str = "mechanical_arm";
pub const CRAFTER: &str = "mechanical_crafter";
pub const CRUSHING_WHEEL: &str = "crushing_wheel";
pub const HAUNTED_BELL: &str = "haunted_bell";
pub const CLOCKWORK_BEARING: &str = "clockwork_bearing";
pub const DISPLAY_LINK: &str = "display_link";
pub const POTATO_CANNON: &str = "potato_cannon";
pub const EXTENDO_GRIP: &str = "extendo_grip";
pub const LINKED_CONTROLLER: &str = "linked_controller";
pub const ARM_BLAZE_BURNER: &str = "arm_blaze_burner";
pub const CRUSHER_MAXED: &str = "crusher_maxed_0000";
pub const ARM_MANY_TARGETS: &str = "arm_many_targets";
pub const POTATO_CANNON_COLLIDE: &str = "potato_cannon_collide";
pub const SELF_DEPLOYING: &str = "self_deploying";
pub const FIST_BUMP: &str = "fist_bump";
pub const CRAFTER_LAZY: &str = "crafter_lazy_000";
pub const EXTENDO_GRIP_DUAL: &str = "extendo_grip_dual";
pub const MUSICAL_ARM: &str = "musical_arm";
pub const TRAIN_CASING: &str = "train_casing_00";
pub const TRAIN: &str = "train";
pub const CONDUCTOR: &str = "conductor";
pub const SIGNAL: &str = "track_signal";
pub const DISPLAY_BOARD: &str = "display_board_0";
pub const TRAIN_WHISTLE: &str = "train_whistle";
pub const TRAIN_PORTAL: &str = "train_portal";
pub const TRACK_CRAFTING: &str = "track_crafting_factory";
pub const LONG_TRAIN: &str = "long_train";
pub const LONG_TRAVEL: &str = "long_travel";
pub const TRAIN_ROADKILL: &str = "train_roadkill";
pub const RED_SIGNAL: &str = "red_signal";
pub const TRAIN_CRASH: &str = "train_crash";
pub const TRAIN_CRASH_BACKWARDS: &str = "train_crash_backwards";

/// `registerAwardables`: what each block can award to the player who placed it.
const OWNED: &[(&str, &[&str])] = &[
    ("andesite_belt_funnel", &[FUNNEL]),
    ("andesite_funnel", &[FUNNEL]),
    ("brass_belt_funnel", &[FUNNEL]),
    ("brass_funnel", &[FUNNEL]),
    ("chute", &[CHUTE]),
    ("smart_chute", &[CHUTE]),
    ("clockwork_bearing", &[CLOCKWORK_BEARING, CONTRAPTION_ACTORS]),
    ("windmill_bearing", &[WINDMILL, WINDMILL_MAXED, CONTRAPTION_ACTORS]),
    ("copper_backtank", &[BACKTANK]),
    ("netherite_backtank", &[BACKTANK]),
    ("creative_fluid_tank", &[STEAM_ENGINE_MAXED, PIPE_ORGAN]),
    ("fluid_tank", &[STEAM_ENGINE_MAXED, PIPE_ORGAN]),
    ("crushing_wheel", &[CRUSHING_WHEEL, CRUSHER_MAXED]),
    ("cuckoo_clock", &[CUCKOO_CLOCK]),
    ("mysterious_cuckoo_clock", &[CUCKOO_CLOCK]),
    (
        "deployer",
        &[TRAIN_CASING, ANDESITE_CASING, BRASS_CASING, COPPER_CASING, FIST_BUMP, DEPLOYER, SELF_DEPLOYING],
    ),
    ("display_link", &[DISPLAY_LINK, DISPLAY_BOARD]),
    ("encased_fan", &[ENCASED_FAN, FAN_PROCESSING]),
    ("factory_gauge", &[FACTORY_GAUGE]),
    ("fluid_pipe", &[WATER_SUPPLY, CROSS_STREAMS, HONEY_DRAIN]),
    ("smart_fluid_pipe", &[WATER_SUPPLY, CROSS_STREAMS, HONEY_DRAIN]),
    ("fluid_valve", &[WATER_SUPPLY, CROSS_STREAMS, HONEY_DRAIN]),
    ("mechanical_pump", &[PUMP, WATER_SUPPLY, CROSS_STREAMS, HONEY_DRAIN]),
    ("hose_pulley", &[HOSE_PULLEY, HOSE_PULLEY_LAVA]),
    ("item_drain", &[DRAIN, CHAINED_DRAIN]),
    ("large_water_wheel", &[LAVA_WHEEL, WATER_WHEEL]),
    ("water_wheel", &[LAVA_WHEEL, WATER_WHEEL]),
    ("mechanical_arm", &[ARM_BLAZE_BURNER, ARM_MANY_TARGETS, MECHANICAL_ARM, MUSICAL_ARM]),
    ("mechanical_crafter", &[CRAFTER, CRAFTER_LAZY]),
    ("mechanical_mixer", &[MIXER]),
    ("mechanical_press", &[PRESS, COMPACTING, TRACK_CRAFTING]),
    ("mechanical_saw", &[SAW_PROCESSING]),
    ("millstone", &[MILLSTONE]),
    ("package_frogport", &[FROGPORT]),
    ("packager", &[PACKAGER]),
    ("portable_fluid_interface", &[PSI]),
    ("portable_storage_interface", &[PSI]),
    ("repackager", &[PACKAGER]),
    ("rotation_speed_controller", &[SPEED_CONTROLLER]),
    ("spout", &[SPOUT, FOODS]),
    ("steam_engine", &[STEAM_ENGINE]),
    ("steam_whistle", &[STEAM_WHISTLE]),
    ("stressometer", &[STRESSOMETER, STRESSOMETER_MAXED]),
    ("track_station", &[CONTRAPTION_ACTORS, TRAIN, LONG_TRAIN, CONDUCTOR]),
    // `LinearActuatorBlockEntity` and the other movers.
    ("cart_assembler", &[CONTRAPTION_ACTORS]),
    ("elevator_pulley", &[CONTRAPTION_ACTORS]),
    ("gantry_carriage", &[CONTRAPTION_ACTORS]),
    ("mechanical_bearing", &[CONTRAPTION_ACTORS]),
    ("mechanical_piston", &[CONTRAPTION_ACTORS]),
    ("rope_pulley", &[CONTRAPTION_ACTORS, PULLEY_MAXED]),
    ("sticky_mechanical_piston", &[CONTRAPTION_ACTORS]),
];

/// What the block `id` (with its `create:`) can award to whoever placed it. Empty: it remembers nobody.
pub fn awards_of(id: &str) -> &'static [&'static str] {
    let Some(id) = id.strip_prefix("create:") else { return &[] };
    OWNED.iter().find(|(block, _)| *block == id).map_or(&[], |(_, awards)| awards)
}

/// `Contraption.containsBlockBreakers`: a drill, saw, plough, roller (`BlockBreakingMovementBehaviour`) or harvester.
pub fn breaks_blocks(id: &str) -> bool {
    matches!(
        id.strip_prefix("create:"),
        Some("mechanical_drill" | "mechanical_saw" | "mechanical_plough" | "mechanical_roller" | "mechanical_harvester")
    )
}

/// `CogWheelBlock.triggerShiftingGearsAdvancement`: where a cogwheel of the other size meshes with one on `axis`.
pub fn meshing_corners(axis: Axis) -> Vec<Pos> {
    let across: Vec<usize> = (0..3).filter(|i| *i != axis.index()).collect();
    let mut corners = Vec::new();
    for a in [-1, 1] {
        for b in [-1, 1] {
            let mut corner = [0; 3];
            corner[across[0]] = a;
            corner[across[1]] = b;
            corners.push(corner);
        }
    }
    corners
}

/// The casing advancement for what a deployer or a hand made by applying one item to a block
/// (`ManualApplicationRecipe.awardAdvancements`).
pub fn casing(made: &str) -> Option<&'static str> {
    match made.strip_prefix("create:")? {
        "andesite_casing" => Some(ANDESITE_CASING),
        "brass_casing" => Some(BRASS_CASING),
        "copper_casing" => Some(COPPER_CASING),
        "railway_casing" => Some(TRAIN_CASING),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machines_remember_their_owner() {
        assert_eq!(awards_of("create:mechanical_press"), [PRESS, COMPACTING, TRACK_CRAFTING]);
        assert!(awards_of("create:shaft").is_empty() && awards_of("minecraft:stone").is_empty());
        let mut blocks: Vec<&str> = OWNED.iter().map(|(block, _)| *block).collect();
        blocks.sort_unstable();
        blocks.dedup();
        assert_eq!(blocks.len(), OWNED.len());
    }

    #[test]
    fn casings() {
        assert_eq!(casing("create:railway_casing"), Some("train_casing_00"));
        assert_eq!(casing("create:cogwheel"), None);
    }
}
