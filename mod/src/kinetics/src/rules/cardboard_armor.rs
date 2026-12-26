//! The Cardboard Armour (`CardboardArmorHandler`, `CardboardArmorHandlerClient`, `CardboardArmorStealthOverlay`): whoever
//! sneaks in the full set is a cardboard box. The disguise test, the box's size and hop, which box it is, and the view
//! from inside.

/// `CardboardArmorItem`: the four pieces, head to feet.
pub const PIECES: [&str; 4] =
    ["create:cardboard_helmet", "create:cardboard_chestplate", "create:cardboard_leggings", "create:cardboard_boots"];

/// `AllPartialModels.PACKAGES_TO_HIDE_AS`: the boxes that aren't rare.
pub const BOXES: [&str; 4] = [
    "create:item/cardboard_package_12x12",
    "create:item/cardboard_package_10x12",
    "create:item/cardboard_package_10x8",
    "create:item/cardboard_package_12x10",
];

/// The sprite of the view from inside the box.
pub const VIEW: &str = "create:misc/package_blur";

/// How often a mob looks whether its target has become a box, in ticks, and how far from a box mobs are asked.
pub const FORGET_EVERY: i64 = 16;
pub const FORGET_WITHIN: f64 = 128.0;

/// `testForStealth`: crouching, not flying, and cardboard in all four slots.
pub fn disguised<S: AsRef<str>>(crouching: bool, flying: bool, worn: impl FnOnce() -> [Option<S>; 4]) -> bool {
    crouching
        && !flying
        && worn().iter().all(|piece| piece.as_ref().is_some_and(|piece| PIECES.contains(&piece.as_ref())))
}

/// `playerHitboxChangesWhenHidingAsBox`: width, height and eye height for a wearer whose usual width is `width` (0.6 times
/// their scale).
pub fn size(width: f32) -> [f32; 3] {
    [width, width * 0.8 / 0.6, width]
}

/// How high the box hops as it walks: `time` in ticks, `walking` the walk cycle's speed (four times the blocks a tick).
pub fn hop(time: f64, walking: f32) -> f32 {
    let swing = ((time % 256.0) as f32 / 2.0).cos().abs() * 2.0 / 16.0;
    swing.min(walking / 4.0 * 5.0)
}

/// Which box a player hides as, from a roll in `[0, 1)`.
pub fn pick(roll: f32) -> usize {
    ((roll * BOXES.len() as f32) as usize).min(BOXES.len() - 1)
}

/// `CardboardArmorStealthOverlay.opacity`: `LerpedFloat.linear().chase(0, 0.25, Chaser.EXP)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shade {
    now: f32,
    before: f32,
    target: f32,
}

impl Shade {
    pub const fn new() -> Self {
        Self { now: 0.0, before: 0.0, target: 0.0 }
    }

    pub fn tick(&mut self, hidden: bool) {
        self.before = self.now;
        self.now += (self.target - self.now) * 0.25;
        if (self.target - self.now).abs() < 1.0 / 512.0 {
            self.now = self.target;
        }
        self.target = if hidden { 1.0 } else { 0.0 };
    }

    /// The overlay's tint (`0xAARRGGBB`), or `None` when nothing shows.
    pub fn tint(&self, partial: f32) -> Option<u32> {
        let alpha = ((self.before + (self.now - self.before) * partial) * 255.0).round() as u32;
        (alpha > 0).then_some(alpha.min(255) << 24 | 0xFF_FFFF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_full_set_hides_and_only_crouching() {
        let full = || PIECES.map(Some);
        assert!(disguised(true, false, full));
        assert!(!disguised(false, false, full));
        assert!(!disguised(true, true, full));
        for missing in 0..4 {
            let mut worn = PIECES.map(Some);
            worn[missing] = None;
            assert!(!disguised(true, false, || worn));
            worn[missing] = Some("minecraft:leather_boots");
            assert!(!disguised(true, false, || worn));
        }
        // Standing, nothing is asked of the slots.
        assert!(!disguised::<&str>(false, false, || unreachable!()));
    }

    #[test]
    fn a_box_is_lower_than_a_block() {
        let [width, height, eyes] = size(0.6);
        assert_eq!((width, eyes), (0.6, 0.6));
        assert!((height - 0.8).abs() < 1e-6);
        assert!((size(1.2)[1] - 1.6).abs() < 1e-6);
    }

    #[test]
    fn the_box_hops_only_while_it_walks() {
        assert_eq!(hop(0.0, 0.0), 0.0);
        assert_eq!(hop(0.0, 1.0), 0.125);
        assert!((hop(0.0, 0.04) - 0.05).abs() < 1e-6);
        assert_eq!(hop(256.0, 1.0), 0.125);
        assert!(hop(std::f64::consts::PI, 1.0) < 1e-6);
    }

    #[test]
    fn every_roll_is_a_box() {
        assert_eq!([0.0, 0.3, 0.5, 0.99, 1.0].map(pick), [0, 1, 2, 3, 3]);
    }

    #[test]
    fn the_view_darkens_and_clears() {
        let mut shade = Shade::new();
        assert_eq!(shade.tint(0.5), None);
        shade.tick(true);
        assert_eq!(shade.tint(1.0), None);
        shade.tick(true);
        assert_eq!(shade.tint(1.0), Some(0x40FF_FFFF));
        assert_eq!(shade.tint(0.5), Some(0x20FF_FFFF));
        (0..40).for_each(|_| shade.tick(true));
        assert_eq!(shade.tint(0.0), Some(0xFFFF_FFFF));
        (0..40).for_each(|_| shade.tick(false));
        assert_eq!(shade.tint(0.0), None);
    }
}
