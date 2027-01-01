//! What a Dispenser on a moving structure does with an item: `AllMountedDispenseItemBehaviors`,
//! `MountedProjectileDispenseBehavior`, and the game's own behaviours Create runs through `DispenserBehaviorConverter`.
//! Plain values only: `machines/mounted_dispense.rs` does it in the world.

use crate::Dir;
use crate::rules::actor::Vec3;
use crate::rules::actor_misc::{Rng, closest};

/// `LevelEvent`s: a dispenser's sounds, by what came out.
pub const DISPENSED: i32 = 1000;
pub const FAILED: i32 = 1001;
pub const LAUNCHED: i32 = 1002;
pub const ROCKET: i32 = 1004;
pub const FIREBALL: i32 = 1018;
/// The smoke in front of it; the data is the way it points.
pub const SMOKE: i32 = 2000;

/// The piece of equipment an item is worn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worn {
    Head,
    Chest,
    Legs,
    Feet,
    OffHand,
}

/// What an item does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act<'a> {
    /// A projectile `entity` is shot with the stack in its `key`.
    Shoot { entity: &'a str, key: &'static str, power: f64, uncertainty: f64 },
    Rocket,
    Fireball,
    Tnt,
    SpawnEgg,
    /// An empty bucket takes what is in front.
    Scoop,
    /// A bucket of this fluid is emptied in front.
    Pour(&'static str),
    PowderSnow,
    Bottle,
    Ignite,
    BoneMeal,
    Shear,
    Wear(Worn),
    /// A boat or raft, or a minecart: an entity named as the item is.
    Boat,
    Minecart,
    ArmorStand,
    /// Thrown out.
    Throw,
}

pub fn act(item: &str) -> Act<'_> {
    let Some(name) = item.strip_prefix("minecraft:") else {
        return if item.ends_with("_spawn_egg") { Act::SpawnEgg } else { worn(item).map_or(Act::Throw, Act::Wear) };
    };
    // `ProjectileItem.DispenseConfig`, and `POTIONS` for the two Create has of its own (half the spread, a quarter more power).
    let shoot = |entity, key, power, uncertainty| Act::Shoot { entity, key, power, uncertainty };
    match name {
        "arrow" | "tipped_arrow" => shoot("minecraft:arrow", "item", 1.1, 6.0),
        "spectral_arrow" => shoot(item, "item", 1.1, 6.0),
        "egg" | "blue_egg" | "brown_egg" => shoot("minecraft:egg", "Item", 1.1, 6.0),
        "snowball" | "ice_ball" => shoot(item, "Item", 1.1, 6.0),
        "experience_bottle" | "splash_potion" | "lingering_potion" => shoot(item, "Item", 1.375, 3.0),
        "wind_charge" => shoot(item, "Item", 1.0, 6.666_666_5),
        "firework_rocket" => Act::Rocket,
        "fire_charge" => Act::Fireball,
        "tnt" => Act::Tnt,
        "bucket" => Act::Scoop,
        "water_bucket" => Act::Pour("minecraft:water"),
        "lava_bucket" => Act::Pour("minecraft:lava"),
        "powder_snow_bucket" => Act::PowderSnow,
        "glass_bottle" => Act::Bottle,
        "flint_and_steel" => Act::Ignite,
        "bone_meal" => Act::BoneMeal,
        "shears" => Act::Shear,
        "armor_stand" => Act::ArmorStand,
        "minecart" => Act::Minecart,
        _ if name.ends_with("_minecart") => Act::Minecart,
        _ if name.ends_with("_boat") || name.ends_with("_raft") => Act::Boat,
        _ if name.ends_with("_spawn_egg") => Act::SpawnEgg,
        _ => worn(item).map_or(Act::Throw, Act::Wear),
    }
}

/// Where armour (`ArmorItem`, Create's own with it), an Elytra or a Shield goes.
fn worn(item: &str) -> Option<Worn> {
    let name = item.rsplit(':').next()?;
    let ends = |end: &str| name.ends_with(end);
    Some(match name {
        "elytra" => Worn::Chest,
        "shield" => Worn::OffHand,
        _ if ends("_helmet") => Worn::Head,
        _ if ends("_chestplate") || ends("_backtank") => Worn::Chest,
        _ if ends("_leggings") => Worn::Legs,
        _ if ends("_boots") => Worn::Feet,
        _ => return None,
    })
}

/// `Projectile.shoot(motion, |motion|, uncertainty)` of a shot with `power` along `facing` from a structure moving at `motion`.
pub fn shot(facing: Vec3, power: f64, motion: Vec3, uncertainty: f64, rng: &mut dyn Rng) -> Vec3 {
    spread([0, 1, 2].map(|a| facing[a] * power + motion[a]), uncertainty, rng)
}

/// `Projectile.shoot` at the speed `way` already has.
fn spread(way: Vec3, uncertainty: f64, rng: &mut dyn Rng) -> Vec3 {
    let speed = way.iter().map(|v| v * v).sum::<f64>().sqrt();
    if speed < 1.0e-5 {
        return [0.0; 3];
    }
    // `random.triangle(0, 0.0172275 * uncertainty)`.
    way.map(|v| (v / speed + 0.017_227_5 * uncertainty * (rng.unit() - rng.unit())) * speed)
}

/// `FIREWORK`: `shoot(facing, 0.5, 1)`, without the structure's motion.
pub fn rocket_shot(facing: Vec3, rng: &mut dyn Rng) -> Vec3 {
    spread(facing.map(|v| v * 0.5), 1.0, rng)
}

/// `FireworkRocketEntity`'s life for a rocket of `flight` powder.
pub fn rocket_life(flight: i32, rng: &mut dyn Rng) -> i32 {
    10 * (1 + flight) + rng.int(6) + rng.int(7)
}

/// The speed a fireball starts with and gains each tick (`AbstractHurtingProjectile.accelerationPower`).
pub const FIREBALL_POWER: f64 = 0.1;

/// `FIRE_CHARGE`: the fireball's first motion. `gaussian` is `random.nextGaussian()`.
pub fn fireball_shot(facing: Vec3, motion: Vec3, gaussian: [f64; 3]) -> Vec3 {
    let way = [0, 1, 2].map(|a| gaussian[a] * 0.05 + facing[a] + motion[a]);
    let length = way.iter().map(|v| v * v).sum::<f64>().sqrt().max(1.0e-5);
    way.map(|v| v / length * FIREBALL_POWER)
}

/// A projectile's `Rotation` for its motion (`Projectile.shoot`).
pub fn rotation([x, y, z]: Vec3) -> [f32; 2] {
    [x.atan2(z).to_degrees() as f32, y.atan2(x.hypot(z)).to_degrees() as f32]
}

/// `new PrimedTnt`'s hop, at `turn` (0 to 1) round the circle, with the structure's push.
pub fn tnt_motion(turn: f64, motion: Vec3) -> Vec3 {
    let angle = turn * std::f64::consts::TAU;
    [motion[0] - angle.sin() * 0.02, motion[1] + f64::from(0.2f32), motion[2] - angle.cos() * 0.02]
}

/// `Direction.toYRot`.
pub fn y_rot(dir: Dir) -> f32 {
    match dir {
        Dir::West => 90.0,
        Dir::North => 180.0,
        Dir::East => 270.0,
        _ => 0.0,
    }
}

/// `Direction.get3DDataValue`.
pub fn data_value(dir: Dir) -> i32 {
    match dir {
        Dir::Down => 0,
        Dir::Up => 1,
        Dir::North => 2,
        Dir::South => 3,
        Dir::West => 4,
        Dir::East => 5,
    }
}

/// `BoatDispenseItemBehavior`: where the boat appears, or None where it is thrown out. `water` is whether the block in front
/// holds water, `over_water` whether it is air over water.
pub fn boat_at(centre: Vec3, facing: Dir, water: bool, over_water: bool) -> Option<Vec3> {
    let lift = match (water, over_water) {
        (true, _) => 1.0,
        (_, true) => 0.0,
        _ => return None,
    };
    let n = facing.normal().map(f64::from);
    let out = 0.5625 + 1.375 / 2.0;
    Some([centre[0] + n[0] * out, centre[1] + n[1] * 1.125 + lift, centre[2] + n[2] * out])
}

/// `MinecartItem`'s dispenser behaviour: where the cart appears. `rail` is the rail in front and whether it slopes, `below` the one
/// under it where the block in front is air.
pub fn cart_at(centre: Vec3, facing: Dir, rail: Option<bool>, below: Option<bool>) -> Option<Vec3> {
    let lift = match (rail, below) {
        (Some(slope), _) => if slope { 0.6 } else { 0.1 },
        (None, Some(slope)) => if slope && facing != Dir::Down { -0.4 } else { -0.9 },
        _ => return None,
    };
    let n = facing.normal().map(f64::from);
    Some([centre[0] + n[0] * 1.125, centre[1].floor() + n[1] + lift, centre[2] + n[2] * 1.125])
}

/// Whether the block in front can be a `Container` (`HopperBlockEntity.getContainerAt`). None of Create's own blocks is one: they have
/// item handlers, which this doesn't ask.
pub fn may_be_container(block: &str) -> bool {
    !block.starts_with("create:")
}

/// The cell in front of the one the dispenser is in.
pub fn front(cell: crate::Pos, normal: Vec3) -> crate::Pos {
    let step = closest(normal).normal();
    [0, 1, 2].map(|a| cell[a] + step[a])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Even;
    impl Rng for Even {
        fn unit(&mut self) -> f64 {
            0.5
        }
        fn int(&mut self, bound: i32) -> i32 {
            bound - 1
        }
    }

    #[test]
    fn items_do_what_a_dispenser_does_with_them() {
        assert!(matches!(act("minecraft:tipped_arrow"), Act::Shoot { entity: "minecraft:arrow", key: "item", .. }));
        assert!(matches!(act("minecraft:blue_egg"), Act::Shoot { entity: "minecraft:egg", key: "Item", .. }));
        assert!(matches!(act("minecraft:splash_potion"), Act::Shoot { power: 1.375, uncertainty: 3.0, .. }));
        assert_eq!(act("minecraft:cow_spawn_egg"), Act::SpawnEgg);
        assert_eq!(act("minecraft:bamboo_chest_raft"), Act::Boat);
        assert_eq!(act("minecraft:hopper_minecart"), Act::Minecart);
        assert_eq!(act("minecraft:lava_bucket"), Act::Pour("minecraft:lava"));
        assert_eq!(act("minecraft:iron_boots"), Act::Wear(Worn::Feet));
        assert_eq!(act("create:copper_backtank"), Act::Wear(Worn::Chest));
        for item in ["minecraft:stone", "minecraft:cod_bucket", "create:wrench", "other:arrow", "minecraft:potion"] {
            assert_eq!(act(item), Act::Throw, "{item}");
        }
    }

    #[test]
    fn a_shot_takes_the_structures_motion_along() {
        let shot = shot([1.0, 0.0, 0.0], 1.1, [0.4, 0.0, 0.0], 6.0, &mut Even);
        assert!((shot[0] - 1.5).abs() < 1e-9 && shot[1].abs() < 1e-9);
        // A rocket doesn't.
        assert!((rocket_shot([0.0, 1.0, 0.0], &mut Even)[1] - 0.5).abs() < 1e-9);
        assert_eq!(rocket_life(1, &mut Even), 31);
        let ball = fireball_shot([0.0, 0.0, 1.0], [0.0, 0.0, 3.0], [0.0; 3]);
        assert!((ball[2] - 0.1).abs() < 1e-9);
    }

    #[test]
    fn a_shot_points_where_it_flies() {
        assert_eq!(rotation([0.0, 0.0, 1.0]), [0.0, 0.0]);
        assert_eq!(rotation([1.0, 0.0, 0.0]), [90.0, 0.0]);
        assert_eq!(rotation([0.0, 2.0, 0.0])[1], 90.0);
    }

    #[test]
    fn boats_need_water_and_carts_a_rail() {
        let centre = [0.5, 64.5, 0.5];
        assert_eq!(boat_at(centre, Dir::East, true, false), Some([1.75, 65.5, 0.5]));
        assert_eq!(boat_at(centre, Dir::East, false, true), Some([1.75, 64.5, 0.5]));
        assert_eq!(boat_at(centre, Dir::East, false, false), None);
        assert_eq!(cart_at(centre, Dir::South, Some(false), None), Some([0.5, 64.1, 1.625]));
        assert_eq!(cart_at(centre, Dir::South, None, Some(false)).map(|at| at[1]), Some(63.1));
        assert_eq!(cart_at(centre, Dir::South, None, None), None);
    }

    #[test]
    fn only_the_games_containers_take_items() {
        assert!(may_be_container("minecraft:chest"));
        assert!(!may_be_container("create:depot"));
    }

    #[test]
    fn a_primed_tnt_hops() {
        let hop = tnt_motion(0.0, [0.1, 0.0, 0.0]);
        assert!((hop[0] - 0.1).abs() < 1e-9 && (hop[1] - 0.2).abs() < 1e-6 && (hop[2] + 0.02).abs() < 1e-9);
    }
}
