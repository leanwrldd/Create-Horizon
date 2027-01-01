//! Open pipe ends: a pump takes the fluid standing in front of a pipe's open end into the pipes, and
//! pours what comes out of one into the world. What counts as an open end, what a block gives, what
//! becomes of it, and what the poured fluid does to what stands in front. No game types.
//!
//! Ported from Create `content/fluids/OpenEndedPipe`, `FluidPropagator.isOpenEnd`,
//! `pipes/VanillaFluidTargets`, `FluidReactions.handlePipeSpillCollision`, `AllFluids.getLavaInteraction`,
//! `impl/effect` (`WaterEffectHandler`, `LavaEffectHandler`, `MilkEffectHandler`, `PotionEffectHandler`,
//! `TeaEffectHandler`) and `FluidFX.spawnPouringLiquid`.
//!
//! Known difference from Create: `CFluids.pipesPlaceFluidSourceBlocks` is always its default, true.

use super::fluids::{CHOCOLATE, HONEY, LAVA, MILK, TEA, WATER};
use super::hose_pulley::has_block_state;
use super::potion_facts::{EFFECTS, POTIONS};
use super::potion_fluid;
use super::pump::{Faces, Pos};
use crate::Dir;

/// `OpenEndFluidHandler`'s capacity, and what a source block holds.
pub const CAPACITY: i32 = 1000;
/// `VanillaFluidTargets.drainBlock`: a full hive's honey.
pub const HIVE: i32 = 250;
/// The honey level a hive gives at.
pub const FULL_HIVE: i32 = 5;
/// The level a drained source is left with (`LiquidBlock.LEVEL`): it runs off on its next tick.
pub const DRAINED_LEVEL: i32 = 14;

/// The blocks that give a fluid without being tanks (`VanillaFluidTargets`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Anything with `honey_level`: that level.
    Hive(i32),
    Cauldron,
    LavaCauldron,
    /// A water cauldron, and whether it is full.
    WaterCauldron { full: bool },
}

/// The block in front of the open end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    pub target: Option<Target>,
    /// Its `waterlogged` property, for a block that has one.
    pub waterlogged: Option<bool>,
    /// `canBeReplaced()`.
    pub replaceable: bool,
    /// Its fluid, still, and whether it is a source (`getFluidState`).
    pub fluid: Option<(String, bool)>,
}

/// `FluidPropagator.isOpenEnd` over a block that is neither a pipe nor a pump facing this way: the faces a
/// pipe's end is open against. `solid(face)`: a full collision face (`hasBlockSolidSide`) of a block outside
/// `create:fan_transparent`.
pub fn open_faces(space: &Space, solid: impl Fn(Dir) -> bool) -> Faces {
    if space.target.is_some() {
        return Faces::of(&Dir::ALL);
    }
    if !space.replaceable && space.waterlogged.is_none() {
        return Faces::default();
    }
    Faces::of(&Dir::ALL.into_iter().filter(|face| !solid(*face)).collect::<Vec<_>>())
}

/// What taking from the block leaves of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// The hive's `honey_level` goes to 0.
    EmptyHive,
    /// An empty cauldron.
    EmptyCauldron,
    /// `waterlogged=false`.
    Unwaterlogged,
    /// The liquid block at [`DRAINED_LEVEL`], unless it would fill up again at once.
    RunningOff,
}

/// `removeFluidFromSpace`: the fluid the block gives, how much, and what is left of it.
pub fn drain_space(space: &Space) -> Option<(String, i32, Left)> {
    match space.target {
        Some(Target::Hive(level)) if level >= FULL_HIVE => return Some((HONEY.to_owned(), HIVE, Left::EmptyHive)),
        Some(Target::LavaCauldron) => return Some((LAVA.to_owned(), CAPACITY, Left::EmptyCauldron)),
        Some(Target::WaterCauldron { full: true }) => return Some((WATER.to_owned(), CAPACITY, Left::EmptyCauldron)),
        _ => {}
    }
    if space.waterlogged.is_none() && !space.replaceable {
        return None;
    }
    let (fluid, true) = space.fluid.as_ref()? else { return None };
    let left = if space.waterlogged.is_some() { Left::Unwaterlogged } else { Left::RunningOff };
    Some((fluid.clone(), CAPACITY, left))
}

/// `FlowingFluid.getNewLiquid` for a source just taken: whether it is a source again at once, so the block
/// needn't change. `sources` is how many of the four blocks beside it are sources of the fluid, `floor` whether
/// the block below is solid or one too, `converts` the game rule for the fluid (`water_source_conversion`).
pub fn refills(sources: usize, floor: bool, converts: bool) -> bool {
    converts && sources >= 2 && floor
}

/// What pouring a fluid at the block does (`provideFluidToSpace`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pour {
    /// The block takes none.
    Refused,
    /// The two fluids meet: the block becomes this one and nothing is poured.
    Reacts(&'static str),
    /// The fluid has no block of its own (potions, tea, milk): it is spilled and gone.
    Spills,
    /// The block takes a bucket's worth and becomes a source.
    Places,
    /// The block takes a bucket's worth and is waterlogged.
    Waterlogs,
    /// The Nether: the bucket's worth fizzles away.
    Evaporates,
}

pub fn pour(space: &Space, fluid: &str, ultra_warm: bool) -> Pour {
    if space.waterlogged.is_none() && !space.replaceable {
        return Pour::Refused;
    }
    if !has_block_state(fluid) {
        return Pour::Spills;
    }
    if let Some((there, source)) = &space.fluid {
        if there != fluid {
            return reaction(fluid, there, *source).map_or(Pour::Refused, Pour::Reacts);
        }
        if *source {
            return Pour::Refused;
        }
    }
    if space.waterlogged.is_some() && fluid != WATER {
        return Pour::Refused;
    }
    if ultra_warm && fluid == WATER {
        return Pour::Evaporates;
    }
    if space.waterlogged.is_some() { Pour::Waterlogs } else { Pour::Places }
}

/// `AllFluids.getLavaInteraction`.
pub fn lava_interaction(fluid: &str) -> Option<&'static str> {
    match fluid {
        HONEY => Some("create:limestone"),
        CHOCOLATE => Some("create:scoria"),
        _ => None,
    }
}

/// `handlePipeSpillCollision`: the block a poured fluid makes of another in the world (`source`: a source of it).
pub fn reaction(poured: &str, there: &str, source: bool) -> Option<&'static str> {
    match (poured, there, source) {
        (LAVA, WATER, true) => Some("minecraft:stone"),
        (LAVA, WATER, false) => Some("minecraft:cobblestone"),
        (LAVA, other, _) => lava_interaction(other),
        (WATER, LAVA, true) => Some("minecraft:obsidian"),
        (WATER, LAVA, false) => Some("minecraft:cobblestone"),
        (other, LAVA, false) => lava_interaction(other),
        _ => None,
    }
}

/// The sides lava looks at for a fluid it turns to stone with (`LiquidBlock.POSSIBLE_FLOW_DIRECTIONS`, seen from the lava).
pub const LAVA_LOOKS: [Dir; 5] = [Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East];

/// `AllFluids.registerFluidInteractions`: what lava turns into with `beside` on one of [`LAVA_LOOKS`]. `source`: a source of lava.
pub fn lava_hardens(beside: &str, source: bool) -> Option<&'static str> {
    lava_interaction(beside).map(|stone| if source { "minecraft:obsidian" } else { stone })
}

// --- the bucket's worth an open end holds ------------------------------------------------------------------

/// `OpenEndFluidHandler`: what was taken from the world and not yet pumped on, or poured and not yet a block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tank {
    pub fluid: Option<String>,
    pub amount: i32,
}

/// What [`Tank::pour`] took and did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Poured {
    pub taken: i32,
    /// The tank is full: the block in front changes as [`pour`] says.
    pub done: bool,
}

impl Tank {
    fn holds(&self, fluid: &str) -> bool {
        self.amount > 0 && self.fluid.as_deref() == Some(fluid)
    }

    /// What the end gives now: its own rest first, then what the block in front has.
    pub fn offer(&self, space: &Space) -> Option<(String, i32)> {
        match &self.fluid {
            Some(fluid) if self.amount > 0 => Some((fluid.clone(), self.amount)),
            _ => drain_space(space).map(|(fluid, amount, _)| (fluid, amount)),
        }
    }

    /// `drainInner`: takes up to `amount` of what [`Tank::offer`] said, and what it leaves of the block.
    pub fn draw(&mut self, space: &Space, amount: i32) -> Option<(String, i32, Option<Left>)> {
        if amount <= 0 {
            return None;
        }
        let mut left = None;
        if self.amount <= 0 {
            let (fluid, given, change) = drain_space(space)?;
            *self = Tank { fluid: Some(fluid), amount: given };
            left = Some(change);
        }
        let fluid = self.fluid.clone()?;
        let taken = amount.min(self.amount);
        self.amount -= taken;
        if self.amount == 0 {
            self.fluid = None;
        }
        Some((fluid, taken, left))
    }

    /// How much of `fluid` the end takes this tick, once [`pour`] says the block takes it (`fill`): a potion's
    /// or another fluid without a block goes a millibucket at a time, and so does the first of a fluid that
    /// does something to who stands in it.
    pub fn room(&self, fluid: &str, outcome: Pour) -> i32 {
        match outcome {
            Pour::Refused | Pour::Reacts(_) => 0,
            Pour::Spills => 1,
            _ if self.holds(fluid) => CAPACITY - self.amount,
            _ if exposure(fluid).is_some() => 1,
            _ => CAPACITY,
        }
    }

    /// `fill`, of no more than [`Tank::room`].
    pub fn pour(&mut self, fluid: &str, amount: i32, outcome: Pour) -> Poured {
        let taken = amount.min(self.room(fluid, outcome)).max(0);
        if taken == 0 {
            return Poured { taken, done: false };
        }
        if outcome == Pour::Spills {
            *self = Tank::default();
            return Poured { taken, done: false };
        }
        if !self.holds(fluid) {
            *self = Tank { fluid: Some(fluid.to_owned()), amount: 0 };
        }
        self.amount += taken;
        let done = self.amount >= CAPACITY;
        if done {
            *self = Tank::default();
        }
        Poured { taken, done }
    }

    /// Puts back what no tank ahead took.
    pub fn give_back(&mut self, fluid: &str, amount: i32) {
        if !self.holds(fluid) {
            *self = Tank { fluid: Some(fluid.to_owned()), amount: 0 };
        }
        self.amount = (self.amount + amount).min(CAPACITY);
    }
}

// --- what stands in front ----------------------------------------------------------------------------------

/// What a poured fluid does to what it falls on (`OpenPipeEffectHandler`).
#[derive(Clone, Debug, PartialEq)]
pub enum Exposure {
    /// Puts out burning entities, fires, candles and campfires.
    Douses,
    /// Sets what isn't fire immune alight for this many ticks.
    Ignites(i32),
    /// Clears a living thing's effects.
    Cures,
    /// Gives a living thing effects.
    Gives(Vec<Effect>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: String,
    pub duration: i32,
    pub amplifier: u8,
    pub visible: bool,
    /// `isInstantenous`: applied at half strength, not added.
    pub instant: bool,
}

/// How often all but the potions act, in ticks.
pub const EVERY: i64 = 5;

pub fn exposure(fluid: &str) -> Option<Exposure> {
    match fluid {
        WATER => Some(Exposure::Douses),
        LAVA => Some(Exposure::Ignites(60)),
        MILK => Some(Exposure::Cures),
        TEA => Some(Exposure::Gives(vec![Effect {
            id: "minecraft:haste".to_owned(),
            duration: 21,
            amplifier: 0,
            visible: false,
            instant: false,
        }])),
        _ => {
            let potion = potion_fluid::parse(fluid)?;
            Some(Exposure::Gives(potion.potion.as_deref().map(effects_of).unwrap_or_default()))
        }
    }
}

/// Whether the fluid acts at `game_time`.
pub fn acts(fluid: &str, game_time: i64) -> bool {
    potion_fluid::is_potion_fluid(fluid) || game_time.rem_euclid(EVERY) == 0
}

fn effect_facts(path: &str) -> Option<(u32, bool)> {
    EFFECTS.iter().find(|(name, ..)| *name == path).map(|(_, colour, instant)| (*colour, *instant))
}

fn potion_facts(potion: &str) -> &'static [(&'static str, i32, u8)] {
    let path = potion.strip_prefix("minecraft:").unwrap_or(potion);
    POTIONS.iter().find(|(name, _)| *name == path).map_or(&[], |(_, effects)| effects)
}

/// `PotionContents.forEachEffect` of a vanilla potion.
pub fn effects_of(potion: &str) -> Vec<Effect> {
    potion_facts(potion)
        .iter()
        .map(|(path, duration, amplifier)| Effect {
            id: format!("minecraft:{path}"),
            duration: *duration,
            amplifier: *amplifier,
            visible: true,
            instant: effect_facts(path).is_some_and(|(_, instant)| instant),
        })
        .collect()
}

/// `PotionContents.getColor`: the mix of its effects' colours, each weighing its amplifier and one;
/// `PotionContents.BASE_POTION_COLOR` for a potion with none.
pub fn potion_colour(potion: Option<&str>) -> u32 {
    const BASE: u32 = 0x38_5DC6;
    let mut sum = [0u32; 3];
    let mut total = 0;
    for (path, _, amplifier) in potion.map_or(&[][..], potion_facts) {
        let Some((colour, _)) = effect_facts(path) else { continue };
        let weight = u32::from(*amplifier) + 1;
        for (i, part) in sum.iter_mut().enumerate() {
            *part += weight * (colour >> (16 - 8 * i) & 255);
        }
        total += weight;
    }
    if total == 0 {
        return BASE;
    }
    sum.iter().fold(0, |colour, part| colour << 8 | part / total)
}

/// What an instantaneous effect does at half strength (`HealOrHarmMobEffect.applyInstantenousEffect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instant {
    Heals(i32),
    Hurts(i32),
}

/// `minecraft:inverted_healing_and_harm`, which is `#minecraft:undead` (the mod API can't ask an entity type's tags).
pub fn is_undead(kind: &str) -> bool {
    matches!(
        kind.strip_prefix("minecraft:").unwrap_or(kind),
        "skeleton" | "stray" | "wither_skeleton" | "skeleton_horse" | "bogged" | "parched" | "zombie_horse"
            | "camel_husk" | "zombie" | "zombie_villager" | "zombified_piglin" | "zoglin" | "drowned" | "husk"
            | "zombie_nautilus" | "wither" | "phantom"
    )
}

/// `inverted`: the undead, whom healing harms (`isInvertedHealAndHarm`).
pub fn instant(id: &str, amplifier: u8, inverted: bool) -> Option<Instant> {
    let harms = match id {
        "minecraft:instant_health" => false,
        "minecraft:instant_damage" => true,
        _ => return None,
    };
    let half = |whole: i32| (0.5 * f64::from(whole << amplifier.min(20)) + 0.5) as i32;
    Some(if harms == inverted { Instant::Heals(half(4)) } else { Instant::Hurts(half(6)) })
}

/// `OpenEndedPipe.aoe`: the block in front and the one below it, two below for an end that points down.
/// `face` is the way the pipe's end points.
pub fn reach(output: Pos, face: Dir) -> ([f64; 3], [f64; 3]) {
    let below = if face == Dir::Down { 2 } else { 1 };
    (
        [f64::from(output[0]), f64::from(output[1] - below), f64::from(output[2])],
        [f64::from(output[0] + 1), f64::from(output[1] + 1), f64::from(output[2] + 1)],
    )
}

/// `BlockPos.betweenClosedStream(aoe)`, which floors the far corner as well: the blocks water dowses.
pub fn doused(output: Pos, face: Dir) -> Vec<Pos> {
    let below = if face == Dir::Down { 2 } else { 1 };
    let mut cells = Vec::new();
    for x in 0..=1 {
        for y in -below..=1 {
            for z in 0..=1 {
                cells.push([output[0] + x, output[1] + y, output[2] + z]);
            }
        }
    }
    cells
}

/// `FluidFX.spawnPouringLiquid`: where a drop starts and how it moves. `pipe` is the pipe's block, `face` the way
/// its end points, `inbound` whether it is sucked in; `random` four numbers from 0 to 1.
pub fn drop(pipe: Pos, face: Dir, inbound: bool, random: [f32; 4]) -> ([f64; 3], [f64; 3]) {
    const RIM: f64 = 0.25 + 1.0 / 64.0;
    let normal = face.normal().map(f64::from);
    let out = 0.5 + f64::from(random[3]) / 4.0;
    let mut offset = [0.0; 3];
    for i in 0..3 {
        // `offsetRandomly` is within the radius each way; the plane of the opening keeps the other two.
        let scatter = (f64::from(random[i]) - 0.5) * 2.0 * RIM * 0.75;
        offset[i] = if normal[i] == 0.0 { scatter } else { normal[i] * out };
    }
    let centre = pipe.map(|v| f64::from(v) + 0.5);
    let mut motion = offset.map(|v| v / 4.0);
    let mut at: [f64; 3] = std::array::from_fn(|i| centre[i] + offset[i]);
    if inbound {
        for i in 0..3 {
            at[i] += motion[i];
            motion[i] = (centre[i] + normal[i] * 0.5 - at[i]) / 16.0;
        }
    }
    at[1] -= 1.0 / 16.0;
    (at, motion)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn air() -> Space {
        Space { replaceable: true, ..Space::default() }
    }

    fn liquid(fluid: &str, source: bool) -> Space {
        Space { fluid: Some((fluid.to_owned(), source)), ..air() }
    }

    fn slab(wet: bool) -> Space {
        Space { waterlogged: Some(wet), fluid: wet.then(|| (WATER.to_owned(), true)), ..Space::default() }
    }

    fn cauldron(target: Target) -> Space {
        Space { target: Some(target), ..Space::default() }
    }

    #[test]
    fn an_end_is_open_against_air_fluids_waterlogged_blocks_and_cauldrons() {
        let all = Faces::of(&Dir::ALL);
        assert_eq!(open_faces(&air(), |_| false), all);
        assert_eq!(open_faces(&liquid(LAVA, false), |_| false), all);
        assert_eq!(open_faces(&cauldron(Target::Cauldron), |_| true), all);
        assert_eq!(open_faces(&Space::default(), |_| false), Faces::default());
        // A bottom slab is shut from below only.
        let faces = open_faces(&slab(false), |f| f == Dir::Down);
        assert!(!faces.has(Dir::Down) && faces.has(Dir::Up) && faces.has(Dir::East));
    }

    #[test]
    fn a_source_gives_a_bucket_and_flowing_water_nothing() {
        assert_eq!(drain_space(&liquid(WATER, true)), Some((WATER.to_owned(), 1000, Left::RunningOff)));
        assert_eq!(drain_space(&liquid(WATER, false)), None);
        assert_eq!(drain_space(&slab(true)), Some((WATER.to_owned(), 1000, Left::Unwaterlogged)));
        assert_eq!(drain_space(&slab(false)), None);
        assert_eq!(drain_space(&air()), None);
        // Kelp holds water but can't be replaced.
        assert_eq!(drain_space(&Space { replaceable: false, ..liquid(WATER, true) }), None);
    }

    #[test]
    fn hives_and_cauldrons_give_when_full() {
        assert_eq!(drain_space(&cauldron(Target::Hive(5))), Some((HONEY.to_owned(), 250, Left::EmptyHive)));
        assert_eq!(drain_space(&cauldron(Target::Hive(4))), None);
        assert_eq!(drain_space(&cauldron(Target::LavaCauldron)), Some((LAVA.to_owned(), 1000, Left::EmptyCauldron)));
        assert!(drain_space(&cauldron(Target::WaterCauldron { full: true })).is_some());
        assert_eq!(drain_space(&cauldron(Target::WaterCauldron { full: false })), None);
        assert_eq!(drain_space(&cauldron(Target::Cauldron)), None);
    }

    #[test]
    fn a_source_between_two_others_over_a_floor_is_endless() {
        assert!(refills(2, true, true));
        assert!(!refills(1, true, true));
        assert!(!refills(4, false, true));
        assert!(!refills(4, true, false));
    }

    #[test]
    fn a_tank_draws_from_the_world_once_a_bucket() {
        let mut tank = Tank::default();
        let lake = liquid(WATER, true);
        assert_eq!(tank.offer(&lake), Some((WATER.to_owned(), 1000)));
        assert_eq!(tank.draw(&lake, 64), Some((WATER.to_owned(), 64, Some(Left::RunningOff))));
        assert_eq!(tank.amount, 936);
        // The rest comes out of the tank, though the block is empty now.
        assert_eq!(tank.offer(&air()), Some((WATER.to_owned(), 936)));
        assert_eq!(tank.draw(&air(), 5000), Some((WATER.to_owned(), 936, None)));
        assert_eq!(tank, Tank::default());
        assert_eq!(tank.draw(&air(), 64), None);
    }

    #[test]
    fn pouring_fills_the_tank_then_places_a_source() {
        let mut tank = Tank::default();
        let outcome = pour(&air(), WATER, false);
        assert_eq!(outcome, Pour::Places);
        // Water's first millibucket goes alone.
        assert_eq!(tank.room(WATER, outcome), 1);
        assert_eq!(tank.pour(WATER, 64, outcome), Poured { taken: 1, done: false });
        assert_eq!(tank.room(WATER, outcome), 999);
        assert_eq!(tank.pour(WATER, 998, outcome), Poured { taken: 998, done: false });
        assert_eq!(tank.pour(WATER, 64, outcome), Poured { taken: 1, done: true });
        assert_eq!(tank, Tank::default());
        // Honey does nothing to anyone, so nothing holds it up.
        assert_eq!(tank.room(HONEY, pour(&air(), HONEY, false)), 1000);
        // The source it made takes no more.
        assert_eq!(pour(&liquid(WATER, true), WATER, false), Pour::Refused);
        assert_eq!(pour(&liquid(WATER, false), WATER, false), Pour::Places);
    }

    #[test]
    fn another_fluid_in_the_tank_is_lost() {
        let mut tank = Tank { fluid: Some(LAVA.to_owned()), amount: 500 };
        tank.pour(HONEY, 64, Pour::Places);
        assert_eq!(tank, Tank { fluid: Some(HONEY.to_owned()), amount: 64 });
    }

    #[test]
    fn what_no_tank_took_goes_back() {
        let mut tank = Tank { fluid: Some(WATER.to_owned()), amount: 900 };
        tank.give_back(WATER, 50);
        assert_eq!(tank.amount, 950);
        let mut tank = Tank::default();
        tank.give_back(WATER, 50);
        assert_eq!(tank, Tank { fluid: Some(WATER.to_owned()), amount: 50 });
    }

    #[test]
    fn only_water_goes_into_a_waterloggable_block() {
        assert_eq!(pour(&slab(false), WATER, false), Pour::Waterlogs);
        assert_eq!(pour(&slab(false), LAVA, false), Pour::Refused);
        assert_eq!(pour(&slab(true), WATER, false), Pour::Refused);
        assert_eq!(pour(&cauldron(Target::Cauldron), WATER, false), Pour::Refused);
        assert_eq!(pour(&Space::default(), WATER, false), Pour::Refused);
    }

    #[test]
    fn water_fizzles_in_the_nether_and_lava_doesnt() {
        assert_eq!(pour(&air(), WATER, true), Pour::Evaporates);
        assert_eq!(pour(&slab(false), WATER, true), Pour::Evaporates);
        assert_eq!(pour(&air(), LAVA, true), Pour::Places);
    }

    #[test]
    fn fluids_that_meet_make_stone() {
        let meet = |poured, there, source| pour(&liquid(there, source), poured, false);
        assert_eq!(meet(WATER, LAVA, true), Pour::Reacts("minecraft:obsidian"));
        assert_eq!(meet(WATER, LAVA, false), Pour::Reacts("minecraft:cobblestone"));
        assert_eq!(meet(LAVA, WATER, true), Pour::Reacts("minecraft:stone"));
        assert_eq!(meet(LAVA, WATER, false), Pour::Reacts("minecraft:cobblestone"));
        assert_eq!(meet(LAVA, HONEY, true), Pour::Reacts("create:limestone"));
        assert_eq!(meet(LAVA, CHOCOLATE, false), Pour::Reacts("create:scoria"));
        assert_eq!(meet(HONEY, LAVA, false), Pour::Reacts("create:limestone"));
        // Honey over a lava source, and honey into water, do nothing.
        assert_eq!(meet(HONEY, LAVA, true), Pour::Refused);
        assert_eq!(meet(HONEY, WATER, true), Pour::Refused);
    }

    #[test]
    fn lava_in_the_world_hardens_beside_honey_and_chocolate() {
        assert_eq!(lava_hardens(HONEY, true), Some("minecraft:obsidian"));
        assert_eq!(lava_hardens(HONEY, false), Some("create:limestone"));
        assert_eq!(lava_hardens(CHOCOLATE, false), Some("create:scoria"));
        // Water is the game's own business.
        assert_eq!(lava_hardens(WATER, false), None);
        assert!(!LAVA_LOOKS.contains(&Dir::Down));
    }

    #[test]
    fn a_potion_spills_a_millibucket_a_tick() {
        let potion = "create:potion[bottle=regular,potion=minecraft:swiftness]";
        let mut tank = Tank::default();
        let outcome = pour(&air(), potion, false);
        assert_eq!(outcome, Pour::Spills);
        assert_eq!(tank.pour(potion, 64, outcome), Poured { taken: 1, done: false });
        assert_eq!(tank, Tank::default());
        // Even over a source: it has no block to place.
        assert_eq!(pour(&liquid(WATER, true), potion, false), Pour::Spills);
        assert_eq!(pour(&Space::default(), potion, false), Pour::Refused);
    }

    #[test]
    fn each_fluid_does_its_own() {
        assert_eq!(exposure(WATER), Some(Exposure::Douses));
        assert_eq!(exposure(LAVA), Some(Exposure::Ignites(60)));
        assert_eq!(exposure(MILK), Some(Exposure::Cures));
        assert_eq!(exposure(HONEY), None);
        let Some(Exposure::Gives(tea)) = exposure(TEA) else { panic!("tea") };
        assert_eq!((tea[0].id.as_str(), tea[0].duration, tea[0].visible), ("minecraft:haste", 21, false));
        let Some(Exposure::Gives(potion)) = exposure("create:potion[bottle=splash,potion=minecraft:strong_harming]")
        else {
            panic!("potion")
        };
        assert_eq!((potion[0].id.as_str(), potion[0].amplifier, potion[0].instant), ("minecraft:instant_damage", 1, true));
        assert!(acts("create:potion", 3) && !acts(WATER, 3) && acts(WATER, 10));
    }

    #[test]
    fn healing_harms_the_undead() {
        assert_eq!(instant("minecraft:instant_health", 0, false), Some(Instant::Heals(2)));
        assert_eq!(instant("minecraft:instant_health", 1, true), Some(Instant::Hurts(6)));
        assert_eq!(instant("minecraft:instant_damage", 0, false), Some(Instant::Hurts(3)));
        assert_eq!(instant("minecraft:instant_damage", 1, true), Some(Instant::Heals(4)));
        assert_eq!(instant("minecraft:speed", 0, false), None);
    }

    #[test]
    fn potions_have_their_own_colours() {
        assert_eq!(potion_colour(None), 0x385DC6);
        assert_eq!(potion_colour(Some("minecraft:water")), 0x385DC6);
        assert_eq!(potion_colour(Some("minecraft:swiftness")), 0x33EBFF);
        // Turtle master: slowness 4 and resistance 3, weighed.
        let mixed = potion_colour(Some("minecraft:turtle_master"));
        assert_eq!(mixed >> 16 & 255, (4 * 0x8B + 3 * 0x91) / 7);
    }

    #[test]
    fn a_downward_end_reaches_a_block_further() {
        assert_eq!(reach([1, 5, 1], Dir::East), ([1.0, 4.0, 1.0], [2.0, 6.0, 2.0]));
        assert_eq!(reach([1, 5, 1], Dir::Down).0[1], 3.0);
        assert!(doused([0, 0, 0], Dir::Down).contains(&[0, -2, 0]));
        assert!(!doused([0, 0, 0], Dir::Up).contains(&[0, -2, 0]));
    }

    #[test]
    fn drops_leave_the_opening_or_run_into_it() {
        let (at, motion) = drop([0, 0, 0], Dir::East, false, [0.5; 4]);
        assert!(at[0] > 1.0 && at[0] < 1.3 && motion[0] > 0.0);
        let (at, motion) = drop([0, 0, 0], Dir::East, true, [0.5; 4]);
        assert!(at[0] > 1.0 && motion[0] < 0.0);
    }
}
