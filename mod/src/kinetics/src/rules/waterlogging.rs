//! Water in a block (`ProperWaterloggedBlock`): what a block placed into water holds, what it keeps when another block
//! takes its place, and what it leaves when it goes. Ported from Create (MIT, the Creators of Create), `mc1.21.1/dev`:
//! `foundation/block/ProperWaterloggedBlock` (`withWater`).
//!
//! No game types: the glue is `waterlogged` in `parts.rs`, `Adapter::set_block` and `util::clear_block`. Which blocks
//! have the property is `WATERLOGGED` in `tools/gen_content.py`.

/// `BlockStateProperties.WATERLOGGED`.
pub const WATERLOGGED: &str = "waterlogged";
pub const WATER: &str = "minecraft:water";
pub const AIR: &str = "minecraft:air";
/// The blocks that only grow or stand in water and hold a source of it themselves.
pub const ALWAYS_WET: [&str; 5] =
    ["minecraft:seagrass", "minecraft:tall_seagrass", "minecraft:kelp", "minecraft:kelp_plant", "minecraft:bubble_column"];

/// `level.getFluidState(pos).getType() == Fluids.WATER`: a source, not water running by. `level` and `waterlogged` are
/// the block's own properties.
pub fn holds_source(block: &str, level: Option<&str>, waterlogged: Option<&str>) -> bool {
    if block == WATER {
        return level.is_none_or(|level| level == "0");
    }
    waterlogged == Some("true") || ALWAYS_WET.contains(&block)
}

/// `withWater` for a block that takes the place of another: whether its state has to be made wet. `wet` is its own
/// `waterlogged`, `None` for a block without one. Only for blocks of this mod: a vanilla block is set as it was asked for.
pub fn takes_water(block: &str, wet: Option<&str>, source: bool) -> bool {
    source && wet == Some("false") && block.starts_with("create:")
}

/// `withWater` for air: what is left where a block goes. Water standing on its own goes too.
pub fn left_behind(waterlogged: Option<&str>) -> &'static str {
    if waterlogged == Some("true") { WATER } else { AIR }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_source_fills_a_block() {
        assert!(holds_source(WATER, Some("0"), None));
        assert!(!holds_source(WATER, Some("3"), None));
        assert!(!holds_source("minecraft:lava", Some("0"), None));
        assert!(!holds_source(AIR, None, None));
        // A composter's level says nothing about water.
        assert!(!holds_source("minecraft:composter", Some("0"), None));
        assert!(holds_source("create:shaft", None, Some("true")));
        assert!(!holds_source("create:shaft", None, Some("false")));
        assert!(holds_source("minecraft:seagrass", None, None));
    }

    #[test]
    fn water_stays_through_a_swap_where_the_new_block_can_hold_it() {
        assert!(takes_water("create:belt", Some("false"), true));
        assert!(!takes_water("create:belt", Some("false"), false));
        assert!(!takes_water("create:belt", Some("true"), true));
        // An encased shaft holds none.
        assert!(!takes_water("create:andesite_encased_shaft", None, true));
        assert!(!takes_water("minecraft:oak_stairs", Some("false"), true));
    }

    #[test]
    fn a_wet_block_leaves_its_water() {
        assert_eq!(left_behind(Some("true")), WATER);
        assert_eq!(left_behind(Some("false")), AIR);
        assert_eq!(left_behind(None), AIR);
    }
}
