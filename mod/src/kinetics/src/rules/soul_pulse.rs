//! What a player sees of a Haunted Bell's pulse: souls that rise, layer by layer, where a mob could spawn in the dark, each
//! over a mark on the ground. Ported from Create (MIT, the Creators of Create), `mc1.21.1/dev` at 4148fd8:
//! `SoulPulseEffect`, `SoulPulseEffectHandler`, `SoulParticle` and `SoulBaseParticle`. The glue is `machines/soul_pulse.rs`.
//!
//! Create's perimeter particles are left out: they belong to pulses that may overlap, and Create sends none.

use std::collections::HashSet;
use std::sync::LazyLock;

use super::held_item;
use super::sandpaper_hand::Op;
use crate::Pos;

/// `SoulPulseEffect.MAX_DISTANCE`.
const MAX_DISTANCE: i32 = 11;
const TICKS_PER_LAYER: i32 = 6;
/// How long a pulse keeps its spots from being shown again after its last layer.
const WAITING_TICKS: i32 = 100;

/// `SoulPulseEffect.genLayers`: the offsets by their rounded distance, the middle with the first.
static LAYERS: LazyLock<Vec<Vec<Pos>>> = LazyLock::new(|| {
    let mut layers = vec![Vec::new(); MAX_DISTANCE as usize];
    let reach = 1 - MAX_DISTANCE..MAX_DISTANCE;
    for x in reach.clone() {
        for y in reach.clone() {
            for z in reach.clone() {
                let distance = f64::from(x * x + y * y + z * z).sqrt().round() as i32;
                if distance <= MAX_DISTANCE {
                    layers[distance.max(1) as usize - 1].push([x, y, z]);
                }
            }
        }
    }
    layers
});

/// `SoulPulseEffect`: one pulse on its way out.
#[derive(Clone, Debug)]
struct Pulse {
    at: Pos,
    distance: i32,
    ticks: i32,
    added: Vec<Pos>,
}

impl Pulse {
    fn finished(&self) -> bool {
        self.ticks <= -WAITING_TICKS
    }

    /// `getPotentialSoulSpawns`.
    fn spots(&self, stands: &mut dyn FnMut(Pos) -> bool) -> Vec<Pos> {
        let layer = self.distance - self.ticks / TICKS_PER_LAYER - 1;
        let Some(offsets) = usize::try_from(layer).ok().and_then(|i| LAYERS.get(i)) else { return Vec::new() };
        offsets.iter().map(|o| std::array::from_fn(|i| o[i] + self.at[i])).filter(|spot| stands(*spot)).collect()
    }

    /// The next layer, when it is due; layers with no spot at all are passed over at once.
    fn tick(&mut self, stands: &mut dyn FnMut(Pos) -> bool) -> Vec<Pos> {
        if self.finished() {
            return Vec::new();
        }
        self.ticks -= 1;
        if self.ticks < 0 || self.ticks % TICKS_PER_LAYER != 0 {
            return Vec::new();
        }
        let mut spots = self.spots(stands);
        while spots.is_empty() && self.ticks > 0 {
            self.ticks -= TICKS_PER_LAYER;
            spots = self.spots(stands);
        }
        spots
    }
}

/// `SoulPulseEffectHandler`: every pulse a client was told of. A spot one of them has shown isn't shown again until that
/// one is over.
#[derive(Clone, Debug, Default)]
pub struct Pulses {
    pulses: Vec<Pulse>,
    occupied: HashSet<Pos>,
}

impl Pulses {
    pub fn add(&mut self, at: Pos, distance: i32) {
        let distance = distance.clamp(1, MAX_DISTANCE);
        self.pulses.push(Pulse { at, distance, ticks: TICKS_PER_LAYER * distance, added: Vec::new() });
    }

    pub fn is_empty(&self) -> bool {
        self.pulses.is_empty()
    }

    pub fn clear(&mut self) {
        *self = Pulses::default();
    }

    /// The spots to show from this tick on; `stands` says whether a mob could spawn at one, whatever the light.
    pub fn tick(&mut self, stands: &mut dyn FnMut(Pos) -> bool) -> Vec<Pos> {
        let mut new = Vec::new();
        for pulse in &mut self.pulses {
            for spot in pulse.tick(stands) {
                if self.occupied.insert(spot) {
                    pulse.added.push(spot);
                    new.push(spot);
                }
            }
        }
        for pulse in self.pulses.iter().filter(|pulse| pulse.finished()) {
            for spot in &pulse.added {
                self.occupied.remove(spot);
            }
        }
        self.pulses.retain(|pulse| !pulse.finished());
        new
    }
}

/// The pictures of `particles/soul.json` and `particles/soul_base.json`.
pub const SOUL_SPRITES: u32 = 53;
pub const BASE_SPRITES: u32 = 8;
const START_FRAMES: i32 = 17;
const LOOP_FRAMES: i32 = 16;
const END_FRAMES: i32 = 20;

/// `SpriteSet.get(age, lifetime)`.
fn sprite(age: i32, lifetime: i32, sprites: u32) -> u32 {
    (age * (sprites as i32 - 1) / lifetime) as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Start,
    Loop { loops: i32 },
    End,
}

/// `SoulParticle` and the `SoulBaseParticle` under it, at one spot.
#[derive(Clone, Debug)]
pub struct Soul {
    pub at: Pos,
    pub mirrored: bool,
    start: i32,
    end: i32,
    loops: i32,
    stage: Stage,
    ticks: i32,
    /// The soul's picture; none once it has gone.
    pub soul: Option<u32>,
    base_life: i32,
    age: i32,
    /// The mark's picture; none once it has gone.
    pub base: Option<u32>,
}

impl Soul {
    /// `rolls`: start, end, loops, mirrored and the mark's lifetime, each `nextFloat`.
    pub fn new(at: Pos, rolls: [f32; 5]) -> Soul {
        let about = |frames: i32, roll: f32| frames + (roll * 5.0 - 4.0) as i32;
        Soul {
            at,
            mirrored: rolls[3] < 0.5,
            start: about(START_FRAMES, rolls[0]),
            end: about(END_FRAMES, rolls[1]),
            loops: (1.0 + rolls[2] * 2.0) as i32,
            stage: Stage::Start,
            ticks: 0,
            soul: Some(0),
            base_life: (90.0 / (rolls[4] * 0.36 + 0.64)) as i32,
            age: 0,
            base: Some(0),
        }
    }

    /// One tick, two of which make a picture; false when both parts have gone. Light on the spot ends them at once.
    pub fn tick(&mut self, dark: bool) -> bool {
        if !dark {
            (self.soul, self.base) = (None, None);
            return false;
        }
        if self.soul.is_some() {
            self.ticks += 1;
            let picture = self.ticks / 2;
            let (frame, next) = match self.stage {
                Stage::Start => {
                    let frame = (picture as f32 / self.start as f32 * START_FRAMES as f32) as i32;
                    (frame, (picture >= self.start).then_some(Some(Stage::Loop { loops: 0 })))
                }
                Stage::Loop { loops } => {
                    let step = picture % LOOP_FRAMES;
                    let loops = loops + i32::from(step == 0);
                    self.stage = Stage::Loop { loops };
                    (START_FRAMES + step, (loops > self.loops).then_some(Some(Stage::End)))
                }
                Stage::End => {
                    let frame = (picture as f32 / self.end as f32 * END_FRAMES as f32) as i32;
                    (START_FRAMES + LOOP_FRAMES + frame, (picture >= self.end).then_some(None))
                }
            };
            if (0..SOUL_SPRITES as i32).contains(&frame) {
                self.soul = Some(sprite(frame, SOUL_SPRITES as i32, SOUL_SPRITES));
            }
            match next {
                Some(Some(stage)) => (self.stage, self.ticks) = (stage, 0),
                Some(None) => self.soul = None,
                None => {}
            }
        }
        if self.base.is_some() {
            self.base = (self.age < self.base_life).then(|| sprite(self.age % LOOP_FRAMES, LOOP_FRAMES, BASE_SPRITES));
            self.age += 1;
        }
        self.soul.is_some() || self.base.is_some()
    }
}

/// The one-quad models of the pictures (`tools/content/bell.py`).
pub fn soul_model(picture: u32) -> String {
    format!("create:block/soul/soul_{picture}")
}

pub fn base_model(picture: u32) -> String {
    format!("create:block/soul/base_{picture}")
}

/// `SoulParticle.getCustomRotation`: upright, turned to the camera, a block wide and high in the middle of its block.
pub fn soul_pose(camera_yaw: f32, mirrored: bool) -> [f32; 12] {
    held_item::matrix(&[
        Op::Rotate([0.0, 1.0, 0.0], -camera_yaw),
        Op::Scale([if mirrored { -1.0 } else { 1.0 }, 1.0, 1.0]),
    ])
}

/// The mark lies a hundredth of a block over the ground (the model lies on it).
pub fn base_pose() -> [f32; 12] {
    held_item::matrix(&[Op::Translate([0.0, 0.01, 0.0])])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(pulses: &mut Pulses, ticks: i32, stands: &mut dyn FnMut(Pos) -> bool) -> Vec<(i32, Vec<Pos>)> {
        (1..=ticks)
            .filter_map(|tick| {
                let new = pulses.tick(stands);
                (!new.is_empty()).then_some((tick, new))
            })
            .collect()
    }

    #[test]
    fn layers_go_by_the_rounded_distance() {
        assert!(LAYERS[0].contains(&[0, 0, 0]) && LAYERS[0].contains(&[1, 1, 0]) && LAYERS[1].contains(&[1, 1, 1]));
        assert_eq!(LAYERS[2].iter().filter(|p| p[0] == 0 && p[1] == 0).count(), 2);
        let all: HashSet<Pos> = LAYERS.iter().flatten().copied().collect();
        assert_eq!(all.len(), LAYERS.iter().map(Vec::len).sum::<usize>(), "no offset twice");
    }

    #[test]
    fn a_pulse_shows_a_layer_every_six_ticks_from_the_inside_out() {
        let mut pulses = Pulses::default();
        pulses.add([10, 64, 10], 3);
        let shown = run(&mut pulses, 40, &mut |p| p[1] == 64 && p[2] == 10);
        let ticks: Vec<i32> = shown.iter().map(|(tick, _)| *tick).collect();
        assert_eq!(ticks, vec![6, 12, 18]);
        assert_eq!(shown[0].1.len(), 3, "the middle and its two neighbours");
        assert!(shown[2].1.contains(&[13, 64, 10]) && shown[2].1.contains(&[7, 64, 10]));
    }

    #[test]
    fn empty_layers_are_passed_over_and_spots_wait_for_their_pulse_to_end() {
        let mut pulses = Pulses::default();
        pulses.add([0; 3], 3);
        assert_eq!(run(&mut pulses, 10, &mut |p| p == [3, 0, 0]), vec![(6, vec![[3, 0, 0]])]);
        pulses.add([0; 3], 3);
        assert!(run(&mut pulses, 60, &mut |p| p == [3, 0, 0]).is_empty(), "shown already");
        run(&mut pulses, 200, &mut |_| false);
        assert!(pulses.is_empty() && pulses.occupied.is_empty());
        pulses.add([0; 3], 3);
        assert_eq!(run(&mut pulses, 10, &mut |p| p == [3, 0, 0]).len(), 1);
    }

    #[test]
    fn a_soul_rises_sways_and_goes_and_its_mark_outlives_or_follows_it() {
        let mut soul = Soul::new([0; 3], [0.0, 0.0, 0.0, 0.0, 0.5]);
        assert_eq!((soul.start, soul.end, soul.loops, soul.mirrored), (13, 16, 1, true));
        let mut pictures = Vec::new();
        let mut ticks = 0;
        while soul.tick(true) {
            ticks += 1;
            assert!(ticks < 400);
            pictures.extend(soul.soul);
            assert!(soul.base.is_none_or(|b| b < BASE_SPRITES));
        }
        assert!(pictures.iter().all(|p| *p < SOUL_SPRITES));
        assert!(pictures.contains(&0) && pictures.contains(&50), "the first and the last picture");
        // 26 ticks up, 32 round, 32 away.
        assert_eq!(pictures.len(), 26 + 32 + 32 - 1);
        assert_eq!(ticks, 109, "the mark stays 90 / 0.82 ticks");
    }

    #[test]
    fn light_ends_a_soul() {
        let mut soul = Soul::new([0; 3], [0.5; 5]);
        assert!(soul.tick(true));
        assert!(!soul.tick(false));
        assert_eq!((soul.soul, soul.base), (None, None));
    }

    #[test]
    fn a_soul_faces_the_camera() {
        let m = soul_pose(90.0, false);
        // Looking west (yaw 90) the camera sees the face that points north in the model: it must point east.
        let turned: [f32; 3] = std::array::from_fn(|r| -m[r * 4 + 2]);
        assert!((turned[0] - 1.0).abs() < 1.0e-6 && turned[2].abs() < 1.0e-6);
    }
}
