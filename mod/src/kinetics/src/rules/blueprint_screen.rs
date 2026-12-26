//! The Crafting Blueprint's screen (`BlueprintScreen`, `BlueprintMenu`): where its parts are, and what a click on its
//! ghost slots does (`GhostItemMenu`). No game types: a stack is whatever the glue uses.

use super::gui_textures::{gui, Gui};
use super::menu_input::{CLONE, PICKUP, QUICK_MOVE, THROW};
use super::trains::station_screen::Rect;

/// The menu type (`AllMenuTypes.CRAFTING_BLUEPRINT`; `data/create/horizon/menu/crafting_blueprint.json`).
pub const MENU: &str = "create:crafting_blueprint";
/// Server to client: whether the result was worked out from the grid (`inferredIcon`).
pub const VIEW_CHANNEL: &str = "create:blueprint_view";

/// The grid, the result, and the second item shown on the plate.
pub const GRID: usize = 9;
pub const RESULT: usize = 9;
pub const SECONDARY: usize = 10;
pub const SLOTS: usize = 11;

// ---- the layout ---------------------------------------------------------------------------------------------------

/// `AllGuiTextures.BLUEPRINT`.
pub const BACKGROUND: Gui = gui("curiosities_2", 0, 109, 179, 109);
/// `setWindowOffset(1, 0)`: Horizon centres a menu's screen, so the window is that much wider on the left.
const OFFSET: i32 = 1;
pub const LEFT: i32 = 2 * OFFSET;
pub const WIDTH: i32 = LEFT + BACKGROUND.w;
/// `BG.getHeight() + 4 + PLAYER_INVENTORY.getHeight()`.
pub const HEIGHT: i32 = BACKGROUND.h + 4 + 108;
/// `getLeftOfCentered(PLAYER_INVENTORY.getWidth())`, and the first slot (`addPlayerSlots(8, 131)`).
pub const INVENTORY: (i32, i32) = (LEFT + (BACKGROUND.w - 176) / 2, BACKGROUND.h + 4);
pub const INVENTORY_SLOTS: (i32, i32) = (LEFT + 8, 131);
pub const TITLE: (i32, i32) = (LEFT + 15, 4);
pub const TITLE_COLOUR: u32 = 0xFF_FFFF;
pub const INVENTORY_TITLE: (i32, i32) = (INVENTORY.0 + 8, INVENTORY.1 + 6);
pub const INVENTORY_TITLE_COLOUR: u32 = 0x40_4040;
pub const RESET: Rect = Rect { x: LEFT + BACKGROUND.w - 62, y: BACKGROUND.h - 24, w: 18, h: 18 };
pub const CONFIRM: Rect = Rect { x: LEFT + BACKGROUND.w - 33, y: BACKGROUND.h - 24, w: 18, h: 18 };
/// The plate itself, drawn beside the window (`GuiGameElement.at(width + 20, height - 32).scale(40)`), by its middle.
pub const PICTURE: Rect = Rect { x: LEFT + BACKGROUND.w + 2, y: BACKGROUND.h - 48, w: 60, h: 60 };
pub const PICTURE_SCALE: f32 = 40.0;
pub const PICTURE_YAW: f32 = 45.0;
pub const PICTURE_PITCH: f32 = 22.5;

/// The buttons as the client names them to the server.
pub const RESET_BUTTON: i32 = 0;
pub const CONFIRM_BUTTON: i32 = 1;

/// `BlueprintMenu.addSlots`.
pub fn slot_at(slot: usize) -> (i32, i32) {
    let (x, y) = match slot {
        RESULT => (123, 40),
        SECONDARY => (135, 57),
        _ => (29 + (slot % 3) as i32 * 18, 21 + (slot / 3) as i32 * 18),
    };
    (LEFT + x, y)
}

/// The button at `at`, from the window's corner.
pub fn button_at(at: [f32; 2]) -> Option<i32> {
    if RESET.contains(0, 0, at) {
        Some(RESET_BUTTON)
    } else if CONFIRM.contains(0, 0, at) {
        Some(CONFIRM_BUTTON)
    } else {
        None
    }
}

/// The ghost slot at `at`, from the window's corner.
pub fn slot_under(at: [f32; 2]) -> Option<usize> {
    (0..SLOTS).find(|slot| {
        let (x, y) = slot_at(*slot);
        Rect { x, y, w: 16, h: 16 }.contains(0, 0, at)
    })
}

// ---- the tooltip --------------------------------------------------------------------------------------------------

/// `BlueprintScreen.addToTooltip`: the lines of a ghost slot, gold ones first (`true`), then grey, by their key after
/// `gui.crafting_blueprint.` in Create's language file. Create passes `true` for `isEmptySlot` whether the slot holds
/// anything or not, so its "inferred" and "manually assigned" lines never show; they do here, on a filled result slot.
pub fn tooltip(slot: usize, filled: bool, inferred: bool) -> Vec<(&'static str, bool)> {
    match slot {
        RESULT if filled => vec![("display_slot", true), (if inferred { "inferred" } else { "manually_assigned" }, false)],
        RESULT => vec![("display_slot", true)],
        SECONDARY => vec![("secondary_display_slot", true), ("optional", false)],
        _ => vec![("crafting_slot", true), ("filter_items_viable", false)],
    }
}

// ---- clicks -------------------------------------------------------------------------------------------------------

/// What a click changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Click<S> {
    /// Nothing of the menu's: the game's own click on the player's slots stands.
    Own,
    /// Nothing at all.
    Nothing,
    /// The ghost slot now holds this.
    Set(usize, Option<S>),
    /// Creative's middle click: the cursor holds a full stack of it.
    Carry(S),
}

/// `GhostItemMenu.clicked` and `quickMoveStack`, for the menu's `slot` (the 11 ghosts, then the player's 36). `under` is
/// what a player's slot holds; `one_of` makes a stack of one.
pub fn click<S: Clone>(
    ghosts: &[Option<S>; SLOTS],
    under: Option<&S>,
    cursor: Option<&S>,
    slot: i32,
    mode: i32,
    creative: bool,
    one_of: impl Fn(&S) -> S,
) -> Click<S> {
    let Ok(slot) = usize::try_from(slot) else { return Click::Own };
    if slot >= SLOTS {
        if mode != QUICK_MOVE {
            return Click::Own;
        }
        let Some(stack) = under else { return Click::Nothing };
        return match ghosts.iter().position(Option::is_none) {
            Some(free) => Click::Set(free, Some(one_of(stack))),
            None => Click::Nothing,
        };
    }
    match mode {
        THROW => Click::Nothing,
        QUICK_MOVE => Click::Set(slot, None),
        CLONE => match &ghosts[slot] {
            Some(stack) if creative && cursor.is_none() => Click::Carry(stack.clone()),
            _ => Click::Nothing,
        },
        _ => {
            debug_assert!(mode >= PICKUP);
            Click::Set(slot, cursor.map(one_of))
        }
    }
}

/// What the result slot becomes after a change (`onCraftMatrixChanged`, `BlueprintCraftSlot.setChanged`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Result<S> {
    pub stack: Option<S>,
    pub inferred: bool,
}

/// `changed` is the slot that was clicked, `made` what the grid makes now.
pub fn settle<S: Clone>(changed: usize, result: Option<S>, inferred: bool, made: Option<S>) -> Result<S> {
    if changed < GRID {
        match made {
            Some(made) => Result { stack: Some(made), inferred: true },
            None if inferred => Result { stack: None, inferred: false },
            None => Result { stack: result, inferred },
        }
    } else if changed == RESULT && result.is_some() {
        Result { stack: result, inferred: false }
    } else {
        Result { stack: result, inferred }
    }
}

#[cfg(test)]
mod tests {
    use super::super::menu_input::SWAP;
    use super::*;

    type S = (&'static str, u32);

    fn ghosts(filled: &[(usize, S)]) -> [Option<S>; SLOTS] {
        let mut all = [None; SLOTS];
        for (slot, stack) in filled {
            all[*slot] = Some(*stack);
        }
        all
    }

    fn one(stack: &S) -> S {
        (stack.0, 1)
    }

    #[test]
    fn a_ghost_slot_takes_one_of_what_the_cursor_holds_and_an_empty_hand_clears_it() {
        let empty = ghosts(&[]);
        assert_eq!(click(&empty, None, Some(&("log", 64)), 4, PICKUP, false, one), Click::Set(4, Some(("log", 1))));
        let filled = ghosts(&[(4, ("log", 1))]);
        assert_eq!(click(&filled, None, None, 4, PICKUP, false, one), Click::Set(4, None));
        assert_eq!(click(&filled, None, Some(&("log", 64)), 4, QUICK_MOVE, false, one), Click::Set(4, None));
        assert_eq!(click(&filled, None, None, 4, THROW, false, one), Click::Nothing);
        assert_eq!(click(&filled, None, None, 4, SWAP, false, one), Click::Set(4, None));
    }

    #[test]
    fn shift_click_copies_a_carried_stack_into_the_first_free_slot_repeats_and_all() {
        let some = ghosts(&[(0, ("log", 1)), (2, ("log", 1))]);
        assert_eq!(click(&some, Some(&("log", 20)), None, 30, QUICK_MOVE, false, one), Click::Set(1, Some(("log", 1))));
        assert_eq!(click(&some, None, None, 30, QUICK_MOVE, false, one), Click::Nothing);
        assert_eq!(click(&some, Some(&("log", 20)), None, 30, PICKUP, false, one), Click::Own);
        assert_eq!(click(&some, None, Some(&("log", 20)), -999, PICKUP, false, one), Click::Own);
        let full = [Some(("log", 1)); SLOTS];
        assert_eq!(click(&full, Some(&("log", 20)), None, 30, QUICK_MOVE, false, one), Click::Nothing);
    }

    #[test]
    fn only_a_creative_player_with_an_empty_cursor_takes_a_ghost() {
        let some = ghosts(&[(9, ("chest", 1))]);
        assert_eq!(click(&some, None, None, 9, CLONE, true, one), Click::Carry(("chest", 1)));
        assert_eq!(click(&some, None, None, 9, CLONE, false, one), Click::Nothing);
        assert_eq!(click(&some, None, Some(&("log", 1)), 9, CLONE, true, one), Click::Nothing);
    }

    #[test]
    fn the_result_follows_the_grid_until_it_is_set_by_hand() {
        let made = settle(0, None, false, Some("planks"));
        assert_eq!(made, Result { stack: Some("planks"), inferred: true });
        // The grid makes nothing any more.
        assert_eq!(settle(0, made.stack, made.inferred, None), Result { stack: None, inferred: false });
        // Set by hand: a grid that makes nothing leaves it, one that makes something takes it over.
        let hand = settle(RESULT, Some("clock"), true, Some("planks"));
        assert_eq!(hand, Result { stack: Some("clock"), inferred: false });
        assert_eq!(settle(3, hand.stack, hand.inferred, None), hand);
        assert_eq!(settle(3, hand.stack, hand.inferred, Some("planks")), Result { stack: Some("planks"), inferred: true });
        assert_eq!(settle(SECONDARY, Some("clock"), true, None), Result { stack: Some("clock"), inferred: true });
    }

    #[test]
    fn the_parts_sit_where_create_puts_them() {
        assert_eq!(slot_at(0), (31, 21));
        assert_eq!(slot_at(8), (67, 57));
        assert_eq!(slot_at(RESULT), (125, 40));
        assert_eq!((WIDTH, HEIGHT), (181, 221));
        assert_eq!(INVENTORY, (3, 113));
        assert_eq!(slot_under([126.0, 41.0]), Some(RESULT));
        assert_eq!(slot_under([5.0, 5.0]), None);
        assert_eq!(button_at([RESET.x as f32 + 1.0, RESET.y as f32 + 1.0]), Some(RESET_BUTTON));
        assert_eq!(button_at([CONFIRM.x as f32 + 1.0, CONFIRM.y as f32 + 1.0]), Some(CONFIRM_BUTTON));
        assert_eq!(button_at([0.0, 0.0]), None);
    }

    #[test]
    fn a_filled_result_slot_says_where_its_item_came_from() {
        assert_eq!(tooltip(RESULT, true, true)[1].0, "inferred");
        assert_eq!(tooltip(RESULT, true, false)[1].0, "manually_assigned");
        assert_eq!(tooltip(RESULT, false, false).len(), 1);
        assert_eq!(tooltip(0, true, false)[0], ("crafting_slot", true));
    }
}
