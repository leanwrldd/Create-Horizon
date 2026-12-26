//! The Peculiar Bell and the Haunted Bell: `PeculiarBellBlock.tryConvert` (a peculiar bell over soul fire
//! becomes a haunted one), the ring, `HauntedBellPulser` (when a held haunted bell pulses) and where a
//! soul may stand (`SoulPulseEffect.canSpawnSoulAt`), with no game types. The pulse itself is
//! `rules/soul_pulse.rs`.

pub const PECULIAR_BELL: &str = "create:peculiar_bell";
pub const HAUNTED_BELL: &str = "create:haunted_bell";
/// `HauntedBellPulser.DISTANCE`: how far the held bell's pulse reaches.
pub const DISTANCE: i32 = 3;
/// `HauntedBellPulser.RECHARGE_TICKS`: a pulse each 8 game ticks.
pub const RECHARGE_TICKS: i64 = 8;
/// `HauntedBellPulser.WARMUP_TICKS`: ticks of holding before the first pulse.
pub const WARMUP_TICKS: i32 = 10;

/// `HauntedBellBlockEntity.DISTANCE`: how far the pulse of a ringing haunted bell reaches.
pub const RING_PULSE_DISTANCE: i32 = 10;
/// `HauntedBellBlockEntity.RECHARGE_TICKS`: a haunted bell that rang takes no ring again for this long.
pub const RING_RECHARGE_TICKS: i64 = 65;
/// `HauntedBellBlockEntity.EFFECT_TICKS`: how long it throws soul particles and escaping souls after a ring.
pub const EFFECT_TICKS: i32 = 20;

use crate::{Axis, Dir};

/// The two bells that ring by themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bell {
    Peculiar,
    Haunted,
}

/// Which bell a block is.
pub fn bell_of(block: &str) -> Option<Bell> {
    match block {
        PECULIAR_BELL => Some(Bell::Peculiar),
        HAUNTED_BELL => Some(Bell::Haunted),
        _ => None,
    }
}

/// `PeculiarBellBlock.playSound` and `HauntedBellBlock.playSound`: the sound entry, its volume and its pitch.
pub fn ring_sound(bell: Bell) -> (&'static str, f32, f32) {
    match bell {
        Bell::Peculiar => ("peculiar_bell_use", 2.0, 0.94),
        Bell::Haunted => ("haunted_bell_use", 4.0, 1.0),
    }
}

/// `HauntedBellBlockEntity.ring`: a haunted bell still ringing (less than `RECHARGE_TICKS` since it did) refuses another;
/// the peculiar one always rings. `since_last` is the ticks since the last ring that was heard, if any.
pub fn can_ring(bell: Bell, since_last: Option<i64>) -> bool {
    match bell {
        Bell::Peculiar => true,
        Bell::Haunted => since_last.is_none_or(|ticks| ticks >= RING_RECHARGE_TICKS),
    }
}

/// The direction the bell swings. `AbstractBellBlock.neighborChanged` rings along the facing for a floor or ceiling bell and
/// the facing's clockwise for a wall one; a hit swings it along the side struck (`BellBlock.onHit`), which the ring hook
/// doesn't say, so it is the one of the two allowed directions that points at the player (`toward`: the player's offset
/// in x and z from the bell), or the redstone one when there is none.
pub fn swing_direction(attachment: &str, facing: Dir, toward: Option<[f64; 2]>) -> Dir {
    let wall = matches!(attachment, "single_wall" | "double_wall");
    let default = if wall { facing.clockwise_about(Axis::Y) } else { facing };
    let Some([dx, dz]) = toward else {
        return default;
    };
    let along = default.axis();
    let offset = if along == Axis::X { dx } else { dz };
    if offset.abs() < 1.0e-6 {
        return default;
    }
    let sign = if offset > 0.0 { 1 } else { -1 };
    [default, default.opposite()].into_iter().find(|d| d.sign() == sign).unwrap_or(default)
}

/// `HauntedBellBlockEntity.playSound` (the escaping soul): the volume (0.6 or none) and pitch from three rolls.
pub fn soul_escape(roll_a: f32, roll_b: f32, roll_pitch: f32) -> (f32, f32) {
    let volume = if roll_a * 0.4 + roll_b > 0.9 { 0.6 } else { 0.0 };
    (volume, 0.6 + roll_pitch * 0.4)
}

/// `HauntedBellBlockEntity.tick`'s particle: the spot in the block (x and z `nextDouble`, y half up) and its motion
/// (`nextDouble * .04 - .02` across, 0.1 up), from four rolls.
pub fn soul_particle(block: [i32; 3], rolls: [f64; 4]) -> ([f64; 3], [f64; 3]) {
    (
        [f64::from(block[0]) + rolls[0], f64::from(block[1]) + 0.5, f64::from(block[2]) + rolls[1]],
        [rolls[2] * 0.04 - 0.02, 0.1, rolls[3] * 0.04 - 0.02],
    )
}

/// `PeculiarBellBlock.tryConvert`: the blocks that haunt a bell above them.
pub fn haunts(below: &str) -> bool {
    below == "minecraft:soul_fire" || below == "minecraft:soul_campfire"
}

/// The states a bell keeps when it turns haunted.
pub const STATES: [(&str, &str); 10] = [
    ("facing", "north"),
    ("facing", "south"),
    ("facing", "west"),
    ("facing", "east"),
    ("attachment", "floor"),
    ("attachment", "ceiling"),
    ("attachment", "single_wall"),
    ("attachment", "double_wall"),
    ("powered", "true"),
    ("powered", "false"),
];

/// `PeculiarBellBlock.spawnConversionParticles`: how many soul flames burst from a bell that turns, from a roll.
pub fn conversion_flames(roll: f32) -> usize {
    15 + ((roll * 10.0) as usize).min(9)
}

/// The way one of them goes (`Vec3.directionFromRotation`, mostly upwards), from three rolls.
pub fn conversion_motion(rolls: [f32; 3]) -> [f64; 3] {
    let pitch = f64::from(rolls[0] * 120.0 - 90.0).to_radians();
    let yaw = f64::from(rolls[1] * 360.0).to_radians();
    let speed = f64::from(rolls[2]) * 0.1 + 0.1;
    [-yaw.sin() * pitch.cos() * speed, -pitch.sin() * speed, yaw.cos() * pitch.cos() * speed]
}

/// The box a mob's feet need free of anything to stand on (`SoulPulseEffect.canSpawnSoulAt`: a fifth of a block wide,
/// three quarters high).
const FEET: [f64; 6] = [0.4, 0.0, 0.4, 0.6, 0.75, 0.6];

/// `NaturalSpawner.isValidEmptySpawnBlock` for a zombie: whether a mob may spawn with this block round it. `boxes` is its
/// collision shape.
fn empty(block: &str, boxes: &[[f64; 6]]) -> bool {
    let path = block.rsplit_once(':').map_or(block, |(_, path)| path);
    let full = boxes.iter().any(|b| b[..3].iter().all(|c| *c <= 0.0) && b[3..].iter().all(|c| *c >= 1.0));
    let in_the_way = matches!(
        path,
        "water" | "lava" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" | "fire" | "soul_fire"
            | "campfire" | "soul_campfire" | "cactus" | "sweet_berry_bush" | "wither_rose" | "powder_snow"
            | "redstone_wire" | "lever" | "redstone_torch" | "redstone_wall_torch" | "tripwire_hook"
    ) || ["rail", "_button", "_pressure_plate"].iter().any(|kind| path.ends_with(kind));
    !full && !in_the_way
}

/// `BlockState.isValidSpawn`: whether a mob may spawn on top of this block, `boxes` being its collision shape and `light`
/// what it gives off.
fn floor(block: &str, boxes: &[[f64; 6]], light: u8) -> bool {
    let path = block.rsplit_once(':').map_or(block, |(_, path)| path);
    let never = matches!(path, "bedrock" | "barrier" | "ice" | "frosted_ice" | "magma_block" | "scaffolding")
        || ["glass", "leaves", "trapdoor", "copper_grate"].iter().any(|kind| path.ends_with(kind));
    let level_top = boxes.iter().any(|b| b[0] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[5] >= 1.0 && b[4] == 1.0);
    level_top && !never && light < 14
}

/// One block as a mob sees it: its name, its collision boxes and the light it gives off.
pub struct Seen {
    pub block: String,
    pub boxes: Vec<[f64; 6]>,
    pub light: u8,
}

/// `SoulPulseEffect.canSpawnSoulAt` with the light left out: a zombie could spawn at a spot. `look(0)` is the spot, `look(1)`
/// the block above and `look(-1)` the one below.
pub fn stands(mut look: impl FnMut(i32) -> Seen) -> bool {
    let at = look(0);
    let meets = |b: &[f64; 6]| (0..3).all(|i| b[i] < FEET[i + 3] && b[i + 3] > FEET[i]);
    if !empty(&at.block, &at.boxes) || at.boxes.iter().any(meets) {
        return false;
    }
    let below = look(-1);
    if !floor(&below.block, &below.boxes, below.light) {
        return false;
    }
    let above = look(1);
    empty(&above.block, &above.boxes)
}

/// `HauntedBellPulser.hauntedBellCreatesPulse`: the warm-up before the first pulse, then (as the source
/// reads: `gameTime % RECHARGE_TICKS != 0`) a pulse on every game tick that is not a multiple of
/// `RECHARGE_TICKS`. Each pulse only adds the spots it hasn't shown, so the glue sends them as
/// often as it likes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulser {
    ticks: i32,
}

impl Default for Pulser {
    fn default() -> Self {
        Self { ticks: WARMUP_TICKS }
    }
}

impl Pulser {
    /// One tick of holding a haunted bell: whether it pulses now.
    pub fn tick(&mut self, game_time: i64) -> bool {
        let first = self.ticks == 1;
        self.ticks -= 1;
        if self.ticks > 0 {
            return false;
        }
        self.ticks = 0;
        first || game_time % RECHARGE_TICKS != 0
    }
}

/// `AbstractBellBlockEntity.RING_DURATION`: how many ticks a ring swings the bell.
pub const RING_DURATION: i64 = 74;

/// `BellRenderer.getSwingAngle`: the swing in radians `time` ticks into a ring.
pub fn swing_angle(time: f32) -> f32 {
    let t = time / 1.5;
    1.2 * (t / std::f32::consts::PI).sin() / (2.5 + t / 3.0)
}

/// How far into its ring a bell is (ticks, with the partial tick), or none when it rang
/// `RING_DURATION` or more ticks ago (or never).
pub fn ring_time(now: i64, rang_at: Option<i64>, partial: f32) -> Option<f32> {
    let ticks = now - rang_at?;
    (0..RING_DURATION).contains(&ticks).then(|| ticks as f32 + partial)
}

/// `BellRenderer.renderSafe`'s turn of the bell about +y, in degrees (counterclockwise from above):
/// `AngleHelper.horizontalAngle` of the facing (south 0, east 90, north 180, west 270), a quarter
/// more on a wall.
pub fn body_turn(facing: Dir, attachment: &str) -> f32 {
    let angle = match facing {
        Dir::East => 90.0,
        Dir::North => 180.0,
        Dir::West => 270.0,
        _ => 0.0,
    };
    if matches!(attachment, "single_wall" | "double_wall") { angle + 90.0 } else { angle }
}

/// The axis the bell swings about: `ringDirection.getCounterClockWise()` as a vector.
pub fn swing_axis(direction: Dir) -> [f32; 3] {
    let [x, y, z] = direction.clockwise_about(Axis::Y).opposite().normal();
    [x as f32, y as f32, z as f32]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bell_swings_for_74_ticks_about_the_counterclockwise_side_and_turns_with_its_facing() {
        assert_eq!(swing_angle(0.0), 0.0);
        assert!(swing_angle(7.0) > 0.0);
        assert_eq!(ring_time(110, Some(100), 0.5), Some(10.5));
        assert_eq!(ring_time(174, Some(100), 0.5), None);
        assert_eq!(ring_time(99, Some(100), 0.0), None);
        assert_eq!(ring_time(100, None, 0.0), None);
        // `Direction.NORTH.getCounterClockWise()` is west.
        assert_eq!(swing_axis(Dir::North), [-1.0, 0.0, 0.0]);
        assert_eq!(swing_axis(Dir::East), [0.0, 0.0, -1.0]);
        assert_eq!(body_turn(Dir::South, "floor"), 0.0);
        assert_eq!(body_turn(Dir::East, "ceiling"), 90.0);
        assert_eq!(body_turn(Dir::North, "single_wall"), 270.0);
    }

    #[test]
    fn a_haunted_bell_must_wait_for_its_recharge_a_peculiar_one_never_does() {
        assert!(can_ring(Bell::Haunted, None));
        assert!(!can_ring(Bell::Haunted, Some(64)));
        assert!(can_ring(Bell::Haunted, Some(65)));
        assert!(can_ring(Bell::Peculiar, Some(1)));
        assert_eq!(bell_of("create:haunted_bell"), Some(Bell::Haunted));
        assert_eq!(bell_of("minecraft:bell"), None);
        assert_eq!(ring_sound(Bell::Peculiar), ("peculiar_bell_use", 2.0, 0.94));
        assert_eq!(ring_sound(Bell::Haunted), ("haunted_bell_use", 4.0, 1.0));
    }

    #[test]
    fn a_bell_swings_along_its_axis_towards_the_one_who_hit_it() {
        // Floor and ceiling bells swing along the facing's axis, wall bells across it.
        assert_eq!(swing_direction("floor", Dir::North, None), Dir::North);
        assert_eq!(swing_direction("single_wall", Dir::North, None), Dir::East);
        assert_eq!(swing_direction("floor", Dir::North, Some([5.0, 3.0])), Dir::South);
        assert_eq!(swing_direction("floor", Dir::North, Some([5.0, -3.0])), Dir::North);
        assert_eq!(swing_direction("ceiling", Dir::East, Some([-2.0, 9.0])), Dir::West);
        assert_eq!(swing_direction("double_wall", Dir::East, Some([9.0, -2.0])), Dir::North);
    }

    #[test]
    fn the_escaping_soul_is_mostly_silent() {
        assert_eq!(soul_escape(0.0, 0.5, 0.0).0, 0.0);
        assert_eq!(soul_escape(1.0, 0.6, 1.0), (0.6, 1.0));
        let (spot, motion) = soul_particle([10, 64, -3], [0.5, 0.25, 0.0, 1.0]);
        assert_eq!(spot, [10.5, 64.5, -2.75]);
        assert!((motion[0] + 0.02).abs() < 1e-12 && motion[1] == 0.1 && (motion[2] - 0.02).abs() < 1e-12);
    }

    #[test]
    fn soul_fire_and_a_soul_campfire_haunt_a_bell() {
        assert!(haunts("minecraft:soul_fire") && haunts("minecraft:soul_campfire"));
        assert!(!haunts("minecraft:campfire") && !haunts("minecraft:fire"));
    }

    #[test]
    fn a_soul_stands_where_a_zombie_could_spawn() {
        const FULL: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let spot = |below: (&str, &[[f64; 6]]), at: (&str, &[[f64; 6]]), above: (&str, &[[f64; 6]])| {
            stands(|dy| {
                let (block, boxes) = [below, at, above][(dy + 1) as usize];
                Seen { block: format!("minecraft:{block}"), boxes: boxes.to_vec(), light: 0 }
            })
        };
        let (stone, air) = (("stone", &[FULL][..]), ("air", &[][..]));
        assert!(spot(stone, air, air));
        assert!(spot(stone, ("short_grass", &[]), air));
        assert!(!spot(air, air, air) && !spot(stone, stone, air) && !spot(stone, air, stone));
        assert!(!spot(stone, ("white_carpet", &[[0.0, 0.0, 0.0, 1.0, 0.0625, 1.0]]), air));
        assert!(!spot(stone, ("water", &[]), air) && !spot(stone, ("powered_rail", &[]), air));
        assert!(!spot(("glass", &[FULL]), air, air));
        assert!(!spot(("oak_slab", &[[0.0, 0.0, 0.0, 1.0, 0.5, 1.0]]), air, air));
        assert!(spot(("oak_slab", &[[0.0, 0.5, 0.0, 1.0, 1.0, 1.0]]), air, air));
        let lamp = |dy| Seen { block: "minecraft:sea_lantern".into(), boxes: if dy < 0 { vec![FULL] } else { vec![] }, light: 15 };
        assert!(!stands(lamp));
    }

    #[test]
    fn a_bell_that_turns_throws_up_soul_flames() {
        assert_eq!((conversion_flames(0.0), conversion_flames(0.999)), (15, 24));
        let up = conversion_motion([0.0, 0.3, 1.0]);
        assert!((up[1] - 0.2).abs() < 1.0e-9 && up[0].abs() < 1.0e-9);
    }

    #[test]
    fn the_pulse_waits_ten_ticks_then_goes_on_the_ticks_that_are_not_multiples_of_eight() {
        let mut p = Pulser::default();
        let mut pulses = Vec::new();
        for t in 1..=40i64 {
            if p.tick(t) {
                pulses.push(t);
            }
        }
        // Nothing for the warm-up: the first pulse is the tenth tick, the first with no ticks left.
        assert_eq!(pulses[0], 10);
        // First pulse is the tick the warm-up ends; every later pulse is a tick that is not a multiple of 8.
        assert!(pulses.iter().skip(1).all(|t| t % 8 != 0), "{pulses:?}");
        assert!(!pulses.contains(&16) && !pulses.contains(&24) && pulses.contains(&17));
    }
}
