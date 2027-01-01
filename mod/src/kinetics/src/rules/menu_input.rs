//! The clicks of a chest view with input slots (`Host::open_menu_with_input`'s stand-in), as a plain state machine.
//!
//! The new API's chest menu (`open_menu`) moves nothing on a click: each click reaches the mod (`menu_clicked`), which
//! has to do what the menu would. This is that, for a chest view of `size` slots followed by the player's 27 main and
//! 9 hotbar slots (`ChestMenu`'s order): the PICKUP, QUICK_MOVE, SWAP and PICKUP_ALL clicks, mirrored from Horizon's
//! `menu/click.rs` (`AbstractContainerMenu.doClick`, `moveItemStackTo`, `Slot.safeInsert`), and the drags (QUICK_CRAFT),
//! throws and clones. No game types: a stack is the Toolbox's [`Stack`], so the glue builds both from the real ones, and
//! throws what [`Menu::dropped`] holds.
//!
//! The Toolbox's own menu (`rules::toolbox_screen`) clicks the same way on its 32 slots, whose compartments take one
//! kind of item each ([`Menu::filters`]).
//!
//! Not done: a swap with the off hand.

use std::ops::Range;

use super::toolbox::{can_share, Item, Stack, COMPARTMENTS, SLOT_LIMIT, STACKS_PER_COMPARTMENT};

/// `ClickType`'s ids as the click packet carries them.
pub const PICKUP: i32 = 0;
pub const QUICK_MOVE: i32 = 1;
pub const SWAP: i32 = 2;
pub const CLONE: i32 = 3;
pub const THROW: i32 = 4;
pub const QUICK_CRAFT: i32 = 5;
pub const PICKUP_ALL: i32 = 6;
/// `AbstractContainerMenu.SLOT_CLICKED_OUTSIDE`.
pub const OUTSIDE: i32 = -999;

/// The player's inventory below the view: 27 main slots, then the 9 of the hotbar.
pub const PLAYER_SLOTS: usize = 36;
const HOTBAR: usize = 9;

/// A drag under way (`quickcraftStatus`, `quickcraftType`, `quickcraftSlots`): it comes as several clicks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drag {
    started: bool,
    /// 0 splits the stack evenly, 1 puts one in each slot, 2 (creative) fills each.
    kind: i32,
    slots: Vec<usize>,
}

impl Drag {
    pub fn is_under_way(&self) -> bool {
        self.started
    }
}

/// What the slots of a view take (`Slot.mayPlace`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Takes {
    #[default]
    Anything,
    /// A Postbox or a Frogport.
    Packages,
    /// `SchematicTableMenu`: something to write on; the second slot only gives.
    SchematicTable,
    /// `SchematicannonInventory.isItemValid`.
    Schematicannon,
}

impl Takes {
    fn allows(self, slot: usize, item: &str) -> bool {
        match self {
            Self::Anything => true,
            Self::Packages => super::package::is_package(item),
            Self::SchematicTable => {
                slot == 0 && matches!(item, "create:empty_schematic" | "create:schematic_and_quill" | "create:schematic")
            }
            Self::Schematicannon => match slot {
                0 => item == "create:schematic",
                2 => matches!(item, "create:clipboard" | "minecraft:book" | "minecraft:written_book"),
                4 => item == "minecraft:gunpowder",
                _ => false,
            },
        }
    }
}

/// What a click in a mod's menu works on besides the block's own slots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hands {
    /// 27 main slots, then the 9 of the hotbar.
    pub player: Vec<Option<Stack>>,
    pub cursor: Option<Stack>,
    pub drag: Drag,
}

/// A click of a menu as it arrives: the slot (the view's, then the player's 36), the button and the `ClickType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    pub slot: i32,
    pub button: i32,
    pub mode: i32,
    /// The player is in creative.
    pub creative: bool,
}

/// `AbstractContainerMenu.clicked` in a menu of `size` slots over `view`: what is thrown.
pub fn click_view(view: &mut Vec<Option<Stack>>, size: usize, takes: Takes, hands: &mut Hands, click: Click) -> Vec<Stack> {
    view.resize(size, None);
    let mut menu = Menu::new(std::mem::take(view), std::mem::take(&mut hands.player), 0..size);
    menu.takes = takes;
    menu.cursor = hands.cursor.take();
    menu.drag = std::mem::take(&mut hands.drag);
    menu.creative = click.creative;
    menu.click(click.slot, click.button, click.mode);
    hands.player = menu.slots.split_off(size);
    hands.player.resize(PLAYER_SLOTS, None);
    *view = menu.slots;
    hands.cursor = menu.cursor;
    hands.drag = menu.drag;
    menu.dropped
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    /// The view's slots, then the player's 36.
    pub slots: Vec<Option<Stack>>,
    pub cursor: Option<Stack>,
    /// How many slots the view has of its own.
    pub size: usize,
    /// Which of them take items (`Slot.mayPlace`); the rest only give them up, as a result slot does.
    pub input: Range<usize>,
    /// The Toolbox's: what each compartment of the view's slots takes (`ToolboxInventory.isItemValid`).
    pub filters: Option<[Option<Item>; COMPARTMENTS]>,
    /// What the view's slots take besides.
    pub takes: Takes,
    /// The player is in creative (`hasInfiniteMaterials`).
    pub creative: bool,
    /// The drag under way, kept by the caller from click to click.
    pub drag: Drag,
    /// What the click throws in front of the player.
    pub dropped: Vec<Stack>,
}

fn same(a: &Stack, b: &Stack) -> bool {
    super::toolbox::same_stack(&a.item, &b.item)
}

fn tidy(stack: &mut Option<Stack>) {
    if stack.as_ref().is_some_and(|s| s.count == 0) {
        *stack = None;
    }
}

impl Menu {
    pub fn new(view: Vec<Option<Stack>>, player: Vec<Option<Stack>>, input: Range<usize>) -> Self {
        let size = view.len();
        let mut slots = view;
        let mut player = player;
        player.resize(PLAYER_SLOTS, None);
        slots.extend(player);
        Self { slots, cursor: None, size, input, filters: None, takes: Takes::Anything, creative: false, drag: Drag::default(), dropped: Vec::new() }
    }

    pub fn view(&self) -> &[Option<Stack>] {
        &self.slots[..self.size]
    }

    fn may_place(&self, slot: usize, item: &Item) -> bool {
        if slot >= self.size {
            return true;
        }
        self.input.contains(&slot)
            && self.takes.allows(slot, &item.id)
            && self.filters.as_ref().is_none_or(|filters| {
                item.fits && filters[slot / STACKS_PER_COMPARTMENT].as_ref().is_none_or(|filter| can_share(filter, item))
            })
    }

    /// `ToolboxInventory.setStackInSlot`: the first item put in is what the compartment takes from then on.
    fn remember(&mut self, slot: usize) {
        if slot < self.size
            && let Some(filters) = &mut self.filters
            && let Some(stack) = &self.slots[slot]
        {
            filters[slot / STACKS_PER_COMPARTMENT].get_or_insert_with(|| stack.item.clone());
        }
    }

    /// `Slot.getMaxStackSize(stack)`: the container's 64, or the item's own smaller size.
    fn limit(stack: &Stack) -> u32 {
        SLOT_LIMIT.min(stack.item.max_stack)
    }

    /// `Slot.safeInsert(stack, amount)`: moves up to `amount` of `stack` into slot `s`, what fits.
    fn insert(&mut self, s: usize, stack: &mut Stack, amount: u32) {
        if !self.may_place(s, &stack.item) {
            return;
        }
        let limit = Self::limit(stack);
        let moved = match &mut self.slots[s] {
            Some(have) if same(have, stack) => {
                let room = limit.saturating_sub(have.count);
                let moved = amount.min(stack.count).min(room);
                have.count += moved;
                moved
            }
            Some(_) => 0,
            empty => {
                let moved = amount.min(stack.count).min(limit);
                if moved > 0 {
                    *empty = Some(Stack::new(stack.item.clone(), moved));
                }
                moved
            }
        };
        stack.count -= moved;
        self.remember(s);
    }

    /// Takes up to `amount` from slot `s`, leaving the slot to keep the rest (`Slot.safeTake`).
    fn take(&mut self, s: usize, amount: u32) -> Option<Stack> {
        let have = self.slots[s].as_mut()?;
        let taken = amount.min(have.count);
        if taken == 0 {
            return None;
        }
        have.count -= taken;
        let out = Stack::new(have.item.clone(), taken);
        tidy(&mut self.slots[s]);
        Some(out)
    }

    /// `AbstractContainerMenu.clicked`: whether anything could have changed.
    pub fn click(&mut self, slot: i32, button: i32, mode: i32) {
        if mode == QUICK_CRAFT {
            self.drag(slot, button);
            return;
        }
        if self.drag.started {
            // Any other click ends a drag, and does nothing else.
            self.drag = Drag::default();
            return;
        }
        if slot == OUTSIDE {
            if (mode == PICKUP || mode == QUICK_MOVE)
                && let Some(mut carried) = self.cursor.take()
            {
                let out = if button == 0 { carried.count } else { 1 };
                self.dropped.push(Stack::new(carried.item.clone(), out));
                carried.count -= out;
                self.cursor = Some(carried);
                tidy(&mut self.cursor);
            }
            return;
        }
        let Ok(s) = usize::try_from(slot) else { return };
        if s >= self.slots.len() {
            return;
        }
        match mode {
            PICKUP if button == 0 || button == 1 => self.pickup(s, button == 0),
            QUICK_MOVE if button == 0 || button == 1 => {
                // `while (!clicked.isEmpty() && ItemStack.isSameItem(slot, clicked))`: the same stack again.
                let mut moved = self.quick_move(s);
                while let Some(stack) = moved {
                    if !self.slots[s].as_ref().is_some_and(|now| same(now, &stack)) {
                        break;
                    }
                    moved = self.quick_move(s);
                }
            }
            SWAP if (0..9).contains(&button) => self.swap(s, button as usize),
            PICKUP_ALL => self.pickup_all(s, button),
            CLONE if self.creative && self.cursor.is_none() => {
                self.cursor = self.slots[s].as_ref().map(|stack| Stack::new(stack.item.clone(), stack.item.max_stack));
            }
            THROW if self.cursor.is_none() => {
                let all = self.slots[s].as_ref().map_or(0, |stack| stack.count);
                let out = self.take(s, if button == 0 { 1 } else { all });
                self.dropped.extend(out);
            }
            _ => {}
        }
    }

    /// `canItemQuickReplace(slot, stack, true)`.
    fn quick_replace(&self, s: usize, stack: &Stack) -> bool {
        self.slots[s].as_ref().is_none_or(|have| same(have, stack) && have.count <= stack.item.max_stack)
    }

    /// The QUICK_CRAFT branch of `doClick`: a start, one click for each slot passed over, an end.
    fn drag(&mut self, slot: i32, button: i32) {
        let (step, kind) = (button & 3, button >> 2 & 3);
        let Some(carried) = self.cursor.clone() else {
            self.drag = Drag::default();
            return;
        };
        match (step, self.drag.started) {
            (0, false) if kind < 2 || (kind == 2 && self.creative) => self.drag = Drag { started: true, kind, slots: Vec::new() },
            (1, true) => {
                let Some(s) = usize::try_from(slot).ok().filter(|s| *s < self.slots.len()) else { return };
                if self.quick_replace(s, &carried)
                    && self.may_place(s, &carried.item)
                    && (self.drag.kind == 2 || carried.count as usize > self.drag.slots.len())
                    && !self.drag.slots.contains(&s)
                {
                    self.drag.slots.push(s);
                }
            }
            (2, true) => {
                let Drag { kind, slots, .. } = std::mem::take(&mut self.drag);
                if let [only] = slots[..] {
                    if kind < 2 {
                        self.pickup(only, kind == 0);
                    }
                    return;
                }
                let mut left = carried.count;
                for &s in &slots {
                    if !self.quick_replace(s, &carried) || !(kind == 2 || carried.count as usize >= slots.len()) {
                        continue;
                    }
                    let have = self.slots[s].as_ref().map_or(0, |have| have.count);
                    let share = match kind {
                        0 => carried.count / slots.len() as u32,
                        1 => 1,
                        _ => carried.item.max_stack,
                    };
                    let count = (share + have).min(Self::limit(&carried));
                    left = left.saturating_sub(count.saturating_sub(have));
                    self.slots[s] = Some(Stack::new(carried.item.clone(), count));
                    self.remember(s);
                }
                self.cursor = Some(Stack::new(carried.item, left));
                tidy(&mut self.cursor);
            }
            _ => self.drag = Drag::default(),
        }
    }

    /// The PICKUP branch of `doClick`.
    fn pickup(&mut self, s: usize, primary: bool) {
        let clicked = self.slots[s].clone();
        let carried = self.cursor.take();
        match (clicked, carried) {
            (None, None) => {}
            (None, Some(mut carried)) => {
                let amount = if primary { carried.count } else { 1 };
                self.insert(s, &mut carried, amount);
                self.cursor = Some(carried);
                tidy(&mut self.cursor);
            }
            (Some(clicked), None) => {
                let amount = if primary { clicked.count } else { clicked.count.div_ceil(2) };
                self.cursor = self.take(s, amount);
            }
            (Some(clicked), Some(mut carried)) => {
                if self.may_place(s, &carried.item) {
                    if same(&clicked, &carried) {
                        let amount = if primary { carried.count } else { 1 };
                        self.insert(s, &mut carried, amount);
                        self.cursor = Some(carried);
                        tidy(&mut self.cursor);
                    } else if carried.count <= Self::limit(&carried) {
                        // Swap: the slot's stack goes on the cursor.
                        self.cursor = Some(clicked);
                        self.slots[s] = Some(carried);
                        self.remember(s);
                    } else {
                        self.cursor = Some(carried);
                    }
                } else if same(&clicked, &carried) {
                    // A take-only slot adds to the cursor up to the item's stack size.
                    let room = carried.item.max_stack.saturating_sub(carried.count);
                    let took = self.take(s, room.min(clicked.count));
                    let mut carried = carried;
                    carried.count += took.map_or(0, |t| t.count);
                    self.cursor = Some(carried);
                } else {
                    self.cursor = Some(carried);
                }
            }
        }
    }

    /// `AbstractContainerMenu.moveItemStackTo`: first onto stacks of the same kind, then into empty slots, from
    /// `start` up (or `end` down when `backwards`). What is left stays in `stack`.
    fn move_to(&mut self, stack: &mut Stack, range: Range<usize>, backwards: bool) {
        let order = |from: &Range<usize>| -> Vec<usize> {
            if backwards { from.clone().rev().collect() } else { from.clone().collect() }
        };
        let slots = order(&range);
        if stack.item.stackable() {
            for &i in &slots {
                if stack.count == 0 {
                    break;
                }
                if self.may_place(i, &stack.item) && self.slots[i].as_ref().is_some_and(|have| same(have, stack)) {
                    let amount = stack.count;
                    self.insert(i, stack, amount);
                }
            }
        }
        for &i in &slots {
            if stack.count == 0 {
                break;
            }
            if self.slots[i].is_none() && self.may_place(i, &stack.item) {
                let amount = stack.count;
                self.insert(i, stack, amount);
            }
        }
    }

    /// `ChestMenu.quickMoveStack`: the view's slots go to the inventory (the last slot first), the inventory's into
    /// the view. The stack as it was when moving began, if anything moved.
    fn quick_move(&mut self, s: usize) -> Option<Stack> {
        let original = self.slots[s].clone()?;
        let mut stack = original.clone();
        let total = self.slots.len();
        if s < self.size {
            self.move_to(&mut stack, self.size..total, true);
        } else {
            self.move_to(&mut stack, 0..self.size, false);
        }
        if stack.count == original.count {
            return None;
        }
        self.slots[s] = if stack.count == 0 { None } else { Some(stack) };
        Some(original)
    }

    /// The SWAP branch of `doClick`: the slot and hotbar slot `button` exchange.
    fn swap(&mut self, target: usize, button: usize) {
        let hotbar = self.size + PLAYER_SLOTS - HOTBAR + button;
        if target == hotbar {
            return;
        }
        self.swap_with(target, hotbar);
        self.remember(target);
    }

    fn swap_with(&mut self, target: usize, hotbar: usize) {
        let source = self.slots[hotbar].clone();
        let there = self.slots[target].clone();
        match (source, there) {
            (None, None) => {}
            (None, Some(taken)) => {
                self.slots[hotbar] = Some(taken);
                self.slots[target] = None;
            }
            (Some(mut source), None) => {
                if self.may_place(target, &source.item) {
                    let max = Self::limit(&source);
                    if source.count > max {
                        let part = Stack::new(source.item.clone(), max);
                        source.count -= max;
                        self.slots[hotbar] = Some(source);
                        self.slots[target] = Some(part);
                    } else {
                        self.slots[hotbar] = None;
                        self.slots[target] = Some(source);
                    }
                }
            }
            (Some(mut source), Some(taken)) => {
                if self.may_place(target, &source.item) {
                    let max = Self::limit(&source);
                    if source.count > max {
                        // What doesn't fit stays in the hotbar slot; the old stack goes to the inventory's room.
                        let part = Stack::new(source.item.clone(), max);
                        source.count -= max;
                        self.slots[hotbar] = Some(source);
                        self.slots[target] = Some(part);
                        let mut taken = taken;
                        let end = self.slots.len();
                        self.move_to(&mut taken, self.size..end, true);
                    } else {
                        self.slots[hotbar] = Some(taken);
                        self.slots[target] = Some(source);
                    }
                }
            }
        }
    }

    /// The PICKUP_ALL branch of `doClick` (a double click): everything of the cursor's kind, partly filled stacks
    /// first, from the first slot (left button) or the last.
    fn pickup_all(&mut self, s: usize, button: i32) {
        let Some(carried) = self.cursor.clone() else { return };
        if self.slots[s].is_some() {
            return;
        }
        let total = self.slots.len();
        let max = carried.item.max_stack;
        let order: Vec<usize> = if button == 0 { (0..total).collect() } else { (0..total).rev().collect() };
        for pass in 0..2 {
            for &t in &order {
                let have = self.cursor.as_ref().map_or(0, |c| c.count);
                if have >= max {
                    break;
                }
                let Some(item) = self.slots[t].clone() else { continue };
                if !same(&item, &carried) || (pass == 0 && item.count == item.item.max_stack) {
                    continue;
                }
                if let Some(taken) = self.take(t, (max - have).min(item.count))
                    && let Some(cursor) = self.cursor.as_mut()
                {
                    cursor.count += taken.count;
                }
            }
        }
    }
}

/// The inventory slot (0 to 8 the hotbar) of a menu's player slot `index`: 27 main ones, then the hotbar.
pub fn inventory_slot(index: usize) -> usize {
    if index < 27 { index + 9 } else { index - 27 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_lists_the_main_slots_before_the_hotbar() {
        assert_eq!([0, 26, 27, 35].map(inventory_slot), [9, 35, 0, 8]);
    }
    use crate::rules::toolbox::Item;

    fn item(id: &str, max: u32) -> Item {
        Item { id: id.into(), components: String::new(), max_stack: max, damageable: false, fits: true }
    }
    fn stack(id: &str, max: u32, count: u32) -> Option<Stack> {
        Some(Stack::new(item(id, max), count))
    }
    fn menu(view: Vec<Option<Stack>>) -> Menu {
        let size = view.len();
        Menu::new(view, vec![], 0..size)
    }

    #[test]
    fn left_click_takes_a_stack_and_puts_it_down() {
        let mut m = menu(vec![stack("a", 64, 10), None, None]);
        m.click(0, 0, PICKUP);
        assert_eq!(m.cursor, stack("a", 64, 10));
        assert_eq!(m.slots[0], None);
        m.click(2, 0, PICKUP);
        assert_eq!(m.cursor, None);
        assert_eq!(m.slots[2], stack("a", 64, 10));
    }

    #[test]
    fn right_click_takes_half_rounded_up_and_places_one() {
        let mut m = menu(vec![stack("a", 64, 5), None]);
        m.click(0, 1, PICKUP);
        assert_eq!(m.cursor, stack("a", 64, 3));
        assert_eq!(m.slots[0], stack("a", 64, 2));
        m.click(1, 1, PICKUP);
        assert_eq!(m.slots[1], stack("a", 64, 1));
        assert_eq!(m.cursor, stack("a", 64, 2));
    }

    #[test]
    fn another_kind_swaps_and_the_same_kind_stacks_up_to_the_limit() {
        let mut m = menu(vec![stack("a", 64, 60), stack("b", 64, 1)]);
        m.cursor = stack("a", 64, 10);
        m.click(0, 0, PICKUP);
        assert_eq!(m.slots[0], stack("a", 64, 64));
        assert_eq!(m.cursor, stack("a", 64, 6));
        m.click(1, 0, PICKUP);
        assert_eq!(m.slots[1], stack("a", 64, 6));
        assert_eq!(m.cursor, stack("b", 64, 1));
    }

    #[test]
    fn an_unstackable_item_stays_at_one() {
        let mut m = menu(vec![stack("pick", 1, 1), None]);
        m.click(0, 0, PICKUP);
        m.click(1, 1, PICKUP);
        assert_eq!(m.slots[1], stack("pick", 1, 1));
        assert_eq!(m.cursor, None);
    }

    #[test]
    fn a_slot_outside_the_input_only_gives() {
        let mut m = Menu::new(vec![stack("a", 64, 3), None], vec![], 1..2);
        m.cursor = stack("a", 64, 2);
        m.click(0, 0, PICKUP);
        // Not placed on the output; it is taken from up to the cursor's room.
        assert_eq!(m.slots[0], None);
        assert_eq!(m.cursor, stack("a", 64, 5));
        m.click(1, 0, PICKUP);
        assert_eq!(m.slots[1], stack("a", 64, 5));
    }

    #[test]
    fn shift_click_moves_between_the_view_and_the_inventory() {
        let mut m = Menu::new(vec![stack("a", 64, 10), None], vec![stack("a", 64, 60)], 0..2);
        // From the inventory (menu slot 2): onto the same kind first, then the empty slot.
        m.click(2, 0, QUICK_MOVE);
        assert_eq!(m.slots[0], stack("a", 64, 64));
        assert_eq!(m.slots[1], stack("a", 64, 6));
        assert_eq!(m.slots[2], None);
        // From the view back: the last inventory slot first.
        m.click(1, 0, QUICK_MOVE);
        assert_eq!(m.slots[1], None);
        assert_eq!(m.slots[2 + PLAYER_SLOTS - 1], stack("a", 64, 6));
    }

    #[test]
    fn number_key_swaps_with_the_hotbar_slot() {
        let mut m = Menu::new(vec![stack("a", 64, 4), None], vec![], 0..2);
        let hotbar = 2 + PLAYER_SLOTS - 9;
        m.click(0, 0, SWAP);
        assert_eq!(m.slots[hotbar], stack("a", 64, 4));
        assert_eq!(m.slots[0], None);
        m.click(1, 0, SWAP);
        assert_eq!(m.slots[1], stack("a", 64, 4));
        assert_eq!(m.slots[hotbar], None);
    }

    #[test]
    fn double_click_gathers_the_kind_onto_the_cursor() {
        let mut m = menu(vec![None, stack("a", 64, 20), stack("a", 64, 64), stack("b", 64, 5)]);
        m.cursor = stack("a", 64, 1);
        m.click(0, 0, PICKUP_ALL);
        assert_eq!(m.cursor, stack("a", 64, 64));
        assert_eq!(m.slots[1], None);
        assert_eq!(m.slots[2], stack("a", 64, 21));
        assert_eq!(m.slots[3], stack("b", 64, 5));
    }

    fn drag_over(m: &mut Menu, kind: i32, slots: &[i32]) {
        m.click(OUTSIDE, kind << 2, QUICK_CRAFT);
        for slot in slots {
            m.click(*slot, kind << 2 | 1, QUICK_CRAFT);
        }
        m.click(OUTSIDE, kind << 2 | 2, QUICK_CRAFT);
    }

    #[test]
    fn a_drag_splits_evenly_or_puts_one_each() {
        let mut m = menu(vec![None, stack("a", 64, 3), None, stack("b", 64, 1)]);
        m.cursor = stack("a", 64, 10);
        drag_over(&mut m, 0, &[0, 1, 2, 3]);
        assert_eq!((&m.slots[0], &m.slots[1], &m.slots[2]), (&stack("a", 64, 3), &stack("a", 64, 6), &stack("a", 64, 3)));
        assert_eq!((&m.slots[3], &m.cursor), (&stack("b", 64, 1), &stack("a", 64, 1)));
        let mut m = menu(vec![None, None, None]);
        m.cursor = stack("a", 64, 2);
        drag_over(&mut m, 1, &[0, 1, 2]);
        assert_eq!(m.slots[..3], [stack("a", 64, 1), stack("a", 64, 1), None]);
        assert_eq!((m.cursor, m.drag), (None, Drag::default()));
    }

    #[test]
    fn a_drag_over_one_slot_is_a_click_and_another_click_ends_one() {
        let mut m = menu(vec![None, None]);
        m.cursor = stack("a", 64, 9);
        drag_over(&mut m, 1, &[1]);
        assert_eq!((&m.slots[1], &m.cursor), (&stack("a", 64, 1), &stack("a", 64, 8)));
        m.click(OUTSIDE, 0, QUICK_CRAFT);
        m.click(0, 0, PICKUP);
        assert_eq!((&m.slots[0], &m.cursor), (&None, &stack("a", 64, 8)));
        m.click(0, 0, PICKUP);
        assert_eq!(m.slots[0], stack("a", 64, 8));
    }

    #[test]
    fn a_click_outside_and_the_drop_key_throw() {
        let mut m = menu(vec![stack("a", 64, 5)]);
        m.cursor = stack("b", 64, 3);
        m.click(OUTSIDE, 1, PICKUP);
        m.click(OUTSIDE, 0, PICKUP);
        m.click(0, 0, THROW);
        m.click(0, 1, THROW);
        let dropped: Vec<(&str, u32)> = m.dropped.iter().map(|s| (s.item.id.as_str(), s.count)).collect();
        assert_eq!(dropped, [("b", 1), ("b", 2), ("a", 1), ("a", 4)]);
        assert_eq!((m.cursor, &m.slots[0]), (None, &None));
    }

    #[test]
    fn a_middle_click_copies_only_in_creative() {
        let mut m = menu(vec![stack("a", 16, 5)]);
        m.click(0, 2, CLONE);
        assert_eq!(m.cursor, None);
        m.creative = true;
        m.click(0, 2, CLONE);
        assert_eq!((m.cursor, &m.slots[0]), (stack("a", 16, 16), &stack("a", 16, 5)));
    }
}
