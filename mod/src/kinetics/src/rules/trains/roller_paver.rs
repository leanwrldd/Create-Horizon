//! The ground under the track that a Mechanical Roller on a train rolls over: `RollerMovementBehaviour.createHeightProfileForTracks`,
//! `TrackPaverV2` and `PaveTask`. A scout starts where the carriage's first bogey is, goes to where the Roller is and two blocks on;
//! every edge it runs along gives the cells beneath it, as far aside as the Roller sits, with the height to pave them at. Ported from
//! Create (MIT, the Creators of Create).
//!
//! No game types: the glue is `machines/roller_actor.rs`.

use std::collections::BTreeMap;

use super::bezier::BezierConnection;
use super::graph::TrackEdge;
use super::network::TrackGraph;
use super::travelling_point::{Listeners, SteerDirection, TrackSelector, TravellingPoint};
use super::vec::{
    Vec3, add, bezier, bezier_derivative, block_containing, center_of, cross, floor, length, normalize, scale, slerp, sub,
};
use crate::{Axis, Dir, Pos};

/// `PaveTask.heightValues`: each column's height; `.5` more where a slab goes on top.
pub type Heights = BTreeMap<(i32, i32), f32>;

/// Where a Roller sits in its carriage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    /// The Roller's block, from the first bogey's.
    pub local: Pos,
    /// The Roller's own facing.
    pub facing: Dir,
    /// The first bogey's `AXIS` (`X` for any other block).
    pub axis: Axis,
    /// `CarriageContraptionEntity.getInitialOrientation`.
    pub orientation: Dir,
}

impl Seat {
    /// `(widthWiseOffset, lengthWiseOffset)`: how far aside of the track and how far along it from the bogey.
    fn offsets(&self) -> (f64, f64) {
        let step: i32 = self.orientation.normal().iter().sum();
        let (wide, long) = match self.axis {
            Axis::X => (-self.local[2], -self.local[0]),
            Axis::Y => (0, 0),
            Axis::Z => (-self.local[0], self.local[2]),
        };
        let beside = i32::from(self.facing == self.orientation.clockwise_about(Axis::Y));
        (f64::from(wide * step), f64::from(long * step - 1 + beside))
    }
}

/// `createHeightProfileForTracks`: the columns under the Roller on `graph`, `bogey` being the first bogey's trailing point.
pub fn profile(graph: &TrackGraph, bogey: &TravellingPoint, seat: &Seat, dimension: u32) -> Heights {
    let (wide, long) = seat.offsets();
    let mut heights = Heights::new();
    let mut scout = TravellingPoint { blocked: false, upside_down: false, ..bogey.clone() };
    let mut steer = TrackSelector::steer(SteerDirection::None, [0.0, 1.0, 0.0]);
    scout.travel(graph, long + 1.0, &mut steer, &mut Listeners::default());
    let mut paved = |edge: &TrackEdge, from: f64, to: f64| {
        if !edge.is_inter_dimensional() && edge.loc1.dimension == dimension {
            pave(&mut heights, wide, graph, edge, from, to);
        }
    };
    scout.travel(graph, 2.0, &mut steer, &mut Listeners { traversed: Some(&mut paved), ..Listeners::default() });
    for height in heights.values_mut() {
        *height += seat.local[1] as f32;
    }
    heights
}

/// The cells a profile paves, and whether a slab goes on top of each.
pub fn anchors(heights: &Heights) -> Vec<(Pos, bool)> {
    heights
        .iter()
        .map(|((x, z), height)| {
            let height = f64::from(*height);
            ([*x, floor(height), *z], height > height.floor() + 0.45)
        })
        .collect()
}

/// `TrackPaverV2.pave`.
fn pave(heights: &mut Heights, wide: f64, graph: &TrackGraph, edge: &TrackEdge, from: f64, to: f64) {
    if let Some(turn) = &edge.turn {
        pave_curve(heights, wide, turn, from, to);
        return;
    }
    let diff = sub(edge.loc2.location(), edge.loc1.location());
    let direction = diff.map(|v| v.clamp(-1.0, 1.0));
    let extent = ((to - from) / length(direction) + 0.5).floor() as i32;
    let whole = edge.length();
    let near = f64::from(1.0_f32 / 16.0);
    let at = edge.position(Some(graph), from.max(near).min(whole - near) / whole);
    let start = block_containing(sub(at, [0.0, if diff[1] != 0.0 { 1.0 } else { 0.5 }, 0.0]));
    pave_straight(heights, wide, start, direction, extent);
}

/// `TrackPaverV2.paveStraight`.
fn pave_straight(heights: &mut Heights, wide: f64, start: Pos, direction: Vec3, extent: i32) {
    let mut put = |at: Vec3| {
        let [x, y, z] = block_containing(at);
        heights.insert((x, z), y as f32);
    };
    let normal = cross(direction, [0.0, 1.0, 0.0]);
    let diagonal = length([direction[0], 0.0, direction[2]]) > 1.125;
    let flip = if wide > 0.0 { 1 } else { -i32::from(wide < 0.0) };
    let shrink = if diagonal { f64::from(std::f32::consts::SQRT_2) } else { 1.0 };
    let steps = |r: f64| ((r / shrink).abs() * 2.0 + 0.5) as i32;
    let (current, next) = (steps(wide), steps(wide + f64::from(flip)));
    for i in 0..extent {
        let main = add(center_of(start), scale(direction, f64::from(i)));
        let aside = |by: i32| add(main, scale(normal, f64::from(flip * by)));
        if !diagonal {
            put(aside(current / 2));
            continue;
        }
        if current % 2 == 1 || next % 2 == 0 {
            for side in [1.0, -1.0] {
                let off = add(scale(normalize(direction), side), scale(normalize(normal), f64::from(flip)));
                put(add(aside(current / 2), scale(off, 0.5)));
            }
        }
        if current % 2 == 0 || next % 2 == 1 {
            put(aside(if current % 2 == 1 { (current + 1) / 2 } else { current / 2 }));
        }
    }
}

/// `TrackPaverV2.paveCurve`.
fn pave_curve(heights: &mut Heights, wide: f64, curve: &BezierConnection, from: f64, to: f64) {
    let base = curve.be_positions[0];
    let (r1, r2) = (-wide - 0.575, -wide + 0.575);
    let [start, end] = curve.starts.map(|at| add(sub(at, base.map(f64::from)), [0.0, 3.0 / 16.0, 0.0]));
    let start_handle = add(scale(curve.axes[0], curve.handle_length()), start);
    let end_handle = add(scale(curve.axes[1], curve.handle_length()), end);
    // The two edges of the strip at `t`, and the middle of it.
    let strip = |t: f32| {
        let normal = if curve.normals[0] == curve.normals[1] { curve.normals[0] } else { slerp(t, curve.normals[0], curve.normals[1]) };
        let along = normalize(bezier_derivative(start, end, start_handle, end_handle, t));
        let across = normalize(cross(normal, along));
        let middle = add(bezier(start, end, start_handle, end_handle, t), scale(normal, f64::from(-1.175_f32)));
        (add(middle, scale(across, r2)), add(middle, scale(across, r1)), middle)
    };
    let (segments, lut) = (curve.segment_count(), curve.step_lut());
    let at = |i: usize| if i == segments { 1.0 } else { i as f32 * lut[i] / segments as f32 };
    let (from, to) = (from / curve.length(), to / curve.length());
    let mut levels: BTreeMap<(i32, i32), f64> = BTreeMap::new();
    for i in 0..segments {
        let (t, t1) = (at(i), at(i + 1));
        if f64::from(t1) < from || f64::from(t) > to {
            continue;
        }
        let ((a, d, middle), (b, c, middle1)) = (strip(t), strip(t1));
        let y = (middle[1] + middle1[1]) / 2.0;
        let span = |axis: usize| {
            let values = [a, b, c, d].map(|corner| corner[axis]);
            let low = values.into_iter().fold(f64::MAX, f64::min);
            let high = values.into_iter().fold(f64::MIN, f64::max);
            floor(low)..=floor(high)
        };
        let flat = |corner: Vec3| [corner[0] as f32, corner[2] as f32];
        let [a, b, c, d] = [a, b, c, d].map(flat);
        for x in span(0) {
            for z in span(2) {
                let p = [x as f32 + 0.5, z as f32 + 0.5];
                if in_triangle(a, b, c, p) || in_triangle(a, c, d, p) {
                    let level = levels.entry((x, z)).or_insert(y);
                    *level = level.min(y);
                }
            }
        }
    }
    for ((x, z), y) in levels {
        let half = if y - y.floor() >= 0.5 { 0.5 } else { 0.0 };
        heights.insert((x + base[0], z + base[2]), (floor(y) + base[1]) as f32 + half);
    }
}

/// `TrackPaverV2.isInTriangle`.
fn in_triangle(a: [f32; 2], b: [f32; 2], c: [f32; 2], p: [f32; 2]) -> bool {
    let (pcx, pcy) = (p[0] - c[0], p[1] - c[1]);
    let (cbx, bcy) = (c[0] - b[0], b[1] - c[1]);
    let d = bcy * (a[0] - c[0]) + cbx * (a[1] - c[1]);
    let s = bcy * pcx + cbx * pcy;
    let t = (c[1] - a[1]) * pcx + (a[0] - c[0]) * pcy;
    if d < 0.0 { s <= 0.0 && t <= 0.0 && s + t >= d } else { s >= 0.0 && t >= 0.0 && s + t <= d }
}

#[cfg(test)]
mod tests {
    use super::super::graph::{DiscoveredLocation, TrackNodeLocation, Uuid};
    use super::super::network::RailNetworks;
    use super::*;

    /// One edge from `a` to `b`, and a point on it.
    fn rail(a: Vec3, b: Vec3, turn: Option<BezierConnection>, at: f64) -> (RailNetworks, Uuid, TravellingPoint) {
        let mut nets = RailNetworks::new();
        let graph = nets.new_graph();
        let id = graph.id;
        nets.put_graph_with_default_group(graph);
        let spot = |v: Vec3| DiscoveredLocation::new(0, v).with_normal([0.0, 1.0, 0.0]);
        nets.create_node_if_absent(id, &spot(a));
        nets.create_node_if_absent(id, &spot(b));
        nets.connect_nodes(id, &spot(a), &spot(b), turn);
        let node = |v: Vec3| nets.graphs[&id].locate_node(&TrackNodeLocation::new(v, 0)).unwrap().net_id;
        let point = TravellingPoint::new(node(a), node(b), at, false);
        (nets, id, point)
    }

    fn seat(local: Pos) -> Seat {
        Seat { local, facing: Dir::East, axis: Axis::X, orientation: Dir::East }
    }

    #[test]
    fn straight_track_is_paved_under_the_roller() {
        // Track at y 64 along z 0.5: the block under it is 63.
        let (nets, id, point) = rail([0.0, 64.0, 0.5], [30.0, 64.0, 0.5], None, 10.0);
        let graph = &nets.graphs[&id];
        let on = |local: Pos| profile(graph, &point, &seat(local), 0).into_iter().collect::<Vec<_>>();
        // `-1` then `+1`: the two blocks from the bogey on.
        assert_eq!(on([0, 0, 0]), vec![((10, 0), 63.0), ((11, 0), 63.0)]);
        // Three blocks on (the local x runs against the way), two aside.
        assert_eq!(on([-3, 0, 2]), vec![((13, -2), 63.0), ((14, -2), 63.0)]);
        // A Roller that sits higher paves higher.
        assert_eq!(on([0, 1, -1]), vec![((10, 1), 64.0), ((11, 1), 64.0)]);
        // Another dimension's track isn't paved here.
        assert!(profile(graph, &point, &seat([0, 0, 0]), 1).is_empty());
    }

    #[test]
    fn diagonal_track_has_no_gaps() {
        let (nets, id, point) = rail([0.0, 64.0, 0.0], [20.0, 64.0, 20.0], None, 10.0);
        let graph = &nets.graphs[&id];
        let mut all = Heights::new();
        for z in -1..=1 {
            all.extend(profile(graph, &point, &seat([0, 0, z]), 0));
        }
        assert!(!all.is_empty() && all.values().all(|y| *y == 63.0));
        // Every row the three Rollers cross between their first and last cell is whole.
        for ((x, z), _) in &all {
            let row: Vec<i32> = all.keys().filter(|(_, other)| other == z).map(|(x, _)| *x).collect();
            assert_eq!(row.len() as i32, row.iter().max().unwrap() - row.iter().min().unwrap() + 1, "{x} {z}");
        }
    }

    #[test]
    fn a_climbing_curve_asks_for_slabs() {
        let (a, b) = ([0.0, 64.0, 0.5], [16.0, 68.0, 0.5]);
        let up = [0.0, 1.0, 0.0];
        let curve = BezierConnection::new(
            [[0, 64, 0], [16, 68, 0]],
            [a, b],
            [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]],
            [up, up],
            true,
            false,
            "create:andesite",
        );
        let mut all = Heights::new();
        pave_curve(&mut all, 0.0, &curve, 0.0, curve.length());
        assert_eq!(all.len(), 16);
        let heights: Vec<f32> = all.values().copied().collect();
        assert!(heights.windows(2).all(|pair| pair[0] <= pair[1]), "{heights:?}");
        assert_eq!((heights[0], heights[15]), (63.0, 67.0));
        let cells = anchors(&all);
        assert!(cells.iter().any(|(_, slab)| *slab) && cells.iter().any(|(_, slab)| !*slab));
        // Only the part between the two distances.
        let mut half = Heights::new();
        pave_curve(&mut half, 0.0, &curve, 0.0, curve.length() / 2.0);
        assert!(half.len() < 11 && half.contains_key(&(0, 0)) && !half.contains_key(&(15, 0)));
    }
}
