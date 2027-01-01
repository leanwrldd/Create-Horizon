//! Where a Factory Gauge's panels are on the block and how the arrows between them run (`FactoryPanelBlock.getTargetedSlot`,
//! `getXRot`, `getYRot`, `FactoryPanelSlotPositioning.getCenterOfSlot`, `FactoryPanelConnection.getPath` and `calculatePathDiff`,
//! `FactoryPanelRenderer.renderPath`). All in block units; no game types. The collision test of the path search is a closure.
//!
//! Known differences from Create, for the README:
//! - `getPath`'s cache (the path kept while the bend mode is the one it was found with) is the caller's.
//! - `noCollision(AABB(v, v).inflate(1/128))` is the caller's `blocked`: a point test against the block collision boxes.

use super::factory_gauge::{PanelPosition, Slot};
use super::stock_link::AttachFace;
use super::value_box::{Vec3, horizontal_angle, rotate, rotate_centered};
use crate::{Axis, Dir, Pos};

/// `FactoryPanelBlock.getXRot` in degrees.
pub fn x_rot(face: AttachFace) -> f64 {
    match face {
        AttachFace::Ceiling => 90.0,
        AttachFace::Floor => -90.0,
        AttachFace::Wall => 0.0,
    }
}

/// `FactoryPanelBlock.getYRot` in degrees.
pub fn y_rot(face: AttachFace, facing: Dir) -> f64 {
    (if face == AttachFace::Ceiling { 180.0 } else { 0.0 }) + horizontal_angle(facing)
}

/// The panel's spot on the face, `lift` above the surface, in the block's own coordinates (`getCenterOfSlot` for `lift` 1.5/16;
/// `getTargetedSlot` uses 0).
pub fn slot_point(face: AttachFace, facing: Dir, slot: Slot, lift: f64) -> Vec3 {
    let vec = [0.25 + f64::from(slot.x_offset()) * 0.5, lift, 0.25 + f64::from(slot.y_offset()) * 0.5];
    let vec = rotate_centered(vec, 180.0, Axis::Y);
    let vec = rotate_centered(vec, x_rot(face) + 90.0, Axis::X);
    rotate_centered(vec, y_rot(face, facing), Axis::Y)
}

/// `getCenterOfSlot`.
pub fn center_of_slot(face: AttachFace, facing: Dir, slot: Slot) -> Vec3 {
    slot_point(face, facing, slot, 1.5 / 16.0)
}

/// `getTargetedSlot`: the panel nearest to a click (`local_click` in the block's coordinates). A tie goes to the later slot.
pub fn targeted_slot(face: AttachFace, facing: Dir, local_click: Vec3) -> Slot {
    let mut best = f64::MAX;
    let mut best_slot = Slot::BottomLeft;
    for slot in Slot::ALL {
        let at = slot_point(face, facing, slot, 0.0);
        let diff: f64 = (0..3).map(|i| (at[i] - local_click[i]).powi(2)).sum();
        if diff > best {
            continue;
        }
        best = diff;
        best_slot = slot;
    }
    best_slot
}

/// `FactoryPanelConnection.calculatePathDiff`: from the connection's source panel `from` to the panel `to` it feeds, in the
/// face's own frame (y dropped).
pub fn path_diff(face: AttachFace, facing: Dir, from: PanelPosition, to: PanelPosition) -> Vec3 {
    let slot_x = f64::from(to.slot.x_offset() - from.slot.x_offset());
    let slot_y = f64::from(to.slot.y_offset() - from.slot.y_offset());
    let mut diff = [
        f64::from(to.pos[0] - from.pos[0]),
        f64::from(to.pos[1] - from.pos[1]),
        f64::from(to.pos[2] - from.pos[2]),
    ];
    diff = rotate(diff, -y_rot(face, facing), Axis::Y);
    diff = rotate(diff, -x_rot(face) - 90.0, Axis::X);
    diff = rotate(diff, -180.0, Axis::Y);
    [diff[0] + slot_x * 0.5, 0.0, diff[2] + slot_y * 0.5]
}

/// `FactoryPanelConnectionHandler` when a Redstone Link or Display Link is clicked: the link's own slot is the one of the four whose
/// `calculatePathDiff` to the panel `to` is shortest (`if (bestDistance < diff.lengthSqr()) continue`, so a tie goes to the later slot).
pub fn best_link_slot(face: AttachFace, facing: Dir, link: Pos, to: PanelPosition) -> Slot {
    let mut best = f64::INFINITY;
    let mut best_slot = Slot::TopLeft;
    for slot in Slot::ALL {
        let diff = path_diff(face, facing, PanelPosition { pos: link, slot }, to);
        let length: f64 = diff.iter().map(|c| c * c).sum();
        if best < length {
            continue;
        }
        best = length;
        best_slot = slot;
    }
    best_slot
}

fn manhattan(a: (i32, i32)) -> i32 {
    a.0.abs() + a.1.abs()
}

fn step(at: (i32, i32), d: Dir) -> (i32, i32) {
    let n = d.normal();
    (at.0 + n[0], at.1 + n[2])
}

/// `Mth.positiveCeilDiv(x, 2)`.
fn ceil_half(x: i32) -> i32 {
    -(-x).div_euclid(2)
}

/// `FactoryPanelConnection.getPath`: the half-block steps (horizontal directions in the face's frame) from the target panel towards
/// the source. `bend_mode` -1 searches the modes 0 to 4 for one whose path doesn't pass through anything (`blocked(point)` is told
/// the world point of each corner, `start` being the target's panel centre in the world).
pub fn connection_path(diff: Vec3, bend_mode: i32, start: Vec3, face: AttachFace, facing: Dir, blocked: &dyn Fn(Vec3) -> bool) -> Vec<Dir> {
    let find_suitable = bend_mode == -1;
    let mut path: Vec<Dir> = Vec::new();
    for mode in 0..=4 {
        path.clear();
        if !find_suitable && mode != bend_mode {
            continue;
        }
        let desperate = mode == 4;
        let mut first = (0, 0);
        let mut last = ((diff[0] * 2.0 + 0.1).floor() as i32, (diff[2] * 2.0 + 0.1).floor() as i32);
        if mode > 1 {
            let flip_x = (diff[0] > 0.0) ^ (mode % 2 == 1);
            let flip_z = (diff[2] > 0.0) ^ (mode % 2 == 0);
            let (ceil_x, ceil_z) = (ceil_half(last.0), ceil_half(last.1));
            let (floor_x, floor_z) = (last.0.div_euclid(2), last.1.div_euclid(2));
            first = (if flip_x { floor_x } else { ceil_x }, if flip_z { floor_z } else { ceil_z });
            last = (if !flip_x { floor_x } else { ceil_x }, if !flip_z { floor_z } else { ceil_z });
        }
        let mut last_direction: Option<Dir> = None;
        let mut current: Option<Dir> = None;
        for mut travel in [first, last] {
            let z_is_farther = travel.1.abs() > travel.0.abs();
            let z_preferred = if desperate { z_is_farther } else { mode % 2 == 1 };
            let order = if z_preferred {
                [Dir::South, Dir::North, Dir::West, Dir::East]
            } else {
                [Dir::West, Dir::East, Dir::South, Dir::North]
            };
            for _ in 0..100 {
                if travel == (0, 0) {
                    break;
                }
                for d in order {
                    if last_direction.is_some_and(|l| d == l.opposite()) {
                        continue;
                    }
                    if current.is_none_or(|c| manhattan(step(travel, d)) < manhattan(step(travel, c))) {
                        current = Some(d);
                    }
                }
                let Some(c) = current else {
                    break;
                };
                last_direction = Some(c);
                travel = step(travel, c);
                path.push(c);
            }
        }
        if find_suitable && !desperate {
            let mut travelled = (0, 0);
            let mut clear = true;
            for d in path.iter().take(path.len().saturating_sub(1)) {
                travelled = step(travelled, *d);
                let offset = [f64::from(travelled.0) * 0.5, 0.0, f64::from(travelled.1) * 0.5];
                let offset = rotate(offset, 180.0, Axis::Y);
                let offset = rotate(offset, x_rot(face) + 90.0, Axis::X);
                let offset = rotate(offset, y_rot(face, facing), Axis::Y);
                if blocked([start[0] + offset[0], start[1] + offset[1], start[2] + offset[2]]) {
                    clear = false;
                    break;
                }
            }
            if !clear {
                continue;
            }
        }
        break;
    }
    path
}

/// What `renderPath` shows of a panel's arrows besides the path: the colour (`getIngredientStatusColor`, RGB) and the height of the
/// strip above the surface in 1/512 blocks (`yOffset`, before the per-direction 1/4 pixel).
pub fn arrow_color(count: i32, missing_address: bool, redstone_powered: bool, waiting: bool, satisfied: bool, promised_satisfied: bool) -> u32 {
    if count == 0 || missing_address || redstone_powered {
        0x88_8898
    } else if waiting {
        0x5B_3B3B
    } else if satisfied {
        0x9E_FF7F
    } else if promised_satisfied {
        0x22_AFAF
    } else {
        0x3D_6EBD
    }
}

/// `Color.mixColors`: `share` of the way from one colour to the other.
fn mix(from: u32, to: u32, share: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        let (a, b) = ((from >> shift & 0xFF) as f32, (to >> shift & 0xFF) as f32);
        out | ((a + (b - a) * share) as u32 & 0xFF) << shift
    })
}

/// An ingredient's arrow while the bulb still glows from the last request (`renderPath`): its colour and height. `success` is how
/// that request went for this ingredient.
pub fn pulse(colour: u32, height: f64, glow: f32, success: bool, promised_satisfied: bool) -> (u32, f64) {
    let share = 1.0 - (1.0 - glow) * (1.0 - glow);
    let lifted = if promised_satisfied { height } else { height + if success { 1.0 } else { 2.0 } * f64::from(share) };
    (mix(colour, if success { 0xEA_F2EC } else { 0xE5_654B }, share), lifted)
}

/// The bulb's glow `ticks` later (`LerpedFloat.chase(.., 0.175, Chaser.EXP)`).
pub fn chase_glow(glow: f32, lit: bool, ticks: f64) -> f32 {
    let target = if lit { 1.0 } else { 0.0 };
    target + (glow - target) * (1.0 - 0.175_f32).powf(ticks.max(0.0) as f32)
}

/// `renderBulb`: how strong (0 to 200) the light around a bulb of this glow is, if it shines. It is strongest on the way up.
pub fn bulb_light(glow: f32) -> Option<u8> {
    (glow >= 0.125).then(|| (200.0 * (1.0 - 2.0 * (glow - 0.75).powi(2)).clamp(0.0, 1.0)) as u8)
}

/// A moving piece of an arrow (`AllSpriteShifts.FACTORY_PANEL_CONNECTIONS`): the box and its top's place on the sheet, in texels.
/// A line lies in the sheet's left half and an arrowhead in its right.
pub fn moving_piece(head: bool, dir: Dir) -> ([f32; 3], [f32; 3], [f32; 4]) {
    let (from, to, [u, v, w, h]) = match dir {
        Dir::North => ([-2.0, 0.1, -8.0], [2.0, 0.15, 0.0], [4.0, 0.0, 4.0, 8.0]),
        Dir::South => ([-2.0, 0.1, 0.0], [2.0, 0.15, 8.0], [0.0, 0.0, 4.0, 8.0]),
        Dir::West => ([-8.0, 0.1, -2.0], [0.0, 0.15, 2.0], [0.0, 12.0, 8.0, 4.0]),
        _ => ([0.0, 0.1, -2.0], [8.0, 0.15, 2.0], [0.0, 8.0, 8.0, 4.0]),
    };
    let u = if head { u + 8.0 } else { u };
    // Turned by half a turn on the model.
    (from, to, [u + w, v + h, u, v])
}

/// `renderPath`'s `yOffset` for an ingredient arrow.
pub fn arrow_height(satisfied: bool, promised_satisfied: bool) -> f64 {
    1.0 + if promised_satisfied { 1.0 } else if satisfied { 0.0 } else { 2.0 }
}

/// `renderPath` for an attached link: a Display Link's dots, or a Redstone Link's line, which is lit while a signal runs through it.
/// `output`: the link listens and powers the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkArrow {
    pub color: u32,
    pub height: f64,
    pub dots: bool,
    /// The arrow points at the link.
    pub reversed: bool,
}

pub fn link_arrow(display: bool, output: bool, count: i32, satisfied: bool, redstone_powered: bool) -> LinkArrow {
    if display {
        return LinkArrow { color: 0x3C_9852, height: 0.0, dots: true, reversed: true };
    }
    let lit = if output { redstone_powered } else { satisfied };
    let color = match lit {
        _ if !output && count == 0 => 0x88_8898,
        true => 0xEF_0000,
        false => 0x58_0101,
    };
    LinkArrow { color, height: 0.5, dots: false, reversed: !output }
}

/// `FactoryPanelModel.addPanel`: which of the four panel models.
pub fn panel_model(count: i32, restocker: bool) -> &'static str {
    match (restocker, count > 0) {
        (false, false) => "panel",
        (false, true) => "panel_with_bulb",
        (true, false) => "panel_restocker",
        (true, true) => "panel_restocker_with_bulb",
    }
}

/// `renderBulb`: the bulb of a panel with a target amount.
pub fn bulb(count: i32, missing_address: bool, redstone_powered: bool) -> Option<&'static str> {
    (count > 0).then_some(if redstone_powered || missing_address { "bulb_red" } else { "bulb_light" })
}

/// The box a panel fills (`FactoryPanelBlockEntity.getShape`): what the look meets.
pub fn panel_shape(face: AttachFace, facing: Dir, slot: Slot) -> [f64; 6] {
    let centre = slot_point(face, facing, slot, 1.0 / 16.0);
    let flat = super::stock_link::connected_direction(face, facing).axis().index();
    let half = |i: usize| if i == flat { 1.0 / 16.0 } else { 4.0 / 16.0 };
    std::array::from_fn(|i| if i < 3 { centre[i] - half(i) } else { centre[i - 3] + half(i - 3) })
}

/// The outline of a panel (`FactoryPanelConnectionHandler.getBB`) in the block's coordinates: 3/16 round its centre, flat.
pub fn panel_box(face: AttachFace, facing: Dir, slot: Slot) -> (Vec3, Vec3) {
    let centre = center_of_slot(face, facing, slot);
    let flat = super::stock_link::connected_direction(face, facing).axis().index();
    let size = |i: usize| if i == flat { 0.0 } else { 3.0 / 16.0 };
    (std::array::from_fn(|i| centre[i] - size(i)), std::array::from_fn(|i| centre[i] + size(i)))
}

/// The pose of one path segment (`renderPath`'s translations, before the three centred turns): the segment's offset on the panel's
/// own plane, for step `i` of `path`, and the direction its model is named after (`direction.getOpposite()`). An arrow that runs from
/// the panel to a link is `reversed`: its head is at the path's other end.
pub fn segment(target: Slot, path: &[Dir], i: usize, height: f64, reversed: bool) -> (Vec3, Dir) {
    let (mut x, mut z) = (0.0, 0.0);
    for d in &path[..if reversed { i } else { i + 1 }] {
        let n = d.normal();
        x += f64::from(n[0]) * 0.5;
        z += f64::from(n[2]) * 0.5;
    }
    let d = path[i];
    let two_d = match d {
        Dir::South => 0,
        Dir::West => 1,
        Dir::North => 2,
        _ => 3,
    };
    (
        [f64::from(target.x_offset()) * 0.5 + 0.25 + x, (height + f64::from(two_d % 2) * 0.125) / 512.0, f64::from(target.y_offset()) * 0.5 + 0.25 + z],
        if reversed { d } else { d.opposite() },
    )
}

/// Why `FactoryPanelBehaviour.moveTo` (with `FactoryPanelConnectionHandler.clientTick`'s checks) leaves a panel where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveRefusal {
    /// `FactoryPanelBehaviour.at(level, newPos) != null`.
    Occupied,
    /// The block there is neither air nor a gauge.
    NotAGauge,
    /// A gauge block with another face or facing.
    OtherState,
    /// A connection would be 24 or more blocks long (`closerThan(newPos.pos(), 24)`).
    TooFar,
    /// Not on the same plane (`facing.getAxis().choose(diff) != 0`).
    OffSurface,
    /// A Packager behind the new spot.
    OnPackager,
}

/// `moveTo`'s checks. `connected` are the blocks of every panel and link the panel is connected to.
pub fn check_move(
    target_active: bool,
    target_is_free_or_gauge: bool,
    same_state: bool,
    connected: &[[i32; 3]],
    new_pos: [i32; 3],
    diff_along_face_axis: i32,
    packager_behind: bool,
) -> Option<MoveRefusal> {
    if target_active {
        return Some(MoveRefusal::Occupied);
    }
    if !target_is_free_or_gauge {
        return Some(MoveRefusal::NotAGauge);
    }
    if !same_state {
        return Some(MoveRefusal::OtherState);
    }
    if diff_along_face_axis != 0 {
        return Some(MoveRefusal::OffSurface);
    }
    if packager_behind {
        return Some(MoveRefusal::OnPackager);
    }
    let far = |p: &[i32; 3]| (0..3).map(|i| i64::from(p[i] - new_pos[i]).pow(2)).sum::<i64>() >= 24 * 24;
    if connected.iter().any(far) {
        return Some(MoveRefusal::TooFar);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bulb_shines_once_it_glows() {
        assert_eq!(bulb_light(0.0), None);
        assert_eq!(bulb_light(0.1), None);
        assert_eq!(bulb_light(0.75), Some(200));
        assert_eq!(bulb_light(1.0), Some(175));
        assert!(bulb_light(0.2).is_some_and(|light| light < 90));
    }

    #[test]
    fn a_move_is_checked() {
        let ok = |active, gauge, same, conn: &[[i32; 3]], along, pack| check_move(active, gauge, same, conn, [0, 0, 0], along, pack);
        assert_eq!(ok(false, true, true, &[[3, 0, 0]], 0, false), None);
        assert_eq!(ok(true, true, true, &[], 0, false), Some(MoveRefusal::Occupied));
        assert_eq!(ok(false, false, true, &[], 0, false), Some(MoveRefusal::NotAGauge));
        assert_eq!(ok(false, true, false, &[], 0, false), Some(MoveRefusal::OtherState));
        assert_eq!(ok(false, true, true, &[], 1, false), Some(MoveRefusal::OffSurface));
        assert_eq!(ok(false, true, true, &[], 0, true), Some(MoveRefusal::OnPackager));
        assert_eq!(ok(false, true, true, &[[24, 0, 0]], 0, false), Some(MoveRefusal::TooFar));
        assert_eq!(ok(false, true, true, &[[23, 0, 0]], 0, false), None);
    }

    fn near(a: Vec3, b: Vec3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn a_wall_gauge_has_its_four_panels_on_the_face() {
        // A gauge on the north face of its block's south neighbour... facing south: the face is the z = 0 plane or the z = 1 plane;
        // either way every slot centre is on one plane and the four are distinct, a half block apart.
        let points: Vec<Vec3> = Slot::ALL.iter().map(|s| slot_point(AttachFace::Wall, Dir::South, *s, 0.0)).collect();
        let z = points[0][2];
        assert!(points.iter().all(|p| (p[2] - z).abs() < 1e-9));
        assert!(z.abs() < 1e-9 || (z - 1.0).abs() < 1e-9, "z = {z}");
        for (i, a) in points.iter().enumerate() {
            for b in &points[i + 1..] {
                assert!(!near(*a, *b));
            }
        }
    }

    #[test]
    fn a_click_picks_the_nearest_panel() {
        for face in [AttachFace::Wall, AttachFace::Floor, AttachFace::Ceiling] {
            for facing in [Dir::North, Dir::East, Dir::South, Dir::West] {
                for slot in Slot::ALL {
                    let at = slot_point(face, facing, slot, 0.0);
                    assert_eq!(targeted_slot(face, facing, at), slot, "{face:?} {facing:?} {slot:?}");
                    // A click a little to the side of the centre still means that panel.
                    let c = center_of_slot(face, facing, slot);
                    assert_eq!(targeted_slot(face, facing, c), slot);
                }
            }
        }
    }

    #[test]
    fn the_rotations_are_the_blocks() {
        assert_eq!(x_rot(AttachFace::Floor), -90.0);
        assert_eq!(x_rot(AttachFace::Ceiling), 90.0);
        assert_eq!(y_rot(AttachFace::Ceiling, Dir::East), 270.0);
        assert_eq!(y_rot(AttachFace::Wall, Dir::West), 270.0);
    }

    #[test]
    fn a_path_between_two_panels_walks_the_difference() {
        let from = PanelPosition { pos: [0, 64, 0], slot: Slot::BottomLeft };
        let to = PanelPosition { pos: [2, 64, 0], slot: Slot::BottomLeft };
        let diff = path_diff(AttachFace::Wall, Dir::South, from, to);
        assert!(near([diff[0].abs(), diff[1], diff[2]], [2.0, 0.0, 0.0]), "{diff:?}");
        let path = connection_path(diff, -1, [0.0; 3], AttachFace::Wall, Dir::South, &|_| false);
        // Two blocks apart is four half-block steps, none of them backwards, all along the one axis.
        assert_eq!(path.len(), 4);
        assert!(path.iter().all(|d| *d == path[0]));
        assert!(matches!(path[0], Dir::East | Dir::West));
    }

    #[test]
    fn a_blocked_straight_path_bends() {
        let from = PanelPosition { pos: [0, 64, 0], slot: Slot::BottomLeft };
        let to = PanelPosition { pos: [2, 66, 0], slot: Slot::BottomLeft };
        let diff = path_diff(AttachFace::Wall, Dir::South, from, to);
        let free = connection_path(diff, -1, [0.0; 3], AttachFace::Wall, Dir::South, &|_| false);
        assert_eq!(free.len(), 8);
        // Everything blocked: the search settles on the last mode, still a full path.
        let stuck = connection_path(diff, -1, [0.0; 3], AttachFace::Wall, Dir::South, &|_| true);
        assert_eq!(stuck.len(), 8);
        // A set bend mode is used as it is.
        for mode in 0..4 {
            let path = connection_path(diff, mode, [0.0; 3], AttachFace::Wall, Dir::South, &|_| true);
            assert_eq!(path.len(), 8, "mode {mode}");
        }
    }

    #[test]
    fn a_link_takes_the_slot_nearest_the_panel() {
        // `FactoryPanelConnectionHandler`: a link in the same row as the panel, a block aside, is given a slot of that row, the one
        // whose path is shortest (the slot beside it on the near side).
        let to = PanelPosition { pos: [0, 64, 0], slot: Slot::BottomLeft };
        for link in [[2, 64, 0], [-2, 64, 0], [0, 64, 2]] {
            let best = best_link_slot(AttachFace::Wall, Dir::South, link, to);
            let length = |slot| {
                let d = path_diff(AttachFace::Wall, Dir::South, PanelPosition { pos: link, slot }, to);
                d[0] * d[0] + d[2] * d[2]
            };
            for other in Slot::ALL {
                assert!(length(best) <= length(other) + 1e-9, "{link:?} {best:?} {other:?}");
            }
            assert_eq!(best.y_offset(), to.slot.y_offset(), "{link:?}");
        }
    }

    #[test]
    fn panels_on_the_same_block_are_a_half_block_apart() {
        let from = PanelPosition { pos: [0, 64, 0], slot: Slot::BottomLeft };
        let to = PanelPosition { pos: [0, 64, 0], slot: Slot::BottomRight };
        let diff = path_diff(AttachFace::Wall, Dir::South, from, to);
        assert!(near([diff[0].abs(), diff[1], diff[2]], [0.5, 0.0, 0.0]), "{diff:?}");
        let path = connection_path(diff, -1, [0.0; 3], AttachFace::Wall, Dir::South, &|_| false);
        assert_eq!(path.len(), 1);
    }

    #[test]
    fn arrow_colours_follow_the_state() {
        assert_eq!(arrow_color(0, false, false, false, true, true), 0x88_8898);
        assert_eq!(arrow_color(2, true, false, false, true, true), 0x88_8898);
        assert_eq!(arrow_color(2, false, false, true, true, true), 0x5B_3B3B);
        assert_eq!(arrow_color(2, false, false, false, true, false), 0x9E_FF7F);
        assert_eq!(arrow_color(2, false, false, false, false, true), 0x22_AFAF);
        assert_eq!(arrow_color(2, false, false, false, false, false), 0x3D_6EBD);
        assert_eq!(arrow_height(true, false), 1.0);
        assert_eq!(arrow_height(false, true), 2.0);
        assert_eq!(arrow_height(false, false), 3.0);
    }

    #[test]
    fn links_and_panels_show_their_state() {
        let path = [Dir::East, Dir::East];
        // Drawn from the panel out: the first piece is at the panel, named after its own direction.
        let (first, model) = segment(Slot::BottomLeft, &path, 0, 0.0, true);
        let (second, _) = segment(Slot::BottomLeft, &path, 1, 0.0, true);
        assert_eq!((model, second[0] - first[0]), (Dir::East, 0.5));
        assert_eq!(first[0], f64::from(Slot::BottomLeft.x_offset()) * 0.5 + 0.25);
        // A listening link that stops the panel, a transmitter that waits, and one without a target.
        assert_eq!(link_arrow(false, true, 5, true, true), LinkArrow { color: 0xEF_0000, height: 0.5, dots: false, reversed: false });
        assert_eq!(link_arrow(false, false, 5, false, true).color, 0x58_0101);
        assert_eq!(link_arrow(false, false, 0, true, false).color, 0x88_8898);
        assert!(link_arrow(true, false, 0, false, false).dots);
        assert_eq!(bulb(0, true, true), None);
        assert_eq!(bulb(3, true, false), Some("bulb_red"));
        assert_eq!(bulb(3, false, false), Some("bulb_light"));
        let (lo, hi) = panel_box(AttachFace::Wall, Dir::South, Slot::TopLeft);
        assert_eq!(lo[2], hi[2]);
        assert!((hi[0] - lo[0] - 0.375).abs() < 1e-9);
    }

    #[test]
    fn a_panel_fills_its_quarter_of_the_face() {
        // On a floor: two pixels high, a quarter of the block, the four beside each other.
        let boxes = Slot::ALL.map(|slot| panel_shape(AttachFace::Floor, Dir::South, slot));
        for b in boxes {
            assert!(b[1].abs() < 1e-9 && (b[4] - 0.125).abs() < 1e-9, "{b:?}");
            assert!((b[3] - b[0] - 0.5).abs() < 1e-9 && (b[5] - b[2] - 0.5).abs() < 1e-9);
            assert!(b.iter().all(|v| (-1e-9..=1.0 + 1e-9).contains(v)));
        }
        assert_eq!(boxes.iter().map(|b| ((b[0] * 2.0).round() as i32, (b[2] * 2.0).round() as i32)).collect::<std::collections::BTreeSet<_>>().len(), 4);
    }

    #[test]
    fn a_request_makes_the_arrows_flash() {
        assert_eq!(pulse(0x3D_6EBD, 3.0, 0.0, true, false), (0x3D_6EBD, 3.0));
        assert_eq!(pulse(0x3D_6EBD, 3.0, 1.0, true, false), (0xEA_F2EC, 4.0));
        assert_eq!(pulse(0x3D_6EBD, 3.0, 1.0, false, false), (0xE5_654B, 5.0));
        assert_eq!(pulse(0x3D_6EBD, 2.0, 1.0, false, true).1, 2.0);
        assert!((chase_glow(1.0, false, 1.0) - 0.825).abs() < 1e-6);
        assert!(chase_glow(0.0, true, 60.0) > 0.99);
        assert_eq!(moving_piece(true, Dir::North).2, [16.0, 8.0, 12.0, 0.0]);
        assert_eq!(moving_piece(false, Dir::East).2, [8.0, 12.0, 0.0, 8.0]);
    }

    #[test]
    fn segments_advance_half_a_block_each() {
        let path = [Dir::East, Dir::East, Dir::South];
        let (a, model) = segment(Slot::TopRight, &path, 0, 0.0, false);
        assert_eq!(model, Dir::West);
        let (b, _) = segment(Slot::TopRight, &path, 1, 0.0, false);
        assert!((b[0] - a[0] - 0.5).abs() < 1e-9);
        let (c, _) = segment(Slot::TopRight, &path, 2, 0.0, false);
        assert!((c[2] - b[2] - 0.5).abs() < 1e-9);
    }
}
