//! What the Wrench does to a block that has no use of its own for it (`WrenchItem.useOn`, `IWrenchable`; MIT, the Creators
//! of Create): sneaking picks the block up. A machine that turns, or does something else, answers the click itself, before this.

use crate::{Axis, Dir};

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

/// `IWrenchable.getRotatedBlockState`: how a click on `clicked` leaves the property that says which way a block lies. An
/// `axis` or a `facing` (`property`) goes round the clicked side's axis; a `horizontal` facing only turns from above or
/// below. `None` when the click changes nothing.
pub fn turned(property: &str, value: &str, horizontal: bool, clicked: Dir) -> Option<&'static str> {
    let next = match property {
        "axis" => super::encased::rotate_axis(Axis::from_name(value)?, clicked.axis()).name(),
        "facing" if horizontal && clicked.axis() != Axis::Y => return None,
        "facing" => super::drill::wrench_facing(Dir::from_name(value)?, clicked).name(),
        _ => return None,
    };
    (next != value).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_turns_a_block_round_the_side_it_hits() {
        assert_eq!(turned("axis", "x", false, Dir::Up), Some("z"));
        assert_eq!(turned("axis", "x", false, Dir::South), Some("y"));
        assert_eq!(turned("axis", "x", false, Dir::East), None, "along its own axis");
        assert_eq!(turned("facing", "north", false, Dir::Up), Some("east"));
        assert_eq!(turned("facing", "north", false, Dir::North), None);
        assert_eq!(turned("facing", "west", true, Dir::Down), Some("north"));
        assert_eq!(turned("facing", "west", true, Dir::South), None, "a press doesn't lie down");
    }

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
