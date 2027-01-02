//! One right click that reaches a block more than once. No game types.
//!
//! On Horizon's `right_click_block` hook a click is heard once for each hand the game tries (the
//! main hand, and the off hand when the main hand's turn consumed nothing, which a cancelled
//! click doesn't). The v1 event doesn't say which hand it is for, so a block that must act once
//! per click remembers the last click it took and drops the repeat: same player, same block,
//! within a tick of it. The glue keeps the memory (per player); this is the decision.
//!
//! No Create counterpart: Create's click is consumed on the first hand.

use super::trains::train_doors;
use super::cart_assembler::RailType;
use super::{copycat, deployer, encased, logistics_item, seat, toolbox, wheel_material};
use crate::{Dir, Pos};

/// Ticks after a taken click in which the same click, heard again, is its repeat. The two calls
/// of one click arrive together; the client's own repeat while the button is held is four ticks.
pub const WINDOW: i64 = 1;

/// A click a block took: when (game time) and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    pub tick: i64,
    pub pos: Pos,
}

/// Whether a click at `tick` on `pos` is the rest of `last`, the click this player's last block
/// took (none if they haven't taken one). A game time that went back (another world, a reload)
/// is a new click.
pub fn is_repeat(last: Option<Click>, tick: i64, pos: Pos) -> bool {
    last.is_some_and(|last| last.pos == pos && within(last.tick, tick))
}

/// Whether anything happening at `tick` is the rest of `last`, wherever it was: the item use the
/// client sends after a click a block took (a bucket's own use) has no position.
pub fn is_repeat_anywhere(last: Option<Click>, tick: i64) -> bool {
    last.is_some_and(|last| within(last.tick, tick))
}

/// Whether the off hand's turn of a click at `tick` comes to nothing, because the main hand's turn did something at `took`
/// (none if this player's main hand hasn't done anything). The client gives the off hand its turn when it saw the main
/// hand's do nothing, and it doesn't see what only the server decides: a bearing turned with the Wrench would also be
/// started by the empty off hand.
pub fn off_hand_is_late(took: Option<i64>, tick: i64) -> bool {
    took.is_some_and(|took| within(took, tick))
}

fn within(taken: i64, now: i64) -> bool {
    (0..=WINDOW).contains(&(now - taken))
}

/// Most ticks between two calls of a use button held down on one block. The client repeats a held
/// use every four ticks (`Minecraft.rightClickDelay`); one more for the packets straddling a tick.
pub const HELD_GAP: i64 = 5;

/// Whether a click at `tick` on `pos` is the use button still held since `last`, the last click
/// this player's button made on a block (heard, whether it acted or not). A depot answers one
/// press once: without this a held button takes back, every other repeat, what the press put down
/// (play-test 2026-12-08). Create's own depot flips on a held button too; that's left out here.
pub fn is_held(last: Option<Click>, tick: i64, pos: Pos) -> bool {
    last.is_some_and(|last| last.pos == pos && (0..=HELD_GAP).contains(&(tick - last.tick)))
}

/// Most ticks between two calls of an attack button held down on one block: after a block that breaks at once a creative
/// player's client waits five ticks (`MultiPlayerGameMode.destroyDelay`), and one more for the packets.
pub const HELD_ATTACK_GAP: i64 = 7;

/// [`is_held`] for the attack button.
pub fn is_held_attack(last: Option<Click>, tick: i64, pos: Pos) -> bool {
    last.is_some_and(|last| last.pos == pos && (0..=HELD_ATTACK_GAP).contains(&(tick - last.tick)))
}

/// Whether the held item's own `useOn` (`ItemPart::use_on`) runs the old `use_item_on` hook for a click.
/// A sneaking player's held item skips the block's `useItemOn`, so it always does. For a click that isn't
/// sneaking, a block of Create's own already heard it through its block part (running it again would
/// repeat the handlers), but any other block (a vanilla sapling under the Tree Fertilizer, a vanilla
/// block under a Filter) has no part and the item is the only way the hook hears the click.
pub fn item_use_reaches_old_hook(sneaking: bool, clicked_block: &str) -> bool {
    sneaking || !clicked_block.starts_with("create:")
}

/// Whether the block `block` takes a click with the block item `item` instead of letting it be placed (`useItemOn`), for a
/// player who isn't sneaking and clicks its side `face`: planks on a Water Wheel, a casing on a shaft, cogwheel, belt or
/// pipe, anything on top of a Depot. A client asks it, so it doesn't show the item placed and one fewer in the hand; the
/// server still decides, and may place the item after all (planks of the wood the wheel already is, a block on a Copycat
/// that has its material). The value boxes, which take any item too, are `value_box_blocks::hit_box`.
pub fn block_takes(block: &str, item: &str, face: Option<Dir>) -> bool {
    match block {
        // `DepotBlock` and `EjectorBlock`: `SharedDepotBlockMethods.onUse`. The Arm picks them as its targets.
        "create:depot" | "create:weighted_ejector" => face == Some(Dir::Up) && item != "create:mechanical_arm",
        // `ElevatorContactBlock.useItemOn`: it opens, whatever is held.
        "create:elevator_contact" => item != "create:wrench",
        // `PlacardBlock.useItemOn` and `PackagerBlock.useItemOn` let nothing through but what goes on a packager.
        "create:placard" => true,
        // `ToolboxBlock.useItemOn`: it opens, whatever is held.
        box_ if toolbox::is_toolbox(box_) => item != "create:wrench",
        // `SlidingDoorBlock.useWithoutItem`.
        door if train_doors::is_sliding_door(door) => true,
        // `FactoryPanelBlock.useItemOn`: a click beside the panels' boxes is taken too.
        "create:factory_gauge" | "create:item_hatch" => true,
        // `ContraptionControlsBlock.useWithoutItem` and `DisplayLinkBlock.useWithoutItem`.
        "create:contraption_controls" | "create:display_link" => item != "create:wrench",
        // These open their screen: `StationBlock`, `ThresholdSwitchBlock`, `RedstoneRequesterBlock`, `ClipboardBlock`; the last two
        // flip (`ToggleLatchBlock`).
        "create:track_station" | "create:stockpile_switch" | "create:redstone_requester" | "create:clipboard"
        | "create:powered_latch" | "create:powered_toggle_latch" => item != "create:wrench",
        // `StockTickerBlock.useItemOn`: a linked item is tuned to the ticker instead.
        "create:stock_ticker" => item != "create:wrench" && !logistics_item::is_linked_item(item),
        // `FrogportBlock.useItemOn` and `PostboxBlock.useItemOn`: the screen opens, whatever is held.
        "create:package_frogport" => true,
        // `SchematicTableBlock.useWithoutItem` and `SchematicannonBlock.useWithoutItem`: their menus, whatever is held.
        "create:schematic_table" | "create:schematicannon" => true,
        box_ if box_.ends_with("_postbox") => true,
        "create:hand_crank" | "create:analog_lever" | "create:desk_bell" | "create:lectern_controller" => true,
        // `SeatBlock.useItemOn`: the player sits down.
        seat if seat::colour_of_block(seat).is_some() => true,
        // `TableClothBlock.useItemOn`: the item goes on sale. Another cloth is put beside it (`placement_helpers`).
        cloth if cloth.ends_with("_table_cloth") => face != Some(Dir::Down) && !item.ends_with("_table_cloth"),
        "create:packager" | "create:repackager" => {
            !matches!(item, "create:stock_link" | "create:factory_gauge" | "create:package_frogport")
        }
        "create:copycat_panel" | "create:copycat_step" => copycat::accepted(item, face, block == "create:copycat_panel").is_some(),
        "create:water_wheel" | "create:large_water_wheel" | "create:water_wheel_structure" => wheel_material::wood_of(item).is_some(),
        "create:belt" => matches!(item, "create:andesite_casing" | "create:brass_casing" | "create:shaft"),
        "create:fluid_pipe" => item == "create:copper_casing",
        _ => encased::encased_by(item, block).is_some(),
    }
}

/// [`block_takes`] for the blocks whose answer hangs on their state: `property` reads it, and `hit` is where the click met the
/// block, from its corner.
pub fn state_takes(block: &str, item: &str, face: Option<Dir>, hit: [f64; 3], property: &dyn Fn(&str) -> Option<String>) -> bool {
    let facing = || property("facing").as_deref().and_then(Dir::from_name);
    match block {
        // `MechanicalCrafterBlock.useItemOn`: the front takes an ingredient.
        "create:mechanical_crafter" => {
            face.is_some() && face == facing() && !matches!(item, "create:wrench" | "create:mechanical_arm")
        }
        // `DeployerBlock.useItemOn`: the hand takes what it will use. Another Deployer is put beside it (`placement_helpers`).
        "create:deployer" => {
            !matches!(item, "create:wrench" | "create:deployer")
                && facing().is_some_and(|facing| deployer::is_hand(deployer::along_from_back(facing, hit, [0; 3])))
        }
        // `CartAssemblerBlock.useItemOn`: another kind of rail.
        "create:cart_assembler" => {
            RailType::of_block(item).is_some_and(|rail| property("rail_type").is_some_and(|now| now != rail.name()))
        }
        _ => false,
    }
}

/// Whether the block takes a sneaking player's click with `item` too: the Item Hatch
/// (`ItemHatchHandler.useOnItemHatchIgnoresSneak`), and a Toolbox, which links the hotbar slot.
pub fn takes_sneaking(block: &str, item: &str) -> bool {
    (block == "create:item_hatch" || toolbox::is_toolbox(block)) && item != "create:wrench"
}

/// `BracketBlockItem.useOn`: a Bracket goes on a shaft, a cogwheel or a pipe and is never placed as a block, sneaking or
/// not.
pub fn never_placed(item: &str) -> bool {
    matches!(item, "create:wooden_bracket" | "create:metal_bracket")
}

/// The items whose click never uses the block (`event.setUseBlock(FALSE)`): a Funnel goes onto a chest without opening it
/// (`FunnelItem.funnelItemAlwaysPlacesWhenUsed`), Super Glue sticks to it (`SuperGlueItem.glueItemAlwaysPlacesWhenUsed`; a
/// chassis takes the glue itself) and a Display Link picks it (`ClickToLinkBlockItem.linkableItemAlwaysPlacesWhenUsed`).
pub fn skips_block(item: &str, block: &str) -> bool {
    match item {
        "create:andesite_funnel" | "create:brass_funnel" => true,
        "create:super_glue" => !crate::rules::chassis::is_chassis(block),
        "create:display_link" => block != item,
        _ => false,
    }
}

/// Blocks whose own click (`useWithoutItem`) comes before that of the item in hand: a Clipboard opens their menu, or the
/// door, and not itself. Create's others with a click of their own answer it before the item is asked.
pub fn block_goes_first(block: &str) -> bool {
    matches!(block, "create:schematicannon" | "create:schematic_table")
        || block.strip_prefix("create:").is_some_and(|path| path.ends_with("_door") || path.ends_with("_trapdoor"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_off_hand_acts_only_when_the_main_hand_did_nothing() {
        assert!(!off_hand_is_late(None, 100));
        assert!(off_hand_is_late(Some(100), 100) && off_hand_is_late(Some(100), 101));
        // The next click, or another world's clock.
        assert!(!off_hand_is_late(Some(100), 104) && !off_hand_is_late(Some(100), 5));
    }

    #[test]
    fn an_elevator_contact_opens_for_anything_but_the_wrench() {
        assert!(block_takes("create:elevator_contact", "minecraft:stone", None));
        assert!(!block_takes("create:elevator_contact", "create:wrench", None));
    }

    #[test]
    fn a_funnel_glue_and_a_display_link_never_use_the_block() {
        assert!(skips_block("create:andesite_funnel", "minecraft:chest"));
        assert!(skips_block("create:display_link", "create:depot") && !skips_block("create:display_link", "create:display_link"));
        assert!(skips_block("create:super_glue", "minecraft:barrel") && !skips_block("create:super_glue", "create:linear_chassis"));
        assert!(!skips_block("create:wrench", "minecraft:chest"));
    }

    #[test]
    fn menus_and_doors_open_before_a_clipboard() {
        for block in ["create:schematicannon", "create:schematic_table", "create:brass_door", "create:train_trapdoor"] {
            assert!(block_goes_first(block), "{block}");
        }
        assert!(!block_goes_first("create:shaft") && !block_goes_first("minecraft:stone"));
    }

    #[test]
    fn blocks_with_a_screen_or_a_seat_take_any_item() {
        for block in ["create:track_station", "create:stockpile_switch", "create:redstone_requester", "create:stock_ticker",
            "create:clipboard", "create:hand_crank", "create:analog_lever", "create:red_seat", "create:blue_table_cloth"] {
            assert!(block_takes(block, "minecraft:stone", Some(Dir::Up)), "{block}");
        }
        assert!(!block_takes("create:track_station", "create:wrench", None));
        // A Stock Link is tuned to the ticker; a cloth is put down beside a cloth.
        assert!(!block_takes("create:stock_ticker", "create:stock_link", None));
        assert!(!block_takes("create:blue_table_cloth", "create:red_table_cloth", Some(Dir::Up)));
        assert!(!block_takes("create:blue_table_cloth", "minecraft:stone", Some(Dir::Down)));
    }

    #[test]
    fn a_crafters_front_a_deployers_hand_and_an_assemblers_rail_take_items() {
        let north = |key: &str| (key == "facing").then(|| "north".to_owned());
        let takes = |block: &str, item: &str, face: Dir, z: f64| state_takes(block, item, Some(face), [0.5, 0.5, z], &north);
        assert!(takes("create:mechanical_crafter", "minecraft:stone", Dir::North, 0.0));
        assert!(!takes("create:mechanical_crafter", "minecraft:stone", Dir::Up, 0.0));
        assert!(!takes("create:mechanical_crafter", "create:wrench", Dir::North, 0.0));
        // It faces north: the hand is the block's north quarter.
        assert!(takes("create:deployer", "minecraft:stone", Dir::Up, 0.1));
        assert!(!takes("create:deployer", "minecraft:stone", Dir::Up, 0.6));
        assert!(!takes("create:deployer", "create:deployer", Dir::North, 0.0));
        let rail = |key: &str| (key == "rail_type").then(|| "regular".to_owned());
        let rails = |item: &str| state_takes("create:cart_assembler", item, None, [0.0; 3], &rail);
        assert!(rails("minecraft:powered_rail") && !rails("minecraft:rail") && !rails("minecraft:stone"));
    }

    #[test]
    fn the_item_hatch_takes_a_sneaking_click() {
        assert!(takes_sneaking("create:item_hatch", "minecraft:stone") && !takes_sneaking("create:item_hatch", "create:wrench"));
        // A Toolbox links the slot sneaking and opens otherwise, whatever is held; the Wrench picks it up.
        for (item, takes) in [("minecraft:cobblestone", true), ("create:wrench", false)] {
            assert_eq!(takes_sneaking("create:red_toolbox", item), takes);
            assert_eq!(block_takes("create:red_toolbox", item, None), takes);
        }
        assert!(!takes_sneaking("create:depot", "minecraft:stone") && block_takes("create:item_hatch", "minecraft:stone", None));
    }

    const AT: Pos = [4, 70, -3];

    fn taken(tick: i64) -> Option<Click> {
        Some(Click { tick, pos: AT })
    }

    #[test]
    fn the_first_click_is_new() {
        assert!(!is_repeat(None, 100, AT));
        assert!(!is_repeat_anywhere(None, 100));
    }

    #[test]
    fn the_off_hands_call_is_a_repeat() {
        // Same tick, and the tick after: the packets of one click may straddle a tick.
        assert!(is_repeat(taken(100), 100, AT));
        assert!(is_repeat(taken(100), 101, AT));
    }

    #[test]
    fn a_later_click_is_new() {
        // The client repeats a held button every four ticks; even two ticks on is new.
        assert!(!is_repeat(taken(100), 102, AT));
        assert!(!is_repeat(taken(100), 104, AT));
    }

    #[test]
    fn another_block_is_new() {
        assert!(!is_repeat(taken(100), 100, [4, 70, -2]));
        assert!(!is_repeat(taken(100), 100, [5, 70, -3]));
        assert!(!is_repeat(taken(100), 100, [4, 71, -3]));
    }

    #[test]
    fn time_going_back_is_new() {
        assert!(!is_repeat(taken(100), 99, AT));
        assert!(!is_repeat(taken(100), 0, AT));
        assert!(!is_repeat_anywhere(taken(100), 40));
    }

    #[test]
    fn the_item_use_after_a_click_has_no_position() {
        assert!(is_repeat_anywhere(taken(100), 100));
        assert!(is_repeat_anywhere(taken(100), 101));
        assert!(!is_repeat_anywhere(taken(100), 102));
    }

    #[test]
    fn a_repeat_does_not_extend_the_window() {
        // The memory is only written for a new click: this is how the glue uses it. A third call
        // at tick 101 against a click taken at 100 is still a repeat; one at 102 is new.
        let last = taken(100);
        assert!(is_repeat(last, 101, AT));
        assert!(!is_repeat(last, 102, AT));
    }

    fn heard(tick: i64) -> Option<Click> {
        Some(Click { tick, pos: AT })
    }

    #[test]
    fn a_held_buttons_repeats_are_held() {
        // Play-test 2026-12-08: down at 7174, repeats at 7178 and 7182. Each is held against the
        // call before it, so the glue keeps the chain going by remembering every call it hears.
        assert!(is_held(heard(7174), 7178, AT));
        assert!(is_held(heard(7178), 7182, AT));
        // The packets of a repeat may land a tick late, or with the press's off-hand call.
        assert!(is_held(heard(100), 105, AT));
        assert!(is_held(heard(100), 100, AT));
    }

    #[test]
    fn a_new_press_is_not_held() {
        assert!(!is_held(None, 100, AT));
        assert!(!is_held(heard(100), 106, AT));
        assert!(!is_held(heard(100), 140, AT));
    }

    #[test]
    fn holding_onto_another_block_or_after_time_went_back_is_not_held() {
        assert!(!is_held(heard(100), 104, [4, 70, -2]));
        assert!(!is_held(heard(100), 99, AT));
        assert!(!is_held(heard(100), 0, AT));
    }

    #[test]
    fn a_held_attack_waits_longer_between_its_calls() {
        let taken = Some(Click { tick: 100, pos: AT });
        assert!(is_held_attack(taken, 100, AT) && is_held_attack(taken, 106, AT));
        assert!(!is_held_attack(taken, 108, AT) && !is_held_attack(taken, 99, AT));
        assert!(!is_held_attack(taken, 101, [4, 70, -2]) && !is_held_attack(None, 101, AT));
    }

    #[test]
    fn a_plain_click_on_a_vanilla_block_reaches_the_items_hook() {
        // Tree Fertilizer on an oak sapling: the sapling has no part of ours.
        assert!(item_use_reaches_old_hook(false, "minecraft:oak_sapling"));
        assert!(!item_use_reaches_old_hook(false, "create:shaft"));
        assert!(item_use_reaches_old_hook(true, "create:shaft"));
    }

    #[test]
    fn blocks_take_the_items_that_change_them() {
        for (block, item) in [
            ("create:water_wheel", "minecraft:oak_planks"),
            ("create:water_wheel_structure", "minecraft:warped_planks"),
            ("create:shaft", "create:andesite_casing"),
            ("create:large_cogwheel", "create:brass_casing"),
            ("create:belt", "create:brass_casing"),
            ("create:fluid_pipe", "create:copper_casing"),
            ("create:depot", "minecraft:stone"),
            ("create:weighted_ejector", "minecraft:stone"),
            ("create:placard", "minecraft:stone"),
            ("create:packager", "minecraft:stone"),
            ("create:copycat_step", "minecraft:stone"),
        ] {
            assert!(block_takes(block, item, Some(Dir::Up)), "{item} on {block}");
        }
        // Against the side of a Depot a block is placed.
        assert!(!block_takes("create:depot", "minecraft:stone", Some(Dir::North)));
        for (block, item) in [
            ("create:water_wheel", "minecraft:oak_log"),
            ("create:shaft", "minecraft:oak_planks"),
            ("create:shaft", "create:copper_casing"),
            ("minecraft:stone", "create:andesite_casing"),
            ("create:depot", "create:mechanical_arm"),
            ("create:packager", "create:stock_link"),
            ("create:copycat_step", "minecraft:chest"),
        ] {
            assert!(!block_takes(block, item, Some(Dir::Up)), "{item} on {block}");
        }
        assert!(never_placed("create:metal_bracket") && !never_placed("create:shaft"));
    }
}
