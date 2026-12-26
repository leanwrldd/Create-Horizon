//! The Extendo Grip (`ExtendoGripItem`): a reach bonus while held (3 blocks for one, 5 for two, one in
//! each hand), more knockback, and wear that a worn Backtank can take instead. No game types.

pub const EXTENDO_GRIP: &str = "create:extendo_grip";
/// `singleRangeAttributeModifier` and `doubleRangeAttributeModifier`: `ADD_VALUE` to
/// `Attributes.BLOCK_INTERACTION_RANGE`.
pub const SINGLE_RANGE: f64 = 3.0;
pub const DOUBLE_RANGE: f64 = 5.0;
/// `Attributes.BLOCK_INTERACTION_RANGE`'s base for a player.
pub const BASE_REACH: f64 = 4.5;
/// `attacksByExtendoGripHaveMoreKnockback`: `event.setStrength(strength + 2)`.
pub const EXTRA_KNOCKBACK: f64 = 2.0;
/// `CEquipment.maxExtendoGripActions`: free actions a full Copper Backtank gives.
pub const MAX_ACTIONS: i32 = 1000;

/// How many grips are held: `holdingExtendo` is one hand xor the other, `holdingDualExtendo` both.
pub fn grips(main: bool, off: bool) -> u8 {
    u8::from(main) + u8::from(off)
}

/// A modifier the grips put on a player: the attribute, the modifier's id, and what it adds while it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub attribute: &'static str,
    pub id: &'static str,
    pub adds: Option<f64>,
}

pub const BLOCK_REACH: &str = "minecraft:block_interaction_range";
pub const ENTITY_REACH: &str = "minecraft:entity_interaction_range";

/// `singleRangeAttributeModifier`, `doubleRangeAttributeModifier`, and what stands for
/// `dontMissEntitiesWhenYouHaveHighReachDistance`: Create lets a click on nothing reach entities as far as blocks (half a block
/// less outside creative), which here is the entity reach itself. Vanilla's are 4.5 and 3, and 5 and 5 in creative.
pub fn reach(grips: u8, creative: bool) -> [Reach; 3] {
    let (one, two) = ((grips == 1).then_some(SINGLE_RANGE), (grips > 1).then_some(DOUBLE_RANGE));
    let entities = one.or(two).map(|adds| if creative { adds } else { BASE_REACH + adds - 0.5 - 3.0 });
    [
        Reach { attribute: BLOCK_REACH, id: "create:single_range_attribute_modifier", adds: one },
        Reach { attribute: BLOCK_REACH, id: "create:double_range_attribute_modifier", adds: two },
        Reach { attribute: ENTITY_REACH, id: "create:extendo_grip_entity_range", adds: entities },
    ]
}

/// Whether a player's reach base is one that earlier builds of this port left behind (they changed the base itself).
pub fn left_behind(base: f64) -> bool {
    [SINGLE_RANGE, DOUBLE_RANGE].iter().any(|adds| (base - BASE_REACH - adds).abs() < 1e-6)
}

/// `BacktankUtil.canAbsorbDamage`'s cost: `max(airInBacktank / usesPerTank, 1)`; free with no limit.
pub fn backtank_cost(max_air: i32, uses_per_tank: i32) -> Option<i32> {
    (uses_per_tank != 0).then(|| (max_air / uses_per_tank).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_grip_adds_three_and_two_add_five() {
        assert_eq!(grips(true, false), 1);
        assert_eq!(grips(false, true), 1);
        assert_eq!(grips(true, true), 2);
        assert_eq!(grips(false, false), 0);
        let adds = |grips| reach(grips, false).map(|reach| reach.adds);
        assert_eq!(adds(0), [None; 3]);
        // Blocks to 7.5 and 9.5, entities to 7 and 9.
        assert_eq!(adds(1), [Some(3.0), None, Some(4.0)]);
        assert_eq!(adds(2), [None, Some(5.0), Some(6.0)]);
        // In creative both reach 8.
        assert_eq!(reach(1, true)[2].adds, Some(3.0));
    }

    #[test]
    fn a_base_an_older_build_left_is_known() {
        assert!(left_behind(7.5) && left_behind(9.5));
        assert!(!left_behind(4.5) && !left_behind(6.0));
    }

    #[test]
    fn a_backtank_takes_the_use_at_a_share_of_its_air() {
        assert_eq!(backtank_cost(900, 1000), Some(1));
        assert_eq!(backtank_cost(900, 10), Some(90));
        assert_eq!(backtank_cost(900, 0), None);
    }
}
