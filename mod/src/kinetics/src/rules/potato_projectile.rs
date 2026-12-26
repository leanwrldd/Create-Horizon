//! What a Potato Cannon's shot does from the barrel to where it lands (`PotatoProjectileEntity`,
//! `AllPotatoProjectileBlockHitActions`, `AllPotatoProjectileEntityHitActions`, `AllPotatoProjectileRenderModes`). The
//! types of ammunition are `potato_cannon`. No game types.

use super::sandpaper_hand::Op;
use super::potato_cannon::Type;

/// `AllEntityTypes.POTATO_PROJECTILE`.
pub const ENTITY: &str = "create:potato_projectile";
/// `PotatoCannonProjectileType`'s defaults, which every type has: `gravityMultiplier` 1 and `drag` 0.99.
const GRAVITY: f64 = 0.05;
const DRAG: f64 = 0.99;
/// `AbstractHurtingProjectile.accelerationPower`, which Create leaves at its default.
const ACCELERATION: f64 = 0.1;
/// `getLiquidInertia`.
const IN_WATER: f64 = 0.8;
/// What Horizon's own tick of a thrown entity without gravity multiplies its motion by before it moves (0.99F as a double).
const THROWN_DRAG: f64 = 0.990_000_009_536_743_2;

fn length(v: [f64; 3]) -> f64 {
    v.iter().map(|c| c * c).sum::<f64>().sqrt()
}

/// One tick of flight at `motion`: how far the shot moves, and its motion after.
pub fn flight(motion: [f64; 3], in_water: bool) -> ([f64; 3], [f64; 3]) {
    let moved = [motion[0], motion[1] - GRAVITY, motion[2]].map(|c| c * DRAG);
    let speed = length(moved);
    let faster = if speed > 1e-4 { 1.0 + ACCELERATION / speed } else { 1.0 };
    (moved, moved.map(|c| c * faster * if in_water { IN_WATER } else { 1.0 }))
}

/// The motion to give the entity so that its next tick moves it by `by`.
pub fn motion_for(by: [f64; 3]) -> [f64; 3] {
    by.map(|c| c / THROWN_DRAG)
}

/// `PotatoCannonItem.use`: `look` and the barrel's `correction`, at `speed`.
pub fn launch(look: [f64; 3], correction: [f64; 3], speed: f64) -> [f64; 3] {
    let to: [f64; 3] = std::array::from_fn(|i| look[i] + correction[i]);
    let len = length(to).max(1e-9);
    to.map(|c| c / len * speed)
}

/// A shot stuck to what it hit (`setStuckEntity`): it slides down it, faster and faster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuck {
    pub offset: [f64; 3],
    pub fall: f64,
}

impl Stuck {
    /// One tick: the offset from the target's feet, or `None` once it has slid off.
    pub fn slide(&mut self) -> Option<[f64; 3]> {
        if self.offset[1] < -0.1 {
            return None;
        }
        self.fall += 0.007;
        self.offset[1] -= self.fall;
        Some(self.offset)
    }
}

/// `setEnchantmentEffectsFromCannon`: the chance that the shot can be picked up again, by the level of Potato Recovery.
pub fn recovery_chance(level: u32) -> f32 {
    if level == 0 { 0.0 } else { 0.125 + level as f32 * 0.125 }
}

/// `type.onBlockHit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockHit {
    /// `PlantCrop`: on top of a block, where it can grow.
    Plant(&'static str),
    /// `PlaceBlockOnGround`: on top of a block, else it falls down the side.
    Place(&'static str),
}

pub fn block_hit(kind: &Type) -> Option<BlockHit> {
    Some(match kind.name {
        "potato" => BlockHit::Plant("minecraft:potatoes"),
        "carrot" => BlockHit::Plant("minecraft:carrots"),
        "melon_block" => BlockHit::Place("minecraft:melon"),
        "pumpkin_block" => BlockHit::Place("minecraft:pumpkin"),
        _ => return None,
    })
}

/// How a melon that hit a side falls (`PlaceBlockOnGround`): its height, from where it hit and whether the block it is placed in
/// has something above and below it.
pub fn falling_height(hit: f64, place: i32, above: bool, below: bool) -> f64 {
    let mut y = hit - 0.5;
    if above {
        y = y.min(f64::from(place));
    }
    if below {
        y = y.max(f64::from(place));
    }
    y
}

/// `type.onEntityHit`, but for the effects of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityHit {
    /// `ChorusTeleport`, somewhere this many blocks across.
    Teleport(i32),
    /// `CureZombieVillager`.
    Cure,
    /// The stew's own effects (`SuspiciousStew`).
    Stew,
}


/// Whether two shots that touch burst (`tickCount < 10` for both: they were fired together).
pub fn shots_meet(age: u32, other: u32) -> bool {
    age >= 10 || other >= 10
}

pub fn entity_hit(kind: &Type) -> Option<EntityHit> {
    Some(match kind.name {
        "chorus_fruit" => EntityHit::Teleport(20),
        "golden_apple" => EntityHit::Cure,
        "suspicious_stew" => EntityHit::Stew,
        _ => return None,
    })
}

/// Whether what gave its effects can still be recovered or drop something (`recoverable`): foods and Glow Berries are used up.
pub fn recoverable(kind: &Type) -> bool {
    !matches!(kind.name, "glow_berry" | "enchanted_golden_apple" | "golden_apple" | "pufferfish")
}

/// One of the 16 places `ChorusTeleport` tries. The rolls are `nextDouble()`s.
pub fn teleport_to(from: [f64; 3], diameter: i32, rolls: [f64; 3], lowest: f64, highest: f64) -> [f64; 3] {
    let d = f64::from(diameter);
    [
        from[0] + (rolls[0] - 0.5) * d,
        (from[1] + (rolls[1] * d).floor() - f64::from(diameter / 2)).clamp(lowest, highest),
        from[2] + (rolls[2] - 0.5) * d,
    ]
}

/// How long a hit keeps its target from being hurt again, for what reloads faster than that.
pub fn hurt_pause(kind: &Type) -> Option<i32> {
    (kind.reload_ticks < 10).then_some(kind.reload_ticks + 10)
}

/// `type.renderMode()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Tumble,
    TowardMotion { spin: f32 },
}

pub fn mode(kind: &Type) -> Mode {
    match kind.name {
        "carrot" | "suspicious_stew" | "pufferfish" | "fish" => Mode::TowardMotion { spin: 1.0 },
        "golden_carrot" | "beetroot" => Mode::TowardMotion { spin: 2.0 },
        _ => Mode::Tumble,
    }
}

const X: [f32; 3] = [1.0, 0.0, 0.0];
const Y: [f32; 3] = [0.0, 1.0, 0.0];
const Z: [f32; 3] = [0.0, 0.0, 1.0];

/// `entityRandom`: a number of the entity's own, under `max`.
fn own(id: u32, max: u32) -> f32 {
    (id.wrapping_mul(0x9E37_79B1) >> 8).wrapping_mul(31).rem_euclid(max) as f32
}

fn degrees(y: f64, x: f64) -> f32 {
    y.atan2(x).to_degrees() as f32
}

/// How the item of entity `id`, `age` ticks old, turns in flight: `motion` is its last tick's, `from_eye` where it is seen from
/// the camera.
pub fn pose(kind: &Type, id: u32, age: f32, motion: [f64; 3], from_eye: [f64; 3]) -> Vec<Op> {
    let flat = |v: [f64; 3]| (v[0] * v[0] + v[2] * v[2]).sqrt();
    match mode(kind) {
        Mode::Tumble => vec![
            Op::Rotate(Y, degrees(from_eye[0], from_eye[2]) + 180.0),
            Op::Rotate(X, degrees(from_eye[1], flat(from_eye))),
            Op::Rotate(Z, age * 2.0 * own(id, 16)),
            Op::Rotate(X, age * own(id, 32)),
        ],
        Mode::TowardMotion { spin } => vec![
            Op::Rotate(Y, degrees(motion[0], motion[2])),
            Op::Rotate(X, 270.0 + degrees(motion[1], -flat(motion))),
            Op::Rotate(Y, age * 20.0 * spin + own(id, 360)),
            Op::Rotate(Z, -140.0),
        ],
    }
}

/// `StuckToEntity`: turned the way it came.
pub fn stuck_pose(offset: [f64; 3]) -> Vec<Op> {
    vec![Op::Rotate(Y, degrees(offset[0], offset[2]))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::potato_cannon::type_for;

    fn of(item: &str) -> &'static Type {
        type_for(item).unwrap()
    }

    #[test]
    fn a_shot_falls_and_speeds_up() {
        let (moved, next) = flight([0.0, 0.0, 2.0], false);
        assert!((moved[1] + 0.05 * 0.99).abs() < 1e-9 && (moved[2] - 1.98).abs() < 1e-9);
        assert!((length(next) - length(moved) - 0.1).abs() < 1e-9);
        // Water slows it after the move.
        let (wet, after) = flight([0.0, 0.0, 2.0], true);
        assert_eq!(wet, moved);
        assert!((after[2] - next[2] * 0.8).abs() < 1e-9);
        // A shot at rest only falls.
        assert!(flight([0.0; 3], false).1[1] < 0.0);
    }

    #[test]
    fn the_motion_given_moves_it_that_far() {
        let motion = motion_for([1.0, -0.5, 0.0]);
        assert!((motion[0] * f64::from(0.99_f32) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn it_leaves_along_the_look_at_the_types_speed() {
        let out = launch([0.0, 0.0, 1.0], [0.05, 0.0, 0.0], 3.0);
        assert!((length(out) - 3.0).abs() < 1e-9 && out[0] > 0.0);
    }

    #[test]
    fn a_stuck_shot_slides_off() {
        let mut stuck = Stuck { offset: [0.3, 1.0, 0.0], fall: 0.0 };
        assert_eq!(stuck.slide(), Some([0.3, 0.993, 0.0]));
        let ticks = std::iter::from_fn(|| stuck.slide()).count();
        assert!((10..30).contains(&ticks), "{ticks}");
    }

    #[test]
    fn recovery_is_an_eighth_more_a_level() {
        assert_eq!([0, 1, 2, 3].map(recovery_chance), [0.0, 0.25, 0.375, 0.5]);
    }

    #[test]
    fn crops_are_planted_and_melons_placed() {
        assert_eq!(block_hit(of("minecraft:potato")), Some(BlockHit::Plant("minecraft:potatoes")));
        assert_eq!(block_hit(of("minecraft:carrot")), Some(BlockHit::Plant("minecraft:carrots")));
        assert_eq!(block_hit(of("minecraft:melon")), Some(BlockHit::Place("minecraft:melon")));
        assert_eq!(block_hit(of("minecraft:pumpkin")), Some(BlockHit::Place("minecraft:pumpkin")));
        assert_eq!(block_hit(of("minecraft:baked_potato")), None);
    }

    #[test]
    fn a_falling_melon_keeps_clear_of_its_neighbours() {
        assert_eq!(falling_height(70.9, 70, false, false), 70.4);
        assert_eq!(falling_height(70.9, 70, true, false), 70.0);
        assert_eq!(falling_height(70.2, 70, false, true), 70.0);
    }

    #[test]
    fn what_a_hit_does_besides_hurting() {
        assert_eq!(entity_hit(of("minecraft:chorus_fruit")), Some(EntityHit::Teleport(20)));
        assert_eq!(entity_hit(of("minecraft:golden_apple")), Some(EntityHit::Cure));
        assert_eq!(entity_hit(of("minecraft:apple")), None);
        assert!(!recoverable(of("minecraft:pufferfish")) && recoverable(of("minecraft:poisonous_potato")));
        assert_eq!(teleport_to([0.0, 64.0, 0.0], 20, [0.5, 0.0, 1.0], 0.0, 300.0), [0.0, 54.0, 10.0]);
        assert_eq!(teleport_to([0.0, 2.0, 0.0], 20, [0.5, 0.0, 0.5], 0.0, 300.0)[1], 0.0);
    }

    #[test]
    fn a_quick_shot_shortens_the_pause_between_hurts() {
        assert_eq!(hurt_pause(of("minecraft:beetroot")), Some(15));
        assert_eq!(hurt_pause(of("minecraft:apple")), None);
    }

    #[test]
    fn long_food_flies_point_first() {
        assert_eq!(mode(of("minecraft:carrot")), Mode::TowardMotion { spin: 1.0 });
        assert_eq!(mode(of("minecraft:potato")), Mode::Tumble);
        // Level flight east: turned to the east, laid down.
        let ops = pose(of("minecraft:carrot"), 1, 0.0, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert_eq!(ops[0], Op::Rotate(Y, 90.0));
        assert_eq!(ops[1], Op::Rotate(X, 450.0));
    }

    #[test]
    fn shots_fired_together_pass_each_other() {
        assert!(!shots_meet(3, 9));
        assert!(shots_meet(3, 10));
    }
}
