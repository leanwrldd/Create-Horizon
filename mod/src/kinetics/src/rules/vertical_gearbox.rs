//! Vertical Gearbox: which way `VerticalGearboxItem.updateCustomBlockEntityTag` turns the Gearbox
//! it places.

use crate::{Axis, Dir};

/// The gearbox's `axis` property: the axis the shaft ends beside it do not use (so they meet its
/// side shafts), or, with none, `player.getDirection().getClockWise().getAxis()`.
pub fn axis(preferred: Option<Axis>, player_facing: Dir) -> Axis {
    match preferred {
        None => player_facing.clockwise_about(Axis::Y).axis(),
        Some(Axis::X) => Axis::Z,
        Some(_) => Axis::X,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neighbouring_shaft_decides_the_axis() {
        assert_eq!(axis(Some(Axis::X), Dir::North), Axis::Z);
        assert_eq!(axis(Some(Axis::Z), Dir::East), Axis::X);
    }

    #[test]
    fn without_a_shaft_it_follows_the_player() {
        // Facing north, the clockwise side is east: the x axis.
        assert_eq!(axis(None, Dir::North), Axis::X);
        assert_eq!(axis(None, Dir::East), Axis::Z);
        assert_eq!(axis(None, Dir::South), Axis::X);
        assert_eq!(axis(None, Dir::West), Axis::Z);
    }
}
