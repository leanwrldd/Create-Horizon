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
    /// A bucket with this creature in it, mostly with `water`; `sound` is its own.
    Creature { entity: &'static str, water: bool, sound: &'static str },
    /// A shulker box is set down.
    ShulkerBox,
    /// A head or skull goes on whoever stands there, or stays.
    Skull,
    /// The same, but it may finish a wither or a golem first.
    WitherSkull,
    Pumpkin,
    /// Glowstone for a respawn anchor.
    Charge,
    Wax,
    Brush,
    /// A chest for a donkey, a mule or a llama.
    Chest,
    /// Something only some animals wear.
    Outfit(Outfit),
    /// A bottle of water on dirt (any other potion is thrown out).
    Mud,
    /// Thrown out.
    Throw,
}

/// What an animal wears beside armour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outfit {
    Saddle,
    HorseArmor,
    NautilusArmor,
    Carpet,
    Harness,
}

impl Outfit {
    fn of(name: &str) -> Option<Self> {
        Some(match name {
            "saddle" => Self::Saddle,
            _ if name.ends_with("_horse_armor") => Self::HorseArmor,
            _ if name.ends_with("_nautilus_armor") => Self::NautilusArmor,
            _ if name.ends_with("_carpet") => Self::Carpet,
            _ if name.ends_with("_harness") => Self::Harness,
            _ => return None,
        })
    }

    /// Whether an animal of `kind` wears it (`Equippable.allowedEntities`), if it isn't `wild` or, where that counts, a `baby`.
    pub fn suits(self, kind: &str, wild: bool, baby: bool) -> bool {
        let Some(kind) = kind.strip_prefix("minecraft:") else { return false };
        let nautilus = matches!(kind, "nautilus" | "zombie_nautilus");
        let (kinds, grown) = match self {
            Self::Saddle => (
                nautilus
                    || matches!(
                        kind,
                        "horse" | "skeleton_horse" | "zombie_horse" | "donkey" | "mule" | "pig" | "strider" | "camel" | "camel_husk"
                    ),
                true,
            ),
            Self::HorseArmor => (matches!(kind, "horse" | "zombie_horse"), false),
            Self::NautilusArmor => (nautilus, true),
            Self::Carpet => (is_llama(kind), false),
            Self::Harness => (kind == "happy_ghast", true),
        };
        kinds && !wild && !(grown && baby)
    }
}

fn is_llama(kind: &str) -> bool {
    matches!(kind, "llama" | "trader_llama")
}

/// The sound of a chest put on a mob of `kind` (`AbstractChestedHorse`); none for one that carries none.
pub fn chest_sound(kind: &str) -> Option<&'static str> {
    Some(match kind.strip_prefix("minecraft:")? {
        "donkey" => "minecraft:entity.donkey.chest",
        "mule" => "minecraft:entity.mule.chest",
        kind if is_llama(kind) => "minecraft:entity.llama.chest",
        _ => return None,
    })
}

/// The creature in a bucket (`MobBucketItem`).
fn creature(name: &str) -> Option<Act<'static>> {
    let (entity, water, sound) = match name {
        "cod_bucket" => ("minecraft:cod", true, "minecraft:item.bucket.empty_fish"),
        "salmon_bucket" => ("minecraft:salmon", true, "minecraft:item.bucket.empty_fish"),
        "pufferfish_bucket" => ("minecraft:pufferfish", true, "minecraft:item.bucket.empty_fish"),
        "tropical_fish_bucket" => ("minecraft:tropical_fish", true, "minecraft:item.bucket.empty_fish"),
        "axolotl_bucket" => ("minecraft:axolotl", true, "minecraft:item.bucket.empty_axolotl"),
        "tadpole_bucket" => ("minecraft:tadpole", true, "minecraft:item.bucket.empty_tadpole"),
        "sulfur_cube_bucket" => ("minecraft:sulfur_cube", false, "minecraft:item.bucket.empty_sulfur_cube"),
        _ => return None,
    };
    Some(Act::Creature { entity, water, sound })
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
        "glowstone" => Act::Charge,
        "honeycomb" => Act::Wax,
        "brush" => Act::Brush,
        "chest" => Act::Chest,
        "potion" => Act::Mud,
        "carved_pumpkin" => Act::Pumpkin,
        "wither_skeleton_skull" => Act::WitherSkull,
        "shulker_box" => Act::ShulkerBox,
        _ if name.ends_with("_shulker_box") => Act::ShulkerBox,
        _ if name.ends_with("_skull") || name.ends_with("_head") => Act::Skull,
        "minecart" => Act::Minecart,
        _ if name.ends_with("_minecart") => Act::Minecart,
        _ if name.ends_with("_boat") || name.ends_with("_raft") => Act::Boat,
        _ if name.ends_with("_spawn_egg") => Act::SpawnEgg,
        _ => creature(name)
            .or_else(|| Outfit::of(name).map(Act::Outfit))
            .unwrap_or_else(|| worn(item).map_or(Act::Throw, Act::Wear)),
    }
}

/// A figure a pumpkin or a skull finishes, as `BlockPattern` writes them: `^` the heads, `#` its blocks, `~` air, a space anything.
pub type Figure = &'static [&'static str];
pub const SNOW_GOLEM: Figure = &["^", "#", "#"];
pub const IRON_GOLEM: Figure = &["~^~", "###", "~#~"];
pub const COPPER_GOLEM: Figure = &["^", "#"];
pub const WITHER: Figure = &["^^^", "###", "~#~"];

/// `canSpawnGolem`, `canSpawnMob`: whether the blocks round the empty cell `head` are the `figure` but for its heads, whichever way
/// it is turned. `is` says whether a cell is what a `#` or a `~` stands for.
pub fn waits_for_head(figure: Figure, head: crate::Pos, is: &mut dyn FnMut(crate::Pos, u8) -> bool) -> bool {
    let heads = figure.first().map_or(&[][..], |row| row.as_bytes());
    for up in Dir::ALL.map(Dir::normal) {
        for side in Dir::ALL.map(Dir::normal) {
            if (0..3).any(|i| up[i] != 0 && side[i] != 0) {
                continue;
            }
            for (own, _) in heads.iter().enumerate().filter(|(_, key)| **key == b'^') {
                let fits = figure.iter().enumerate().all(|(y, row)| {
                    row.bytes().enumerate().all(|(x, key)| {
                        let (x, y) = (x as i32 - own as i32, y as i32);
                        matches!(key, b'^' | b' ') || is([0, 1, 2].map(|i| head[i] + side[i] * x - up[i] * y), key)
                    })
                });
                if fits {
                    return true;
                }
            }
        }
    }
    false
}

/// A skull's `rotation` for the way the dispenser points (`RotationSegment.convertToSegment`).
pub fn skull_rotation(facing: Dir) -> u8 {
    match facing {
        Dir::West => 4,
        Dir::North => 8,
        Dir::East => 12,
        _ => 0,
    }
}

/// `HoneycombItem.getWaxed`, if there is a block called that: a waxed copper block is named so.
pub fn waxed(block: &str) -> Option<String> {
    let (space, name) = block.split_once(':')?;
    (!name.starts_with("waxed_")).then(|| format!("{space}:waxed_{name}"))
}

/// A charged respawn anchor's next `charges`; none for a full one.
pub fn charged(charges: u8) -> Option<u8> {
    (charges < 4).then_some(charges + 1)
}

const DYES: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown",
    "green", "red", "black",
];
/// `TropicalFish.Pattern`: the small ones, then the large.
const PATTERNS: [&str; 12] = [
    "kob", "sunstreak", "snooper", "dasher", "brinely", "spotty", "flopper", "stripey", "glitter", "blockfish", "betty", "clayfish",
];
const AXOLOTLS: [&str; 5] = ["lucy", "wild", "gold", "cyan", "blue"];

fn place_in(names: &[&str], name: &str) -> Option<i32> {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    names.iter().position(|n| *n == name).map(|at| at as i32)
}

/// A tropical fish's saved `Variant` for the pattern and the two colours on its bucket.
pub fn tropical_fish(pattern: &str, base: &str, colour: &str) -> Option<i32> {
    let pattern = place_in(&PATTERNS, pattern)?;
    Some(pattern / 6 | (pattern % 6) << 8 | place_in(&DYES, base)? << 16 | place_in(&DYES, colour)? << 24)
}

/// An axolotl's saved `Variant`.
pub fn axolotl(variant: &str) -> Option<i32> {
    place_in(&AXOLOTLS, variant)
}

/// Whether bees stay in at this time of day (`BeehiveBlockEntity.releaseOccupant`: at night).
pub fn bees_sleep(day_time: i64) -> bool {
    (12542..23460).contains(&day_time.rem_euclid(24000))
}

/// A bee's `Age` after `ticks` in the hive (`Occupant.setBeeReleaseData`): nearer to 0.
pub fn bee_age(age: i32, ticks: i32) -> i32 {
    if age < 0 { (age + ticks).min(0) } else { (age - ticks).max(0) }
}

/// Where a bee comes out of the hive at `hive` that faces `facing` (`releaseOccupant`; a bee is 0.7 wide and 0.6 high).
pub fn bee_exit(hive: crate::Pos, facing: Dir) -> Vec3 {
    let (normal, lift) = (facing.normal(), [0.0, -0.3, 0.0]);
    [0, 1, 2].map(|i| f64::from(hive[i]) + 0.5 + f64::from(normal[i]) * 0.9 + lift[i])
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
        for item in ["minecraft:stone", "create:wrench", "other:arrow", "minecraft:trapped_chest", "other:glowstone"] {
            assert_eq!(act(item), Act::Throw, "{item}");
        }
    }

    #[test]
    fn rarer_items_have_their_own_use() {
        assert!(matches!(act("minecraft:cod_bucket"), Act::Creature { entity: "minecraft:cod", water: true, .. }));
        assert!(matches!(act("minecraft:sulfur_cube_bucket"), Act::Creature { water: false, .. }));
        assert_eq!(act("minecraft:red_shulker_box"), Act::ShulkerBox);
        assert_eq!(act("minecraft:player_head"), Act::Skull);
        assert_eq!(act("minecraft:wither_skeleton_skull"), Act::WitherSkull);
        assert_eq!(act("minecraft:saddle"), Act::Outfit(Outfit::Saddle));
        assert_eq!(act("minecraft:iron_horse_armor"), Act::Outfit(Outfit::HorseArmor));
        assert_eq!(act("minecraft:white_carpet"), Act::Outfit(Outfit::Carpet));
        assert_eq!(act("minecraft:potion"), Act::Mud);
    }

    #[test]
    fn animals_wear_what_suits_them() {
        assert!(Outfit::Saddle.suits("minecraft:pig", false, false));
        assert!(!Outfit::Saddle.suits("minecraft:pig", false, true));
        assert!(!Outfit::Saddle.suits("minecraft:horse", true, false));
        assert!(!Outfit::Saddle.suits("minecraft:cow", false, false));
        assert!(Outfit::HorseArmor.suits("minecraft:horse", false, false));
        assert!(!Outfit::HorseArmor.suits("minecraft:donkey", false, false));
        assert!(Outfit::Carpet.suits("minecraft:trader_llama", false, false));
        assert!(chest_sound("minecraft:mule").is_some() && chest_sound("minecraft:horse").is_none());
    }

    #[test]
    fn a_head_finishes_a_figure_any_way_round() {
        // An iron golem on its feet: the arms along z, the head at the origin.
        let iron = [[0, -1, -1], [0, -1, 0], [0, -1, 1], [0, -2, 0]];
        let mut is = |at: crate::Pos, key: u8| iron.contains(&at) == (key == b'#');
        assert!(waits_for_head(IRON_GOLEM, [0, 0, 0], &mut is));
        assert!(!waits_for_head(IRON_GOLEM, [0, 0, 1], &mut is));
        assert!(!waits_for_head(SNOW_GOLEM, [0, 1, 0], &mut is));
        // Any of a wither's three heads, lying on its back.
        let wither = [[-1, 0, 1], [0, 0, 1], [1, 0, 1], [0, 0, 2]];
        let mut is = |at: crate::Pos, key: u8| wither.contains(&at) == (key == b'#');
        for x in -1..=1 {
            assert!(waits_for_head(WITHER, [x, 0, 0], &mut is), "{x}");
        }
        assert!(!waits_for_head(WITHER, [2, 0, 0], &mut is));
    }

    #[test]
    fn a_bucket_says_which_fish_it_holds() {
        assert_eq!(tropical_fish("kob", "white", "white"), Some(0));
        // Betty is the fifth of the large ones.
        assert_eq!(tropical_fish("betty", "orange", "minecraft:red"), Some(1 | 4 << 8 | 1 << 16 | 14 << 24));
        assert_eq!(tropical_fish("trout", "white", "white"), None);
        assert_eq!(axolotl("blue"), Some(4));
    }

    #[test]
    fn bees_come_out_by_day_and_older() {
        assert!(!bees_sleep(6000) && bees_sleep(24000 + 18000));
        assert_eq!((bee_age(-500, 600), bee_age(-900, 600), bee_age(300, 100), bee_age(0, 50)), (0, -300, 200, 0));
        let out = bee_exit([10, 64, 10], Dir::West);
        assert!((out[0] - 9.6).abs() < 1e-9 && (out[1] - 64.2).abs() < 1e-9 && (out[2] - 10.5).abs() < 1e-9);
    }

    #[test]
    fn wax_and_charges_go_on_once() {
        assert_eq!(waxed("minecraft:cut_copper").as_deref(), Some("minecraft:waxed_cut_copper"));
        assert_eq!(waxed("minecraft:waxed_cut_copper"), None);
        assert_eq!((charged(0), charged(3), charged(4)), (Some(1), Some(4), None));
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
