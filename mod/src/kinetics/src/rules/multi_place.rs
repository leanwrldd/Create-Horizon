//! A whole layer of a wide Fluid Tank or Item Vault from one click on its end. Ported from Create's
//! `FluidTankItem.tryMultiPlace` and `ItemVaultItem.tryMultiPlace` (MIT, the Creators of Create).
//!
//! No game types here: the glue (`machines/multi_place.rs`) finds the multi-block that was clicked and reads the cells.

use crate::{Axis, Dir, Pos};

/// `SILENCED_METAL`: the blocks of a layer are less noisy than the one that was clicked. Volume and pitch.
pub const QUIET: (f32, f32) = (0.1, 1.5);

/// The multi-block whose end was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whole {
    /// The block with the lowest coordinates.
    pub controller: Pos,
    /// The way it is long: `Y` for a tank.
    pub axis: Axis,
    pub width: i32,
    pub length: i32,
}

/// What stands in a cell of the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// The same kind of block: it stays.
    Same,
    /// Something a block can take the place of.
    Free,
    Taken,
}

/// The cells of the layer next to the end `clicked`, when the block put at `placed` is in that layer. Empty for a
/// multi-block one wide and for a click on a side.
pub fn layer(whole: Whole, clicked: Dir, placed: Pos) -> Vec<Pos> {
    let Whole { controller, axis, width, length } = whole;
    if width <= 1 || clicked.axis() != axis {
        return Vec::new();
    }
    let along = match axis {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    };
    let mut start = controller;
    start[along] += if clicked.normal()[along] < 0 { -1 } else { length };
    if start[along] != placed[along] {
        return Vec::new();
    }
    let cell = |a: i32, b: i32| match axis {
        Axis::X => [start[0], start[1] + a, start[2] + b],
        Axis::Y => [start[0] + a, start[1], start[2] + b],
        Axis::Z => [start[0] + a, start[1] + b, start[2]],
    };
    (0..width).flat_map(|a| (0..width).map(move |b| cell(a, b))).collect()
}

/// The cells to fill. Nothing at all when one is taken or the player `holds` too few (`None`: a creative player).
pub fn to_fill(cells: &[(Pos, Cell)], holds: Option<u32>) -> Vec<Pos> {
    if cells.iter().any(|(_, cell)| *cell == Cell::Taken) {
        return Vec::new();
    }
    let free: Vec<Pos> = cells.iter().filter(|(_, cell)| *cell == Cell::Free).map(|(pos, _)| *pos).collect();
    if holds.is_some_and(|holds| (holds as usize) < free.len()) { Vec::new() } else { free }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TANK: Whole = Whole { controller: [10, 64, 20], axis: Axis::Y, width: 2, length: 3 };

    #[test]
    fn a_click_on_top_of_a_tank_fills_the_layer_above_it() {
        let cells = layer(TANK, Dir::Up, [11, 67, 20]);
        assert_eq!(cells, [[10, 67, 20], [10, 67, 21], [11, 67, 20], [11, 67, 21]]);
    }

    #[test]
    fn a_click_underneath_fills_the_layer_below() {
        assert_eq!(layer(TANK, Dir::Down, [10, 63, 21])[3], [11, 63, 21]);
        assert_eq!(layer(Whole { width: 3, ..TANK }, Dir::Down, [10, 63, 21]).len(), 9);
    }

    #[test]
    fn nothing_for_a_side_a_narrow_tank_or_a_block_outside_the_layer() {
        assert!(layer(TANK, Dir::East, [12, 64, 20]).is_empty());
        assert!(layer(Whole { width: 1, ..TANK }, Dir::Up, [10, 67, 20]).is_empty());
        // The tank grew in the meantime.
        assert!(layer(TANK, Dir::Up, [10, 66, 20]).is_empty());
    }

    #[test]
    fn a_vault_grows_along_its_own_axis() {
        let vault = Whole { controller: [0, 0, 0], axis: Axis::X, width: 2, length: 4 };
        assert_eq!(layer(vault, Dir::East, [4, 1, 1]), [[4, 0, 0], [4, 0, 1], [4, 1, 0], [4, 1, 1]]);
        assert_eq!(layer(vault, Dir::West, [-1, 1, 1])[0], [-1, 0, 0]);
        assert!(layer(vault, Dir::Up, [0, 2, 0]).is_empty());
        let vault = Whole { axis: Axis::Z, ..vault };
        assert_eq!(layer(vault, Dir::South, [1, 1, 4]), [[0, 0, 4], [0, 1, 4], [1, 0, 4], [1, 1, 4]]);
    }

    #[test]
    fn blocks_already_there_stay_and_cost_nothing() {
        let cells = [([0; 3], Cell::Same), ([1; 3], Cell::Free), ([2; 3], Cell::Free)];
        assert_eq!(to_fill(&cells, Some(2)), [[1; 3], [2; 3]]);
        assert_eq!(to_fill(&cells, None).len(), 2);
    }

    #[test]
    fn all_or_nothing() {
        let cells = [([0; 3], Cell::Same), ([1; 3], Cell::Free), ([2; 3], Cell::Free)];
        assert!(to_fill(&cells, Some(1)).is_empty());
        assert!(to_fill(&[([1; 3], Cell::Free), ([2; 3], Cell::Taken)], None).is_empty());
    }
}
