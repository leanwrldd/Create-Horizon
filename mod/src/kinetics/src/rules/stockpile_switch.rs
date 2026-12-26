//! The Threshold Switch's rules (`ThresholdSwitchBlockEntity`): how full the block it looks at
//! is, when its signal turns on and off, and the glass it shows. No game types.
//!
//! Ported from Create `content/redstone/thresholdSwitch/ThresholdSwitchBlockEntity`
//! (`updateCurrentLevel`, `shouldBePowered`) and `ThresholdSwitchScreen` (the ranges and the
//! step of its two inputs).
//!
//! The screen is `rules::threshold_screen`.

/// The saved defaults: `onWhenAbove = 128` and `offWhenBelow = 64`.
pub const ON_ABOVE: i32 = 128;
pub const OFF_BELOW: i32 = 64;
/// `scheduleBlockTick`: ticks from a change of state to the change of the signal.
pub const POWER_DELAY: i32 = 2;
/// `setLazyTickRate(10)`: ticks between looks at the block it faces.
pub const LAZY_TICK: i64 = 10;
/// A stack of items: the step of the screen's input in stacks.
pub const STACK: i32 = 64;
/// A bucket: the step of the screen's input for fluids (`valueStep = 1000`).
pub const BUCKET: i32 = 1000;
/// `Math.min(stackInSlot.getOrDefault(MAX_STACK_SIZE, 64), slotLimit)` for an empty slot: 64.
pub const EMPTY_SLOT_SPACE: i32 = 64;

/// What the switch looks at (`ThresholdType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unsupported,
    Items,
    Fluids,
    /// `CUSTOM`: a pulley, read as the height its structure hangs at (`ThresholdSwitchObservable`).
    Height,
}

/// How full the block it looks at is, in the unit of its kind: items or millibuckets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub min: i32,
    pub current: i32,
    pub max: i32,
}

/// The room in one inventory slot (`updateCurrentLevel`): the item's stack size, or 64 for an
/// empty one, never more than the slot's limit.
pub fn slot_space(stack_size: Option<u32>, slot_limit: u32) -> i32 {
    stack_size.map_or(EMPTY_SLOT_SPACE, |size| size.min(slot_limit) as i32)
}

/// `Mth.clamp(currentLevel, currentMinLevel, currentMaxLevel)`.
pub fn clamp(level: i32, min: i32, max: i32) -> i32 {
    level.max(min).min(max.max(min))
}

/// The switch's own state after a look: `redstoneState` turns off at or below `off_below` and on
/// at or above `on_above`, and keeps what it was between them.
pub fn next_state(powered: bool, current: i32, on_above: i32, off_below: i32) -> bool {
    if powered && current <= off_below {
        false
    } else if !powered && current >= on_above {
        true
    } else {
        powered
    }
}

/// `shouldBePowered`: the signal, which the Invert button flips.
pub fn should_be_powered(inverted: bool, state: bool) -> bool {
    inverted != state
}

/// The `level` property the glass shows (`displayLevel`): 0 when empty, else 1 to 5 by how full.
pub fn display_level(level: Level) -> i32 {
    if level.current > 0 {
        let normed = (level.current - level.min) as f32 / (level.max - level.min) as f32;
        // Java's `(int)` of NaN is 0, as Rust's `as`.
        (1.0 + normed * 4.0) as i32
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signal_turns_on_at_the_upper_threshold_and_off_at_the_lower() {
        // Starts off; rising past 128 turns it on, staying between keeps it, 64 turns it off.
        assert!(!next_state(false, 127, ON_ABOVE, OFF_BELOW));
        assert!(next_state(false, 128, ON_ABOVE, OFF_BELOW));
        assert!(next_state(true, 100, ON_ABOVE, OFF_BELOW));
        assert!(next_state(true, 65, ON_ABOVE, OFF_BELOW));
        assert!(!next_state(true, 64, ON_ABOVE, OFF_BELOW));
        assert!(!next_state(false, 100, ON_ABOVE, OFF_BELOW));
    }

    #[test]
    fn inverting_flips_the_signal() {
        assert!(should_be_powered(false, true));
        assert!(!should_be_powered(false, false));
        assert!(!should_be_powered(true, true));
        assert!(should_be_powered(true, false));
    }

    #[test]
    fn the_glass_shows_how_full_it_is() {
        let at = |current| display_level(Level { min: 0, current, max: 1000 });
        assert_eq!(at(0), 0);
        assert_eq!(at(1), 1);
        assert_eq!(at(250), 2);
        assert_eq!(at(500), 3);
        assert_eq!(at(750), 4);
        assert_eq!(at(1000), 5);
        // A target with no room reads as empty, not as a division by zero.
        assert_eq!(display_level(Level { min: 0, current: 0, max: 0 }), 0);
    }

    #[test]
    fn a_slot_holds_its_stack_size_or_64_when_empty() {
        assert_eq!(slot_space(Some(16), 64), 16);
        assert_eq!(slot_space(Some(64), 64), 64);
        assert_eq!(slot_space(None, 64), 64);
        assert_eq!(slot_space(Some(99), 64), 64);
        assert_eq!(clamp(70, 0, 60), 60);
        assert_eq!(clamp(-1, 0, 60), 0);
    }
}
