//! The Copper and Netherite Diving Helmets and Boots: `DivingHelmetItem.breatheUnderwater`,
//! `DivingBootsItem` and `NetheriteDivingHandler`, with no game types. What the helmet does with the
//! air of a backtank, who is fire immune, and the boots' sinking.

pub const COPPER_HELMET: &str = "create:copper_diving_helmet";
pub const NETHERITE_HELMET: &str = "create:netherite_diving_helmet";
pub const COPPER_BOOTS: &str = "create:copper_diving_boots";
pub const NETHERITE_BOOTS: &str = "create:netherite_diving_boots";
pub const NETHERITE_BACKTANK: &str = "create:netherite_backtank";
/// `Entity.getMaxAirSupply`: what a breath refills to.
pub const MAX_AIR_SUPPLY: i32 = 300;
/// `level.getGameTime() % 20 == 0`: a tank gives up one air a second.
pub const CONSUME_PERIOD: u32 = 20;
/// `DivingBootsItem.accelerateDescentUnderwater`: the extra pull down each tick, in blocks a tick.
pub const SINK: f64 = 0.05;
/// What a jump off the sea floor adds.
pub const SEA_FLOOR_JUMP: f64 = 0.5;

pub fn is_diving_helmet(id: &str) -> bool {
    id == COPPER_HELMET || id == NETHERITE_HELMET
}

pub fn is_diving_boots(id: &str) -> bool {
    id == COPPER_BOOTS || id == NETHERITE_BOOTS
}

/// `NetheriteDivingHandler.isNetheriteArmor`: armour with `FIRE_RESISTANT`, which in vanilla is
/// every netherite piece (and Create's).
pub fn is_netherite_armor(id: &str) -> bool {
    (id.starts_with("minecraft:netherite_") || id.starts_with("create:netherite_"))
        && ["_helmet", "_chestplate", "_leggings", "_boots", "_backtank"].iter().any(|s| id.ends_with(s))
}

/// `NetheriteDivingHandler`'s four bits: a netherite diving helmet, a netherite backtank with air, and
/// netherite leggings and boots. `chest` is the worn chest item and its air.
pub fn full_netherite_set(helmet: Option<&str>, chest: Option<(&str, i32)>, legs: Option<&str>, feet: Option<&str>) -> bool {
    helmet == Some(NETHERITE_HELMET)
        && chest.is_some_and(|(id, air)| id == NETHERITE_BACKTANK && air > 0)
        && legs.is_some_and(is_netherite_armor)
        && feet.is_some_and(is_netherite_armor)
}

/// The damage a fully dressed player doesn't take (`setFireImmune`: burning, lava, fire, hot floors).
pub fn is_fire_damage(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "minecraft:in_fire" | "minecraft:on_fire" | "minecraft:lava" | "minecraft:hot_floor"
    )
}

/// What the helmet does about breathing (`breatheUnderwater` for water).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breath {
    pub can_breathe: bool,
    /// How much air this tick refills (the maximum), when the helmet took over.
    pub refill: Option<i32>,
    /// Whether the tank gives one air this tick (every `CONSUME_PERIOD`th).
    pub uses_air: bool,
}

/// `can_breathe` is what the game found, `helmet` whether a diving helmet is worn, `tank_air` the air
/// of the tank that would be used (0 for none) and `counter` how many ticks the helmet has been
/// breathing for this player.
pub fn breathe(can_breathe: bool, helmet: bool, tank_air: i32, counter: u32) -> Breath {
    if !helmet || can_breathe || tank_air <= 0 {
        return Breath { can_breathe, refill: None, uses_air: false };
    }
    Breath { can_breathe: true, refill: Some(MAX_AIR_SUPPLY), uses_air: counter % CONSUME_PERIOD == 0 }
}

/// `breatheUnderwater` in lava: a netherite helmet and a netherite tank with air drain one air a
/// second (nothing refills).
pub fn lava_drain(helmet: Option<&str>, chest: Option<(&str, i32)>, in_lava: bool, counter: u32) -> bool {
    in_lava
        && helmet == Some(NETHERITE_HELMET)
        && chest.is_some_and(|(id, air)| id == NETHERITE_BACKTANK && air > 0)
        && counter % CONSUME_PERIOD == 0
}

/// How the player who moves is doing after their own tick, on the client that moves them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    pub velocity: [f64; 3],
    pub on_ground: bool,
    /// The last move was stopped by a floor or a ceiling: in water Create takes both for ground.
    pub vertical_collision: bool,
    pub swimming: bool,
    pub flying: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub jumping: bool,
    /// The keys held: forward is positive, either side isn't zero.
    pub forward: f32,
    pub strafe: f32,
}

/// `DivingBootsItem.accelerateDescentUnderwater`, for a player in water with the boots on: what their velocity gains this
/// tick. They sink, jump off the sea floor, and walk faster until they are fast.
pub fn water_kick(m: &Motion) -> [f64; 3] {
    if m.swimming || m.flying {
        return [0.0; 3];
    }
    let up = if m.jumping && (m.on_ground || m.vertical_collision) { SEA_FLOOR_JUMP } else { -SINK };
    let [x, _, z] = m.velocity;
    let slow = x.hypot(z) < 0.145 && (m.forward > 0.0 || m.strafe != 0.0) && !m.sneaking;
    let gain = if slow { 0.3 } else { 0.0 };
    [x * gain, up, z * gain]
}

/// `DivingBootsItem.getMovementMultiplier` in lava, for the netherite boots. `was_grounded` is `LavaGrounded`: they stood on
/// the ground at the last tick; `eye_in_lava` their eyes are under it. `y` is the velocity of the move just made.
pub fn lava_multiplier(m: &Motion, y: f64, was_grounded: bool, eye_in_lava: bool) -> [f64; 2] {
    let falling = if y < 0.0 { (2.5 - y.abs() * 2.0).max(0.0) } else { 1.0 };
    if m.on_ground {
        return [if m.sprinting { 1.85 } else { 1.75 }, falling];
    }
    let vertical = if m.jumping && was_grounded {
        if y == 0.0 { 0.0 } else { (if eye_in_lava { 1.0 } else { 0.5 }) / y }
    } else if y > 0.0 {
        1.3
    } else {
        falling
    };
    [1.75, vertical]
}

/// What the velocity gains from [`lava_multiplier`]. Create multiplies right after the move, before the lava's drag and
/// pull (`LivingEntity.travelInLava`); here both are over, so they are taken off first. `depth` is how deep the player stands
/// in the lava.
pub fn lava_kick(m: &Motion, was_grounded: bool, eye_in_lava: bool, depth: f64) -> [f64; 3] {
    if m.flying {
        return [0.0; 3];
    }
    // Deeper than `getFluidJumpThreshold` the drag is a half all round; shallower, falling keeps four fifths and sinks a
    // little more (`getFluidFallingAdjustedMovement`).
    let (drag, pull) = match (depth > 0.4, m.sprinting) {
        (true, _) => (0.5, 0.02),
        (false, true) => (0.8, 0.02),
        (false, false) => (0.8, 0.025),
    };
    let [x, y, z] = m.velocity;
    let moved = (y + pull) / drag;
    // Standing still is a hair off zero after that sum.
    let moved = if moved.abs() < 1.0e-6 { 0.0 } else { moved };
    let [sideways, up] = lava_multiplier(m, moved, was_grounded, eye_in_lava);
    let lift = if moved == 0.0 { 0.0 } else { moved * (up - 1.0) * drag };
    [x * (sideways - 1.0), lift, z * (sideways - 1.0)]
}

// ---- the air left (`RemainingAirOverlay`) ------------------------------------------------------------------------------

/// `MobEffectUtil.hasWaterBreathing`.
pub const BREATHING_EFFECTS: [&str; 3] =
    ["minecraft:water_breathing", "minecraft:conduit_power", "minecraft:breath_of_the_nautilus"];

/// What the player wears and is in, as the client knows it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Diver<'a> {
    pub helmet: Option<&'a str>,
    /// The tank worn and its air.
    pub tank: Option<(&'a str, i32)>,
    pub in_lava: bool,
    /// The eyes are in water, and not in a bubble column.
    pub eyes_in_water: bool,
    /// An effect or the game mode lets them breathe there.
    pub breathes_water: bool,
}

/// The seconds of air to show, while the helmet breathes from the tank (`breatheUnderwater`'s `VisualBacktankAir`).
pub fn air_shown(d: &Diver<'_>) -> Option<i32> {
    let (tank, air) = d.tank.filter(|(_, air)| *air > 0)?;
    let helmet = d.helmet.filter(|id| is_diving_helmet(id))?;
    let shows = if d.in_lava {
        helmet == NETHERITE_HELMET && tank == NETHERITE_BACKTANK
    } else {
        d.eyes_in_water && !d.breathes_water
    };
    shows.then_some(air)
}

/// Where the tank is drawn, its time beside it (16, 5) further: above the right half of the hotbar, a row lower with a
/// netherite tank.
pub fn air_at(size: [i32; 2], tank: &str) -> (i32, i32) {
    (size[0] / 2 + 90, size[1] - 53 + if tank == NETHERITE_BACKTANK { 9 } else { 0 })
}

/// `StringUtil.formatTickDuration` of the seconds left after this one.
pub fn air_text(air: i32) -> String {
    let left = (air - 1).max(0);
    let (hours, minutes, seconds) = (left / 3600, left / 60 % 60, left % 60);
    if hours > 0 { format!("{hours:02}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

/// White, and in the last minute redder every other second.
pub fn air_colour(air: i32) -> u32 {
    if air >= 60 || air % 2 != 0 {
        return 0xFF_FFFF;
    }
    let white = (air as f32 / 60.0).max(0.25);
    let other = (255.0 * white) as u32;
    0xFF_0000 | other << 8 | other
}

/// How a worn diving helmet clears the fog of the fluid the camera is in (`ClientEvents.getFogDensity`): the start and
/// end of the fog that `start` and `end` become. `None` leaves the fog alone.
pub fn clear_fog(helmet: &str, in_water: bool, in_lava: bool, start: f32, end: f32) -> Option<(f32, f32)> {
    if in_water && is_diving_helmet(helmet) {
        Some((start, end * 6.25))
    } else if in_lava && helmet == NETHERITE_HELMET {
        Some((-4.0, 20.0))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helmet_lets_a_player_breathe_while_a_tank_has_air() {
        let b = breathe(false, true, 100, 1);
        assert!(b.can_breathe);
        assert_eq!(b.refill, Some(300));
        assert!(!b.uses_air);
        assert!(breathe(false, true, 100, 20).uses_air);
        assert!(breathe(false, true, 100, 0).uses_air);
    }

    #[test]
    fn nothing_changes_without_a_helmet_or_air_or_when_the_player_can_breathe() {
        for (can, helmet, air) in [(false, false, 100), (false, true, 0), (true, true, 100)] {
            let b = breathe(can, helmet, air, 0);
            assert_eq!(b, Breath { can_breathe: can, refill: None, uses_air: false });
        }
    }

    #[test]
    fn a_full_netherite_set_needs_all_four_pieces_and_air() {
        let full = |c: i32| {
            full_netherite_set(
                Some(NETHERITE_HELMET),
                Some((NETHERITE_BACKTANK, c)),
                Some("minecraft:netherite_leggings"),
                Some("create:netherite_diving_boots"),
            )
        };
        assert!(full(1));
        assert!(!full(0));
        let boots = Some("minecraft:netherite_boots");
        let legs = Some("minecraft:netherite_leggings");
        assert!(!full_netherite_set(Some(COPPER_HELMET), Some((NETHERITE_BACKTANK, 5)), legs, boots));
        assert!(!full_netherite_set(Some(NETHERITE_HELMET), Some(("create:copper_backtank", 5)), legs, boots));
        assert!(!full_netherite_set(Some(NETHERITE_HELMET), Some((NETHERITE_BACKTANK, 5)), Some("minecraft:diamond_leggings"), boots));
        assert!(!full_netherite_set(Some(NETHERITE_HELMET), Some((NETHERITE_BACKTANK, 5)), None, boots));
    }

    #[test]
    fn netherite_armour_is_by_name() {
        assert!(is_netherite_armor("minecraft:netherite_boots"));
        assert!(is_netherite_armor("create:netherite_backtank"));
        assert!(!is_netherite_armor("minecraft:netherite_sword"));
        assert!(!is_netherite_armor("create:copper_diving_boots"));
    }

    #[test]
    fn fire_damage_is_what_burns() {
        assert!(is_fire_damage("minecraft:lava"));
        assert!(is_fire_damage("minecraft:in_fire"));
        assert!(!is_fire_damage("minecraft:drown"));
    }

    #[test]
    fn lava_diving_drains_a_netherite_tank_each_second() {
        let tank = Some((NETHERITE_BACKTANK, 10));
        assert!(lava_drain(Some(NETHERITE_HELMET), tank, true, 20));
        assert!(!lava_drain(Some(NETHERITE_HELMET), tank, true, 7));
        assert!(!lava_drain(Some(NETHERITE_HELMET), tank, false, 20));
        assert!(!lava_drain(Some(COPPER_HELMET), tank, true, 20));
        assert!(!lava_drain(Some(NETHERITE_HELMET), Some(("create:copper_backtank", 10)), true, 20));
        assert!(is_diving_boots(COPPER_BOOTS) && is_diving_helmet(NETHERITE_HELMET));
    }

    #[test]
    fn the_boots_sink_a_player_and_help_them_walk() {
        let still = Motion::default();
        assert_eq!(water_kick(&still), [0.0, -0.05, 0.0]);
        for m in [Motion { swimming: true, ..still }, Motion { flying: true, ..still }] {
            assert_eq!(water_kick(&m), [0.0; 3]);
        }
        let walking = Motion { velocity: [0.1, 0.0, 0.0], forward: 1.0, on_ground: true, ..still };
        assert!((water_kick(&walking)[0] - 0.03).abs() < 1e-9);
        assert_eq!(water_kick(&Motion { sneaking: true, ..walking })[0], 0.0);
        assert_eq!(water_kick(&Motion { velocity: [0.15, 0.0, 0.0], ..walking })[0], 0.0);
        assert_eq!(water_kick(&Motion { forward: -1.0, ..walking })[0], 0.0);
    }

    #[test]
    fn a_jump_leaves_the_sea_floor_only_from_the_ground() {
        let jump = Motion { jumping: true, on_ground: true, ..Motion::default() };
        assert_eq!(water_kick(&jump)[1], 0.5);
        assert_eq!(water_kick(&Motion { on_ground: false, ..jump })[1], -0.05);
    }

    #[test]
    fn lava_is_walked_faster_and_jumped_out_of() {
        // On the ground: the move ended at y 0, then the lava pulled.
        let walk = Motion { velocity: [0.02, -0.02, 0.0], on_ground: true, ..Motion::default() };
        let kick = lava_kick(&walk, true, true, 1.0);
        assert!((kick[0] - 0.015).abs() < 1e-9 && kick[1] == 0.0);
        assert!((lava_kick(&Motion { sprinting: true, ..walk }, true, true, 1.0)[0] - 0.017).abs() < 1e-9);
        // The first tick of a jump from the ground: the move becomes a whole block a tick, then the drag halves it.
        let jump = Motion { velocity: [0.0, 0.0, 0.0], jumping: true, ..Motion::default() };
        let after = lava_kick(&jump, true, true, 1.0)[1];
        assert!((after - (0.5 - 0.02)).abs() < 1e-9, "{after}");
        // Not from the ground: a rise is a little faster, a fall is hurried until it is fast.
        assert_eq!(lava_multiplier(&jump, 0.04, false, true), [1.75, 1.3]);
        assert_eq!(lava_multiplier(&jump, -0.5, false, true), [1.75, 1.5]);
        assert_eq!(lava_multiplier(&jump, -2.0, false, true), [1.75, 0.0]);
    }

    #[test]
    fn the_air_shows_while_the_helmet_breathes() {
        let d = Diver { helmet: Some(COPPER_HELMET), tank: Some(("create:copper_backtank", 90)), eyes_in_water: true, ..Diver::default() };
        assert_eq!(air_shown(&d), Some(90));
        assert_eq!(air_shown(&Diver { eyes_in_water: false, ..d }), None);
        assert_eq!(air_shown(&Diver { breathes_water: true, ..d }), None);
        assert_eq!(air_shown(&Diver { helmet: None, ..d }), None);
        assert_eq!(air_shown(&Diver { tank: Some(("create:copper_backtank", 0)), ..d }), None);
        assert_eq!(air_shown(&Diver { in_lava: true, ..d }), None);
        let netherite = Diver { helmet: Some(NETHERITE_HELMET), tank: Some((NETHERITE_BACKTANK, 90)), in_lava: true, ..Diver::default() };
        assert_eq!(air_shown(&netherite), Some(90));
    }

    #[test]
    fn the_air_reads_as_a_time() {
        assert_eq!((air_text(900), air_text(61), air_text(1), air_text(3700)), ("14:59".into(), "01:00".into(), "00:00".into(), "01:01:39".into()));
        assert_eq!((air_colour(60), air_colour(31), air_colour(30), air_colour(2)), (0xFF_FFFF, 0xFF_FFFF, 0xFF_7F7F, 0xFF_3F3F));
        assert_eq!((air_at([640, 360], "create:copper_backtank"), air_at([640, 360], NETHERITE_BACKTANK)), ((410, 307), (410, 316)));
    }

    #[test]
    fn helmets_clear_the_fog() {
        assert_eq!(clear_fog(COPPER_HELMET, true, false, -8.0, 96.0), Some((-8.0, 600.0)));
        assert_eq!(clear_fog(NETHERITE_HELMET, true, false, -8.0, 96.0), Some((-8.0, 600.0)));
        assert_eq!(clear_fog(COPPER_HELMET, false, true, 0.25, 1.0), None);
        assert_eq!(clear_fog(NETHERITE_HELMET, false, true, 0.25, 1.0), Some((-4.0, 20.0)));
        assert_eq!(clear_fog("minecraft:iron_helmet", true, false, -8.0, 96.0), None);
        assert_eq!(clear_fog(NETHERITE_HELMET, false, false, 0.0, 100.0), None);
    }
}
