//! The Encased Fan's particles: the air flow that drifts along the current and takes the colour of
//! what it passes through, and the sparks over an item being processed. Ported from Create 6.0.10's
//! `AirCurrent.tick`, `AirFlowParticle`, `AirFlowParticleData` and the `morphAirFlow` and
//! `spawnProcessingParticles` of `AllFanProcessingTypes` (MIT, the Creators of Create). No game types.
//!
//! The air is a particle type of the mod's own (`create:air_flow`), moved by [`flow_tick`] with what the client knows of the
//! fan's current. Create's particles add others as they fly (flames over lava); Horizon's can't, so the glue adds them.

use crate::Dir;
use super::fan::{Kind, Segment, kind_at_offset};

/// `CClient.fanParticleDensity`'s default: the chance of a flow particle each tick.
pub const SPAWN_CHANCE: f32 = 0.5;
/// The particle type's name.
pub const AIR_FLOW: &str = "create:air_flow";
/// `AirFlowParticle.lifetime`.
pub const LIFETIME: i32 = 40;
/// The colour of the air over no type (`setColor(0xEEEEEE)`).
pub const AIR_COLOUR: u32 = 0xEE_EEEE;
/// The air's alpha over no type (`setAlpha(.25f)`).
pub const AIR_ALPHA: f32 = 0.25;
/// How far a flow particle may leave the current's box (`bounds.inflate(.25f)`).
pub const INFLATE: f64 = 0.25;

/// What the glue draws with a vanilla particle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Particle {
    Flame,
    /// `new BlockParticleOption(BLOCK, Blocks.LAVA.defaultBlockState())`.
    LavaBlock,
    Bubble,
    BubblePop,
    Smoke,
    LargeSmoke,
    SoulFireFlame,
    Poof,
    Spit,
    /// `DustParticleOptions(colour, scale)`, the colour as `0xRRGGBB`.
    Dust(u32, f32),
}

/// One particle to send: where, and its motion in blocks per tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Emit {
    pub particle: Particle,
    pub at: [f64; 3],
    pub velocity: [f64; 3],
}

/// `Color.mixColors(a, b, weight)`: each channel from `a` towards `b`.
pub fn mix_colours(a: u32, b: u32, weight: f32) -> u32 {
    let channel = |shift: u32| {
        let (x, y) = (((a >> shift) & 255) as f32, ((b >> shift) & 255) as f32);
        ((x + (y - x) * weight) as u32).min(255) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// `Color.asVectorF`: the colour as 0..1 channels.
pub fn rgb(colour: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| ((colour >> shift) & 255) as f32 / 255.0)
}

/// What a type's `morphAirFlow` does to a flow particle: its colour, its alpha, and the extra
/// particles it throws, each with a share of the particle's own motion (`spawnExtraParticle`).
#[derive(Clone, Debug, PartialEq)]
pub struct Morph {
    pub colour: u32,
    pub alpha: f32,
    pub extras: Vec<(Particle, f32)>,
}

/// `FanProcessingType.morphAirFlow`, its rolls from `roll` (`nextFloat`) in Create's order.
pub fn morph_air_flow(kind: Kind, roll: &mut dyn FnMut() -> f32) -> Morph {
    // (the two colours mixed, alpha, [(extra, chance, speed share)])
    let (from, to, alpha, extras): (u32, u32, f32, [(Particle, f32, f32); 2]) = match kind {
        Kind::Blasting => (
            0xFF4400,
            0xFF8855,
            0.5,
            [(Particle::Flame, 1.0 / 32.0, 0.25), (Particle::LavaBlock, 1.0 / 16.0, 0.25)],
        ),
        Kind::Haunting => (
            0x0,
            0x126568,
            1.0,
            [(Particle::SoulFireFlame, 1.0 / 128.0, 0.125), (Particle::Smoke, 1.0 / 32.0, 0.125)],
        ),
        Kind::Smoking => (
            0x0,
            0x555555,
            1.0,
            [(Particle::Smoke, 1.0 / 32.0, 0.125), (Particle::LargeSmoke, 1.0 / 32.0, 0.125)],
        ),
        Kind::Splashing => (
            0x4499FF,
            0x2277FF,
            1.0,
            [(Particle::Bubble, 1.0 / 32.0, 0.125), (Particle::BubblePop, 1.0 / 32.0, 0.125)],
        ),
    };
    let colour = mix_colours(from, to, roll());
    let mut thrown = Vec::new();
    for (particle, chance, share) in extras {
        if roll() < chance {
            thrown.push((particle, share));
        }
    }
    Morph { colour, alpha, extras: thrown }
}

/// `FanProcessingType.spawnProcessingParticles` at `at`, for an item in the current (an item on a
/// belt or depot in Create): one in eight ticks, a few particles over the item.
pub fn processing_particles(kind: Kind, at: [f64; 3], roll: &mut dyn FnMut() -> f32) -> Vec<Emit> {
    // `level.random.nextInt(8) != 0`.
    if (roll() * 8.0) as i32 != 0 {
        return Vec::new();
    }
    let [x, y, z] = at;
    let up = |dy: f64| [0.0, dy, 0.0];
    match kind {
        Kind::Blasting => vec![Emit { particle: Particle::LargeSmoke, at: [x, y + 0.25, z], velocity: up(1.0 / 16.0) }],
        Kind::Smoking => vec![Emit { particle: Particle::Poof, at: [x, y + 0.25, z], velocity: up(1.0 / 16.0) }],
        Kind::Haunting => {
            // `offsetRandomly(ZERO, random, 1).multiply(1, .05, 1).normalize().scale(.15)`.
            let spread = [roll(), roll(), roll()].map(|r| f64::from((r - 0.5) * 2.0));
            let flat = [spread[0], spread[1] * f64::from(0.05_f32), spread[2]];
            let length = flat.iter().map(|v| v * v).sum::<f64>().sqrt();
            let offset = if length == 0.0 {
                [0.0; 3]
            } else {
                flat.map(|v| v / length * f64::from(0.15_f32))
            };
            let at = [x + offset[0], y + offset[1], z + offset[2]];
            let mut out = vec![Emit {
                particle: Particle::SoulFireFlame,
                at: [at[0], at[1] + f64::from(0.45_f32), at[2]],
                velocity: [0.0; 3],
            }];
            if (roll() * 2.0) as i32 == 0 {
                out.push(Emit {
                    particle: Particle::Smoke,
                    at: [at[0], at[1] + 0.25, at[2]],
                    velocity: [0.0; 3],
                });
            }
            out
        }
        Kind::Splashing => {
            let mut spot = |particle| Emit {
                particle,
                at: [
                    x + f64::from((roll() - 0.5) * 0.5),
                    y + 0.5,
                    z + f64::from((roll() - 0.5) * 0.5),
                ],
                velocity: up(1.0 / 8.0),
            };
            vec![spot(Particle::Dust(0x0055FF, 1.0)), spot(Particle::Spit)]
        }
    }
}

// --- the flow along the current -----------------------------------------------------------------

/// The air current a flow particle lives in (`AirCurrent`): its fan, which way it blows, how far,
/// its segments and the box entities must touch.
#[derive(Clone, Copy, Debug)]
pub struct Current<'a> {
    pub fan: [i32; 3],
    pub facing: Dir,
    pub pushing: bool,
    /// `AirCurrent.maxDistance`: the limited reach.
    pub reach: f32,
    pub segments: &'a [Segment],
    pub bounds: ([f64; 3], [f64; 3]),
}

impl Current<'_> {
    /// Where a flow particle starts (`AirCurrent.tick`): the face of the fan when pushing, the far
    /// end of the current when pulling, from the middle of the fan block.
    pub fn origin(&self) -> [f64; 3] {
        let offset = if self.pushing { 0.5 } else { f64::from(self.reach) + 0.5 };
        let n = self.facing.normal();
        let centre = self.fan.map(|v| f64::from(v) + 0.5);
        [0, 1, 2].map(|i| centre[i] + f64::from(n[i]) * offset)
    }

    /// `AirFlowParticle`'s distance from the fan's face (`|(pos - centre) * direction| - .5`).
    pub fn distance(&self, position: [f64; 3]) -> f64 {
        let axis = self.facing.axis().index();
        (position[axis] - (f64::from(self.fan[axis]) + 0.5)).abs() - 0.5
    }

    /// `bounds.inflate(.25f).contains(x, y, z)`.
    pub fn contains(&self, position: [f64; 3]) -> bool {
        (0..3).all(|i| {
            self.bounds.0[i] - INFLATE <= position[i] && position[i] < self.bounds.1[i] + INFLATE
        })
    }

    /// The particle's motion at `distance`, blocks per tick (`AirFlowParticle.tick`): the current's
    /// direction over eight, scaled by how much of the reach is left, halved.
    pub fn motion(&self, distance: f64) -> [f64; 3] {
        let n = self.facing.normal();
        let sign = if self.pushing { 1.0 } else { -1.0 };
        let scale = f64::from(self.reach) - (distance - 1.0);
        n.map(|v| f64::from(v) / 8.0 * sign * scale * 0.5)
    }
}

/// One tick of a flow particle.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The motion of this tick, blocks.
    pub motion: [f64; 3],
    pub colour: u32,
    pub alpha: f32,
    /// The picture, of [`PICTURES`](super::fx::PICTURES).
    pub picture: u32,
    /// What `morphAirFlow` throws where the particle is.
    pub extras: Vec<Emit>,
}

/// `AirCurrent.tick`'s chance of a flow particle, and where it is born.
pub fn born(current: &Current<'_>, roll: &mut dyn FnMut() -> f32) -> Option<[f64; 3]> {
    // `VecHelper.offsetRandomly(ZERO, random, .25f)`.
    (roll() < SPAWN_CHANCE).then(|| super::fx::add(current.origin(), super::fx::scatter(0.25, roll)))
}

/// `AirFlowParticle.tick` for a particle at `position` that moved by `motion` last tick; none when it left the current.
pub fn flow_tick(current: &Current<'_>, position: [f64; 3], motion: [f64; 3], roll: &mut dyn FnMut() -> f32) -> Option<Step> {
    if !current.contains(position) {
        return None;
    }
    let distance = current.distance(position);
    if distance > f64::from(current.reach) + 1.0 || distance < -0.25 {
        return None;
    }
    // `sprites.get(index, 8)`.
    let picture = |index: i32| (index * 7 / 8) as u32;
    let (colour, alpha, picture, extras) = match kind_at_offset(current.segments, current.reach, current.pushing, distance as f32) {
        None => {
            let index = (distance / f64::from(current.reach) * 8.0 + f64::from((roll() * 4.0) as i32)) as i32;
            (AIR_COLOUR, AIR_ALPHA, picture(index.clamp(0, 7)), Vec::new())
        }
        Some(kind) => {
            let morph = morph_air_flow(kind, roll);
            // `spawnExtraParticle` uses the particle's motion from before this tick's.
            let extras = morph.extras.into_iter().map(|(particle, share)| Emit {
                particle,
                at: position,
                velocity: motion.map(|v| v * f64::from(share)),
            });
            (morph.colour, morph.alpha, picture((roll() * 3.0) as i32), extras.collect())
        }
    };
    Some(Step { motion: current.motion(distance), colour, alpha, picture, extras })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::fan;

    fn rolls(values: &[f32]) -> impl FnMut() -> f32 + '_ {
        let mut i = 0;
        move || {
            let v = values[i % values.len()];
            i += 1;
            v
        }
    }

    /// A fan at x 0 blowing east for `reach` blocks.
    fn current(reach: f32, pushing: bool, segments: &[Segment]) -> Current<'_> {
        Current {
            fan: [0, 64, 0],
            facing: Dir::East,
            pushing,
            reach,
            segments,
            bounds: fan::bounds([0, 64, 0], Dir::East, reach).unwrap(),
        }
    }

    #[test]
    fn colours_mix_channel_by_channel() {
        assert_eq!(mix_colours(0xFF4400, 0xFF8855, 0.0), 0xFF4400);
        assert_eq!(mix_colours(0x000000, 0x555555, 1.0), 0x555555);
        assert_eq!(mix_colours(0x000000, 0x126568, 0.5), 0x093234);
        assert_eq!(rgb(0x0055FF), [0.0, 1.0 / 3.0, 1.0]);
    }

    #[test]
    fn lava_air_is_orange_and_throws_flames_and_lava_drops() {
        // Rolls: the mix, then the flame chance (1/32), then the lava chance (1/16).
        let m = morph_air_flow(Kind::Blasting, &mut rolls(&[0.0, 0.01, 0.01]));
        assert_eq!(m, Morph { colour: 0xFF4400, alpha: 0.5, extras: vec![(Particle::Flame, 0.25), (Particle::LavaBlock, 0.25)] });
        let m = morph_air_flow(Kind::Blasting, &mut rolls(&[1.0, 0.5, 0.5]));
        assert_eq!(m.colour, 0xFF8855);
        assert!(m.extras.is_empty());
        // Between 1/32 and 1/16 only the lava drop falls.
        let m = morph_air_flow(Kind::Blasting, &mut rolls(&[0.5, 0.04, 0.04]));
        assert_eq!(m.extras, vec![(Particle::LavaBlock, 0.25)]);
    }

    #[test]
    fn every_type_has_its_own_air() {
        let none = &mut rolls(&[0.9]);
        assert_eq!(morph_air_flow(Kind::Haunting, none).alpha, 1.0);
        let m = morph_air_flow(Kind::Haunting, &mut rolls(&[1.0, 0.005, 0.03]));
        assert_eq!(m.colour, 0x126568);
        assert_eq!(m.extras, vec![(Particle::SoulFireFlame, 0.125), (Particle::Smoke, 0.125)]);
        let m = morph_air_flow(Kind::Smoking, &mut rolls(&[1.0, 0.03, 0.03]));
        assert_eq!(m.colour, 0x555555);
        assert_eq!(m.extras, vec![(Particle::Smoke, 0.125), (Particle::LargeSmoke, 0.125)]);
        let m = morph_air_flow(Kind::Splashing, &mut rolls(&[0.0, 0.03, 0.03]));
        assert_eq!(m.colour, 0x4499FF);
        assert_eq!(m.extras, vec![(Particle::Bubble, 0.125), (Particle::BubblePop, 0.125)]);
    }

    #[test]
    fn processing_sparks_come_one_tick_in_eight() {
        assert!(processing_particles(Kind::Blasting, [0.0; 3], &mut rolls(&[0.2])).is_empty());
        let out = processing_particles(Kind::Blasting, [1.0, 2.0, 3.0], &mut rolls(&[0.1]));
        assert_eq!(out, vec![Emit { particle: Particle::LargeSmoke, at: [1.0, 2.25, 3.0], velocity: [0.0, 0.0625, 0.0] }]);
        let out = processing_particles(Kind::Smoking, [1.0, 2.0, 3.0], &mut rolls(&[0.1]));
        assert_eq!(out[0].particle, Particle::Poof);
        assert_eq!(out[0].at, [1.0, 2.25, 3.0]);
    }

    #[test]
    fn water_sparks_are_dust_and_spit_above_the_item() {
        let out = processing_particles(Kind::Splashing, [0.0, 10.0, 0.0], &mut rolls(&[0.0, 0.5, 0.5, 1.0, 0.5]));
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].particle, Particle::Dust(0x0055FF, 1.0));
        assert_eq!(out[1].particle, Particle::Spit);
        assert_eq!(out[0].at, [0.0, 10.5, 0.0]);
        assert_eq!(out[1].at, [0.25, 10.5, 0.0]);
        assert_eq!(out[1].velocity, [0.0, 0.125, 0.0]);
    }

    #[test]
    fn soul_fire_sparks_hug_the_item() {
        // All three offset rolls at 1.0 give (1, 0.05, 1) normalised and scaled to .15; the smoke
        // is the second `nextInt(2)` roll being 0.
        let out = processing_particles(Kind::Haunting, [0.0, 0.0, 0.0], &mut rolls(&[0.0, 1.0, 1.0, 1.0, 0.0]));
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].particle, Particle::SoulFireFlame);
        let flat = (1.0_f64 + 0.05 * 0.05 + 1.0).sqrt();
        assert!((out[0].at[0] - 0.15 / flat).abs() < 1e-6);
        assert!((out[0].at[1] - (0.15 * 0.05 / flat + 0.45)).abs() < 1e-6);
        assert_eq!(out[1].particle, Particle::Smoke);
        assert!((out[1].at[1] - (0.15 * 0.05 / flat + 0.25)).abs() < 1e-6);
        // No smoke on the other half.
        let out = processing_particles(Kind::Haunting, [0.0; 3], &mut rolls(&[0.0, 1.0, 1.0, 1.0, 0.9]));
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn a_pushing_flow_starts_at_the_face_and_a_pulling_one_at_the_far_end() {
        let pushing = current(6.0, true, &[]);
        assert_eq!(pushing.origin(), [1.0, 64.5, 0.5]);
        let pulling = current(6.0, false, &[]);
        assert_eq!(pulling.origin(), [7.0, 64.5, 0.5]);
        // The face is at distance 0 from the fan's face.
        assert_eq!(pushing.distance([1.0, 64.5, 0.5]), 0.0);
        assert_eq!(pushing.distance([4.0, 64.5, 0.5]), 3.0);
    }

    #[test]
    fn the_flow_slows_as_it_leaves_the_fan() {
        let c = current(6.0, true, &[]);
        // distance 0: (6 + 1) * .5 / 8; distance 6: (6 - 5) * .5 / 8.
        assert_eq!(c.motion(0.0), [7.0 * 0.5 / 8.0, 0.0, 0.0]);
        assert_eq!(c.motion(6.0), [1.0 * 0.5 / 8.0, 0.0, 0.0]);
        let p = current(6.0, false, &[]);
        assert_eq!(p.motion(6.0), [-1.0 * 0.5 / 8.0, 0.0, 0.0]);
    }

    /// Flies a particle to its end; its steps, and where it was before each.
    fn fly(c: &Current<'_>, roll: &mut dyn FnMut() -> f32) -> Vec<([f64; 3], Step)> {
        let mut at = c.origin();
        let mut motion = [0.0; 3];
        let mut steps = Vec::new();
        while let Some(step) = flow_tick(c, at, motion, roll) {
            if steps.len() as i32 == LIFETIME {
                break;
            }
            motion = step.motion;
            steps.push((at, step));
            at = super::super::fx::add(at, motion);
        }
        steps
    }

    #[test]
    fn air_flies_to_the_end_of_the_current_as_faint_wisps() {
        let c = current(6.0, true, &[Segment { kind: None, start: 0, end: 6 }]);
        let steps = fly(&c, &mut rolls(&[0.5]));
        assert!(steps.len() > 5 && steps.len() <= LIFETIME as usize);
        assert!(steps.iter().all(|(_, s)| s.colour == AIR_COLOUR && s.alpha == AIR_ALPHA && s.motion[0] > 0.0 && s.extras.is_empty()));
        // Its picture goes by how far it is.
        assert!(steps[0].1.picture < steps.last().unwrap().1.picture && steps.last().unwrap().1.picture == 6);
        assert!(steps.last().unwrap().0[0] > 6.0);
    }

    #[test]
    fn the_air_takes_the_colour_of_the_lava_it_passes_and_throws_flames() {
        // Plain air for 2 blocks, then lava to the end (`segments(6, pushing, lava at block 3)`).
        let segments = [
            Segment { kind: None, start: 0, end: 2 },
            Segment { kind: Some(Kind::Blasting), start: 2, end: 6 },
        ];
        let c = current(6.0, true, &segments);
        let steps = fly(&c, &mut rolls(&[0.0]));
        for (at, step) in &steps {
            // The face is at x 1; past the reach (`getTypeAt` is none beyond it) the air is plain again.
            let over_lava = at[0] > 3.0 && at[0] <= 7.0;
            assert_eq!(step.alpha, if over_lava { 0.5 } else { AIR_ALPHA }, "at {at:?}");
            assert_eq!(step.extras.len(), if over_lava { 2 } else { 0 });
        }
        let thrown = steps.iter().find(|(_, s)| !s.extras.is_empty()).unwrap();
        assert!(thrown.1.extras[0].velocity[0] > 0.0, "at a quarter of its own motion");
    }

    #[test]
    fn air_is_born_half_the_ticks_near_the_face_and_ends_outside_the_current() {
        let c = current(6.0, true, &[]);
        assert_eq!(born(&c, &mut rolls(&[0.5])), None);
        assert_eq!(born(&c, &mut rolls(&[0.1, 1.0, 0.5, 0.0])), Some([1.25, 64.5, 0.25]));
        assert_eq!(flow_tick(&c, [3.0, 66.0, 0.5], [0.0; 3], &mut rolls(&[0.5])), None);
        assert_eq!(flow_tick(&c, [0.5, 64.5, 0.5], [0.0; 3], &mut rolls(&[0.5])), None);
        // A fan facing a wall has no current at all.
        assert!(fan::bounds([0, 64, 0], Dir::East, 0.1).is_none());
    }
}
