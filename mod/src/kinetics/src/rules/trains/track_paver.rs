//! `TrackPaver` and `TrackPlacement.paveTracks`: the block in the off hand is laid under the track that is placed. A slab goes down
//! doubled (and in halves where a curve climbs), a wall or a Metal Girder only at both sides of the straight runs, anything else as it
//! is. With a girder the curve is built with its own girders (`BezierConnection.hasGirder`, drawn by `GirderAngles`), which are paid
//! for as `paveCurve` counts them.
//!
//! No game types: the glue asks which spots are free and places the blocks.

use std::collections::HashSet;

use super::bezier::BezierConnection;
use super::track_paver_facts::REFUSED;
use super::vec::{Vec3, add, bezier, bezier_derivative, block_containing as containing, cross, normalize, scale, slerp, sub};
use crate::{Axis, Pos};

/// `AllBlocks.METAL_GIRDER`.
pub const GIRDER: &str = "create:metal_girder";
/// `AllItemTags.INVALID_FOR_TRACK_PAVING`.
const INVALID: [&str; 2] = ["create:metal_bracket", "create:wooden_bracket"];

/// Whether the block item `item` paves (`shouldPave`, and `paveTracks`' own refusals). `mod_entity`: a mod's block with a block entity.
pub fn paves(item: &str, mod_entity: bool) -> bool {
    !mod_entity && !INVALID.contains(&item) && REFUSED.binary_search(&item).is_err()
}

/// What sort of block `TrackPaver` has in hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Girder,
    Wall,
    Slab,
    Full,
}

impl Kind {
    /// `slab`: `defaultBlockState.hasProperty(SlabBlock.TYPE)`; `wall`: a `WallBlock`.
    pub fn of(item: &str, slab: bool, wall: bool) -> Self {
        match (item, slab, wall) {
            (GIRDER, ..) => Self::Girder,
            (_, true, _) => Self::Slab,
            (_, _, true) => Self::Wall,
            _ => Self::Full,
        }
    }

    /// `isWallLike`.
    fn wall_like(self) -> bool {
        matches!(self, Self::Girder | Self::Wall)
    }
}

/// One straight run to pave: `TrackPaver.paveStraight(level, startPos, direction, extent, ..)`.
#[derive(Clone, Copy, Debug)]
pub struct Straight {
    /// The block below the run's first track block (`pavePos.below()`).
    pub start: Pos,
    pub direction: Vec3,
    pub extent: i32,
}

/// The state a block goes down in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
    Default,
    /// A girder along a run that is along X or Z.
    Beam(Axis),
    Double,
    Bottom,
    Top,
}

impl Put {
    pub fn properties(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Default => &[],
            Self::Beam(Axis::X) => &[("axis", "x"), ("x", "true"), ("top", "false"), ("bottom", "false")],
            Self::Beam(_) => &[("axis", "z"), ("z", "true"), ("top", "false"), ("bottom", "false")],
            Self::Double => &[("type", "double")],
            Self::Bottom => &[("type", "bottom")],
            Self::Top => &[("type", "top")],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub pos: Pos,
    pub put: Put,
}

/// What a paving takes and does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pavement {
    pub spots: Vec<Spot>,
    /// `info.requiredPavement`: the items to pay.
    pub required: usize,
}

/// `if (Vec3.atLowerCornerOf(d.getNormal()).equals(direction))` over the horizontal directions: the axis of a run that points
/// along exactly one of them.
pub fn beam_axis(direction: Vec3) -> Option<Axis> {
    let [x, y, z] = direction;
    if y != 0.0 {
        return None;
    }
    if x.abs() == 1.0 && z == 0.0 {
        Some(Axis::X)
    } else if z.abs() == 1.0 && x == 0.0 {
        Some(Axis::Z)
    } else {
        None
    }
}

/// The blocks `paveStraight` puts something on: both sides of the run at each step, and unless it is a wall what is between them
/// (with the corners a diagonal run would leave open).
pub fn straight_spots(run: &Straight, wall_like: bool) -> Vec<Pos> {
    const DIAG_FILLER: f64 = 0.45_f32 as f64;
    let start = run.start.map(|v| f64::from(v) + 0.5);
    // `direction.cross(new Vec3(0, 1, 0))`, not normalised.
    let main_normal = cross(run.direction, [0.0, 1.0, 0.0]);
    let (side, ahead) = (normalize(main_normal), normalize(run.direction));
    let mut out: Vec<Pos> = Vec::new();
    let mut reach = |at: Vec3| {
        let pos = containing(at);
        if !out.contains(&pos) {
            out.push(pos);
        }
    };
    for i in 0..run.extent.max(0) {
        let main = add(start, scale(run.direction, f64::from(i)));
        reach(add(main, main_normal));
        reach(sub(main, main_normal));
        if wall_like {
            continue;
        }
        reach(main);
        for (there, along) in [(i < run.extent - 1, DIAG_FILLER), (i > 0, -DIAG_FILLER)] {
            for x in [DIAG_FILLER, -DIAG_FILLER] {
                if there {
                    reach(add(add(main, scale(side, x)), scale(ahead, along)));
                }
            }
        }
    }
    out
}

/// `paveCurve`'s `yLevels`: for each column the rails or the middle between them pass over, the lowest height a block below them has
/// to reach, in the world.
fn curve_columns(bc: &BezierConnection) -> Vec<([i32; 2], f64)> {
    let corner = bc.be_positions[0].map(f64::from);
    let local = |v: Vec3| add(sub(v, corner), [0.0, f64::from(3.0_f32 / 16.0), 0.0]);
    let (end1, end2) = (local(bc.starts[0]), local(bc.starts[1]));
    let handle = bc.handle_length();
    let (finish1, finish2) = (add(scale(bc.axes[0], handle), end1), add(scale(bc.axes[1], handle), end2));
    let [fn1, fn2] = bc.normals;
    let count = bc.segment_count();
    let mut out: Vec<([i32; 2], f64)> = Vec::new();
    for i in 0..count {
        let t = bc.segment_t(i) + 0.5 / count as f32;
        let result = bezier(end1, end2, finish1, finish2, t);
        let derivative = normalize(bezier_derivative(end1, end2, finish1, finish2, t));
        let face_normal = if fn1 == fn2 { fn1 } else { slerp(t, fn1, fn2) };
        let normal = scale(normalize(cross(face_normal, derivative)), f64::from(0.97_f32));
        let below = add(result, scale(face_normal, -1.125));
        for at in [add(below, normal), sub(below, normal), below] {
            let pos = containing(at);
            let key = [pos[0] + bc.be_positions[0][0], pos[2] + bc.be_positions[0][2]];
            let y = at[1] + corner[1];
            match out.iter_mut().find(|(k, _)| *k == key) {
                Some((_, lowest)) => *lowest = lowest.min(y),
                None => out.push((key, y)),
            }
        }
    }
    out
}

/// `paveCurve` for a wall-like block that is a girder: nothing is placed, the cost is the curve's own girders.
pub fn curve_cost(segment_count: usize) -> usize {
    segment_count.div_ceil(2) * 2
}

/// `paveTracks`: the runs (end 1's then end 2's, each `extent` long, plus one when a curve joins them), then the curve. `free` is
/// `placeBlockIfFree`'s test (not that block already, and replaceable). A spot is visited once, free or not, as the shared
/// `visited` set does.
pub fn pave(runs: &[Straight], kind: Kind, curve: Option<&BezierConnection>, free: impl Fn(Pos) -> bool) -> Pavement {
    let mut visited: HashSet<Pos> = HashSet::new();
    let mut out = Pavement::default();
    for run in runs {
        let put = match kind {
            Kind::Girder => beam_axis(run.direction).map_or(Put::Default, Put::Beam),
            Kind::Slab => Put::Double,
            Kind::Wall | Kind::Full => Put::Default,
        };
        for pos in straight_spots(run, kind.wall_like()) {
            if visited.insert(pos) && free(pos) {
                out.spots.push(Spot { pos, put });
                out.required += if kind == Kind::Slab { 2 } else { 1 };
            }
        }
    }
    let Some(bc) = curve else { return out };
    match kind {
        Kind::Girder => out.required += curve_cost(bc.segment_count()),
        Kind::Wall => {}
        Kind::Slab | Kind::Full => {
            for ([x, z], y) in curve_columns(bc) {
                let floor = y.floor();
                let half = kind == Kind::Slab && y - floor >= 0.5;
                let pos = [x, floor as i32 + i32::from(half), z];
                if !visited.insert(pos) {
                    continue;
                }
                if free(pos) {
                    let put = match (half, kind) {
                        (true, _) => Put::Bottom,
                        (_, Kind::Slab) => Put::Double,
                        _ => Put::Default,
                    };
                    out.spots.push(Spot { pos, put });
                    // `!placeSlab ? 2 : 1`: in Create a full block under a curve costs two as well.
                    out.required += if half { 1 } else { 2 };
                }
                let below = [x, pos[1] - 1, z];
                if half && visited.insert(below) && free(below) {
                    out.spots.push(Spot { pos: below, put: Put::Top });
                    out.required += 1;
                }
            }
        }
    }
    out
}

/// What `TrackPlacement.tryConnect` takes of the off-hand item's stacks: first from the inventory's slots, then (`j == size + 1`)
/// the off hand: how many come out of the off hand, given `required`, what the inventory has and what the off hand has.
/// `None` when there are too few (`not_enough_pavement`).
pub fn off_hand_share(required: usize, in_inventory: usize, in_off_hand: usize) -> Option<usize> {
    if in_inventory + in_off_hand < required {
        return None;
    }
    Some(required.saturating_sub(in_inventory))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::trains::track_block::curve_start;

    #[test]
    fn a_curve_costs_two_girders_for_every_track_it_costs() {
        // `getGirderItemCost`: `getTrackItemCost() * 2`, `(segments + 1) / 2` tracks.
        assert_eq!(curve_cost(10), 10);
        assert_eq!(curve_cost(11), 12);
        assert_eq!(curve_cost(1), 2);
        assert_eq!(curve_cost(0), 0);
    }

    #[test]
    fn a_run_along_x_has_girders_at_both_sides() {
        let run = Straight { start: [10, 63, 10], direction: [1.0, 0.0, 0.0], extent: 3 };
        let spots = straight_spots(&run, true);
        // cross((1,0,0), up) = (0,0,1): one block either side of each of the three.
        assert_eq!(spots.len(), 6);
        for x in 10..13 {
            assert!(spots.contains(&[x, 63, 9]) && spots.contains(&[x, 63, 11]), "{spots:?}");
        }
        assert_eq!(beam_axis(run.direction), Some(Axis::X));
        assert_eq!(beam_axis([0.0, 0.0, -1.0]), Some(Axis::Z));
        assert_eq!(beam_axis([1.0, 0.0, 1.0]), None);
    }

    #[test]
    fn the_two_ends_share_what_they_have_visited_and_a_taken_spot_costs_nothing() {
        // Two runs side by side touch the same blocks between them.
        let a = Straight { start: [0, 5, 0], direction: [1.0, 0.0, 0.0], extent: 2 };
        let b = Straight { start: [0, 5, 2], direction: [1.0, 0.0, 0.0], extent: 2 };
        let all = pave(&[a, b], Kind::Girder, None, |_| true);
        // a: z -1 and 1; b: z 1 and 3: z = 1 only once (2 x 2 + 2 x 2 - 2).
        assert_eq!(all.spots.len(), 6);
        assert_eq!(all.required, 6);
        // A block already there costs nothing and places nothing.
        let some = pave(&[a], Kind::Girder, None, |p| p != [0, 5, 1]);
        assert_eq!(some.required, 3);
        // The curve adds its own.
        let bc = curve([0, 64, 0], [9, 64, 9]);
        assert_eq!(pave(&[a], Kind::Girder, Some(&bc), |_| true).required, 4 + curve_cost(bc.segment_count()));
        assert_eq!(pave(&[a], Kind::Wall, Some(&bc), |_| true).required, 4, "nothing under a curve for a wall");
    }

    /// A quarter turn from X to Z.
    fn curve(from: Pos, to: Pos) -> BezierConnection {
        let (x, z) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let up = [0.0, 1.0, 0.0];
        let starts = [curve_start(from, x), curve_start(to, scale(z, -1.0))];
        BezierConnection::new([from, to], starts, [x, scale(z, -1.0)], [up, up], true, false, "create:andesite")
    }

    #[test]
    fn what_paves() {
        assert!(paves("minecraft:stone", false) && paves("minecraft:oak_fence", false) && paves("create:andesite_casing", false));
        for refused in ["minecraft:chest", "minecraft:torch", "minecraft:powder_snow", "create:metal_bracket"] {
            assert!(!paves(refused, false), "{refused}");
        }
        assert!(!paves("create:depot", true));
        assert!(REFUSED.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(Kind::of(GIRDER, false, false), Kind::Girder);
        assert_eq!(Kind::of("minecraft:oak_slab", true, false), Kind::Slab);
        assert_eq!(Kind::of("minecraft:brick_wall", false, true), Kind::Wall);
    }

    #[test]
    fn a_full_run_is_three_wide_and_a_slab_costs_two() {
        let run = Straight { start: [10, 63, 10], direction: [1.0, 0.0, 0.0], extent: 3 };
        let full = pave(&[run], Kind::Full, None, |_| true);
        assert_eq!((full.spots.len(), full.required), (9, 9));
        assert!(full.spots.iter().all(|s| s.put == Put::Default && s.pos[1] == 63));
        let slab = pave(&[run], Kind::Slab, None, |_| true);
        assert_eq!((slab.spots.len(), slab.required), (9, 18));
        // A diagonal run fills the corners between its steps.
        let diagonal = Straight { start: [0, 63, 0], direction: [1.0, 0.0, 1.0], extent: 2 };
        let spots = straight_spots(&diagonal, false);
        assert!(spots.contains(&[1, 63, 0]) && spots.contains(&[0, 63, 1]), "{spots:?}");
    }

    #[test]
    fn a_level_curve_is_paved_right_below() {
        let bc = curve([0, 64, 0], [9, 64, 9]);
        let full = pave(&[], Kind::Full, Some(&bc), |_| true);
        assert!(full.spots.len() > 25, "{}", full.spots.len());
        assert!(full.spots.iter().all(|s| s.pos[1] == 63 && s.put == Put::Default), "{:?}", full.spots);
        assert_eq!(full.required, full.spots.len() * 2);
        assert!(pave(&[], Kind::Slab, Some(&bc), |_| true).spots.iter().all(|s| s.put == Put::Double));
    }

    #[test]
    fn a_climbing_curve_takes_half_slabs() {
        let (x, up) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let (from, to) = ([0, 64, 0], [16, 67, 0]);
        let starts = [curve_start(from, x), curve_start(to, scale(x, -1.0))];
        let bc = BezierConnection::new([from, to], starts, [x, scale(x, -1.0)], [up, up], true, false, "create:andesite");
        let slab = pave(&[], Kind::Slab, Some(&bc), |_| true);
        let bottoms: Vec<Pos> = slab.spots.iter().filter(|s| s.put == Put::Bottom).map(|s| s.pos).collect();
        assert!(!bottoms.is_empty());
        for pos in bottoms {
            assert!(slab.spots.contains(&Spot { pos: [pos[0], pos[1] - 1, pos[2]], put: Put::Top }), "{pos:?}");
        }
        assert_eq!(slab.required, slab.spots.iter().map(|s| if s.put == Put::Double { 2 } else { 1 }).sum::<usize>());
    }

    #[test]
    fn what_the_inventory_lacks_comes_from_the_off_hand() {
        assert_eq!(off_hand_share(10, 4, 20), Some(6));
        assert_eq!(off_hand_share(10, 40, 20), Some(0));
        assert_eq!(off_hand_share(10, 4, 5), None);
    }
}
