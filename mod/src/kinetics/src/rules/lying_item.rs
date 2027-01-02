//! How an item lies on a belt, a depot and the like (`BeltRenderer.renderItem`, `DepotRenderer.renderItem`,
//! `BeltHelper.isItemUpright`): a block in a small heap, a package full size, a bottle or a bucket on end facing the
//! viewer, anything else flat in a fan.

/// How an item is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// `BakedModel.isGui3d`: a model with a shape of its own, not a flat picture.
    pub solid: bool,
    /// `BeltHelper.isItemUpright`.
    pub upright: bool,
    /// `PackageItem.isPackage`.
    pub package: bool,
}

/// Whether NeoForge gives the item a fluid handler: the plain buckets (`BucketItem` itself, so none with an animal or powder
/// snow) and the milk bucket, whose fluid Create turns on.
pub fn holds_fluid(item: &str) -> bool {
    let name = item.rsplit(':').next().unwrap_or(item);
    const OTHER: [&str; 8] =
        ["powder_snow", "cod", "salmon", "pufferfish", "tropical_fish", "axolotl", "tadpole", "sulfur_cube"];
    name == "bucket" || name.strip_suffix("_bucket").is_some_and(|what| !OTHER.contains(&what))
}

/// `TransportedItemStack`'s angle for an item saved with `angle` (any of 360): an upright one faces ahead, a package lies nearly
/// square.
pub fn angle(look: Look, angle: i32) -> i32 {
    if look.upright {
        180
    } else if look.package {
        angle.rem_euclid(360) / 90 * 90 + angle.rem_euclid(20) - 10
    } else {
        angle
    }
}

/// How far aside of its saved place the item lies for that angle (`getTargetSideOffset`).
pub fn side_shift(saved: i32, shown: i32) -> f32 {
    (shown - saved) as f32 / (360.0 * 3.0)
}

/// The copies drawn after the first: `Mth.log2` of the count, halved.
pub fn more_copies(count: u32) -> u32 {
    count.max(1).ilog2() / 2
}

/// `ShadowRenderHelper.renderShadow(ms, buffer, .75f, .2f)`: the shadow under an item on a belt, half as wide as this on each side
/// and this far over the pose its item lies at.
pub const SHADOW_RADIUS: f32 = 0.2;
pub const SHADOW_LIFT: f32 = -1.0 / 8.0 + 0.005;
/// The side of the shadow's picture, in pixels.
pub const SHADOW_SIDE: u32 = 64;

/// The shadow's picture, four bytes a pixel: a black disc that nearly fills it, as strong as `renderShadow` draws the game's
/// `misc/shadow.png` (half of .75).
pub fn shadow_picture() -> Vec<u8> {
    const STRENGTH: f32 = 0.75 / 2.0;
    const DISC: f32 = 30.5;
    let middle = SHADOW_SIDE as f32 / 2.0;
    let pixel = |i: u32| {
        let (x, y) = ((i % SHADOW_SIDE) as f32 + 0.5 - middle, (i / SHADOW_SIDE) as f32 + 0.5 - middle);
        let cover = (DISC - x.hypot(y) + 0.5).clamp(0.0, 1.0);
        [0, 0, 0, (cover * STRENGTH * 255.0).round() as u8]
    };
    (0..SHADOW_SIDE * SHADOW_SIDE).flat_map(pixel).collect()
}

/// The game's drawing of an item entity `age` ticks old (`ItemEntityRenderer`): how far up it bobs, and its turn in degrees. A
/// flat item stands a sixteenth over its place, as does a block's small cube.
pub fn floating(solid: bool, age: f32) -> (f32, f32) {
    let bob = (age / 10.0).sin() * 0.1 + 0.1;
    (bob + if solid { 0.0 } else { 3.0 / 16.0 }, (age / 20.0).to_degrees())
}

/// Which way the viewer of a Ponder scene turned by `yaw` degrees looks, as [`facing_viewer`] takes it.
pub fn scene_view(yaw: f32) -> [f64; 3] {
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    [-sin, 0.0, cos]
}

/// The turn about the vertical, in degrees, that has an upright item face a viewer `to_item` away from it.
pub fn facing_viewer(to_item: [f64; 3]) -> f32 {
    (to_item[0].atan2(to_item[2]) as f32).to_degrees() + 180.0
}

/// `java.util.Random`, for the scatter of a block item's copies.
pub struct JavaRandom(u64);

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5_DEEC_E66D;
    const MASK: u64 = (1 << 48) - 1;

    pub fn new(seed: i64) -> Self {
        JavaRandom((seed as u64 ^ Self::MULTIPLIER) & Self::MASK)
    }

    pub fn next_float(&mut self) -> f32 {
        self.0 = (self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB)) & Self::MASK;
        (self.0 >> 24) as u32 as f32 / (1 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shadow_is_a_faint_black_disc() {
        let picture = shadow_picture();
        assert_eq!(picture.len(), 64 * 64 * 4);
        let at = |x: usize, y: usize| &picture[(y * 64 + x) * 4..][..4];
        assert_eq!(at(32, 32), [0, 0, 0, 96]);
        assert_eq!(at(3, 32), [0, 0, 0, 96]);
        assert_eq!(at(0, 32)[3], 0);
        assert_eq!(at(8, 8)[3], 0);
    }

    const FLAT: Look = Look { solid: false, upright: false, package: false };

    #[test]
    fn plain_buckets_hold_a_fluid() {
        for item in ["minecraft:bucket", "minecraft:water_bucket", "minecraft:milk_bucket", "create:honey_bucket"] {
            assert!(holds_fluid(item), "{item}");
        }
        for item in ["minecraft:powder_snow_bucket", "minecraft:cod_bucket", "minecraft:stone", "minecraft:potion"] {
            assert!(!holds_fluid(item), "{item}");
        }
    }

    #[test]
    fn an_upright_item_lies_in_the_middle_and_a_package_nearly_square() {
        let upright = Look { upright: true, ..FLAT };
        assert_eq!((angle(FLAT, 77), angle(upright, 77)), (77, 180));
        let side = (77 - 180) as f32 / 1080.0;
        assert!((side + side_shift(77, 180)).abs() < 1e-6);
        let package = Look { package: true, solid: true, ..FLAT };
        for saved in 0..360 {
            let off = (angle(package, saved) + 45).rem_euclid(90) - 45;
            assert!((-10..10).contains(&off), "{saved}");
        }
    }

    #[test]
    fn an_upright_item_turns_to_the_viewer() {
        // The viewer stands south of it, then east.
        assert!((facing_viewer([0.0, 0.0, -2.0]) - 360.0).abs() < 1e-3);
        assert!((facing_viewer([-2.0, 1.0, 0.0]) - 90.0).abs() < 1e-3);
    }

    #[test]
    fn an_upright_item_of_a_scene_turns_with_the_view() {
        // Seen from the north, then with the scene turned a quarter.
        assert!((facing_viewer(scene_view(0.0)) - 180.0).abs() < 1e-3);
        assert!((facing_viewer(scene_view(90.0)) - 90.0).abs() < 1e-3);
    }

    #[test]
    fn an_item_in_the_air_bobs_and_turns() {
        assert_eq!(floating(true, 0.0), (0.1, 0.0));
        assert_eq!(floating(false, 0.0).0, 0.1 + 0.1875);
        assert!((floating(true, 20.0).1 - 57.295_78).abs() < 1e-3);
    }

    #[test]
    fn copies_grow_with_the_count() {
        assert_eq!([0, 1, 3, 4, 16, 64].map(more_copies), [0, 0, 0, 1, 2, 3]);
    }

    #[test]
    fn java_random_matches_java() {
        // `new Random(0).nextFloat()`, twice.
        let mut r = JavaRandom::new(0);
        assert_eq!((r.next_float(), r.next_float()), (0.730_967_76, 0.831_441));
    }
}
