//! What an entity that lands on one of Create's blocks gets back: `updateEntityAfterFallOn` and `fallOn` of `SailBlock`,
//! `StickerBlock` and `SeatBlock` (a seat's softer fall is `rules::seat::fall_damage`). A bounce is a factor of the speed
//! it landed with; the game multiplies it by 0.8 for what isn't alive, as each of Create's does. No game types.
//!
//! Create's Sticker lets the fall hurt whether it bounces or not (`causeFallDamage` is outside the `if`), so it isn't here.

/// `SailBlock.bounce`.
pub const SAIL: f32 = 0.26;
/// `StickerBlock.bounceUp`.
pub const STICKER: f32 = 1.0;
/// `SeatBlock.updateEntityAfterFallOn`, as a bed's.
pub const SEAT: f32 = 0.66;

/// A dyed or white sail, not the bare frame.
fn is_sail(block: &str) -> bool {
    block.strip_prefix("create:").is_some_and(|path| path.ends_with("_sail"))
}

/// The share of its speed an entity keeps when it lands on `block`, or none if the block doesn't throw it back.
/// `faces_up`: the block's `facing` is up. `seated`: someone sits there (or it's an entity no seat takes).
pub fn restitution(block: &str, faces_up: bool, seated: bool) -> Option<f32> {
    if is_sail(block) {
        Some(SAIL)
    } else if block == "create:sticker" && faces_up {
        Some(STICKER)
    } else if seated && super::seat::colour_of_block(block).is_some() {
        Some(SEAT)
    } else {
        None
    }
}

/// `SailBlock.fallOn`: a fall onto cloth of a sail doesn't hurt (`super.fallOn(.., 0)`).
pub fn breaks_the_fall(block: &str) -> bool {
    is_sail(block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sails_catch_and_their_frame_does_not() {
        assert_eq!(restitution("create:white_sail", false, false), Some(SAIL));
        assert_eq!(restitution("create:light_blue_sail", true, false), Some(SAIL));
        assert_eq!(restitution("create:sail_frame", true, false), None);
        assert!(breaks_the_fall("create:red_sail"));
        assert!(!breaks_the_fall("create:sail_frame") && !breaks_the_fall("create:sticker"));
    }

    #[test]
    fn a_sticker_throws_back_only_upright() {
        assert_eq!(restitution("create:sticker", true, false), Some(STICKER));
        assert_eq!(restitution("create:sticker", false, false), None);
    }

    #[test]
    fn a_seat_throws_back_when_it_is_taken() {
        assert_eq!(restitution("create:red_seat", false, true), Some(SEAT));
        assert_eq!(restitution("create:red_seat", false, false), None);
        assert_eq!(restitution("create:shaft", true, true), None);
    }
}
