//! How a Copycat shows its material: which pieces of the material's faces are drawn where, and which sides a Copycat beside
//! it hides. Ported from Create `mc1.21.1/dev` (MIT, the Creators of Create): `CopycatStepModel`, `CopycatPanelModel`,
//! `CopycatBarsModel` (`getCroppedQuads`), `CopycatStepBlock` and `CopycatPanelBlock` (`hidesNeighborFace`, `isOccluded`). No
//! game types.
//!
//! Create cuts the material's own faces into pieces and moves them together, so that the texture keeps its size and its
//! edges. The game hands out a block's faces and cuts them (`FaceSprite.quad_on`); here is where to cut and how far to move.
//!
//! The material's textures join those around it (`ConnectedTextureBehaviour` through `FilteredBlockAndTintGetter` and
//! `CopycatBlock.getAppearance`): [`joins_towards`] and [`shows_itself`] say which blocks beside it count, and as what.
//!
//! Known differences from Create:
//! - Bars show the bars' own texture on their edges as well, not that of their ends (the same one for the game's bars).

use crate::rules::connected_textures::Quad;
use crate::rules::copycat::{Material, is_bars};
use crate::rules::ct_blocks::TABLE;
use crate::{Axis, Dir, Pos};

/// A Copycat's state, without the water in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Panel { facing: Dir },
    Step { facing: Dir, top: bool },
}

/// A piece of the material: what lies in the box `from`..`to` of its block, moved by `moved`, on `sides` only.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub moved: [f32; 3],
    pub sides: Vec<Dir>,
}

pub const SIDES: [Dir; 6] = [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East];

fn normal(dir: Dir) -> [f32; 3] {
    dir.normal().map(|n| n as f32)
}

fn along(by: [f32; 3], n: [f32; 3], distance: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| by[i] + n[i] * distance)
}

/// The slab `thick` deep of a whole block at its `side`.
fn slab((from, to): ([f32; 3], [f32; 3]), side: Dir, thick: f32) -> ([f32; 3], [f32; 3]) {
    let (mut from, mut to) = (from, to);
    for (i, n) in side.normal().into_iter().enumerate() {
        match n {
            1 => from[i] = to[i] - thick,
            -1 => to[i] = from[i] + thick,
            _ => {}
        }
    }
    (from, to)
}

const WHOLE: ([f32; 3], [f32; 3]) = ([0.0; 3], [1.0; 3]);

fn all_but(left_out: &[Dir]) -> Vec<Dir> {
    SIDES.into_iter().filter(|side| !left_out.contains(side)).collect()
}

/// `getCroppedQuads`: a step is put together of the material's four long edges, a panel of a thin slice of its back and a
/// thicker one of its front.
pub fn pieces(shape: Shape) -> Vec<Piece> {
    match shape {
        Shape::Panel { facing } => [(facing.opposite(), 1.0 / 16.0, 0.0), (facing, 2.0 / 16.0, -13.0 / 16.0)]
            .into_iter()
            .map(|(side, thick, by)| {
                let (from, to) = slab(WHOLE, side, thick);
                // Nothing is drawn where the two meet.
                Piece { from, to, moved: along([0.0; 3], normal(facing), by), sides: all_but(&[side.opposite()]) }
            })
            .collect(),
        Shape::Step { facing, top: upper } => {
            let mut made = Vec::new();
            for (edge, up) in [(facing, true), (facing.opposite(), true), (facing, false), (facing.opposite(), false)] {
                let end = if up { Dir::Up } else { Dir::Down };
                let (from, to) = slab(slab(WHOLE, edge, 0.25), end, 0.25);
                // The far edge comes half a block nearer; so does the end the step doesn't reach.
                let across = if edge == facing { 0.0 } else { 0.5 };
                let down = if up == upper { 0.0 } else if upper { 0.5 } else { -0.5 };
                let moved = along(along([0.0; 3], normal(facing), across), [0.0, 1.0, 0.0], down);
                made.push(Piece { from, to, moved, sides: all_but(&[edge.opposite(), end.opposite()]) });
            }
            made
        }
    }
}

/// The windows of stained glass (`AllPaletteBlocks`, `translucent`).
const TRANSLUCENT_WINDOWS: [&str; 2] = ["birch_window", "weathered_iron_window"];

/// `BlockState.skipRendering`: whether a block of `own` leaves out its face on `side` towards a block of `beside`. Glass and
/// its like do towards more of themselves (`HalfTransparentBlock`, `ConnectedGlassBlock`, `WindowBlock`), mangrove roots only
/// up and down.
pub fn skips(own: &str, beside: &str, side: Dir) -> bool {
    let path = |block: &'_ str| block.strip_prefix("create:").unwrap_or("").to_owned();
    let (mine, theirs) = (path(own), path(beside));
    let (is_glass, is_window) = (|path: &str| path.ends_with("framed_glass"), |path: &str| path.ends_with("_window"));
    if is_glass(&mine) {
        return is_glass(&theirs) || is_window(&theirs);
    }
    if is_window(&mine) {
        let joins = is_glass(&theirs) || is_window(&theirs);
        return own == beside || joins && side.axis() != Axis::Y && !TRANSLUCENT_WINDOWS.contains(&mine.as_str());
    }
    if own != beside {
        return false;
    }
    match own.strip_prefix("minecraft:") {
        Some("mangrove_roots") => side.axis() == Axis::Y,
        Some(path) => {
            matches!(path, "glass" | "tinted_glass" | "ice" | "frosted_ice" | "slime_block" | "honey_block")
                || path.ends_with("_stained_glass")
                || path.ends_with("copper_grate")
        }
        None => mine == "tiled_glass",
    }
}

/// Whether a material's textures join.
pub fn joins(block: &str) -> bool {
    TABLE.blocks.contains_key(block)
}

/// Whether what stands beside a Copycat of `material` changes its look.
pub fn looks_around(shape: Shape, material: &Material) -> bool {
    joins(&material.block)
        || SIDES.into_iter().any(|side| skips(&material.block, &material.block, side))
        || matches!(shape, Shape::Panel { .. }) && is_bars(&material.block)
}

/// `isOccluded`: whether the face of `other` towards the Copycat `state` lies on it. `dir` is as each block passes it.
fn is_occluded(state: Shape, other: Shape, dir: Dir) -> bool {
    let sideways = |facing: Dir, others: Dir| {
        facing.opposite() == others && dir == facing || others == facing && dir.axis() != facing.axis()
    };
    match (state, other) {
        (Shape::Panel { facing }, Shape::Panel { facing: others }) => sideways(facing, others),
        (Shape::Step { facing, top }, Shape::Step { facing: others, top: upper }) => {
            let vertical = dir.axis() == Axis::Y;
            if top != upper {
                return vertical && (dir == Dir::Up) == top;
            }
            !vertical && sideways(facing, others)
        }
        _ => false,
    }
}

/// What stands on one side of a Copycat.
#[derive(Clone, Copy, Debug)]
pub enum Beside<'a> {
    Copycat(Shape, &'a Material),
    Block(&'a str),
}

/// Whether the face on `side` of the Copycat `own` of `material` is left out (`CopycatModel.gatherOcclusionData`).
pub fn is_hidden(own: Shape, material: &Material, side: Dir, beside: Beside<'_>) -> bool {
    match beside {
        Beside::Copycat(other, others) => match (own, other) {
            (Shape::Panel { facing }, Shape::Panel { facing: theirs }) => {
                if is_bars(&material.block) && is_bars(&others.block) {
                    return facing == theirs;
                }
                skips(&others.block, &material.block, side) && is_occluded(other, own, side)
            }
            (Shape::Step { .. }, Shape::Step { .. }) => {
                skips(&others.block, &material.block, side) && is_occluded(other, own, side.opposite())
            }
            _ => false,
        },
        Beside::Block(block) => can_be_occluded(own, side) && skips(&material.block, block, side),
    }
}

/// `canFaceBeOccluded`: the sides on which a Copycat reaches the edge of its block with a whole face (a step's with half).
fn can_be_occluded(own: Shape, side: Dir) -> bool {
    match own {
        Shape::Panel { facing } => facing.opposite() == side,
        Shape::Step { facing, top } => {
            if side.axis() == Axis::Y { top == (side == Dir::Up) } else { side == facing }
        }
    }
}

/// `emissiveRendering`: a material as bright in the dark.
pub fn shines(block: &str) -> bool {
    block == "minecraft:magma_block"
}

/// How far `offset` goes the way of `facing`.
fn ahead(offset: Pos, facing: Dir) -> i32 {
    let n = facing.normal();
    (0..3).map(|i| offset[i] * n[i]).sum()
}

/// `canConnectTexturesToward`: whether the textures of the Copycat `own` may join what is at `offset` from it, a Copycat of
/// this shape or any other block. What they may not join is air to them.
pub fn joins_towards(own: Shape, offset: Pos, other: Option<Shape>) -> bool {
    match (own, other) {
        (Shape::Panel { facing }, _) if offset == facing.normal() => false,
        (Shape::Panel { facing }, Some(other @ Shape::Panel { .. })) => {
            is_occluded(own, other, facing) || own == other && ahead(offset, facing) == 0
        }
        (Shape::Panel { facing }, _) => ahead(offset, facing) != 1,
        (Shape::Step { facing, .. }, _) if offset == facing.opposite().normal() => false,
        (Shape::Step { facing, .. }, Some(other @ Shape::Step { .. })) => match offset[1] {
            0 => is_occluded(own, other, facing) || own == other && ahead(offset, facing) == 0,
            y => is_occluded(other, own, if y < 0 { Dir::Up } else { Dir::Down }),
        },
        (Shape::Step { .. }, _) => false,
    }
}

/// `isIgnoredConnectivitySide`: whether the Copycat `other`, at `offset` from the Copycat `own`, counts as a Copycat and not as
/// its material for the textures on `own`'s side `face`.
pub fn shows_itself(other: Shape, own: Shape, offset: Pos, face: Dir) -> bool {
    match (other, own) {
        (Shape::Panel { facing }, Shape::Panel { facing: owns }) => facing == owns.opposite() && ahead(offset, facing) != 1,
        (Shape::Panel { facing }, _) => facing != face.opposite(),
        (Shape::Step { facing, top }, Shape::Step { facing: owns, top: upper }) => {
            if top != upper {
                return offset[1] == 0;
            }
            facing == owns.opposite() && ahead(offset, facing) != -1
        }
        (Shape::Step { .. }, _) => true,
    }
}

/// The texture of bars, which `CopycatBarsModel` puts on its own model (the model's particle).
pub fn bars_sprite(block: &str) -> String {
    let (namespace, path) = block.split_once(':').unwrap_or(("minecraft", block));
    let path = path.strip_prefix("waxed_").unwrap_or(path);
    if namespace == "create" { format!("create:block/bars/{path}") } else { format!("{namespace}:block/{path}") }
}

/// `copycat_panel/bars.json` and `bars_vertical.json`, turned to `facing`: the bars, a texel from the panel's back, then
/// their two texels deep edges with the side each lies on.
pub fn bars(facing: Dir) -> Vec<(Option<Dir>, Quad)> {
    let (right, up) = match facing {
        Dir::South => (Dir::East, Dir::Up),
        Dir::North => (Dir::West, Dir::Up),
        Dir::East => (Dir::North, Dir::Up),
        Dir::West => (Dir::South, Dir::Up),
        Dir::Up => (Dir::East, Dir::North),
        Dir::Down => (Dir::East, Dir::South),
    };
    let at = |a: (Dir, f32), b: (Dir, f32), deep: f32| {
        let back = along([0.5; 3], normal(facing), deep - 0.5);
        along(along(back, normal(a.0), a.1), normal(b.0), b.1)
    };
    let front = Quad {
        corners: [(-0.5, 0.5), (-0.5, -0.5), (0.5, -0.5), (0.5, 0.5)].map(|(a, b)| at((right, a), (up, b), 1.0 / 16.0)),
        uv: [0.0, 0.0, 16.0, 16.0],
    };
    let mut made = vec![(None, front)];
    for (side, length) in [(right, up), (right.opposite(), up), (up, right), (up.opposite(), right)] {
        // Counterclockwise seen from outside, whichever way round the two lie.
        let (a, b, n) = (normal(facing), normal(length), normal(side));
        let cross = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let outward = (0..3).map(|i| cross[i] * n[i]).sum::<f32>() > 0.0;
        let (near, far) = if outward { (0.0, 2.0 / 16.0) } else { (2.0 / 16.0, 0.0) };
        let corners = [(near, 0.5), (near, -0.5), (far, -0.5), (far, 0.5)].map(|(deep, l)| at((side, 0.5), (length, l), deep));
        made.push((Some(side), Quad { corners, uv: [7.0, 0.0, 9.0, 16.0] }));
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::copycat::{panel_box, step_box};

    const FLAT: [Dir; 4] = [Dir::North, Dir::South, Dir::West, Dir::East];

    fn of(block: &str) -> Material {
        Material { block: block.to_owned(), props: Vec::new() }
    }

    fn glass() -> Material {
        of("minecraft:glass")
    }

    /// Every box of `shape`'s pieces where it ends up.
    fn placed(shape: Shape) -> Vec<[f32; 6]> {
        pieces(shape)
            .iter()
            .map(|p| [0, 1, 2, 3, 4, 5].map(|i| if i < 3 { p.from[i] } else { p.to[i - 3] } + p.moved[i % 3]))
            .collect()
    }

    fn fill(shape: Shape, outline: [f64; 6]) {
        let boxes = placed(shape);
        for i in 0..6 {
            let edge = boxes.iter().map(|b| b[i]).fold(if i < 3 { f32::MAX } else { f32::MIN }, if i < 3 { f32::min } else { f32::max });
            assert!((edge - outline[i] as f32).abs() < 1e-5, "{shape:?} {boxes:?} {outline:?}");
        }
        let volume = |b: &[f32; 6]| (b[3] - b[0]) * (b[4] - b[1]) * (b[5] - b[2]);
        let whole = volume(&outline.map(|c| c as f32));
        assert!((boxes.iter().map(volume).sum::<f32>() - whole).abs() < 1e-5, "{shape:?}");
    }

    #[test]
    fn the_pieces_fill_the_shape() {
        for facing in SIDES {
            fill(Shape::Panel { facing }, panel_box(facing));
        }
        for facing in FLAT {
            for top in [false, true] {
                fill(Shape::Step { facing, top }, step_box(facing, top));
            }
        }
    }

    #[test]
    fn no_face_is_drawn_inside() {
        for shape in [Shape::Panel { facing: Dir::West }, Shape::Step { facing: Dir::North, top: true }] {
            let boxes = placed(shape);
            for (piece, own) in pieces(shape).iter().zip(&boxes) {
                for side in &piece.sides {
                    let (i, far) = (side.normal().iter().position(|n| *n != 0).unwrap(), side.normal().iter().any(|n| *n > 0));
                    let (here, there) = if far { (i + 3, i) } else { (i, i + 3) };
                    let met = boxes.iter().filter(|b| *b != own).any(|b| {
                        (b[there] - own[here]).abs() < 1e-5 && (0..3).filter(|j| *j != i).all(|j| (b[j] - own[j]).abs() < 1e-5)
                    });
                    assert!(!met, "{shape:?} {side:?}");
                }
            }
        }
        assert_eq!(pieces(Shape::Step { facing: Dir::South, top: false }).iter().map(|p| p.sides.len()).sum::<usize>(), 16);
        assert_eq!(pieces(Shape::Panel { facing: Dir::Up }).iter().map(|p| p.sides.len()).sum::<usize>(), 10);
    }

    #[test]
    fn a_wall_of_glass_panels_shows_no_edges_between_them() {
        let wall = Shape::Panel { facing: Dir::South };
        let beside = glass();
        let hidden = |side| is_hidden(wall, &glass(), side, Beside::Copycat(wall, &beside));
        assert!(hidden(Dir::Up) && hidden(Dir::West));
        // One behind the other: a gap lies between.
        assert!(!hidden(Dir::South) && !hidden(Dir::North));
        // Back to back: this one lies on its north side, that one on its south.
        let back = Shape::Panel { facing: Dir::North };
        assert!(is_hidden(wall, &glass(), Dir::North, Beside::Copycat(back, &beside)));
        assert!(!is_hidden(wall, &glass(), Dir::South, Beside::Copycat(back, &beside)));
        assert!(!is_hidden(wall, &glass(), Dir::Up, Beside::Copycat(back, &beside)));
        // Another material, or one that isn't see-through.
        let stone = of("minecraft:stone");
        assert!(!is_hidden(wall, &glass(), Dir::Up, Beside::Copycat(wall, &stone)));
        assert!(!is_hidden(wall, &stone, Dir::Up, Beside::Copycat(wall, &stone)));
    }

    #[test]
    fn steps_hide_each_other_where_they_touch() {
        let step = |facing, top| Shape::Step { facing, top };
        let beside = glass();
        let hidden = |own, side, other| is_hidden(own, &glass(), side, Beside::Copycat(other, &beside));
        let own = step(Dir::South, false);
        assert!(hidden(own, Dir::West, own));
        assert!(!hidden(own, Dir::South, own) && !hidden(own, Dir::Up, own));
        // Face to face.
        assert!(hidden(own, Dir::South, step(Dir::North, false)));
        assert!(!hidden(own, Dir::North, step(Dir::North, false)));
        // A lower one on an upper one.
        assert!(hidden(own, Dir::Down, step(Dir::South, true)));
        assert!(!hidden(own, Dir::Up, step(Dir::South, true)));
        // A panel and a step never do.
        assert!(!hidden(own, Dir::West, Shape::Panel { facing: Dir::South }));
    }

    #[test]
    fn the_block_itself_hides_the_back() {
        let panel = Shape::Panel { facing: Dir::Up };
        assert!(is_hidden(panel, &glass(), Dir::Down, Beside::Block("minecraft:glass")));
        assert!(!is_hidden(panel, &glass(), Dir::Up, Beside::Block("minecraft:glass")));
        assert!(!is_hidden(panel, &glass(), Dir::Down, Beside::Block("minecraft:stone")));
    }

    #[test]
    fn what_is_seen_through_hides_its_like() {
        assert!(skips("create:framed_glass", "create:vertical_framed_glass", Dir::Up));
        assert!(skips("create:framed_glass", "create:oak_window", Dir::Up));
        assert!(skips("create:tiled_glass", "create:tiled_glass", Dir::Up) && !skips("create:framed_glass", "create:tiled_glass", Dir::Up));
        assert!(skips("create:oak_window", "create:framed_glass", Dir::East));
        assert!(!skips("create:oak_window", "create:framed_glass", Dir::Up));
        assert!(!skips("create:birch_window", "create:framed_glass", Dir::East));
        assert!(skips("minecraft:red_stained_glass", "minecraft:red_stained_glass", Dir::Up));
        assert!(!skips("minecraft:red_stained_glass", "minecraft:blue_stained_glass", Dir::Up));
        assert!(skips("minecraft:mangrove_roots", "minecraft:mangrove_roots", Dir::Down));
        assert!(!skips("minecraft:mangrove_roots", "minecraft:mangrove_roots", Dir::East));
        assert!(!skips("minecraft:oak_leaves", "minecraft:oak_leaves", Dir::East));
        let panel = Shape::Panel { facing: Dir::Up };
        assert!(looks_around(panel, &glass()) && looks_around(panel, &of("minecraft:iron_bars")));
        assert!(!looks_around(panel, &of("minecraft:stone")) && !looks_around(panel, &Material::base()));
    }

    #[test]
    fn bars_stand_a_texel_from_the_back() {
        for facing in SIDES {
            let made = bars(facing);
            assert_eq!(made.len(), 5);
            let outline = panel_box(facing);
            for (side, quad) in &made {
                for corner in quad.corners {
                    for i in 0..3 {
                        assert!(f64::from(corner[i]) > outline[i] - 1e-5 && f64::from(corner[i]) < outline[i + 3] + 1e-5, "{facing:?}");
                    }
                }
                let [a, b, c, _] = quad.corners;
                let (u, v) = ([0, 1, 2].map(|i| b[i] - a[i]), [0, 1, 2].map(|i| c[i] - b[i]));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let out = normal(side.unwrap_or(facing));
                assert!((0..3).map(|i| n[i] * out[i]).sum::<f32>() > 0.0, "{facing:?} {side:?}");
            }
        }
        let panel = Shape::Panel { facing: Dir::South };
        let bars = of("minecraft:iron_bars");
        assert!(is_hidden(panel, &bars, Dir::Up, Beside::Copycat(panel, &bars)));
        assert!(!is_hidden(panel, &bars, Dir::Up, Beside::Copycat(Shape::Panel { facing: Dir::North }, &bars)));
    }

    #[test]
    fn a_wall_joins_its_textures() {
        let wall = Shape::Panel { facing: Dir::South };
        for beside in [[1, 0, 0], [0, -1, 0], [-1, 1, 0]] {
            assert!(joins_towards(wall, beside, Some(wall)));
            assert!(!shows_itself(wall, wall, beside, Dir::South));
            // A whole block in the same wall counts too, one before it doesn't.
            assert!(joins_towards(wall, beside, None));
            assert!(!joins_towards(wall, [beside[0], beside[1], 1], None));
        }
        assert!(!joins_towards(wall, [0, 0, 1], Some(wall)));
        // A panel that lies another way.
        assert!(!joins_towards(wall, [1, 0, 0], Some(Shape::Panel { facing: Dir::Up })));
        // Back to back they join, as one wall.
        let back = Shape::Panel { facing: Dir::North };
        assert!(joins_towards(wall, [0, 0, -1], Some(back)));
        assert!(!shows_itself(back, wall, [0, 0, -1], Dir::Up));
        assert!(shows_itself(back, wall, [1, 0, 0], Dir::Up));
        assert!(joins("create:andesite_casing") && !joins("minecraft:stone"));
        assert!(looks_around(wall, &of("create:andesite_casing")));
    }

    #[test]
    fn steps_join_only_steps() {
        let own = Shape::Step { facing: Dir::South, top: false };
        let upper = Shape::Step { facing: Dir::South, top: true };
        assert!(joins_towards(own, [1, 0, 0], Some(own)) && !shows_itself(own, own, [1, 0, 0], Dir::South));
        assert!(!joins_towards(own, [1, 0, 0], None));
        // The upper half in the block below touches it, one above doesn't.
        assert!(joins_towards(own, [0, -1, 0], Some(upper)) && !shows_itself(upper, own, [0, -1, 0], Dir::South));
        assert!(!joins_towards(own, [0, 1, 0], Some(upper)));
        // Towards its back there is nothing of it.
        assert!(!joins_towards(own, [0, 0, -1], Some(own)));
        let across = Shape::Step { facing: Dir::North, top: false };
        assert!(joins_towards(own, [0, 0, 1], Some(across)) && !shows_itself(across, own, [0, 0, 1], Dir::Up));
        assert!(shows_itself(Shape::Panel { facing: Dir::South }, own, [1, 0, 0], Dir::South));
    }

    #[test]
    fn bars_name_their_texture() {
        assert_eq!(bars_sprite("minecraft:iron_bars"), "minecraft:block/iron_bars");
        assert_eq!(bars_sprite("minecraft:waxed_exposed_copper_bars"), "minecraft:block/exposed_copper_bars");
        assert_eq!(bars_sprite("create:brass_bars"), "create:block/bars/brass_bars");
    }
}
