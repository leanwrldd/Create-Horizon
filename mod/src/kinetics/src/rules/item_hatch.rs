//! The Item Hatch (`ItemHatchBlock`, `ItemHatchBlockEntity`, `ItemHatchHandler`): a use on it puts
//! the item in the player's hand (or, sneaking, everything in their inventory outside the
//! hotbar) into the inventory it faces, as much as fits, through a filter. Shulker boxes and
//! other things that can't go in a box are left alone, except packages.
//!
//! No game types: `K` is an item with its components. Which slots go in is decided here ([`offers`]); the glue puts them in
//! one by one and takes what went in from the player (`insertItemStacked`, which Create simulates first and then does).

use crate::Dir;

/// `level.scheduleTick(pos, this, 10)`: the hatch stays open this many ticks.
pub const CLOSE_DELAY: i64 = 10;
/// `Inventory.items.size()`.
pub const PLAYER_SLOTS: usize = 36;
/// `Inventory.isHotbarSlot(i)`: the first nine slots.
pub const HOTBAR_SLOTS: usize = 9;

/// `ItemHatchBlock.getStateForPlacement`: not on the top or bottom of a block; it faces the
/// block it is put against.
pub fn placement_facing(clicked_face: Dir) -> Option<Dir> {
    if matches!(clicked_face, Dir::Up | Dir::Down) { None } else { Some(clicked_face.opposite()) }
}

/// The message once something went in (`CreateLang.translate(..).sendStatus`), as its key and this port's own English.
pub fn message(sneaking: bool) -> (&'static str, &'static str) {
    if sneaking {
        ("create.item_hatch.deposit_inventory", "The inventory's items went in")
    } else {
        ("create.item_hatch.deposit_item", "The held item went in")
    }
}

/// `ItemHatchBlock.useItemOn`, on the server: the player's slots (`items`, the 36 of `inventory.items`) to put into the
/// inventory the hatch faces, in order. The one in the hand (`selected`), or, sneaking, all but the hotbar. `fits_in_boxes`:
/// whether the item can go in a box (`canFitInsideContainerItems`) or is a package. `passes`: the hatch's filter.
pub fn offers<K>(
    items: &[Option<K>],
    selected: usize,
    sneaking: bool,
    fits_in_boxes: &dyn Fn(&K) -> bool,
    passes: &dyn Fn(&K) -> bool,
) -> Vec<usize> {
    items
        .iter()
        .enumerate()
        .take(PLAYER_SLOTS)
        .filter(|(i, _)| if sneaking { *i >= HOTBAR_SLOTS } else { *i == selected && *i < HOTBAR_SLOTS })
        .filter_map(|(i, item)| item.as_ref().map(|item| (i, item)))
        .filter(|(_, item)| fits_in_boxes(item) && passes(item))
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(items: &[(usize, &'static str)]) -> Vec<Option<&'static str>> {
        let mut slots = vec![None; PLAYER_SLOTS];
        for &(slot, item) in items {
            slots[slot] = Some(item);
        }
        slots
    }

    fn fits(item: &&str) -> bool {
        *item != "shulker"
    }

    #[test]
    fn the_hand_offers_its_own_stack_only() {
        let items = player(&[(2, "iron"), (3, "iron"), (12, "dirt")]);
        assert_eq!(offers(&items, 2, false, &fits, &|_| true), [2]);
        assert!(offers(&items, 5, false, &fits, &|_| true).is_empty());
    }

    #[test]
    fn sneaking_offers_the_inventory_but_the_hotbar() {
        let items = player(&[(0, "iron"), (9, "iron"), (10, "dirt"), (20, "shulker"), (35, "iron")]);
        assert_eq!(offers(&items, 0, true, &fits, &|_| true), [9, 10, 35]);
        // The filter holds the dirt back.
        assert_eq!(offers(&items, 0, true, &fits, &|item| *item == "iron"), [9, 35]);
    }

    #[test]
    fn a_shulker_box_stays_in_the_hand() {
        assert!(offers(&player(&[(0, "shulker")]), 0, false, &fits, &|_| true).is_empty());
    }

    #[test]
    fn it_goes_on_the_sides_of_a_block() {
        assert_eq!(placement_facing(Dir::Up), None);
        assert_eq!(placement_facing(Dir::East), Some(Dir::West));
        assert_ne!(message(true), message(false));
    }
}
