//! How the fluid in a tank rises and falls on screen. Ported from Create's `SmartFluidTankBehaviour.TankSegment` (Basin,
//! Spout, Item Drain) and `FluidTankBlockEntity` (MIT, the Creators of Create), both on Ponder's
//! `LerpedFloat.chase(target, speed, Chaser.EXP)`: each tick closes `speed` of the gap.
//!
//! Create keeps the value in the client's block entity and moves it each tick. Here it is worked out from the time that
//! passed since the tank was last drawn.

/// `LerpedFloat`'s `updateChaseTarget`: closer than this is there.
const THERE: f32 = 1.0 / 4096.0;
/// Time that runs back further than this is another time altogether (a Ponder scene played again).
const REWOUND: f64 = 40.0;
/// Fluid Tanks tell clients of a change that goes on every `SYNC_RATE` ticks (`LazySync`).
const LAZY: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `SmartFluidTankBehaviour`: the last fluid is still seen sinking in a tank that is empty by now.
    Behaviour,
    /// `FluidTankBlockEntity`: an empty tank shows nothing.
    FluidTank,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    /// What is seen (`renderedFluid`).
    pub fluid: Option<String>,
    /// How full the tank looks, 0 to 1.
    pub value: f32,
    target: f32,
    speed: f32,
    time: f64,
    changed: f64,
}

impl Level {
    /// Whether it will look the same until the tank's content changes.
    pub fn settled(&self) -> bool {
        self.value == self.target
    }

    pub fn time(&self) -> f64 {
        self.time
    }
}

/// The level at the time `now` (in ticks) of a tank `target` full of `fluid`, which looked like `before` when last drawn. One
/// not drawn before starts at its target.
pub fn follow(before: Option<&Level>, fluid: Option<&str>, target: f32, now: f64, kind: Kind) -> Level {
    let target = if fluid.is_some() { target.clamp(0.0, 1.0) } else { 0.0 };
    let fluid = fluid.map(str::to_owned);
    let Some(before) = before.filter(|before| now > before.time - REWOUND) else {
        return Level { fluid, value: target, target, speed: 1.0, time: now, changed: f64::NEG_INFINITY };
    };
    if kind == Kind::FluidTank && fluid.is_none() {
        return Level { fluid, value: 0.0, target, speed: 1.0, time: now, changed: before.changed };
    }
    let now = now.max(before.time);
    let ticks = (now - before.time) as f32;
    let mut value = before.target + (before.value - before.target) * (1.0 - before.speed).powf(ticks);
    if (value - before.target).abs() < THERE {
        value = before.target;
    }
    let (speed, changed) = if target == before.target {
        (before.speed, before.changed)
    } else {
        let speed = match kind {
            Kind::Behaviour => 0.25,
            Kind::FluidTank if now - before.changed <= LAZY => 0.125,
            Kind::FluidTank => 0.5,
        };
        (speed, now)
    };
    let seen = fluid.or_else(|| before.fluid.clone()).filter(|_| value > 0.0 || target > 0.0);
    Level { fluid: seen, value, target, speed, time: now, changed }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WATER: Option<&str> = Some("minecraft:water");

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1.0e-4
    }

    #[test]
    fn a_tank_seen_for_the_first_time_is_as_full_as_it_is() {
        let level = follow(None, WATER, 0.6, 100.0, Kind::Behaviour);
        assert!(near(level.value, 0.6) && level.settled());
    }

    #[test]
    fn each_tick_closes_a_quarter_of_the_gap() {
        let empty = follow(None, None, 0.0, 0.0, Kind::Behaviour);
        // Kept as drawn for a while, then filled.
        let filled = follow(Some(&empty), WATER, 1.0, 50.0, Kind::Behaviour);
        assert!(near(filled.value, 0.0) && !filled.settled());
        let one = follow(Some(&filled), WATER, 1.0, 51.0, Kind::Behaviour);
        assert!(near(one.value, 0.25));
        // Two halves of a tick are a tick.
        let half = follow(Some(&one), WATER, 1.0, 51.5, Kind::Behaviour);
        let two = follow(Some(&half), WATER, 1.0, 52.0, Kind::Behaviour);
        assert!(near(two.value, 0.4375));
        assert!(follow(Some(&two), WATER, 1.0, 120.0, Kind::Behaviour).settled());
    }

    #[test]
    fn a_basin_s_last_fluid_sinks_out_of_sight() {
        let full = follow(None, WATER, 1.0, 0.0, Kind::Behaviour);
        let drained = follow(Some(&full), None, 0.0, 10.0, Kind::Behaviour);
        let later = follow(Some(&drained), None, 0.0, 11.0, Kind::Behaviour);
        assert_eq!(later.fluid.as_deref(), WATER);
        assert!(near(later.value, 0.75));
        let gone = follow(Some(&later), None, 0.0, 80.0, Kind::Behaviour);
        assert!(gone.fluid.is_none() && gone.settled());
    }

    #[test]
    fn an_empty_fluid_tank_shows_nothing_at_once() {
        let full = follow(None, WATER, 1.0, 0.0, Kind::FluidTank);
        let drained = follow(Some(&full), None, 0.0, 10.0, Kind::FluidTank);
        assert!(drained.fluid.is_none() && drained.settled());
        assert_eq!(drained.value, 0.0);
    }

    #[test]
    fn a_fluid_tank_jumps_to_one_change_and_glides_through_many() {
        let level = follow(None, WATER, 0.0, 0.0, Kind::FluidTank);
        let first = follow(Some(&level), WATER, 0.5, 100.0, Kind::FluidTank);
        assert!(near(follow(Some(&first), WATER, 0.5, 101.0, Kind::FluidTank).value, 0.25));
        let second = follow(Some(&first), WATER, 1.0, 108.0, Kind::FluidTank);
        let next = follow(Some(&second), WATER, 1.0, 109.0, Kind::FluidTank);
        assert!(near(next.value - second.value, (1.0 - second.value) * 0.125));
    }

    #[test]
    fn a_scene_played_again_starts_over() {
        let late = follow(None, WATER, 1.0, 500.0, Kind::Behaviour);
        assert!(follow(Some(&late), None, 0.0, 3.0, Kind::Behaviour).fluid.is_none());
        // The server putting the clock right by a tick isn't that.
        assert!(!follow(Some(&late), WATER, 0.0, 499.0, Kind::Behaviour).settled());
    }
}
