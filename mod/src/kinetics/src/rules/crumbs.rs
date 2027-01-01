//! The crumbs, splashes and sparks Create's machines throw while they work (`spawnParticles` and its like in
//! `MillstoneBlockEntity`, `CrushingWheelControllerBlockEntity`, `MechanicalMixerBlockEntity`, `PressingBehaviour`,
//! `SawBlockEntity`, `SpoutBlockEntity`, `MechanicalCrafterBlockEntity`, `GaugeBlock` and `FrogportBlockEntity`): where each
//! starts and which way it goes. What it looks like (the item, its block, the fluid) is the glue's. Ported from Create
//! 6.0.10 (MIT). No game types.
//!
//! Every function takes its dice as `roll` (`RandomSource.nextFloat`, 0 to 1).

use crate::press::Mode;
use crate::rules::collider::rotate;
use crate::rules::fan_particles::mix_colours;
use crate::rules::fx::{add, scale, scatter, unit};
use crate::rules::goggles_kinetic::SpeedLevel;
use crate::{Axis, Dir, Pos};

/// One particle: where it starts and its speed in blocks a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crumb {
    pub at: [f64; 3],
    pub motion: [f64; 3],
}

type Roll<'a> = &'a mut dyn FnMut() -> f32;

fn lowered(at: [f64; 3], by: f64) -> [f64; 3] {
    [at[0], at[1] - by, at[2]]
}

/// A crumb on a ring of `radius` about `middle`, flung on along the ring the way the machine turns and up by `lift`.
fn swirl(middle: [f64; 3], radius: f64, lift: f64, rpm: f32, roll: Roll) -> Crumb {
    let offset = rotate([0.0, 0.0, radius], f64::from(roll() * 360.0), Some(Axis::Y));
    let target = rotate(offset, if rpm > 0.0 { 25.0 } else { -25.0 }, Some(Axis::Y));
    let way = add(target, scale(offset, -1.0));
    Crumb { at: add(offset, middle), motion: add(add(way, [0.0, lift, 0.0]), scatter(1.0 / 128.0, roll)) }
}

/// `MillstoneBlockEntity.spawnParticles`: one crumb of the input each tick it grinds.
pub fn milled(centre: [f64; 3], rpm: f32, roll: Roll) -> Crumb {
    swirl(centre, 0.5, 0.0, rpm, roll)
}

/// `MechanicalMixerBlockEntity.spillParticle`: one for everything in the Basin each tick the head is at the bottom.
/// `centre` is the Mixer's.
pub fn stirred(centre: [f64; 3], rpm: f32, roll: Roll) -> Crumb {
    swirl(lowered(centre, 1.75), 0.25, 0.25, rpm, roll)
}

/// `CrushingWheelControllerBlockEntity.spawnParticles`: how many a tick, each [`somewhere_in`] the controller and at rest.
pub const CRUSHED: usize = 4;

pub fn somewhere_in(pos: Pos, roll: Roll) -> [f64; 3] {
    pos.map(|v| f64::from(v) + f64::from(roll()))
}

/// `PressingBehaviour.spawnParticles` for one stack that was pressed; `centre` is the Press's.
pub fn pressed(centre: [f64; 3], mode: Mode, roll: Roll) -> Vec<Crumb> {
    let (at, count, side, up) = match mode {
        Mode::World => (lowered(centre, 1.0 + 0.25 + 0.25), 15, 0.125, 0.125),
        Mode::Belt => (lowered(centre, 2.0 - 0.5 + 0.25), 15, 0.125, 0.125),
        Mode::Basin => (lowered(centre, 2.0), 20, 0.175, 0.25),
    };
    (0..count)
        .map(|_| {
            let [x, _, z] = scatter(side, roll);
            Crumb { at, motion: [x, up, z] }
        })
        .collect()
}

/// `SawBlockEntity.spawnParticles`: one crumb each tick the input is over the blade, behind it along `movement`
/// (`rules::saw::item_movement`). A block's crumbs are much faster than an item's.
pub fn sawn(centre: [f64; 3], movement: [i32; 3], remaining: f32, duration: f32, applied: bool, block: bool, roll: Roll) -> Crumb {
    let back = movement.map(|v| -f64::from(v));
    let share = if duration == 0.0 { 0.0 } else { f64::from(remaining / duration) };
    let offset = share / 2.0 - if applied { 0.5 } else { 0.0 };
    let speed = if block { 1.0 } else { 0.125 };
    Crumb {
        at: [centre[0] + back[0] * offset, centre[1] + 0.45, centre[2] + back[2] * offset],
        motion: [back[0] * speed, f64::from(roll()) * speed, back[2] * speed],
    }
}

/// `SawBlockEntity.spawnEventParticles`: ten when the input is cut through. Create gives the upward speed for the third
/// axis too, so they all lean one way; kept.
pub fn cut_through(centre: [f64; 3], roll: Roll) -> Vec<Crumb> {
    (0..10)
        .map(|_| {
            let [x, y, _] = add([0.0, 0.25, 0.0], scatter(0.125, roll));
            Crumb { at: lowered(centre, -5.0 / 16.0), motion: [x, y, y] }
        })
        .collect()
}

/// `SpoutBlockEntity.tick`: the stream shows from this many processing ticks on.
pub const POURS_FROM: i32 = 8;

/// `spawnProcessingParticles`.
pub fn poured(centre: [f64; 3]) -> Crumb {
    Crumb { at: lowered(centre, 0.5), motion: [0.0, -0.1, 0.0] }
}

/// `spawnSplash`: twenty drops on what was filled.
pub fn splash(centre: [f64; 3], roll: Roll) -> Vec<Crumb> {
    (0..20)
        .map(|_| {
            let [x, y, z] = scatter(0.125, roll);
            Crumb { at: lowered(centre, 2.0 - 5.0 / 16.0), motion: [x, y.abs(), z] }
        })
        .collect()
}

fn normal(dir: Dir) -> [f64; 3] {
    dir.normal().map(f64::from)
}

/// A random way in the plane of a face, `length` long.
fn in_plane(face: Dir, spread: f64, length: f64, roll: Roll) -> [f64; 3] {
    let mut way = scatter(spread, roll);
    way[face.axis().index()] = 0.0;
    scale(unit(way), length)
}

/// The middle of the crafter's grid while it crafts.
fn grid_middle(centre: [f64; 3], facing: Dir) -> [f64; 3] {
    add(centre, scale(normal(facing), 0.65))
}

/// `MechanicalCrafterBlockEntity.tick` in `CRAFTING`: a spark closing in on the middle while the items draw together.
pub fn crafting_spark(centre: [f64; 3], facing: Dir, count_down: f32, roll: Roll) -> Option<[f64; 3]> {
    let progress = count_down / 2000.0;
    let offset = in_plane(facing, 0.125, f64::from(progress) * 0.5, roll);
    (progress > 0.5).then(|| add(grid_middle(centre, facing), offset))
}

/// The same tick's burst once the result has appeared: ten crumbs of it.
pub fn crafted(centre: [f64; 3], facing: Dir, roll: Roll) -> Vec<Crumb> {
    (0..10)
        .map(|_| {
            let way = in_plane(facing, 0.125, 0.25, roll);
            Crumb { at: add(grid_middle(centre, facing), way), motion: scale(way, 0.35) }
        })
        .collect()
}

/// `read` when a crafter's items have reached the next one: a spark in front of that one.
pub fn handed_on(centre: [f64; 3], facing: Dir, target: Dir) -> [f64; 3] {
    add(add(centre, scale(normal(facing), 0.75)), normal(target))
}

/// `GaugeBlock.animateTick` for one face with a dial: a little dust about it, more past the end of the scale.
pub fn gauge_dust(centre: [f64; 3], face: Dir, dial: f32, roll: Roll) -> Vec<Crumb> {
    if dial == 0.0 {
        return Vec::new();
    }
    let count = if dial > 1.0 { 4 } else { 1 };
    if count == 1 && roll() > 0.25 {
        return Vec::new();
    }
    (0..count)
        .map(|_| {
            let way = in_plane(face, 0.25, 0.3, roll);
            Crumb { at: add(add(centre, scale(normal(face), 0.55)), way), motion: way }
        })
        .collect()
}

/// `SpeedGaugeBlockEntity.onSpeedChanged`'s colour: the speed level's, a quarter of the way to white.
pub fn speed_colour(rpm: f32) -> u32 {
    let level = match SpeedLevel::of(rpm) {
        SpeedLevel::None => 0x00_0000,
        SpeedLevel::Slow => 0x22_FF22,
        SpeedLevel::Medium => 0x00_84FF,
        SpeedLevel::Fast => 0xFF_55FF,
    };
    mix_colours(level, 0xFF_FFFF, 0.25)
}

/// `StressGaugeBlockEntity.updateFromNetwork`'s colour: green over yellow to red.
pub fn stress_colour(dial: f32) -> u32 {
    if dial < 0.5 {
        mix_colours(0x00_FF00, 0xFF_FF00, dial * 2.0)
    } else if dial < 1.0 {
        mix_colours(0xFF_FF00, 0xFF_0000, dial * 2.0 - 1.0)
    } else {
        0xFF_0000
    }
}

/// `FrogportBlockEntity.startAnimation`: five crumbs of rope where the frog takes a package off its chain.
pub fn rope_crumbs(hook: [f64; 3], roll: Roll) -> Vec<[f64; 3]> {
    (0..5).map(|_| lowered(hook, f64::from(roll()) * 0.25)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::ponder_particles::Rng;

    const AT: [f64; 3] = [10.5, 64.5, -3.5];

    fn dice() -> impl FnMut() -> f32 {
        let mut rng = Rng::seeded(&[7]);
        move || rng.float() as f32
    }

    fn near(a: [f64; 3], b: [f64; 3], by: f64) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= by)
    }

    fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
    }

    #[test]
    fn a_millstone_flings_crumbs_along_its_rim() {
        let mut roll = dice();
        for _ in 0..50 {
            let crumb = milled(AT, 32.0, &mut roll);
            assert!((apart(crumb.at, AT) - 0.5).abs() < 1e-4);
            assert_eq!(crumb.at[1], AT[1]);
            // A chord of 25 degrees on the rim.
            assert!((apart(crumb.motion, [0.0; 3]) - 0.2164).abs() < 0.015, "{crumb:?}");
        }
    }

    #[test]
    fn the_crumbs_follow_the_turn() {
        // No dice: straight to +z. A turn to the right takes that to +x, the other way to -x.
        let mut middle = || 0.5;
        let mut none = || 0.0;
        assert!(milled(AT, 32.0, &mut none).motion[0] > 0.1);
        assert!(milled(AT, -32.0, &mut none).motion[0] < -0.1);
        assert!(milled(AT, 32.0, &mut middle).motion[0] < -0.1);
    }

    #[test]
    fn a_mixer_throws_from_inside_the_basin_and_up() {
        let mut roll = dice();
        let crumb = stirred(AT, 64.0, &mut roll);
        assert!((crumb.at[1] - (AT[1] - 1.75)).abs() < 1e-9);
        assert!((crumb.motion[1] - 0.25).abs() <= 1.0 / 128.0);
    }

    #[test]
    fn a_press_throws_from_where_it_pressed() {
        let mut roll = dice();
        let world = pressed(AT, Mode::World, &mut roll);
        let belt = pressed(AT, Mode::Belt, &mut roll);
        let basin = pressed(AT, Mode::Basin, &mut roll);
        assert_eq!((world.len(), belt.len(), basin.len()), (15, 15, 20));
        // On the floor of the block below; on the belt two below (its top is 13/16 up); in the basin's middle.
        assert_eq!(world[0].at[1], 63.0);
        assert_eq!(belt[0].at[1], 62.75);
        assert_eq!(basin[0].at[1], 62.5);
        for crumb in world.iter().chain(&belt) {
            assert!(crumb.motion[1] == 0.125 && crumb.motion[0].abs() <= 0.125 && crumb.motion[2].abs() <= 0.125);
        }
        assert!(basin.iter().all(|crumb| crumb.motion[1] == 0.25 && crumb.motion[0].abs() <= 0.175));
    }

    #[test]
    fn sawdust_flies_back_from_the_blade() {
        let mut half = || 0.5;
        // Moving east with half the time left: a quarter of a block behind the middle.
        let item = sawn(AT, [1, 0, 0], 25.0, 50.0, false, false, &mut half);
        assert_eq!(item, Crumb { at: [10.25, 64.95, -3.5], motion: [-0.125, 0.0625, 0.0] });
        let block = sawn(AT, [0, 0, -1], 20.0, 20.0, true, true, &mut half);
        assert_eq!(block, Crumb { at: [10.5, 64.95, -3.5], motion: [0.0, 0.5, 1.0] });
        assert_eq!(sawn(AT, [1, 0, 0], 5.0, 0.0, false, false, &mut half).at[0], 10.5);
        let burst = cut_through(AT, &mut dice());
        assert!(burst.len() == 10 && burst.iter().all(|c| c.at[1] == 64.8125 && c.motion[1] >= 0.125 && c.motion[1] == c.motion[2]));
    }

    #[test]
    fn a_spout_pours_down_and_splashes_up() {
        assert_eq!(poured(AT), Crumb { at: [10.5, 64.0, -3.5], motion: [0.0, -0.1, 0.0] });
        let drops = splash(AT, &mut dice());
        assert_eq!(drops.len(), 20);
        assert!(drops.iter().all(|c| c.at[1] == 62.8125 && (0.0..=0.125).contains(&c.motion[1])));
    }

    #[test]
    fn a_crafters_sparks_close_in_and_stop_half_way() {
        let mut roll = dice();
        let middle = [10.5, 64.5, -2.85];
        let early = crafting_spark(AT, Dir::South, 2000.0, &mut roll).unwrap();
        let later = crafting_spark(AT, Dir::South, 1200.0, &mut roll).unwrap();
        assert!((apart(early, middle) - 0.5).abs() < 1e-6 && (apart(later, middle) - 0.3).abs() < 1e-6);
        assert!((early[2] - middle[2]).abs() < 1e-9);
        assert_eq!(crafting_spark(AT, Dir::South, 1000.0, &mut roll), None);
        let burst = crafted(AT, Dir::South, &mut roll);
        assert!(burst.len() == 10 && burst.iter().all(|c| (apart(c.at, middle) - 0.25).abs() < 1e-6 && c.motion[2] == 0.0));
        assert!(near(handed_on(AT, Dir::South, Dir::Up), [10.5, 65.5, -2.75], 1e-9));
    }

    #[test]
    fn a_gauge_dusts_more_past_its_scale() {
        assert!(gauge_dust(AT, Dir::North, 0.0, &mut || 0.0).is_empty());
        assert!(gauge_dust(AT, Dir::North, 0.5, &mut || 0.9).is_empty());
        assert_eq!(gauge_dust(AT, Dir::North, 0.5, &mut || 0.1).len(), 1);
        let much = gauge_dust(AT, Dir::North, 1.125, &mut dice());
        assert_eq!(much.len(), 4);
        for dust in much {
            assert!((dust.at[2] - (AT[2] - 0.55)).abs() < 1e-9 && dust.motion[2] == 0.0);
            assert!((apart(dust.motion, [0.0; 3]) - 0.3).abs() < 1e-6);
        }
    }

    #[test]
    fn the_dust_has_the_dials_colour() {
        assert_eq!(speed_colour(16.0), 0x59_FF59);
        assert_eq!(speed_colour(-64.0), 0x3F_A2FF);
        assert_eq!(speed_colour(256.0), 0xFF_7FFF);
        assert_eq!(stress_colour(0.25), 0x7F_FF00);
        assert_eq!(stress_colour(0.5), 0xFF_FF00);
        assert_eq!(stress_colour(0.75), 0xFF_7F00);
        assert_eq!(stress_colour(1.125), 0xFF_0000);
    }

    #[test]
    fn rope_crumbs_hang_under_the_hook() {
        let crumbs = rope_crumbs(AT, &mut dice());
        assert!(crumbs.len() == 5 && crumbs.iter().all(|at| (0.0..=0.25).contains(&(AT[1] - at[1])) && at[0] == AT[0]));
    }
}
