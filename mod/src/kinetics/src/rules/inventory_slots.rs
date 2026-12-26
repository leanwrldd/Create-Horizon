//! Slot numbers of a player's inventory, in the two numberings the game API uses, and the tally of a carried
//! inventory. Pure numbers: the compat layer reads and writes the slots.

/// Inventory numbers: 0 to 35 the main inventory (0 to 8 the hotbar), 36 feet, 37 legs, 38 chest, 39 head, 40 the off hand.
/// `inventory_tick` numbers (the way the inventory saves them): 0 to 35, 100 feet to 103 head, -106 the off hand.
/// Returns the first for the second; `None` for a number that is neither.
pub fn inventory_number(tick_slot: i32) -> Option<u32> {
    match tick_slot {
        0..=35 => Some(tick_slot as u32),
        100..=103 => Some(36 + (tick_slot - 100) as u32),
        -106 => Some(40),
        _ => None,
    }
}

/// The reverse of [`inventory_number`]: the `inventory_tick` number for an inventory number (41 and 42 have none).
pub fn tick_slot(inventory_number: u32) -> Option<i32> {
    match inventory_number {
        0..=35 => Some(inventory_number as i32),
        36..=39 => Some(100 + (inventory_number - 36) as i32),
        40 => Some(-106),
        _ => None,
    }
}

/// The off hand's inventory number.
pub const OFF_HAND: u32 = 40;

/// A slot that holds the item to take: its inventory number, its count, and whether the stack is plain (no components
/// and no damage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holding {
    pub slot: u32,
    pub count: u32,
    pub plain: bool,
}

/// The slots to take `count` of an item from, and how many from each. The stack in the `selected` slot comes first,
/// whatever it carries: it is the one being used (`heldItem.shrink(..)`). Then the plain stacks of the main inventory in
/// order, and the off hand last. `None` for `selected` takes plain stacks only.
pub fn take_plan(holding: &[Holding], selected: Option<u32>, count: u32) -> Vec<(u32, u32)> {
    let rank = |h: &Holding| match h.slot {
        slot if Some(slot) == selected => Some(0),
        0..=35 if h.plain => Some(1),
        OFF_HAND if h.plain || selected.is_some() => Some(2),
        _ => None,
    };
    let mut order: Vec<(u8, &Holding)> = holding.iter().filter_map(|h| Some((rank(h)?, h))).collect();
    order.sort_by_key(|(rank, h)| (*rank, h.slot));
    let mut left = count;
    let mut plan = Vec::new();
    for (_, h) in order {
        let take = h.count.min(left);
        if take > 0 {
            plan.push((h.slot, take));
            left -= take;
        }
    }
    plan
}

/// `(item, count)` of each plain stack summed by item, in the order an item first appears
/// (what the old `carried_items` told: only stacks with no components and no damage can be taken as a plain item).
pub fn tally<'a>(stacks: impl IntoIterator<Item = (&'a str, u32)>) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for (item, count) in stacks {
        if count == 0 {
            continue;
        }
        match out.iter_mut().find(|(have, _)| have == item) {
            Some((_, total)) => *total += count,
            None => out.push((item.to_owned(), count)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_numberings_meet() {
        assert_eq!(inventory_number(0), Some(0));
        assert_eq!(inventory_number(35), Some(35));
        assert_eq!(inventory_number(100), Some(36));
        assert_eq!(inventory_number(103), Some(39));
        assert_eq!(inventory_number(-106), Some(40));
        assert_eq!(inventory_number(36), None);
        assert_eq!(inventory_number(104), None);
        assert_eq!(inventory_number(-1), None);
    }

    #[test]
    fn they_round_trip() {
        for slot in (0..=35).chain(100..=103).chain([-106]) {
            assert_eq!(tick_slot(inventory_number(slot).unwrap()), Some(slot));
        }
        assert_eq!(tick_slot(41), None);
        assert_eq!(tick_slot(42), None);
    }

    #[test]
    fn the_held_stack_is_taken_first_whatever_it_carries() {
        let h = |slot, count, plain| Holding { slot, count, plain };
        let bag = [h(2, 5, true), h(4, 1, false), h(7, 3, true), h(9, 1, false), h(OFF_HAND, 2, false)];
        // A named stack in the hand, then plain ones; never another named stack of the bag.
        assert_eq!(take_plan(&bag, Some(4), 1), [(4, 1)]);
        assert_eq!(take_plan(&bag, Some(4), 8), [(4, 1), (2, 5), (7, 2)]);
        assert_eq!(take_plan(&bag, Some(4), 99), [(4, 1), (2, 5), (7, 3), (OFF_HAND, 2)]);
        // Another item is held.
        assert_eq!(take_plan(&bag, Some(0), 6), [(2, 5), (7, 1)]);
        // Crafting: plain stacks only.
        assert_eq!(take_plan(&bag, None, 99), [(2, 5), (7, 3)]);
        assert_eq!(take_plan(&bag, Some(4), 0), []);
        // Worn armour is left alone.
        assert_eq!(take_plan(&[h(38, 1, true)], Some(0), 1), []);
    }

    #[test]
    fn the_tally_sums_by_item_in_first_seen_order() {
        let t = tally([("a:b", 3), ("c:d", 1), ("a:b", 5), ("e:f", 0)]);
        assert_eq!(t, vec![("a:b".to_owned(), 8), ("c:d".to_owned(), 1)]);
    }
}
