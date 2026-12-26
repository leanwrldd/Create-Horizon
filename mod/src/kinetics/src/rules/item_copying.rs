//! Copying a written item onto blank ones in the crafting grid (`ItemCopyingRecipe`): a Clipboard, a filter or a Schedule.
//! The rule without game types.

use super::{clipboard, filter, package};

/// The recipe's type and serializer.
pub const ID: &str = "create:item_copying";

/// The items that can be copied (`SupportsItemCopying`), each with the component that is written on it.
pub const COPIED: [(&str, &str); 5] = [
    ("create:clipboard", clipboard::COMPONENT),
    ("create:filter", filter::FILTER_ITEMS),
    ("create:attribute_filter", filter::ATTRIBUTE_FILTER_MATCHED_ATTRIBUTES),
    ("create:package_filter", package::ADDRESS),
    ("create:schedule", "create:train_schedule"),
];

/// `createCopy`: a copy has none of these.
pub const NOT_COPIED: [&str; 2] = ["minecraft:enchantments", "minecraft:stored_enchantments"];

/// What a cell of the grid holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Empty,
    /// An item that can't be copied.
    Other,
    /// One of [`COPIED`], by its place there.
    Copied { item: usize, written: bool },
}

/// `copyCheck`: the cell to copy and how many the grid makes of it: the written item and at least one blank of its kind,
/// and nothing else.
pub fn copy(cells: &[Cell]) -> Option<(usize, u32)> {
    let source = cells.iter().position(|cell| matches!(cell, Cell::Copied { written: true, .. }))?;
    let Cell::Copied { item: kind, .. } = cells[source] else { return None };
    let mut blanks = 0;
    for (index, cell) in cells.iter().enumerate() {
        match *cell {
            Cell::Empty => {}
            _ if index == source => {}
            Cell::Copied { item, written: false } if item == kind => blanks += 1,
            _ => return None,
        }
    }
    (blanks > 0).then_some((source, blanks + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANK: Cell = Cell::Copied { item: 1, written: false };
    const WRITTEN: Cell = Cell::Copied { item: 1, written: true };

    #[test]
    fn blanks_become_copies() {
        assert_eq!(copy(&[BLANK, Cell::Empty, WRITTEN, BLANK]), Some((2, 3)));
    }

    #[test]
    fn nothing_else_may_lie_in_the_grid() {
        assert_eq!(copy(&[WRITTEN, Cell::Empty]), None);
        assert_eq!(copy(&[BLANK, BLANK]), None);
        assert_eq!(copy(&[WRITTEN, WRITTEN]), None);
        assert_eq!(copy(&[WRITTEN, BLANK, Cell::Other]), None);
        assert_eq!(copy(&[WRITTEN, Cell::Copied { item: 0, written: false }]), None);
    }
}
