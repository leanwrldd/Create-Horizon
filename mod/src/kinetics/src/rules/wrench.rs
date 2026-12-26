//! What the Wrench does to a block that has no use of its own for it (`WrenchItem.useOn`, `IWrenchable`; MIT, the Creators
//! of Create): sneaking picks the block up. A machine that turns, or does something else, answers the click itself, before this.

/// The tag of other blocks a sneaking Wrench picks up (`AllBlockTags.WRENCH_PICKUP`): bars, vanilla's redstone, rails.
pub const PICKUP_TAG: &str = "create:wrench_pickup";

/// The `IWrenchable` blocks that nothing else in the port answers for.
const PLAIN: &[&str] = &[
    "andesite_casing",
    "andesite_door",
    "andesite_ladder",
    "andesite_scaffolding",
    "brass_casing",
    "brass_door",
    "brass_ladder",
    "brass_scaffolding",
    "clipboard",
    "controls",
    "copper_backtank",
    "copper_casing",
    "copper_door",
    "copper_ladder",
    "copper_scaffolding",
    "framed_glass_door",
    "framed_glass_trapdoor",
    "item_drain",
    "large_bogey",
    "metal_bracket",
    "netherite_backtank",
    "railway_casing",
    "refined_radiance_casing",
    "shadow_steel_casing",
    "small_bogey",
    "spout",
    "track",
    "track_observer",
    "track_station",
    "train_door",
    "train_trapdoor",
    "wooden_bracket",
];

/// Whether `block` is one of Create's that the Wrench knows, and that has no use of its own for it.
pub fn is_plain(block: &str) -> bool {
    block.strip_prefix("create:").is_some_and(|id| PLAIN.binary_search(&id).is_ok() || id.ends_with("_postbox"))
}

/// Whether a click with the Wrench on the block's top or bottom turns it a quarter (`getRotatedBlockState`: the blocks here
/// with `HORIZONTAL_FACING` that don't take the click for something else first).
pub fn turns(block: &str) -> bool {
    matches!(block, "create:controls" | "create:copper_backtank" | "create:netherite_backtank")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wrench_knows_creates_blocks_and_not_the_rest() {
        assert!(PLAIN.is_sorted(), "looked up by halves");
        for block in ["andesite_casing", "train_door", "spout", "white_postbox", "track"] {
            assert!(is_plain(&format!("create:{block}")), "{block}");
        }
        // Not `IWrenchable`: a click with the Wrench is like any other. The bars are in the tag.
        for block in ["brown_toolbox", "white_seat", "analog_lever", "haunted_bell", "framed_glass", "andesite_bars"] {
            assert!(!is_plain(&format!("create:{block}")), "{block}");
        }
        assert!(!is_plain("minecraft:spout"));
    }

    #[test]
    fn only_blocks_it_knows_turn() {
        assert!(turns("create:controls") && is_plain("create:controls"));
        assert!(!turns("create:andesite_door"), "a door opens");
    }
}
