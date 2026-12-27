//! What a comparator reads from Create's machines (`getAnalogOutputSignal` of each block): the level of a tank, how much of
//! a stack lies on a Depot, how far a dial has turned. The Item Vault, Toolbox, rails, signals and stations have their own.

use super::fluid_tank::comparator_level;

/// `ComparatorUtil.levelOfSmartFluidTank`, `BacktankBlockEntity.getComparatorOutput`: `amount` of `capacity`.
pub fn level_of(amount: i32, capacity: i32) -> i32 {
    if capacity <= 0 { 0 } else { comparator_level(amount as f32 / capacity as f32).clamp(0, 15) }
}

/// `SharedDepotBlockMethods.getComparatorInputOverride`: everything on the plate (`getPresentStackSize`) against the size of
/// one stack; a `max` of 0 (an ejector that takes any size) counts as 64.
pub fn depot(present: u32, max: u32) -> i32 {
    let fraction = present as f32 / if max == 0 { 64 } else { max } as f32;
    ((fraction * 14.0).floor() as i32 + i32::from(present > 0)).clamp(0, 15)
}

/// `GaugeBlock.getAnalogOutputSignal`: the dial's target, rounded up.
pub fn dial(target: f32) -> i32 {
    (target * 14.0).clamp(0.0, 15.0).ceil() as i32
}

/// `LitBlazeBurnerBlock.getAnalogOutputSignal`.
pub fn lit_burner(soul: bool) -> i32 {
    if soul { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tank_reads_its_level() {
        assert_eq!([0, 1, 500, 999, 1000].map(|mb| level_of(mb, 1000)), [0, 1, 8, 14, 15]);
        assert_eq!(level_of(5, 0), 0);
    }

    #[test]
    fn a_depot_reads_its_stack() {
        assert_eq!([0, 1, 32, 64, 128].map(|n| depot(n, 64)), [0, 1, 8, 15, 15]);
        // One of sixteen pearls, and an ejector set to four.
        assert_eq!((depot(16, 16), depot(4, 4), depot(4, 0)), (15, 15, 1));
    }

    #[test]
    fn a_gauge_reads_its_dial() {
        assert_eq!([0.0, 0.01, 0.45, 0.75, 1.0, 1.125].map(dial), [0, 1, 7, 11, 14, 15]);
        assert_eq!((lit_burner(false), lit_burner(true)), (1, 2));
    }
}
