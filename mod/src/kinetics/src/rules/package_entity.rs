//! A package lying about (`PackageEntity`), without the game: how big each box is, how it settles into the machine it lies
//! on, what each kind of hit does to it and what it stands on. The entity itself is `machines/package_entity.rs`.

use crate::rules::package;

/// The entity type (`data/create/horizon/entity_type/package.json`).
pub const ENTITY: &str = "create:package";

/// `createPackageAttributes`: `MAX_HEALTH`.
pub const HEALTH: f32 = 5.0;

/// `insertionDelay` of a new package, and the most it is.
pub const DELAY: i32 = 30;
/// What `decreaseInsertionTimer` takes off it.
const SETTLES_BY: i32 = 3;

/// Whether the game itself uses `item` on a package, as on any mob.
pub fn game_uses(item: &str) -> bool {
    item == "minecraft:name_tag" || item.ends_with("_spawn_egg")
}

/// How far from the feet a middle click may pick a package: the longest reach of the game (5) and the 3 it adds.
pub const PICK_REACH: f64 = 8.0;

/// `PackageEntity.hurt`: the fire a package takes when a hot thing touches it, in ticks.
pub const FIRE_TICKS: i32 = 100;
/// What each burn after that takes off its health, and the health it gives way at.
const BURN: f32 = 0.15;
const GIVES_WAY: f32 = 0.5;

/// `canCollideWith`: how far a package may have sunk into the one below and still stand on it.
const SUNK: f64 = 0.125;
/// The gap left over the package below, so that the two boxes don't touch (touching ones push each other aside).
pub const GAP: f64 = 0.001;

/// The sizes a box comes in (width, height; `PackageStyles`), the first being the entity type's own.
const SIZES: [[f32; 2]; 4] = [[0.75, 0.75], [0.625, 0.75], [0.625, 0.5], [0.75, 0.625]];

/// Which of the four sizes `item` has. Both sides of the game know an entity's size by this number alone.
pub fn size_index(item: &str) -> usize {
    let size = [package::width(item), package::height(item)];
    SIZES.iter().position(|known| *known == size).unwrap_or(0)
}

/// Width, height and eye height of a size.
pub fn size(index: usize) -> [f32; 3] {
    let [width, height] = SIZES[index.min(SIZES.len() - 1)];
    // `LivingEntity`'s own eye height.
    [width, height, height * 0.85]
}

/// The box of a package standing at `at`.
pub fn bounds(at: [f64; 3], size: [f32; 3]) -> [[f64; 3]; 2] {
    let half = f64::from(size[0]) / 2.0;
    [[at[0] - half, at[1], at[2] - half], [at[0] + half, at[1] + f64::from(size[1]), at[2] + half]]
}

/// `AABB.intersects`.
pub fn meets(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> bool {
    (0..3).all(|i| a[0][i] < b[1][i] && b[0][i] < a[1][i])
}

/// `PackageEntity.tick`: the delay grows back while nothing takes the package.
pub fn waits(delay: i32) -> i32 {
    (delay + 1).min(DELAY)
}

/// A package a machine is drawing in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settling {
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub delay: i32,
}

/// `(int) yaw / 90 * 90`: the quarter turn a box lines up with.
pub fn quarter(yaw: f32) -> f32 {
    (yaw as i32 / 90 * 90) as f32
}

/// `AngleHelper.angleLerp(.5f, from, to)`.
fn half_way(from: f32, to: f32) -> f32 {
    let turn = (to - from).rem_euclid(360.0);
    from + (if turn > 180.0 { turn - 360.0 } else { turn }) * 0.5
}

/// `decreaseInsertionTimer`: slowed, drawn a fifth of the way to `target` and lined up. The package is ready to go in when
/// its delay is over.
pub fn settle(package: Settling, target: [f64; 3]) -> (Settling, bool) {
    let [x, y, z] = package.velocity;
    let delay = (package.delay - SETTLES_BY).max(0);
    let next = Settling {
        position: std::array::from_fn(|i| package.position[i] + (target[i] - package.position[i]) * f64::from(0.2_f32)),
        velocity: [x * 0.75, y * 0.75 * 0.25, z * 0.75],
        yaw: half_way(package.yaw, quarter(package.yaw)),
        delay,
    };
    (next, delay == 0)
}

/// What a hit does to a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow {
    Nothing,
    /// It is gone, with all that is in it.
    Remove,
    /// It bursts and its contents fall out.
    Destroy,
    /// It catches fire.
    Ignite,
    /// It burns on.
    Burn,
}

/// What `PackageEntity.hurt` reads of the package and of whoever hit it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Struck {
    pub riding: bool,
    pub delay: i32,
    pub on_fire: bool,
    /// The box has the `fire_resistant` component.
    pub fire_proof: bool,
    /// By a player who may not build (`!mayBuild`).
    pub by_visitor: bool,
}

/// `DamageTypeTags.IS_FIRE`, with Create's own fans.
fn is_fire(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:in_fire"
            | "minecraft:campfire"
            | "minecraft:on_fire"
            | "minecraft:lava"
            | "minecraft:hot_floor"
            | "minecraft:unattributed_fireball"
            | "minecraft:fireball"
            | "create:fan_fire"
            | "create:fan_lava"
    )
}

/// `PackageEntity.hurt`. A type without a namespace is the game's own.
pub fn blow(kind: &str, struck: Struck) -> Blow {
    let named;
    let kind = if kind.contains(':') {
        kind
    } else {
        named = format!("minecraft:{kind}");
        &named
    };
    match kind {
        // `BYPASSES_INVULNERABILITY`.
        "minecraft:out_of_world" | "minecraft:generic_kill" => Blow::Remove,
        "minecraft:in_wall" if struck.riding || struck.delay < 20 => Blow::Nothing,
        // `IS_FALL`.
        "minecraft:fall" | "minecraft:ender_pearl" | "minecraft:stalagmite" => Blow::Nothing,
        kind if is_fire(kind) => match (struck.fire_proof, struck.on_fire) {
            (true, _) => Blow::Nothing,
            (false, true) => Blow::Burn,
            (false, false) => Blow::Ignite,
        },
        _ if struck.by_visitor => Blow::Nothing,
        _ => Blow::Destroy,
    }
}

/// `takeDamage` of one burn: the health left, `None` when the box gives way.
pub fn burn(health: f32) -> Option<f32> {
    let left = health - BURN;
    (left > GIVES_WAY).then_some(left)
}

/// `canCollideWith`: packages stand on packages. `was` is where the package's feet were a tick ago, `own` its box now and
/// `others` the boxes of the packages near; the height it stands at, `None` when nothing is below it.
pub fn stands_on(was: f64, own: [[f64; 3]; 2], others: impl IntoIterator<Item = [[f64; 3]; 2]>) -> Option<f64> {
    others
        .into_iter()
        .filter(|other| [0, 2].into_iter().all(|i| own[0][i] < other[1][i] && other[0][i] < own[1][i]))
        .map(|other| other[1][1])
        // Above it before the move, and down to it after.
        .filter(|top| *top < was + SUNK && own[0][1] <= *top + GAP * 2.0)
        .reduce(f64::max)
}

/// `causeFallDamage`: a fall of this many blocks is far enough to be heard.
pub fn lands_loudly(distance: f64, multiplier: f32) -> bool {
    (distance - 3.0) * f64::from(multiplier) > 0.0
}

/// The mob a spawn egg makes (`SpawnEggItem.getType` of an egg without data of its own).
pub fn mob_of_egg(item: &str) -> Option<&str> {
    item.strip_suffix("_spawn_egg").filter(|kind| !kind.ends_with(':'))
}

/// `PackageItem.useOn`: where the middle of the bottom of a box set down at `point` on the side `face` comes to be.
pub fn set_down_at(point: [f64; 3], face: [i32; 3], size: [f32; 3]) -> [f64; 3] {
    let [x, y, z] = point;
    if face[1] < 0 {
        return [x, y - f64::from(size[1] + 0.25), z];
    }
    let half = f64::from(size[0] / 2.0);
    [x + f64::from(face[0]) * half, y, z + f64::from(face[2]) * half]
}

/// `Inventory.getSuitableHotbarSlot`: the first empty slot from the selected one on, or the first that isn't enchanted, or
/// the selected one. `hotbar` says of each slot whether it is taken and whether by something enchanted.
pub fn hotbar_slot(selected: usize, hotbar: [(bool, bool); 9]) -> usize {
    let from_selected = || (0..9).map(|i| (selected + i) % 9);
    from_selected()
        .find(|i| !hotbar[*i].0)
        .or_else(|| from_selected().find(|i| !hotbar[*i].1))
        .unwrap_or(selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Struck = Struck { riding: false, delay: DELAY, on_fire: false, fire_proof: false, by_visitor: false };

    #[test]
    fn every_box_has_its_own_size() {
        for style in package::STYLES {
            let [width, height, _] = size(size_index(style.item));
            assert_eq!((width, height), (package::width(style.item), package::height(style.item)), "{}", style.item);
        }
        assert_eq!(size(99), size(3));
    }

    #[test]
    fn a_new_package_takes_ten_ticks_to_settle_in() {
        let mut package = Settling { position: [0.0, 1.0, 0.0], velocity: [0.4, -0.4, 0.0], yaw: 100.0, delay: DELAY };
        let mut calls = 0;
        loop {
            let (next, ready) = settle(package, [1.0, 1.0, 1.0]);
            package = next;
            calls += 1;
            if ready {
                break;
            }
        }
        assert_eq!(calls, 10);
        assert!((package.position[0] - 1.0).abs() < 0.11, "{package:?}");
        assert!((package.yaw - 90.0).abs() < 0.02, "{package:?}");
        assert!(package.velocity[0] < 0.03 && package.velocity[1].abs() < 1e-6);
        // Nothing takes it: it needs as long again.
        assert_eq!((0..40).fold(0, |delay, _| waits(delay)), DELAY);
    }

    #[test]
    fn a_box_lines_up_with_the_quarter_below_its_turn() {
        assert_eq!((quarter(100.0), quarter(359.0), quarter(-100.0)), (90.0, 270.0, -90.0));
        assert_eq!(half_way(350.0, 10.0), 360.0);
        assert_eq!(half_way(10.0, 350.0), 0.0);
    }

    #[test]
    fn any_hit_bursts_it_but_a_fall_doesnt() {
        for kind in ["minecraft:player_attack", "minecraft:arrow", "minecraft:explosion", "minecraft:cramming", "create:crush", "drown"] {
            assert_eq!(blow(kind, PLAIN), Blow::Destroy, "{kind}");
        }
        assert_eq!(blow("minecraft:fall", PLAIN), Blow::Nothing);
        assert_eq!(blow("minecraft:generic_kill", PLAIN), Blow::Remove);
        assert_eq!(blow("minecraft:player_attack", Struck { by_visitor: true, ..PLAIN }), Blow::Nothing);
    }

    #[test]
    fn walls_leave_it_alone_while_a_machine_draws_it_in() {
        assert_eq!(blow("minecraft:in_wall", PLAIN), Blow::Destroy);
        assert_eq!(blow("minecraft:in_wall", Struck { delay: 19, ..PLAIN }), Blow::Nothing);
        assert_eq!(blow("minecraft:in_wall", Struck { riding: true, ..PLAIN }), Blow::Nothing);
    }

    #[test]
    fn fire_eats_it_slowly() {
        assert_eq!(blow("minecraft:in_fire", PLAIN), Blow::Ignite);
        assert_eq!(blow("minecraft:on_fire", Struck { on_fire: true, ..PLAIN }), Blow::Burn);
        assert_eq!(blow("minecraft:lava", Struck { on_fire: true, fire_proof: true, ..PLAIN }), Blow::Nothing);
        let mut health = HEALTH;
        let mut burns = 1;
        while let Some(left) = burn(health) {
            health = left;
            burns += 1;
        }
        assert_eq!(burns, 30);
    }

    #[test]
    fn packages_stack() {
        let size = size(0);
        let below = bounds([0.5, 64.0, 0.5], size);
        // Falling onto it: above it a tick ago, in it now.
        assert_eq!(stands_on(65.0, bounds([0.7, 64.6, 0.5], size), [below]), Some(64.75));
        // Standing on it.
        assert_eq!(stands_on(64.75 + GAP, bounds([0.7, 64.75 + GAP, 0.5], size), [below]), Some(64.75));
        // Beside it, above it still, and pushed into its side.
        assert_eq!(stands_on(65.0, bounds([1.5, 64.6, 0.5], size), [below]), None);
        assert_eq!(stands_on(65.4, bounds([0.7, 65.0, 0.5], size), [below]), None);
        assert_eq!(stands_on(64.0, bounds([1.0, 64.0, 0.5], size), [below]), None);
        // The higher of two.
        let higher = bounds([1.0, 64.2, 0.5], size);
        assert_eq!(stands_on(65.2, bounds([0.75, 64.8, 0.5], size), [below, higher]), Some(higher[1][1]));
    }

    #[test]
    fn a_stacked_box_doesnt_touch_the_one_below() {
        let size = size(0);
        let below = bounds([0.5, 64.0, 0.5], size);
        assert!(!meets(below, bounds([0.5, below[1][1] + GAP, 0.5], size)));
        assert!(meets(below, bounds([0.5, below[1][1] - GAP, 0.5], size)));
    }

    #[test]
    fn it_is_set_down_beside_the_face_clicked() {
        let size = size(0);
        assert_eq!(set_down_at([0.2, 65.0, 0.3], [0, 1, 0], size), [0.2, 65.0, 0.3]);
        assert_eq!(set_down_at([1.0, 64.5, 0.3], [1, 0, 0], size), [1.375, 64.5, 0.3]);
        assert_eq!(set_down_at([0.2, 64.0, 0.3], [0, -1, 0], size), [0.2, 63.0, 0.3]);
    }

    #[test]
    fn a_picked_box_goes_to_the_first_free_slot() {
        let (free, taken, enchanted) = ((false, false), (true, false), (true, true));
        let mut hotbar = [taken; 9];
        assert_eq!(hotbar_slot(4, hotbar), 4);
        hotbar[4] = enchanted;
        assert_eq!(hotbar_slot(4, hotbar), 5);
        hotbar[1] = free;
        assert_eq!(hotbar_slot(4, hotbar), 1);
        assert_eq!(hotbar_slot(3, [enchanted; 9]), 3);
    }

    #[test]
    fn an_egg_names_its_mob() {
        assert_eq!(mob_of_egg("minecraft:pig_spawn_egg"), Some("minecraft:pig"));
        assert_eq!(mob_of_egg("minecraft:egg"), None);
        assert_eq!(mob_of_egg("minecraft:_spawn_egg"), None);
    }

    #[test]
    fn a_long_fall_is_heard() {
        assert!(!lands_loudly(3.0, 1.0));
        assert!(lands_loudly(3.2, 1.0));
        assert!(!lands_loudly(10.0, 0.0));
    }
}
