//! Players, mobs and other entities riding a belt (Belts III).
//!
//! Ported from Create 6.0.10 (`mc1.21.1/dev` at `4148fd8`, MIT): `BeltBlock.entityInside`
//! (who is taken), `BeltBlock.canTransportObjects`, `BeltMovementHandler.canBeTransported` and
//! `transportEntity` (how far each tick), and the `TransportedEntityInfo` lifetime that the
//! controller's tick keeps (`BeltBlockEntity.tick`).
//!
//! Create moves the entity itself each tick (`Entity.move(MoverType.SELF, movement)`), on the
//! client for the player. [`carry`] is that move and [`steps`] the calls it is made with. What is ridden
//! can't be moved so here: it gets the velocity that takes it as far through ground friction ([`push`]).

use crate::belt::{Part, Slope};
use crate::{Axis, Dir, Pos};

/// `transportEntity`'s "Too slow": a belt turning slower than this carries nothing.
pub const MIN_RPM: f32 = 1.0;
/// `Math.abs(diffCenter) > 48 / 64f`: further than this from the belt's line, an entity is no
/// longer on it.
pub const REACH_ACROSS: f64 = 48.0 / 64.0;
/// `transportEntity`'s "Not on top": the entity's feet must be this far above the belt block's base.
pub const MIN_HEIGHT: f64 = 0.25;
/// `top`: where the belt's flat part ends in the block, 13 pixels.
const TOP: f64 = 13.0 / 16.0;
/// The horizontal drag of an entity on the ground in a tick: block friction 0.6 times 0.91
/// (`LivingEntity.travel`).
pub const GROUND_FRICTION: f64 = 0.6 * 0.91;

/// The belt block an entity stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Belt {
    pub pos: Pos,
    pub facing: Dir,
    pub slope: Slope,
    pub part: Part,
    /// The belt's speed, RPM, signed (`BeltBlockEntity.getSpeed`).
    pub rpm: f32,
}

/// `BeltBlock.entityInside`'s first checks and `BeltMovementHandler.canBeTransported`: a player
/// who sneaks (unless disguised as a box, whom the caller counts as standing) or flies is not carried.
pub fn can_ride(sneaking: bool, flying: bool) -> bool {
    !sneaking && !flying
}

/// The block the entity's feet are in (`Entity.blockPosition`).
pub fn feet_cell(feet: [f64; 3]) -> Pos {
    feet.map(|v| v.floor() as i32)
}

/// The blocks an entity may be riding, the one Create would remember first (`TransportedEntityInfo.refresh`): the
/// one its feet are in, the one below for an entity that came down on it (`updateEntityAfterFallOn`), and the others
/// its box reaches into at its feet (`entityInside`). Higher ones carry nothing: it isn't on top of them.
pub fn cells_touched(feet: [f64; 3], min: [f64; 3], max: [f64; 3], on_ground: bool) -> Vec<Pos> {
    /// `Entity.checkInsideBlocks` shrinks the box by this.
    const INSIDE: f64 = 1.0e-7;
    let own = feet_cell(feet);
    let mut cells = vec![own];
    if on_ground {
        cells.push([own[0], own[1] - 1, own[2]]);
    }
    let low = |i: usize| (min[i] + INSIDE).floor() as i32;
    let high = |i: usize| (max[i] - INSIDE).floor() as i32;
    for z in low(2)..=high(2) {
        for x in low(0)..=high(0) {
            if [x, own[1], z] != own {
                cells.push([x, own[1], z]);
            }
        }
    }
    cells
}

/// `TransportedEntityInfo`: the belt block an entity last touched, and how many ticks ago.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Riding {
    pub pos: Pos,
    pub ticks: i32,
}

impl Riding {
    /// One tick: `touched` is the belt block the entity touches now, if any, `slope` how the belt at a block slopes.
    /// The block to be carried by, or none once the entity has left the belt (`leftTheBelt`): a flat one holds on for
    /// one tick more, a slope for three.
    pub fn tick(now: Option<Riding>, touched: Option<Pos>, slope: impl Fn(Pos) -> Option<Slope>) -> Option<Riding> {
        let riding = match touched {
            Some(pos) => Riding { pos, ticks: 0 },
            None => now?,
        };
        let limit = if slope(riding.pos)? == Slope::Horizontal { 1 } else { 3 };
        (riding.ticks <= limit).then_some(Riding { ticks: riding.ticks + 1, ..riding })
    }

    /// `info.ticksSinceLastCollision--`: something stands in the way, which the belt waits for.
    pub fn held(self) -> Riding {
        Riding { ticks: self.ticks - 1, ..self }
    }
}

/// One tick's carry, in blocks (`transportEntity`'s `movement`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carry {
    /// Create's move: along the belt, and up or down it on a slope (as many blocks up as along),
    /// plus the pull towards the belt's line.
    pub movement: [f64; 3],
    pub moving_up: bool,
    pub moving_down: bool,
    /// The entity is on the sloped part of the block (`onSlope`).
    pub on_slope: bool,
    /// `getBeltMovementSpeed`, blocks a tick, unsigned.
    pub speed: f64,
}

/// `BeltMovementHandler.transportEntity` for an entity with its feet at `feet` on `belt`: what it
/// is moved by this tick, or none where Create leaves it alone (too slow, not on top, too far
/// to the side, a belt that only turns).
///
/// `centered` adds the pull towards the belt's line, which Create adds only for an entity that isn't
/// walking (`livingEntity.zza == 0 && livingEntity.xxa == 0`).
pub fn carry(belt: &Belt, feet: [f64; 3], centered: bool) -> Option<Carry> {
    if !belt.slope.transports() || belt.rpm.abs() < MIN_RPM {
        return None;
    }
    let pos = belt.pos;
    let height = feet[1] - f64::from(pos[1]);
    // "Not on top": `entityIn.getY() - .25f < pos.getY()`.
    if height - MIN_HEIGHT < 0.0 {
        return None;
    }
    let axis = belt.facing.axis();
    let speed = f64::from(belt.rpm / 480.0);
    // `Direction.get(axis == Axis.X ? NEGATIVE : POSITIVE, axis)`.
    let along = if axis == Axis::X { Dir::West } else { Dir::South }.normal().map(f64::from);
    let mut movement = [along[0] * speed, 0.0, along[2] * speed];
    let diff_center = if axis == Axis::Z {
        f64::from(pos[0]) + 0.5 - feet[0]
    } else {
        f64::from(pos[2]) + 0.5 - feet[2]
    };
    if diff_center.abs() > REACH_ACROSS {
        return None;
    }
    // `onSlope`.
    let upward = belt.slope == Slope::Upward;
    let on_slope = belt.slope.is_diagonal()
        && (matches!(belt.part, Part::Middle | Part::Pulley)
            || (belt.part == if upward { Part::End } else { Part::Start } && height < TOP)
            || (belt.part == if upward { Part::Start } else { Part::End } && height > TOP));
    // `movementFacing`: along the axis, the positive way for a negative speed (not the way the
    // entity moves along z: the swap below makes up for it, as Create's does).
    let facing_positive = belt.facing.sign() > 0;
    let movement_positive = belt.rpm < 0.0;
    let same = movement_positive == facing_positive;
    let mut moving_down = on_slope && belt.slope == if same { Slope::Downward } else { Slope::Upward };
    let mut moving_up = on_slope && belt.slope == if same { Slope::Upward } else { Slope::Downward };
    if axis == Axis::Z {
        std::mem::swap(&mut moving_down, &mut moving_up);
    }
    let along_speed = movement[axis.index()].abs();
    if moving_up {
        movement[1] += along_speed;
    }
    if moving_down {
        movement[1] -= along_speed;
    }
    if centered {
        // `centeringDirection`: positive along the axis across the belt.
        let across = crate::belt::rotation_axis(belt.facing).index();
        movement[across] += diff_center * speed.abs().min(0.1) * 4.0;
    }
    Some(Carry { movement, moving_up, moving_down, on_slope, speed: speed.abs() })
}

/// The velocity to add to an entity that stands on ground so that, with the drag of `friction`
/// each tick, it travels `carry.movement` a tick: added every tick it settles at that speed
/// (`push / (1 - friction)`). Only the horizontal part is pushed: up a slope the entity climbs the
/// belt's stair-stepped collision as it is pushed against it, and down it falls onto the next step.
pub fn push(carry: &Carry, friction: f64) -> [f64; 3] {
    let share = 1.0 - friction;
    [carry.movement[0] * share, 0.0, carry.movement[2] * share]
}

/// The moves `transportEntity` makes one after another: up a slope it first presses the entity down, so that it stands
/// and steps up as it goes along; down one it goes along and then down.
pub fn steps(carry: &Carry) -> Vec<[f64; 3]> {
    /// `minVelocity`.
    const PRESS: f64 = 0.13;
    let [x, y, z] = carry.movement;
    if carry.moving_up {
        vec![[0.0, -y.abs().max(PRESS), 0.0], [x, 0.0, z]]
    } else if carry.moving_down {
        vec![[x, 0.0, z], [0.0, y, 0.0]]
    } else {
        vec![[x, y, z]]
    }
}

/// How far an entity still over a belt is lifted after [`steps`] (`movedPastEndingSlope`'s `setPos`).
pub fn lift(carry: &Carry) -> f64 {
    if carry.on_slope && !carry.moving_down { carry.movement[1] } else { 0.0 }
}

/// The box right ahead of an entity where another one stops it (`transportEntity`'s "Entity Collisions"), or none for a
/// belt fast enough to go through.
pub fn ahead(carry: &Carry, min: [f64; 3], max: [f64; 3]) -> Option<[[f64; 3]; 2]> {
    let length = carry.movement.iter().map(|v| v * v).sum::<f64>().sqrt();
    if carry.speed >= 0.5 || length < 1.0e-4 {
        return None;
    }
    let check = carry.movement.map(|v| v / length * 0.5);
    let a = [0, 1, 2].map(|i| min[i] + check[i] + check[i].abs());
    let b = [0, 1, 2].map(|i| max[i] + check[i] - check[i].abs());
    // A narrow entity's box is turned inside out by that, and the game's box sorts its corners.
    Some([[0, 1, 2].map(|i| a[i].min(b[i])), [0, 1, 2].map(|i| a[i].max(b[i]))])
}

/// `shouldIgnoreBlocking`: what hangs on a wall and what pistons pass through (`PushReaction.IGNORE`) doesn't stop a rider.
pub fn in_the_way(kind: &str) -> bool {
    !matches!(
        kind,
        "minecraft:item_frame"
            | "minecraft:glow_item_frame"
            | "minecraft:painting"
            | "minecraft:leash_knot"
            | "minecraft:area_effect_cloud"
            | "minecraft:marker"
            | "minecraft:interaction"
            | "minecraft:block_display"
            | "minecraft:item_display"
            | "minecraft:text_display"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn belt(facing: Dir, slope: Slope, part: Part, rpm: f32) -> Belt {
        Belt { pos: [10, 4, 10], facing, slope, part, rpm }
    }

    /// Feet on top of the block at the middle of its width, `height` up.
    fn on(b: &Belt, height: f64) -> [f64; 3] {
        [f64::from(b.pos[0]) + 0.5, f64::from(b.pos[1]) + height, f64::from(b.pos[2]) + 0.5]
    }

    #[test]
    fn a_flat_belt_moves_what_stands_on_it_at_its_speed_along_it() {
        // 48 RPM is a tenth of a block a tick; along x the top moves west at a positive speed
        // and along z south (`Direction.get(axis == X ? NEGATIVE : POSITIVE, axis)`).
        let east = belt(Dir::East, Slope::Horizontal, Part::Middle, 48.0);
        let c = carry(&east, on(&east, 0.8125), false).unwrap();
        assert!((c.movement[0] + 0.1).abs() < 1e-6 && c.movement[1] == 0.0 && c.movement[2] == 0.0);
        let south = belt(Dir::South, Slope::Horizontal, Part::Middle, 48.0);
        let c = carry(&south, on(&south, 0.8125), false).unwrap();
        assert!((c.movement[2] - 0.1).abs() < 1e-6 && c.movement[0] == 0.0);
        // A reversed belt runs the other way, and the facing doesn't matter along an axis.
        let back = belt(Dir::North, Slope::Horizontal, Part::Start, -48.0);
        let c = carry(&back, on(&back, 0.8125), false).unwrap();
        assert!((c.movement[2] + 0.1).abs() < 1e-6);
        assert!(!c.moving_up && !c.moving_down && !c.on_slope);
    }

    #[test]
    fn nothing_is_carried_when_too_slow_off_the_top_or_off_to_the_side() {
        let b = belt(Dir::South, Slope::Horizontal, Part::Middle, 0.5);
        assert!(carry(&b, on(&b, 0.8125), false).is_none());
        let b = belt(Dir::South, Slope::Horizontal, Part::Middle, 16.0);
        assert!(carry(&b, on(&b, 0.8125), false).is_some());
        // Feet lower than a quarter block above the block's base: not on top.
        assert!(carry(&b, on(&b, 0.2), false).is_none());
        assert!(carry(&b, on(&b, 0.25), false).is_some());
        // Further across than 48/64 from the belt's middle.
        let mut feet = on(&b, 0.8125);
        feet[0] += 0.76;
        assert!(carry(&b, feet, false).is_none());
        feet[0] -= 0.1;
        assert!(carry(&b, feet, false).is_some());
        // A belt that only turns carries nothing.
        for slope in [Slope::Vertical, Slope::Sideways] {
            let b = belt(Dir::South, slope, Part::Middle, 16.0);
            assert!(carry(&b, on(&b, 0.8125), false).is_none());
        }
    }

    #[test]
    fn a_sneaking_or_flying_player_is_not_carried() {
        assert!(can_ride(false, false));
        assert!(!can_ride(true, false));
        assert!(!can_ride(false, true));
    }

    #[test]
    fn on_a_slope_the_move_climbs_as_far_as_it_goes_along() {
        // Facing east and turning backwards (the top moves east), up: with the facing, so up.
        let up = belt(Dir::East, Slope::Upward, Part::Middle, -96.0);
        let c = carry(&up, on(&up, 0.8), false).unwrap();
        assert!(c.moving_up && !c.moving_down && c.on_slope);
        assert!((c.movement[0] - 0.2).abs() < 1e-6 && (c.movement[1] - 0.2).abs() < 1e-6, "{c:?}");
        // The same belt turning the other way takes things west, down the slope.
        let down = belt(Dir::East, Slope::Upward, Part::Middle, 96.0);
        let c = carry(&down, on(&down, 0.8), false).unwrap();
        assert!(c.moving_down && !c.moving_up);
        assert!((c.movement[0] + 0.2).abs() < 1e-6 && (c.movement[1] + 0.2).abs() < 1e-6);
        // Along z the top moves south at a positive speed: up a belt facing south.
        let south = belt(Dir::South, Slope::Upward, Part::Middle, 96.0);
        let c = carry(&south, on(&south, 0.8), false).unwrap();
        assert!(c.moving_up && c.movement[2] > 0.0 && c.movement[1] > 0.0);
        let north = belt(Dir::North, Slope::Upward, Part::Middle, 96.0);
        let c = carry(&north, on(&north, 0.8), false).unwrap();
        assert!(c.moving_down && c.movement[2] > 0.0 && c.movement[1] < 0.0);
        // A downward belt is the upward one the other way round.
        let downward = belt(Dir::South, Slope::Downward, Part::Middle, 96.0);
        assert!(carry(&downward, on(&downward, 0.8), false).unwrap().moving_down);
    }

    #[test]
    fn the_flat_half_of_a_sloped_end_block_does_not_climb() {
        // Upward, so its last block's flat half is the higher one: below the 13 pixel line the
        // entity is on the slope, above it on the flat top.
        let end = belt(Dir::East, Slope::Upward, Part::End, -96.0);
        assert!(carry(&end, on(&end, 0.5), false).unwrap().on_slope);
        assert!(!carry(&end, on(&end, 0.9), false).unwrap().on_slope);
        // The start block is the other way round.
        let start = belt(Dir::East, Slope::Upward, Part::Start, -96.0);
        assert!(!start_on_slope(&start, 0.5));
        assert!(start_on_slope(&start, 0.9));
    }

    fn start_on_slope(b: &Belt, height: f64) -> bool {
        carry(b, on(b, height), false).unwrap().on_slope
    }

    #[test]
    fn the_belt_pulls_a_still_entity_towards_its_line() {
        let b = belt(Dir::South, Slope::Horizontal, Part::Middle, 48.0);
        let mut feet = on(&b, 0.8125);
        feet[0] += 0.3;
        let free = carry(&b, feet, false).unwrap().movement;
        let pulled = carry(&b, feet, true).unwrap().movement;
        // Across the belt (x for a belt along z): towards the middle, by diff * min(speed, .1) * 4.
        assert_eq!(free[0], 0.0);
        assert!((pulled[0] + 0.3 * 0.1 * 4.0).abs() < 1e-6, "{pulled:?}");
        assert_eq!(pulled[2], free[2]);
        // Along x the pull is along z.
        let east = belt(Dir::East, Slope::Horizontal, Part::Middle, 48.0);
        let mut feet = on(&east, 0.8125);
        feet[2] -= 0.2;
        assert!(carry(&east, feet, true).unwrap().movement[2] > 0.0);
    }

    #[test]
    fn a_push_settles_the_entity_at_the_belts_speed_through_ground_drag() {
        let b = belt(Dir::South, Slope::Horizontal, Part::Middle, 96.0);
        let c = carry(&b, on(&b, 0.8125), false).unwrap();
        let kick = push(&c, GROUND_FRICTION);
        assert_eq!(kick[1], 0.0);
        // The entity's velocity each tick: pushed, moved, then dragged.
        let mut velocity = 0.0;
        let mut moved = 0.0;
        for _ in 0..200 {
            velocity += kick[2];
            moved = velocity;
            velocity *= GROUND_FRICTION;
        }
        assert!((moved - c.movement[2]).abs() < 1e-6, "{moved} against {}", c.movement[2]);
        // Nothing climbs by push: the slope's stairs do it.
        let up = belt(Dir::South, Slope::Upward, Part::Middle, 96.0);
        let c = carry(&up, on(&up, 0.8), false).unwrap();
        assert!(c.movement[1] > 0.0);
        assert_eq!(push(&c, GROUND_FRICTION)[1], 0.0);
    }

    /// A player's box with its feet at `feet`.
    fn bounds(feet: [f64; 3]) -> [[f64; 3]; 2] {
        [[feet[0] - 0.3, feet[1], feet[2] - 0.3], [feet[0] + 0.3, feet[1] + 1.8, feet[2] + 0.3]]
    }

    fn touched(feet: [f64; 3], on_ground: bool) -> Vec<Pos> {
        let [min, max] = bounds(feet);
        cells_touched(feet, min, max, on_ground)
    }

    #[test]
    fn the_feet_look_in_their_own_block_first_and_the_one_below_only_when_they_stand() {
        assert_eq!(touched([3.4, 5.8, -1.4], true), vec![[3, 5, -2], [3, 4, -2]]);
        assert_eq!(touched([3.4, 5.8, -1.4], false), vec![[3, 5, -2]]);
        // Over an edge the box reaches the next block at the same height.
        assert_eq!(touched([3.9, 5.8, 3.5], true), vec![[3, 5, 3], [3, 4, 3], [4, 5, 3]]);
        // Exactly up against it isn't in it.
        assert_eq!(touched([3.7, 5.8, 3.5], false), vec![[3, 5, 3]]);
    }

    #[test]
    fn a_belt_holds_on_to_what_left_it_for_a_moment() {
        for (slope, extra) in [(Slope::Horizontal, 1), (Slope::Upward, 3)] {
            let of = |_| Some(slope);
            let mut now = Riding::tick(None, Some([1, 2, 3]), of);
            assert_eq!(now, Some(Riding { pos: [1, 2, 3], ticks: 1 }));
            for _ in 0..extra {
                now = Riding::tick(now, None, of);
                assert!(now.is_some(), "{slope:?}");
            }
            assert_eq!(Riding::tick(now, None, of), None, "{slope:?}");
        }
        // Nothing ridden, and a belt that is gone.
        assert_eq!(Riding::tick(None, None, |_| Some(Slope::Horizontal)), None);
        assert_eq!(Riding::tick(None, Some([0, 0, 0]), |_| None), None);
        // Waiting for what is in the way doesn't count.
        assert_eq!(Riding { pos: [0, 0, 0], ticks: 1 }.held().ticks, 0);
    }

    #[test]
    fn a_slope_presses_down_before_it_climbs_and_lifts_after() {
        let up = belt(Dir::South, Slope::Upward, Part::Middle, 48.0);
        let c = carry(&up, on(&up, 0.8), false).unwrap();
        let moves = steps(&c);
        assert_eq!(moves[0], [0.0, -0.13, 0.0]);
        assert!((moves[1][2] - 0.1).abs() < 1e-6 && moves[1][1] == 0.0);
        assert!((lift(&c) - 0.1).abs() < 1e-6);
        let down = belt(Dir::South, Slope::Downward, Part::Middle, 48.0);
        let c = carry(&down, on(&down, 0.8), false).unwrap();
        let moves = steps(&c);
        assert!((moves[0][2] - 0.1).abs() < 1e-6 && (moves[1][1] + 0.1).abs() < 1e-6);
        assert_eq!(lift(&c), 0.0);
        let flat = belt(Dir::South, Slope::Horizontal, Part::Middle, 48.0);
        let c = carry(&flat, on(&flat, 0.8125), false).unwrap();
        assert_eq!(steps(&c), vec![c.movement]);
        assert_eq!(lift(&c), 0.0);
    }

    #[test]
    fn a_rider_looks_right_ahead_for_others() {
        let b = belt(Dir::South, Slope::Horizontal, Part::Middle, 48.0);
        let feet = on(&b, 0.8125);
        let [min, max] = bounds(feet);
        let [low, high] = ahead(&carry(&b, feet, false).unwrap(), min, max).unwrap();
        // From its own edge (0.3) to 0.7 ahead, as wide and high as it is.
        assert!((low[2] - feet[2] - 0.3).abs() < 1e-6 && (high[2] - feet[2] - 0.7).abs() < 1e-6, "{low:?} {high:?}");
        assert!((low[0] - min[0]).abs() < 1e-6 && (high[1] - max[1]).abs() < 1e-6);
        // Half a block a tick is too fast to stop for anyone.
        let fast = belt(Dir::South, Slope::Horizontal, Part::Middle, 240.0);
        assert!(ahead(&carry(&fast, feet, false).unwrap(), min, max).is_none());
        assert!(in_the_way("minecraft:pig") && !in_the_way("minecraft:painting"));
    }
}
