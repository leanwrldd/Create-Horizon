//! The effects Create draws with particle types of its own (`AllParticleTypes`): the air a Chute and a Backtank move
//! (`AirParticle`), the rings that show a block's turn to a player with goggles (`RotationIndicatorParticle`,
//! `KineticEffectHandler`), the steam out of an engine and a whistle (`SteamJetParticle`) and the waves of the stock
//! blocks (`WiFiParticle`). The Encased Fan's air is `fan_particles`. Ported from Create 6.0.10 (MIT). No game types.
//!
//! Horizon moves a mod's particle by a function that is given the particle and four numbers of its own. The first two kinds
//! are such particles: [`Mote`] is what the function sees. The last two are not billboards (a cross of quads along the
//! jet, a quad that stays upright), so the glue draws them as models of [`Jet`] and [`Wave`].
//!
//! Known differences from Create: a jet and a wave take the light of the block they are in, not of each corner.

use crate::rules::collider::rotate;
use crate::rules::goggles_kinetic::SpeedLevel;
use crate::rules::held_item;
use crate::rules::ponder_particles::Rng;
use crate::rules::sandpaper_hand::Op;
use crate::rules::steam_engine::{horizontal_angle, vertical_angle};
use crate::{Axis, Dir, Kind, Pos, belt};

/// The particle types' names (`assets/create/particles/<path>.json`, `tools/content/fx.py`).
pub const AIR: &str = "create:air";
pub const INDICATOR: &str = "create:rotation_indicator";

/// The pictures in each of the sets above, and in `air_flow`'s.
pub const PICTURES: i32 = 8;

/// A particle as the game hands it over each tick (`mod_api::ModParticle`): `kept` are the four numbers that stay with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mote {
    pub at: [f64; 3],
    pub motion: [f64; 3],
    /// 1 on the first tick.
    pub age: i32,
    pub lifetime: i32,
    pub size: f32,
    pub rgba: [f32; 4],
    pub frame: u32,
    pub gone: bool,
    pub kept: [f64; 4],
}

/// `SpriteSet.get(age, lifetime)`: the picture at `age`.
pub fn picture(age: i32, lifetime: i32, pictures: i32) -> u32 {
    (age.clamp(0, lifetime.max(1)) * (pictures - 1) / lifetime.max(1)) as u32
}

/// `VecHelper.offsetRandomly(ZERO, random, radius)`, its rolls from `roll` (`nextFloat`).
pub fn scatter(radius: f64, roll: &mut dyn FnMut() -> f32) -> [f64; 3] {
    std::array::from_fn(|_| f64::from(roll() - 0.5) * 2.0 * radius)
}

pub fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + b[i])
}

pub fn scale(v: [f64; 3], by: f64) -> [f64; 3] {
    v.map(|c| c * by)
}

pub fn unit(v: [f64; 3]) -> [f64; 3] {
    let length = length(v);
    if length < 1e-4 { [0.0; 3] } else { scale(v, 1.0 / length) }
}

fn length(v: [f64; 3]) -> f64 {
    v.iter().map(|c| c * c).sum::<f64>().sqrt()
}

/// `TextureSheetParticle.quadSize` (`0.1F * (random * 0.5F + 0.5F) * 2.0F`) times `SimpleAnimatedParticle`s' `0.75F`.
pub fn quad_size(roll: f64) -> f32 {
    (0.1 * (roll * 0.5 + 0.5) * 2.0 * 0.75) as f32
}

// --- air (`AirParticle`) ------------------------------------------------------------------------------------------------

/// One particle to add: where, its way (the particle flies to `at + way`) and the numbers it starts with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drift {
    pub at: [f64; 3],
    pub way: [f64; 3],
    pub data: [f32; 4],
}

/// `new AirParticleData(drag, speed)` at `at`, flying `way`; `seed` is the particle's own dice (0 to 1).
pub fn drift(at: [f64; 3], way: [f64; 3], drag: f32, speed: f32, seed: f32) -> Drift {
    Drift { at, way, data: [drag, speed, seed, 0.0] }
}

/// `AirParticle`'s constructor (at `age` 1) and `tick`: a twirl about the line to its target, sped up or slowed by the drag.
pub fn drift_tick(m: &mut Mote) {
    if m.age <= 1 {
        let [drag, speed, seed, _] = m.kept;
        let way = length(m.motion);
        // `Math.min((int) (length / data.speed), 60)`; a particle that goes nowhere is removed.
        m.lifetime = ((way / speed.max(1e-6)) as i32).min(60);
        if way == 0.0 || m.lifetime < 1 {
            m.gone = true;
            return;
        }
        // The drags in use are quarters: with the dice as the rest, all of it fits in one number.
        m.kept = [m.at[0], m.at[1], m.at[2], (drag * 4.0).round() + seed.clamp(0.0, 0.999_999)];
        m.size = quad_size(Rng::seeded(&[seed.to_bits(), 3]).float());
        m.rgba = [1.0, 1.0, 1.0, 0.25];
    }
    let (drag, seed) = (m.kept[3].floor() / 4.0, m.kept[3].fract());
    let mut dice = Rng::seeded(&[(seed * 1e6) as u64]);
    let (radius, turn, about_x) = (dice.float() / 6.0, dice.float() * 360.0, dice.float() < 0.5);
    let progress = (f64::from(m.age) / f64::from(m.lifetime)).powf(drag);
    let angle = (progress * 2.0 * 360.0 + turn) % 360.0;
    let twirl = rotate([0.0, radius, 0.0], angle, Some(if about_x { Axis::X } else { Axis::Z }));
    m.at = std::array::from_fn(|i| m.kept[i] + m.motion[i] * progress + twirl[i]);
    m.frame = picture(m.age, m.lifetime, PICTURES);
}

/// What a chute's client knows of its air (`ChuteBlockEntity.spawnParticles`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChuteAir {
    /// `getItemMotion`.
    pub motion: f32,
    /// A fan pushes or pulls on it (`push != 0 || pull != 0`).
    pub blown: bool,
    pub open: bool,
    /// `getChuteFacing(state) == DOWN`.
    pub straight: bool,
    /// `isTransparentChute`: it has a window.
    pub window: bool,
    /// No collision in the block above and in the one below.
    pub free_above: bool,
    pub free_below: bool,
    /// `canActivate`.
    pub active: bool,
    /// `bottomPullDistance`.
    pub pulls_from: f32,
}

/// `ChuteBlockEntity.spawnParticles` and `spawnAirFlow` for the chute at `pos`.
pub fn chute_air(pos: Pos, chute: &ChuteAir, roll: &mut dyn FnMut() -> f32) -> Vec<Drift> {
    if chute.motion == 0.0 || !chute.blown {
        return Vec::new();
    }
    let (up, speed) = (chute.motion > 0.0, chute.motion.abs());
    let mut streams: Vec<(f32, f32, f32)> = Vec::new();
    if up && chute.open && chute.free_above {
        streams.push((1.0, 2.0, 0.5));
    }
    if chute.straight {
        if chute.window {
            streams.push(if up { (0.0, 1.0, 1.0) } else { (1.0, 0.0, 1.0) });
        }
        if !up && chute.free_below {
            streams.push((0.0, -1.0, 0.5));
        }
        if up && chute.active && chute.pulls_from > 0.0 {
            streams.extend([(-chute.pulls_from, 0.0, 2.0); 2]);
        }
    }
    let mut out = Vec::new();
    for (from, to, drag) in streams {
        let (x, z) = (roll() * 0.5 + 0.25, roll() * 0.5 + 0.25);
        if roll() < 2.0 * speed {
            let at = add(pos.map(f64::from), [x, from, z].map(f64::from));
            out.push(drift(at, [0.0, f64::from(to - from), 0.0], drag, speed, roll()));
        }
    }
    out
}

/// `BacktankBlockEntity.tick` on the client: air from around a tank that is filling into its middle.
pub fn tank_air(centre: [f64; 3], roll: &mut dyn FnMut() -> f32) -> Drift {
    let away = scatter(0.65, roll);
    drift(add(centre, away), scale(away, -1.0), 1.0, 0.05, roll())
}

/// `SuperGlueItem.spawnParticles` with a full block: the sparks of glue (where, motion) round the face `side` of the block `at`.
pub fn glue_sparks(at: Pos, side: Dir, roll: &mut dyn FnMut() -> f32) -> Vec<([f64; 3], [f64; 3])> {
    let normal = side.normal().map(f64::from);
    let face = add(at.map(|v| f64::from(v) + 0.5), scale(normal, 0.5));
    // `VecHelper.axisAlingedPlaneOf`.
    let plane = normal.map(|n| 1.0 - n.abs());
    (0..40)
        .map(|_| {
            let way = rotate(plane, 360.0 * f64::from(roll()), Some(side.axis()));
            (add(face, way.map(|c| c.clamp(-0.5, 0.5))), scale(unit(way), 1.0 / 16.0))
        })
        .collect()
}

/// `PotatoCannonRenderHandler.beforeShoot` at the muzzle `at`, looking along `look`: how the two crumbs of the shot fly, and
/// the two puffs of air.
pub fn muzzle(at: [f64; 3], look: [f64; 3], roll: &mut dyn FnMut() -> f32) -> [([f64; 3], Drift); 2] {
    std::array::from_fn(|_| {
        let crumb = add(scale(look, 0.1), scatter(0.025, roll));
        let way = add(scale(look, 2.0), scatter(0.5, roll));
        (crumb, drift(at, way, 1.0, 0.25, roll()))
    })
}

/// `BacktankBlockEntity.playFilledEffect`: the ring of spit (where, motion) around a tank that got full.
pub fn tank_full(centre: [f64; 3]) -> Vec<([f64; 3], [f64; 3])> {
    (0..360)
        .step_by(10)
        .map(|degrees| {
            let motion = rotate([0.25, 0.1, 0.0], f64::from(degrees), Some(Axis::Y));
            (add(centre, scale(unit(motion), 0.25)), motion)
        })
        .collect()
}

/// `NozzleBlockEntity.tick`'s puff: where and how it moves, one tick in up to ten. `limit` is `fanPushDistance`.
pub fn nozzle_puff(centre: [f64; 3], range: f32, pushing: bool, limit: i32, roll: &mut dyn FnMut() -> f32) -> Option<([f64; 3], [f64; 3])> {
    let one_in = (limit - range as i32).clamp(1, 10);
    if range == 0.0 || (roll() * one_in as f32) as i32 != 0 {
        return None;
    }
    let away = scatter(if pushing { 1.0 } else { f64::from(range) / 2.0 }, roll);
    let speed = (range * if pushing { 0.025 } else { 1.0 }).clamp(0.0, 0.5) * if pushing { -1.0 } else { 1.0 };
    Some((add(centre, away), scale(unit(scale(away, -1.0)), f64::from(speed))))
}

// --- the rings of a turning block (`RotationIndicatorParticle`) ------------------------------------------------------------

/// How many particles one block shows (`sendParticles(.., 20, 0, 0, 0, 1)`).
pub const RINGS: i32 = 20;
/// `effects.queueRotationIndicators`' wait, and `triggerOverStressedEffect`'s.
pub const WAIT: i32 = 2;

/// `KineticBlock.getParticleInitialRadius` and `getParticleTargetRadius` of a block.
pub fn radii(block: &str) -> (f32, f32) {
    match block.strip_prefix("create:").unwrap_or(block) {
        "shaft" | "powered_shaft" => (0.125, 0.35),
        "gantry_shaft" => (0.25, 0.35),
        "large_cogwheel" | "crushing_wheel" | "water_wheel" => (1.0, 1.125),
        "flywheel" => (1.75, 2.0),
        "large_water_wheel" => (2.25, 2.5),
        "mechanical_crafter" | "mechanical_mixer" | "display_board" => (0.75, 0.85),
        // `KineticBlock`'s own, and a small cogwheel's.
        _ => (0.75, 0.65),
    }
}

/// `KineticBlock.getRotationAxis` of what the block is to its network.
pub fn ring_axis(kind: Kind) -> Option<Axis> {
    match kind {
        Kind::Gearbox(axis) => Some(axis),
        Kind::Belt(facing, _, slope) => Some(belt::rotation_axis_of(facing, slope)),
        _ => match kind.cog() {
            Some((axis, _)) => Some(axis),
            None => Dir::ALL.into_iter().find(|face| kind.has_shaft(*face)).map(Dir::axis),
        },
    }
}

/// `SpeedLevel.getColor` and `getParticleSpeed`.
fn ring_look(level: i32) -> (u32, f64) {
    match level {
        1 => (0x22_FF22, 10.0),
        2 => (0x00_84FF, 20.0),
        _ => (0xFF_55FF, 30.0),
    }
}

/// The numbers a block at `rpm` starts its rings with, or none when it stands still. `now` is the game time.
pub fn ring_data(rpm: f32, axis: Axis, radii: (f32, f32), now: i64) -> Option<[f32; 4]> {
    let level = match SpeedLevel::of(rpm) {
        SpeedLevel::None => return None,
        SpeedLevel::Slow => 1,
        SpeedLevel::Medium => 2,
        SpeedLevel::Fast => 3,
    };
    let code = (axis.index() as i32 * 4 + level) * if rpm < 0.0 { -1 } else { 1 };
    Some([code as f32, radii.0, radii.1, now.rem_euclid(360) as f32])
}

/// `RotationIndicatorParticle`'s constructor (at `age` 1), `tick` and `move`. Only a player with goggles sees them. Its
/// first motion is the particle's dice, each -1 to 1 (`velocity_jitter`).
pub fn ring_tick(m: &mut Mote, goggles: bool) {
    if m.age <= 1 {
        if !goggles {
            m.gone = true;
            return;
        }
        let [code, radius, target, start] = m.kept;
        let dice = m.motion.map(|d| ((d + 1.0) / 2.0).clamp(0.0, 0.999_999));
        // `lifeSpan + random.nextInt(32)`.
        m.lifetime = 10 + (dice[0] * 32.0) as i32;
        m.size = quad_size(dice[1]);
        m.kept = [m.at[0], m.at[1], m.at[2], code];
        m.motion = [radius, target, start];
        let (colour, _) = ring_look((code.abs() as i32) % 4);
        let colour = crate::rules::fan_particles::rgb(crate::rules::fan_particles::mix_colours(colour, 0xFF_FFFF, 0.5));
        m.rgba = [colour[0], colour[1], colour[2], 1.0];
    }
    let [radius, target, start] = m.motion;
    let code = m.kept[3];
    let (colour, speed) = ring_look((code.abs() as i32) % 4);
    let speed = speed * code.signum();
    let axis = Axis::ALL[((code.abs() as i32) / 4).clamp(0, 2) as usize];
    let (age, lifetime) = (f64::from(m.age), f64::from(m.lifetime));
    let mut angle = ((start + age) * speed) % 360.0 - speed / 2.0 * age * (age / lifetime);
    if speed < 0.0 && axis == Axis::Y {
        angle += 180.0;
    }
    let arm = if axis == Axis::Y { [radius, 0.0, 0.0] } else { [0.0, radius, 0.0] };
    let arm = rotate(arm, angle, Some(axis));
    m.at = std::array::from_fn(|i| m.kept[i] + arm[i]);
    m.motion[0] = radius + (target - radius) * f64::from(0.1_f32);
    m.frame = picture(m.age, m.lifetime, PICTURES);
    // `SimpleAnimatedParticle.tick`: from half its life on it fades, and takes the full colour.
    if m.age > m.lifetime / 2 {
        m.rgba[3] = 1.0 - (m.age - m.lifetime / 2) as f32 / m.lifetime as f32;
        let to = crate::rules::fan_particles::rgb(colour);
        for i in 0..3 {
            m.rgba[i] += (to[i] - m.rgba[i]) * 0.2;
        }
    }
}

/// `GeneratingKineticBlockEntity.updateGeneratedRotation`: a source shows its rings when what it makes changes level.
pub fn shows_rings(before: f32, now: f32) -> bool {
    now != 0.0 && SpeedLevel::of(before) != SpeedLevel::of(now)
}

/// `KineticEffectHandler.tick`'s puffs when a block's network gets overstressed or recovers: how many, and how fast at most.
pub fn stress_puffs(overstressed: bool) -> (i32, f64) {
    if overstressed { (5, 0.2) } else { (2, 0.075) }
}

// --- steam (`SteamJetParticle`) ----------------------------------------------------------------------------------------------

/// The pictures of a jet (`particles/steam_jet.json`).
pub const JET_PICTURES: i32 = 23;
const JET_LIFE: i32 = 21;

/// A puff of steam: from `at` along `way`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jet {
    pub at: [f64; 3],
    way: [f64; 3],
    roll: f32,
    age: i32,
}

impl Jet {
    /// `roll` is 0 to 1.
    pub fn new(at: [f64; 3], way: [f64; 3], roll: f32) -> Self {
        Self { at, way, roll, age: 0 }
    }

    /// `Particle.tick`; false once it is over.
    pub fn tick(&mut self) -> bool {
        self.age += 1;
        self.age <= JET_LIFE
    }

    pub fn model(&self) -> String {
        jet_model(picture(self.age, JET_LIFE, JET_PICTURES))
    }

    /// `SteamJetParticle.render`: the cross of quads (a block wide, standing on the middle of its block) turned to point
    /// along the jet, `quadSize` .375.
    pub fn pose(&self) -> [f32; 12] {
        let [x, y, z] = self.way.map(|c| c as f32);
        let yaw = x.atan2(z).to_degrees() - 180.0;
        let pitch = y.atan2((x * x + z * z).sqrt()).to_degrees() - 90.0;
        held_item::matrix(&[
            Op::Rotate([0.0, 1.0, 0.0], yaw),
            Op::Rotate([1.0, 0.0, 0.0], pitch),
            Op::Rotate([0.0, 1.0, 0.0], self.roll * 360.0),
            Op::Scale([0.75; 3]),
        ])
    }
}

pub fn jet_model(picture: u32) -> String {
    format!("create:block/fx/steam_jet_{picture}")
}

/// `SteamEngineBlockEntity.spawnParticles`: the angle it keeps for the next tick, and whether the piston came to the end of
/// its stroke since `before`. `target` is `getTargetAngle` in degrees.
pub fn stroke(before: f32, target: f32) -> (f32, bool) {
    let angle = (target + if target < 0.0 { -180.0 + 75.0 } else { 360.0 - 75.0 }) % 360.0;
    let puffs = if angle >= 0.0 { before > 180.0 && angle < 180.0 } else { before < -180.0 && angle > -180.0 };
    (angle, puffs)
}

/// The engine's puff, `facing` away from its tank: out of a random side of its cylinder.
pub fn engine_jet(centre: [f64; 3], facing: Dir, roll: &mut dyn FnMut() -> f32) -> Jet {
    let [x, y, _] = scatter(1.0, roll);
    let side = scale(unit([x, y, 0.0]), 0.5);
    let out = rotate([side[0], side[1], 1.0], f64::from(vertical_angle(facing)), Some(Axis::X));
    let out = rotate(out, f64::from(horizontal_angle(facing)), Some(Axis::Y));
    let way = add(out, scale(facing.normal().map(f64::from), -0.75));
    Jet::new(add(centre, scale(out, 0.5)), way, roll())
}

/// `WhistleBlockEntity.tickAudio`'s steam out of the mouth, every eighth tick of the game and when the whistle starts.
/// `size` is the ordinal of its `WhistleSize`.
pub fn whistle_jet(centre: [f64; 3], facing: Dir, size: i32, roll: f32) -> Jet {
    let angle = f64::from(180.0 + horizontal_angle(facing));
    let mouth = rotate([0.0, -0.4, f64::from(size) / 16.0], angle, Some(Axis::Y));
    let out = rotate([0.0, 1.0, 0.75], angle, Some(Axis::Y));
    let way = add(out, scale(facing.normal().map(f64::from), -0.75));
    Jet::new(add(centre, add(scale(out, 0.45), mouth)), way, roll)
}

// --- the waves of the stock blocks (`WiFiParticle`) -------------------------------------------------------------------------------

pub const WAVE_PICTURES: i32 = 16;
const WAVE_LIFE: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub at: [f64; 3],
    down: bool,
    age: i32,
}

impl Wave {
    /// `new WiFiParticle.Data()` at `at`: a block over it, or under it when `down`.
    pub fn new(at: [f64; 3], down: bool) -> Self {
        Self { at: add(at, [0.0, if down { -1.0 } else { 1.0 }, 0.0]), down, age: 0 }
    }

    pub fn tick(&mut self) -> bool {
        self.age += 1;
        self.age <= WAVE_LIFE
    }

    pub fn model(&self) -> String {
        wave_model(picture(self.age, WAVE_LIFE, WAVE_PICTURES))
    }

    /// `getCustomRotation`: upright, turned to the camera, on its head when it goes down.
    pub fn pose(&self, camera_yaw: f32) -> [f32; 12] {
        held_item::matrix(&[
            Op::Rotate([0.0, 1.0, 0.0], -camera_yaw),
            Op::Rotate([0.0, 0.0, 1.0], if self.down { 180.0 } else { 0.0 }),
        ])
    }
}

pub fn wave_model(picture: u32) -> String {
    format!("create:block/fx/wifi_{picture}")
}

/// `PackagerLinkBlockEntity.getBulbOffset`: how far the bulb's model moves from the corner it is made at.
pub fn bulb_offset(face: &str, facing: Dir) -> [f32; 3] {
    let (at, angle) = match face {
        "wall" => ([11.0, 6.0, 5.0], 0.0),
        "ceiling" => ([5.0, 6.0, 11.0], -horizontal_angle(facing)),
        _ => ([5.0, 6.0, 11.0], horizontal_angle(facing)),
    };
    // `VecHelper.rotateCentered`.
    let turned = rotate(at.map(|v| v / 16.0 - 0.5), f64::from(angle), Some(Axis::Y));
    turned.map(|v| (v + 0.5) as f32)
}

/// `PackagerLinkBlockEntity.playEffect`: where a Stock Link's wave starts, and whether it goes down. `face` is its
/// `AttachFace`, `facing` its `FACING`.
pub fn link_wave(centre: [f64; 3], face: &str, facing: Dir) -> ([f64; 3], bool) {
    let sign = if face == "floor" { 1.0 } else { -1.0 };
    let up = if face == "wall" { 0.25 } else { 0.0 };
    (add(add(centre, [0.0, up, 0.0]), scale(facing.normal().map(f64::from), sign * 0.125)), face == "ceiling")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rolls(values: &[f32]) -> impl FnMut() -> f32 + '_ {
        let mut i = 0;
        move || {
            i += 1;
            values[(i - 1) % values.len()]
        }
    }

    #[test]
    fn glue_sparks_lie_on_the_face_and_fly_along_it() {
        let sparks = glue_sparks([2, 3, 4], Dir::Up, &mut rolls(&[0.0, 0.1, 0.35, 0.8]));
        assert_eq!(sparks.len(), 40);
        for (at, motion) in &sparks {
            assert!((at[1] - 4.0).abs() < 1e-9 && motion[1].abs() < 1e-9);
            assert!((2.0..=3.0).contains(&at[0]) && (4.0..=5.0).contains(&at[2]));
            assert!((motion.iter().map(|c| c * c).sum::<f64>().sqrt() - 1.0 / 16.0).abs() < 1e-9);
        }
        // No turn: the corner of the face.
        assert_eq!(sparks[0].0, [3.0, 4.0, 5.0]);
        let west = glue_sparks([0, 0, 0], Dir::West, &mut rolls(&[0.3]));
        assert!(west.iter().all(|(at, _)| at[0].abs() < 1e-9));
    }

    #[test]
    fn a_shot_throws_crumbs_and_air_ahead() {
        let out = muzzle([1.0, 2.0, 3.0], [0.0, 0.0, 1.0], &mut rolls(&[0.5]));
        for (crumb, air) in out {
            assert_eq!(crumb, [0.0, 0.0, 0.1]);
            assert_eq!((air.at, air.way), ([1.0, 2.0, 3.0], [0.0, 0.0, 2.0]));
            assert_eq!(air.data[..2], [1.0, 0.25]);
        }
    }

    fn mote(at: [f64; 3], motion: [f64; 3], data: [f32; 4]) -> Mote {
        Mote { at, motion, age: 0, lifetime: 60, size: 0.1, rgba: [1.0; 4], frame: 0, gone: false, kept: data.map(f64::from) }
    }

    fn near(a: [f64; 3], b: [f64; 3]) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-3), "{a:?} is not {b:?}");
    }

    /// Runs a particle to its end, as the engine does; its places by tick.
    fn run(mut m: Mote, tick: impl Fn(&mut Mote)) -> Vec<Mote> {
        let mut seen = Vec::new();
        while m.age < m.lifetime {
            m.age += 1;
            tick(&mut m);
            if m.gone {
                break;
            }
            seen.push(m);
        }
        seen
    }

    #[test]
    fn air_flies_to_its_target_in_its_own_time() {
        let d = drift([1.0, 2.0, 3.0], [0.0, 1.0, 0.0], 0.5, 0.05, 0.3);
        let seen = run(mote(d.at, d.way, d.data), drift_tick);
        // `(int) (1 / .05f)`: the float is a hair over a twentieth.
        assert_eq!(seen.len(), 19, "a block at a twentieth of a block a tick");
        let last = seen.last().unwrap();
        assert!((last.at[1] - 3.0).abs() <= 1.0 / 6.0 + 1e-6 && last.frame == 7);
        // A drag under 1 starts fast: past half way after a quarter of the time or so.
        assert!(seen[5].at[1] > 2.3);
        assert!(seen.iter().all(|m| m.rgba[3] == 0.25 && m.size >= 0.075 && m.size <= 0.15));
        // The twirl stays within a sixth of a block of the line.
        assert!(seen.iter().all(|m| (m.at[0] - 1.0).hypot(m.at[2] - 3.0) <= 1.0 / 6.0 + 1e-6));
    }

    #[test]
    fn air_that_goes_nowhere_is_gone_at_once_and_slow_air_lives_sixty_ticks() {
        assert!(run(mote([0.0; 3], [0.0; 3], [1.0, 0.05, 0.5, 0.0]), drift_tick).is_empty());
        assert_eq!(run(mote([0.0; 3], [0.0, 1.0, 0.0], [1.0, 0.001, 0.5, 0.0]), drift_tick).len(), 60);
    }

    #[test]
    fn a_chute_blows_out_of_its_ends_and_past_its_window() {
        let up = ChuteAir { motion: 0.5, blown: true, open: true, straight: true, window: true, free_above: true, active: true, ..ChuteAir::default() };
        let roll = &mut rolls(&[0.5]);
        let ways = |c: &ChuteAir, roll: &mut dyn FnMut() -> f32| -> Vec<(f64, f64, f32)> {
            chute_air([0, 10, 0], c, roll).iter().map(|d| (d.at[1] - 10.0, d.way[1], d.data[0])).collect()
        };
        assert_eq!(ways(&up, roll), [(1.0, 1.0, 0.5), (0.0, 1.0, 1.0)]);
        // It draws items from three blocks below: two streams more.
        assert_eq!(ways(&ChuteAir { pulls_from: 3.0, ..up }, roll)[2..], [(-3.0, 3.0, 2.0), (-3.0, 3.0, 2.0)]);
        let down = ChuteAir { motion: -0.5, free_below: true, ..up };
        assert_eq!(ways(&down, roll), [(1.0, -1.0, 1.0), (0.0, -1.0, 0.5)]);
        // Leaning, it only blows out of its top; without a fan, or with a slow one and a bad roll, not at all.
        assert_eq!(ways(&ChuteAir { straight: false, ..up }, roll).len(), 1);
        assert!(ways(&ChuteAir { blown: false, ..up }, roll).is_empty());
        assert!(ways(&ChuteAir { motion: 0.1, ..up }, roll).is_empty());
    }

    #[test]
    fn a_filling_tank_draws_air_in_and_a_full_one_spits_a_ring() {
        let d = tank_air([0.5; 3], &mut rolls(&[1.0, 0.5, 0.5, 0.2]));
        near(d.at, [1.15, 0.5, 0.5]);
        near(add(d.at, d.way), [0.5; 3]);
        let ring = tank_full([0.0; 3]);
        assert_eq!(ring.len(), 36);
        near(ring[0].1, [0.25, 0.1, 0.0]);
        assert!((length(ring[9].0) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn a_nozzle_puffs_out_when_it_pushes_and_in_when_it_pulls() {
        let centre = [0.0; 3];
        let (at, way) = nozzle_puff(centre, 20.0, true, 20, &mut rolls(&[0.0, 1.0, 0.5, 0.5])).unwrap();
        near(at, [1.0, 0.0, 0.0]);
        near(way, [0.5, 0.0, 0.0]);
        let (at, way) = nozzle_puff(centre, 20.0, false, 20, &mut rolls(&[0.0, 1.0, 0.5, 0.5])).unwrap();
        near(at, [10.0, 0.0, 0.0]);
        near(way, [-0.5, 0.0, 0.0]);
        assert_eq!(nozzle_puff(centre, 5.0, true, 20, &mut rolls(&[0.5])), None);
        assert_eq!(nozzle_puff(centre, 0.0, true, 20, &mut rolls(&[0.0])), None);
    }

    #[test]
    fn rings_turn_about_the_axis_and_grow() {
        let data = ring_data(64.0, Axis::X, (0.125, 0.35), 720).unwrap();
        assert_eq!(data, [3.0, 0.125, 0.35, 0.0].map(|v| if v == 3.0 { 2.0 } else { v }));
        let seen = run(mote([5.0; 3], [1.0, 0.0, 0.0], data), |m| ring_tick(m, true));
        assert_eq!(seen.len(), 41, "ten ticks and up to 31 more");
        assert!(seen.iter().all(|m| (m.at[0] - 5.0).abs() < 1e-9), "in the plane across the axis");
        let radius = |m: &Mote| (m.at[1] - 5.0).hypot(m.at[2] - 5.0);
        assert!((radius(&seen[0]) - 0.125).abs() < 1e-3 && radius(&seen[40]) > 0.34);
        // 20 degrees a tick to begin with.
        assert!((seen[0].at[1] - 5.0) > 0.0 && (seen[0].at[2] - 5.0) > 0.0);
        assert_eq!(seen[0].rgba, [127.0 / 255.0, 193.0 / 255.0, 1.0, 1.0]);
        assert!(seen[40].rgba[3] < 0.55 && seen[40].rgba[0] < 0.01);
    }

    #[test]
    fn rings_need_goggles_and_a_turning_block() {
        let data = ring_data(-8.0, Axis::Y, radii("create:cogwheel"), 0).unwrap();
        assert_eq!(data[0], -5.0);
        assert!(run(mote([0.0; 3], [0.0; 3], data), |m| ring_tick(m, false)).is_empty());
        assert_eq!(run(mote([0.0; 3], [-1.0, 0.0, 0.0], data), |m| ring_tick(m, true)).len(), 10);
        assert_eq!(ring_data(0.0, Axis::Y, (1.0, 1.0), 0), None);
        assert_eq!(radii("create:flywheel"), (1.75, 2.0));
        assert_eq!(ring_axis(Kind::Gearbox(Axis::Y)), Some(Axis::Y));
        assert_eq!(ring_axis(Kind::Motor(Dir::West)), Some(Axis::X));
        assert_eq!(ring_axis(Kind::shafts(&[Dir::Up])), Some(Axis::Y));
        assert_eq!(ring_axis(Kind::LargeCogwheel(Axis::Z)), Some(Axis::Z));
    }

    #[test]
    fn a_source_shows_its_rings_when_its_level_changes() {
        assert!(shows_rings(0.0, 16.0) && shows_rings(16.0, 256.0) && shows_rings(256.0, -16.0));
        assert!(!shows_rings(16.0, 20.0) && !shows_rings(16.0, 0.0) && !shows_rings(16.0, -16.0));
        assert!(stress_puffs(true).0 > stress_puffs(false).0);
    }

    #[test]
    fn a_piston_puffs_once_a_turn_either_way() {
        for step in [9.0_f32, -9.0] {
            let (mut before, mut puffs) = (0.0, 0);
            for tick in 0..400 {
                let (angle, puff) = stroke(before, (tick as f32 * step) % 360.0);
                before = angle;
                puffs += i32::from(puff);
            }
            assert!((9..=10).contains(&puffs), "{puffs} puffs in ten turns of {step}");
        }
    }

    #[test]
    fn steam_leaves_an_engine_sideways_and_a_whistle_upwards() {
        for facing in Dir::ALL {
            let jet = engine_jet([0.0; 3], facing, &mut rolls(&[1.0, 0.5, 0.5, 0.0]));
            let n = facing.normal().map(f64::from);
            let along = (0..3).map(|i| jet.way[i] * n[i]).sum::<f64>();
            assert!((along - 0.25).abs() < 1e-3, "{facing:?}: a quarter outwards, {:?}", jet.way);
            assert!((length(jet.way) - (0.25_f64 + 0.0625).sqrt()).abs() < 1e-3);
        }
        let jet = whistle_jet([0.0; 3], Dir::North, 1, 0.0);
        near(jet.way, [0.0, 1.0, 0.75 + 0.75]);
    }

    #[test]
    fn a_jet_points_its_model_along_its_way() {
        let along = |way: [f64; 3]| {
            let m = Jet::new([0.0; 3], way, 0.3).pose();
            // Where the model's up goes, a jet's length (.75) away.
            [m[1], m[5], m[9]].map(|v| f64::from(v) / 0.75)
        };
        near(along([0.0, 1.0, 0.0]), [0.0, 1.0, 0.0]);
        near(along([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
        near(along([0.0, 0.0, -2.0]), [0.0, 0.0, -1.0]);
        near(along([0.0, -1.0, 0.0]), [0.0, -1.0, 0.0]);
        let mut jet = Jet::new([0.0; 3], [0.0, 1.0, 0.0], 0.0);
        assert_eq!(jet.model(), "create:block/fx/steam_jet_0");
        assert_eq!((0..40).take_while(|_| jet.tick()).count(), 21);
        assert_eq!(jet.model(), "create:block/fx/steam_jet_22");
    }

    #[test]
    fn a_wave_stands_over_its_block_and_hangs_from_a_ceiling() {
        let mut wave = Wave::new([0.5; 3], false);
        assert_eq!(wave.at, [0.5, 1.5, 0.5]);
        assert_eq!((0..40).take_while(|_| wave.tick()).count(), 16);
        assert_eq!(wave.model(), "create:block/fx/wifi_15");
        assert_eq!(Wave::new([0.5; 3], true).at[1], -0.5);
        assert!(Wave::new([0.5; 3], true).pose(0.0)[5] < 0.0);
        assert_eq!(link_wave([0.0; 3], "floor", Dir::South), ([0.0, 0.0, 0.125], false));
        assert_eq!(bulb_offset("wall", Dir::West), [11.0 / 16.0, 6.0 / 16.0, 5.0 / 16.0]);
        let south = bulb_offset("floor", Dir::South);
        let north = bulb_offset("floor", Dir::North);
        assert!((south[0] + north[0] - 1.0).abs() < 1e-5 && (south[2] + north[2] - 1.0).abs() < 1e-5);
        assert_eq!(link_wave([0.0; 3], "wall", Dir::South), ([0.0, 0.25, -0.125], false));
        assert_eq!(link_wave([0.0; 3], "ceiling", Dir::East), ([-0.125, 0.0, 0.0], true));
    }
}
