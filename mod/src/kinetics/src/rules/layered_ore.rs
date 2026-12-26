//! Striated ores (`LayeredOreFeature`, `LayerPattern`, `AllLayerPatterns`): blobs of Create's stones in tilted layers. The
//! patterns, the layers a blob rolls, and which block goes where.

/// The draws the feature makes, in the game's order.
pub trait Dice {
    /// In `[0, bound)`.
    fn int(&mut self, bound: i32) -> i32;
    /// In `[0, 1)`.
    fn float(&mut self) -> f32;
    /// In `[0, 1)`.
    fn double(&mut self) -> f64;
}

/// The part of the world a blob is written into.
pub trait Ground: Dice {
    /// Put the block of `pair` that stands for what is at `pos`, if it is a stone at all.
    fn put(&mut self, pos: [i32; 3], pair: Pair);
}

/// What takes the place of stone and of deepslate (in the nether, the first one takes the place of its stones).
pub type Pair = [&'static str; 2];

/// The block tags a pair's blocks take the place of, with which of the two does (`LayerPattern.Layer.Builder`).
pub const REPLACES: [(&str, usize); 3] =
    [("minecraft:stone_ore_replaceables", 0), ("minecraft:deepslate_ore_replaceables", 1), ("minecraft:base_stone_nether", 0)];

/// `LayerPattern.Layer`.
#[derive(Debug, PartialEq)]
pub struct Layer {
    pub weight: i32,
    /// Shortest and longest, in blocks.
    pub size: [i32; 2],
    /// One is rolled for each block. None: what is there stays.
    pub blocks: &'static [Pair],
}

pub type Pattern = &'static [Layer];

const fn layer(weight: i32, min: i32, max: i32, blocks: &'static [Pair]) -> Layer {
    Layer { weight, size: [min, max], blocks }
}

/// `passiveBlock`: plain stone. The nether has none to replace, so there the layer is empty.
const PASSIVE: Pair = ["minecraft:stone", "minecraft:deepslate"];
const TUFF: Pair = ["minecraft:tuff"; 2];
const DEEPSLATE: Pair = ["minecraft:deepslate"; 2];
const ANDESITE: Pair = ["minecraft:andesite"; 2];
const CALCITE: Pair = ["minecraft:calcite"; 2];
const DIORITE: Pair = ["minecraft:diorite"; 2];
const SMOOTH_BASALT: Pair = ["minecraft:smooth_basalt"; 2];
const BASALT: Pair = ["minecraft:basalt"; 2];
const DEEP_IN_STONE: Pair = ["minecraft:deepslate", "minecraft:tuff"];
const TUFF_IN_STONE: Pair = ["minecraft:tuff", "minecraft:andesite"];

const SCORIA: Pattern = &[
    layer(2, 2, 5, &[["create:scoria"; 2]]),
    layer(2, 2, 3, &[TUFF, ANDESITE]),
    layer(1, 2, 2, &[TUFF_IN_STONE]),
    layer(1, 1, 2, &[DIORITE]),
];
const CINNABAR: Pattern = &[
    layer(2, 2, 5, &[["create:crimsite"; 2]]),
    layer(1, 2, 3, &[TUFF, DEEPSLATE]),
    layer(1, 2, 2, &[DEEP_IN_STONE]),
    layer(1, 1, 2, &[["create:limestone"; 2]]),
];
const MAGNETITE: Pattern = &[
    layer(2, 2, 5, &[["create:asurine"; 2]]),
    layer(1, 2, 3, &[TUFF, DEEPSLATE]),
    layer(1, 2, 2, &[DEEP_IN_STONE]),
    layer(1, 1, 2, &[CALCITE]),
];
const MALACHITE: Pattern = &[
    layer(4, 2, 5, &[["create:veridium"; 2]]),
    layer(2, 2, 3, &[TUFF, ANDESITE]),
    layer(2, 2, 2, &[TUFF_IN_STONE]),
    layer(3, 1, 2, &[SMOOTH_BASALT]),
];
const LIMESTONE: Pattern = &[
    layer(1, 1, 1, &[PASSIVE]),
    layer(2, 1, 1, &[CALCITE]),
    layer(1, 1, 1, &[DIORITE]),
    layer(2, 2, 4, &[["create:limestone"; 2]]),
];
const OCHRESTONE: Pattern = &[
    layer(2, 2, 5, &[["create:ochrum"; 2]]),
    layer(2, 2, 3, &[TUFF, DEEPSLATE]),
    layer(2, 1, 2, &[["minecraft:dripstone_block"; 2]]),
];
const SCORIA_NETHER: Pattern = &[
    layer(1, 1, 1, &[]),
    layer(2, 2, 5, &[["create:scoria"; 2]]),
    layer(1, 1, 2, &[["minecraft:blackstone"; 2]]),
    layer(1, 2, 3, &[BASALT, SMOOTH_BASALT]),
];
const SCORCHIA_NETHER: Pattern = &[
    layer(4, 1, 1, &[]),
    layer(8, 2, 5, &[["create:scorchia"; 2]]),
    layer(4, 1, 3, &[["minecraft:soul_soil"; 2], ["minecraft:soul_sand"; 2]]),
    layer(1, 1, 1, &[["minecraft:magma_block"; 2]]),
    layer(4, 2, 3, &[BASALT, SMOOTH_BASALT]),
];

/// `striated_ores_overworld` and `striated_ores_nether`.
pub const OVERWORLD: &[Pattern] = &[SCORIA, CINNABAR, MAGNETITE, MALACHITE, LIMESTONE, OCHRESTONE];
pub const NETHER: &[Pattern] = &[SCORIA_NETHER, SCORCHIA_NETHER];

/// The patterns a feature's config names.
pub fn patterns(name: &str) -> Option<&'static [Pattern]> {
    match name {
        "overworld" => Some(OVERWORLD),
        "nether" => Some(NETHER),
        _ => None,
    }
}

/// `LayerPattern.rollNext`: any layer but the one just used, by weight.
fn roll_next(pattern: Pattern, previous: Option<usize>, dice: &mut dyn Dice) -> usize {
    let open = || pattern.iter().enumerate().filter(|(i, _)| Some(*i) != previous);
    let mut rolled = dice.int(open().map(|(_, layer)| layer.weight).sum());
    for (i, layer) in open() {
        rolled -= layer.weight;
        if rolled < 0 {
            return i;
        }
    }
    0
}

/// `Mth.randomBetween`.
fn between(dice: &mut dyn Dice, min: f32, max: f32) -> f32 {
    dice.float() * (max - min) + min
}

/// Vanilla's `SimplexNoise`.
struct Noise {
    offset: [f64; 3],
    table: [usize; 256],
}

const GRADIENTS: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0], [1.0, -1.0, 0.0], [-1.0, -1.0, 0.0], [1.0, 0.0, 1.0], [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0], [-1.0, 0.0, -1.0], [0.0, 1.0, 1.0], [0.0, -1.0, 1.0], [0.0, 1.0, -1.0], [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0], [0.0, -1.0, 1.0], [-1.0, 1.0, 0.0], [0.0, -1.0, -1.0],
];

impl Noise {
    fn new(dice: &mut dyn Dice) -> Self {
        let offset = std::array::from_fn(|_| dice.double() * 256.0);
        let mut table = std::array::from_fn(|i| i);
        for i in 0..256 {
            table.swap(i, i + dice.int(256 - i as i32) as usize);
        }
        Self { offset, table }
    }

    fn p(&self, i: i64) -> usize {
        self.table[(i & 255) as usize]
    }

    /// `getValue(x, y, z)`, about -1 to 1. (The offsets only tell the two-dimensional noise apart, as in vanilla.)
    fn at(&self, [x, y, z]: [f64; 3]) -> f32 {
        const SKEW: f64 = 1.0 / 3.0;
        const UNSKEW: f64 = 1.0 / 6.0;
        let s = (x + y + z) * SKEW;
        let cell = [x + s, y + s, z + s].map(f64::floor);
        let t = (cell[0] + cell[1] + cell[2]) * UNSKEW;
        let d = [x - (cell[0] - t), y - (cell[1] - t), z - (cell[2] - t)];
        let (one, two): ([i64; 3], [i64; 3]) = if d[0] >= d[1] {
            if d[1] >= d[2] {
                ([1, 0, 0], [1, 1, 0])
            } else if d[0] >= d[2] {
                ([1, 0, 0], [1, 0, 1])
            } else {
                ([0, 0, 1], [1, 0, 1])
            }
        } else if d[1] < d[2] {
            ([0, 0, 1], [0, 1, 1])
        } else if d[0] < d[2] {
            ([0, 1, 0], [0, 1, 1])
        } else {
            ([0, 1, 0], [1, 1, 0])
        };
        let [i, j, k] = cell.map(|v| v as i64 & 255);
        let corner = |step: [i64; 3], shift: f64| {
            let gradient = self.p(i + step[0] + self.p(j + step[1] + self.p(k + step[2]) as i64) as i64) % 12;
            let at: [f64; 3] = std::array::from_fn(|axis| d[axis] - step[axis] as f64 + shift);
            let fade = 0.6 - at.iter().map(|v| v * v).sum::<f64>();
            if fade < 0.0 {
                return 0.0;
            }
            let dot: f64 = GRADIENTS[gradient].iter().zip(at).map(|(g, v)| g * v).sum();
            fade * fade * fade * fade * dot
        };
        let sum = corner([0; 3], 0.0) + corner(one, UNSKEW) + corner(two, 2.0 * UNSKEW) + corner([1; 3], 3.0 * UNSKEW);
        debug_assert!(self.offset.iter().all(|v| v.is_finite()));
        (32.0 * sum) as f32
    }
}

const MAX_LAYER_DISPLACEMENT: f32 = 1.75;
const NOISE_FREQUENCY: f32 = 0.125;
const MAX_RADIAL_THRESHOLD_REDUCTION: f32 = 0.25;

/// `LayeredOreFeature.place` for one blob of `size` around `origin`, in the order Create fills it.
pub fn place<G: Ground>(patterns: &[Pattern], size: i32, origin: [i32; 3], dice: &mut G) {
    let pattern = patterns[dice.int(patterns.len() as i32) as usize];
    let radius = size as f32 * 0.5;
    let bound = radius.ceil() as i32 - 1;
    let size = (size + 1) as f32;

    let mut rolled = Vec::new();
    let mut total = 0.0;
    let mut current = None;
    while total < size {
        let next = roll_next(pattern, current, dice);
        let [min, max] = pattern[next].size.map(|v| v as f32);
        let long = between(dice, min, max);
        rolled.push((next, long));
        total += long;
        current = Some(next);
    }

    // Each layer with how far out it reaches and where it starts along the stacking direction.
    let mut layers: Vec<(usize, f32, f32)> = Vec::with_capacity(rolled.len());
    let mut reached = -(total - size) * dice.float();
    for (layer, long) in rolled {
        let start = if layers.is_empty() { f32::NEG_INFINITY } else { reached * (2.0 / size) - 1.0 };
        reached += long;
        if reached < 0.0 {
            continue;
        }
        layers.push((layer, between(dice, 0.5, 1.0), start));
    }

    // Layers lie flat more often than they stand.
    let gy = between(dice, -1.0, 1.0).cbrt();
    let flat = (1.0 - gy * gy).sqrt();
    let theta = dice.float() * std::f32::consts::TAU;
    let (gx, gz) = (theta.cos() * flat, theta.sin() * flat);
    let displacement = Noise::new(dice);
    let edge = Noise::new(dice);

    for bz in -bound..=bound {
        for bx in -bound..=bound {
            for by in -bound..=bound {
                let [dx, dy, dz] = [bx, by, bz].map(|v| v as f32 / radius);
                let distance = dz * dz + dx * dx + dy * dy;
                if distance > 1.0 {
                    continue;
                }
                let pos = [origin[0] + bx, origin[1] + by, origin[2] + bz];
                let at = pos.map(|v| f64::from(v as f32 * NOISE_FREQUENCY));
                let ramp = gx * dx + gy * dy + gz * dz + displacement.at(at) * (MAX_LAYER_DISPLACEMENT / size);
                let index = layers.partition_point(|(_, _, start)| *start <= ramp).max(1) - 1;
                let (layer, reach, _) = layers[index];
                if distance > reach {
                    continue;
                }
                let worn = 1.0 - MAX_RADIAL_THRESHOLD_REDUCTION * (1.0 - edge.at(at)) / 2.0;
                if distance <= reach * worn {
                    if let Some(pair) = roll_block(&pattern[layer], dice) {
                        dice.put(pos, pair);
                    }
                }
            }
        }
    }
}

/// `Layer.rollBlock`.
fn roll_block(layer: &Layer, dice: &mut dyn Dice) -> Option<Pair> {
    match layer.blocks {
        [] => None,
        [only] => Some(*only),
        several => several.get(dice.int(several.len() as i32) as usize).copied(),
    }
}

/// Every block the patterns name, to look their keys up once.
pub fn blocks() -> Vec<&'static str> {
    let mut all: Vec<&str> =
        OVERWORLD.iter().chain(NETHER).flat_map(|pattern| pattern.iter()).flat_map(|layer| layer.blocks).flatten().copied().collect();
    all.sort_unstable();
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A small generator (the tests only need spread, not vanilla's numbers) and what it built.
    struct Lcg(u64, BTreeMap<[i32; 3], Pair>);

    impl Lcg {
        fn new(seed: u64) -> Self {
            Self(seed, BTreeMap::new())
        }
    }

    impl Ground for Lcg {
        fn put(&mut self, pos: [i32; 3], pair: Pair) {
            assert!(self.1.insert(pos, pair).is_none());
        }
    }

    impl Dice for Lcg {
        fn int(&mut self, bound: i32) -> i32 {
            (self.double() * f64::from(bound)) as i32
        }
        fn float(&mut self) -> f32 {
            self.double() as f32 * 0.999_999
        }
        fn double(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }
    }

    fn blob(patterns: &[Pattern], seed: u64) -> BTreeMap<[i32; 3], Pair> {
        let mut ground = Lcg::new(seed);
        place(patterns, 32, [100, 20, -300], &mut ground);
        ground.1
    }

    #[test]
    fn a_blob_stays_in_its_ball_and_has_layers() {
        for seed in 1..30 {
            let blob = blob(OVERWORLD, seed * 7919);
            // Half of a 16 block ball at the least, all of it at the most.
            assert!((2500..=17_200).contains(&blob.len()), "{}", blob.len());
            for [x, y, z] in blob.keys() {
                let d = [x - 100, y - 20, z + 300];
                assert!(d.iter().map(|v| v * v).sum::<i32>() <= 256 && d.iter().all(|v| v.abs() <= 15));
            }
            let kinds: std::collections::BTreeSet<Pair> = blob.values().copied().collect();
            assert!(kinds.len() >= 3, "{kinds:?}");
        }
    }

    #[test]
    fn neighbours_are_mostly_of_one_layer() {
        let blob = blob(&[LIMESTONE], 42);
        let (mut same, mut all) = (0, 0);
        for ([x, y, z], kind) in &blob {
            for next in [[x + 1, *y, *z], [*x, y + 1, *z], [*x, *y, z + 1]] {
                if let Some(other) = blob.get(&next) {
                    all += 1;
                    same += usize::from(other == kind);
                }
            }
        }
        assert!(same * 10 > all * 6, "{same} of {all}");
    }

    #[test]
    fn a_layer_never_follows_itself() {
        let mut dice = Lcg::new(9);
        let mut last = None;
        for _ in 0..500 {
            let next = roll_next(SCORCHIA_NETHER, last, &mut dice);
            assert_ne!(Some(next), last);
            last = Some(next);
        }
    }

    #[test]
    fn the_noise_is_smooth_and_bounded() {
        let noise = Noise::new(&mut Lcg::new(3));
        let mut last = noise.at([0.0; 3]);
        let (mut low, mut high) = (0.0_f32, 0.0_f32);
        for i in 1..4000 {
            let v = noise.at([f64::from(i) * 0.05, f64::from(i) * 0.02, 1.0]);
            assert!(v.abs() <= 1.0 && (v - last).abs() < 0.3, "{v} after {last}");
            (low, high, last) = (low.min(v), high.max(v), v);
        }
        assert!(low < -0.4 && high > 0.4);
        // On a corner of the lattice every part is nothing.
        assert_eq!(noise.at([0.0; 3]), 0.0);
    }

    #[test]
    fn the_configs_name_their_patterns() {
        assert_eq!(patterns("overworld").map(<[Pattern]>::len), Some(6));
        assert_eq!(patterns("nether").map(<[Pattern]>::len), Some(2));
        assert!(patterns("end").is_none());
        for stone in ["scoria", "crimsite", "asurine", "veridium", "limestone", "ochrum", "scorchia"] {
            assert!(blocks().contains(&format!("create:{stone}").as_str()), "{stone}");
        }
    }
}
