//! What the Mechanical Belt takes from items in hand (`BeltBlock.useItemOn` and `onWrenched`):
//! an Andesite or Brass Casing in hand puts a casing round the block clicked
//! (`BeltBlockEntity.setCasingType`), dye or a water bucket dyes or washes the whole belt
//! (`applyColor`), a package goes on it. The Wrench and a Shaft are `belt_slicer.rs`. The belt itself, the press over it, the
//! depot and the hand-off between them are `belt.rs`, `press.rs` and `depot.rs`.
//!
//! Known differences from Create (for the README):
//! - The casing doesn't make the block solid (no `RenderShape.MODEL`, the collision shape of the
//!   belt stays). An andesite casing is drawn as Create does, the brass casing model with its sprite
//!   shifted onto the andesite one (`BeltModel`), and the dye by the belt's scrolling sprite for
//!   that colour (`BeltRenderer`), both through Horizon's UV shift (`draw_terrain_model`).
//! - The casing goes on every slope (Belts III, `belt_look::casing`), and its shape is `belt_shapes`'s.
//! - No `Covered` casing (a block above the belt that makes the casing a cover), and only dyes
//!   and a water bucket wash or dye; no other fluid container. The items are not used up, as in
//!   Create.

use crate::compat::{Flow, Hooks, Host, StandaloneModelsEvent, UseItemOnEvent, PlayerTickEvent,
};

use create_kinetics::rules::belt_look;

use crate::belt;
use crate::util;

use super::{belt_slicer, package, value_box};

const ANDESITE_CASING: &str = "create:andesite_casing";
const BRASS_CASING: &str = "create:brass_casing";
const WATER_BUCKET: &str = "minecraft:water_bucket";
/// `CasingType` ordinals.
const ANDESITE: i32 = 1;
const BRASS: i32 = 2;
/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;

/// `DyeColor`'s names, by the dye item that gives them (`DyeColor.getColor(stack)`).
const DYES: [(&str, &str); 16] = [
    ("minecraft:white_dye", "WHITE"),
    ("minecraft:orange_dye", "ORANGE"),
    ("minecraft:magenta_dye", "MAGENTA"),
    ("minecraft:light_blue_dye", "LIGHT_BLUE"),
    ("minecraft:yellow_dye", "YELLOW"),
    ("minecraft:lime_dye", "LIME"),
    ("minecraft:pink_dye", "PINK"),
    ("minecraft:gray_dye", "GRAY"),
    ("minecraft:light_gray_dye", "LIGHT_GRAY"),
    ("minecraft:cyan_dye", "CYAN"),
    ("minecraft:purple_dye", "PURPLE"),
    ("minecraft:blue_dye", "BLUE"),
    ("minecraft:brown_dye", "BROWN"),
    ("minecraft:green_dye", "GREEN"),
    ("minecraft:red_dye", "RED"),
    ("minecraft:black_dye", "BLACK"),
];

struct BeltsII;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(BeltsII)
}

/// The `DyeColor` an item dyes with.
fn dye_of(item: &str) -> Option<&'static str> {
    DYES.iter().find(|(dye, _)| *dye == item).map(|(_, name)| *name)
}

impl Hooks for BeltsII {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        // The casing on every slope (`BeltGenerator`): flat, diagonal and sideways models.
        for model in belt_look::casing_models() {
            if !event.models.contains(&model) {
                event.models.push(model);
            }
        }
    }

    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        belt::connector_tick(host);
    }

    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let pos = event.pos;
        let item = &*event.stack.item;
        let casing = match item {
            ANDESITE_CASING => Some(ANDESITE),
            BRASS_CASING => Some(BRASS),
            _ => None,
        };
        let wrench = item == util::WRENCH;
        let shaft = item == belt_slicer::SHAFT;
        let package = package::is_package(event.stack);
        if casing.is_none() && !wrench && !shaft && !package && dye_of(item).is_none() && item != WATER_BUCKET {
            return Flow::Continue;
        }
        if host.block(pos) != belt::ID {
            return Flow::Continue;
        }
        // `player.isShiftKeyDown() || !player.mayBuild()`: the item is used another way.
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if wrench && player.sneaking {
            // `useItemOn` passes, and `WrenchItem.useOn` picks the belt up (`onSneakWrenched`).
            return util::wrench(host, pos, |_| {});
        }
        if !value_box::can_interact(&player) {
            return Flow::Continue;
        }
        if wrench {
            return belt_slicer::wrench(host, &player, pos, event.face);
        }
        if shaft {
            return belt_slicer::shaft(host, &player, pos);
        }
        if package {
            if belt::handler_insert(host, pos, event.stack, false).is_none_or(|rest| rest.count > 0) {
                return Flow::Continue;
            }
            package::shrink_held(player.uuid, item);
            return Flow::Cancel;
        }
        if let Some(kind) = casing {
            belt::set_casing(host, pos, kind);
            // `getSoundType().getPlaceSound()` of a casing block (`SoundType.WOOD`).
            host.play_sound("minecraft:block.wood.place", util::centre(pos), BLOCKS, 1.0, 0.8);
            return Flow::Cancel;
        }
        // Dye, or water to wash it off (`DyeColor.getColor(bucket)` is none).
        let color = dye_of(item);
        if belt::apply_color(host, pos, color) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}
