//! Connected textures away from the world's own mesh: the faces of the blocks of [`TABLE`] as the game baked them, so
//! that the blocks of a moving structure can be drawn with the piece of the sheet their neighbours in the structure
//! ask for (`CTModel` in `ContraptionRenderInfo`'s mesh, which reads the structure's own world).
//!
//! The game asks for a state's faces with all its properties while it loads its models, so [`states`] lists the
//! states each of those blocks has.

use std::collections::HashMap;

use crate::rules::connected_textures::{Quad, as_quad};
use crate::rules::contraption::State;
use crate::rules::ct_blocks::{Near, Sprite, Table, pick};
use crate::{Axis, Dir, Pos};

const BOOL: &[&str] = &["false", "true"];
const AXES: &[&str] = &["x", "y", "z"];
const SIDES: &[&str] = &["north", "south", "west", "east"];

/// The properties of a block with connected textures that say what it looks like. Those of the block it is made after
/// (a window pane's, a stair's) are among them; [`IGNORED`] aren't.
fn properties(block: &str) -> Vec<(&'static str, &'static [&'static str])> {
    let path = block.split_once(':').map_or(block, |(_, path)| path);
    match path {
        _ if path.ends_with("_trapdoor") => {
            vec![("facing", SIDES), ("half", &["bottom", "top"]), ("open", BOOL)]
        }
        _ if path.ends_with("_slab") => vec![("type", &["bottom", "double", "top"])],
        _ if path.ends_with("_stairs") => vec![
            ("facing", SIDES),
            ("half", &["bottom", "top"]),
            ("shape", &["inner_left", "inner_right", "outer_left", "outer_right", "straight"]),
        ],
        _ if path.ends_with("_pane") => vec![("east", BOOL), ("north", BOOL), ("south", BOOL), ("west", BOOL)],
        _ if path.ends_with("_pillar") => {
            vec![("axis", AXES), ("east", BOOL), ("north", BOOL), ("south", BOOL), ("west", BOOL)]
        }
        _ if path.ends_with("_cogwheel") => vec![("axis", AXES), ("bottom_shaft", BOOL), ("top_shaft", BOOL)],
        _ if path.ends_with("_encased_shaft") || path == "gearbox" => vec![("axis", AXES)],
        _ if path.ends_with("_scaffolding") => vec![("bottom", BOOL)],
        _ if path.ends_with("linear_chassis") => vec![("axis", AXES), ("sticky_bottom", BOOL), ("sticky_top", BOOL)],
        _ if path.ends_with("fluid_tank") => vec![
            ("bottom", BOOL),
            ("joined_east", BOOL),
            ("joined_north", BOOL),
            ("joined_south", BOOL),
            ("joined_west", BOOL),
            ("shape", &["plain", "window", "window_ne", "window_nw", "window_se", "window_sw"]),
            ("top", BOOL),
        ],
        "brass_tunnel" => vec![
            ("axis", &["x", "z"]),
            ("joined", &["none", "alone", "left", "right", "both"]),
            ("shape", &["straight", "window", "closed", "t_left", "t_right", "cross"]),
        ],
        "encased_fluid_pipe" => {
            vec![("down", BOOL), ("east", BOOL), ("north", BOOL), ("south", BOOL), ("up", BOOL), ("west", BOOL)]
        }
        "mechanical_crafter" => vec![
            ("facing", SIDES),
            ("joined_ccw", BOOL),
            ("joined_cw", BOOL),
            ("joined_down", BOOL),
            ("joined_up", BOOL),
            ("pointing", &["up", "left", "down", "right"]),
        ],
        "metal_girder" => vec![("axis", AXES), ("bottom", BOOL), ("top", BOOL), ("x", BOOL), ("z", BOOL)],
        _ => Vec::new(),
    }
}

/// The properties a block has that change nothing about its look, off where the game asks for a state.
const IGNORED: [&str; 2] = ["powered", "waterlogged"];

/// Which of [`IGNORED`] a block has.
fn ignored(block: &str) -> &'static [&'static str] {
    if block.ends_with("_trapdoor") {
        &IGNORED
    } else if ["_slab", "_stairs", "_pane"].iter().any(|end| block.ends_with(end)) {
        &["waterlogged"]
    } else {
        &[]
    }
}

/// Every state of `block` that looks different, each with all its properties sorted by name.
pub fn states(block: &str) -> Vec<Vec<(&'static str, &'static str)>> {
    let mut all: Vec<Vec<(&str, &str)>> = vec![ignored(block).iter().map(|key| (*key, "false")).collect()];
    for (key, values) in properties(block) {
        all = all
            .iter()
            .flat_map(|state| {
                values.iter().map(move |value| {
                    let mut state = state.clone();
                    state.push((key, *value));
                    state
                })
            })
            .collect();
    }
    for state in &mut all {
        state.sort_unstable();
    }
    all
}

/// What [`Faces`] knows a state by: its properties sorted, without those that change nothing.
fn key<'a>(block: &str, props: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let mut props: Vec<(&str, &str)> = props.filter(|(key, _)| !IGNORED.contains(key)).collect();
    props.sort_unstable();
    let mut out = block.to_owned();
    for (key, value) in props {
        out.push(',');
        out.push_str(key);
        out.push('=');
        out.push_str(value);
    }
    out
}

/// A face of a baked model: its corners in blocks and their place in its sprite (0 to 1), in the same order.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub sprite: String,
    pub corners: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
    pub side: Dir,
    /// The side whose neighbour can hide it.
    pub cull: Option<Dir>,
}

/// The baked faces of each state.
#[derive(Default)]
pub struct Faces(HashMap<String, Vec<Face>>);

impl Faces {
    pub fn insert(&mut self, block: &str, props: &[(&str, &str)], faces: Vec<Face>) {
        self.0.insert(key(block, props.iter().copied()), faces);
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn of(&self, state: &State) -> Option<&Vec<Face>> {
        self.0.get(&key(&state.name, state.props.iter().map(|(k, v)| (k.as_str(), v.as_str()))))
    }
}

/// The blocks of a structure around one of them.
struct Around<'a> {
    at: &'a dyn Fn(Pos) -> Option<&'a State>,
    pos: Pos,
}

impl Around<'_> {
    fn state(&self, at: Pos) -> Option<&State> {
        (self.at)([0, 1, 2].map(|i| self.pos[i] + at[i]))
    }
}

impl Near for Around<'_> {
    fn id(&self, at: Pos) -> &str {
        self.state(at).map_or("minecraft:air", |state| state.name.as_str())
    }

    fn is(&self, at: Pos, key: &str, value: &str) -> bool {
        self.state(at).is_some_and(|state| state.get(key) == Some(value))
    }

    fn world(&self) -> Pos {
        self.pos
    }
}

/// A face ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub sprite: String,
    pub quad: Quad,
    /// How to lay [`UNIT_FACE`] on it, for a block one can see into: that is drawn from its front only, a plain quad
    /// from both sides.
    pub place: Option<Place>,
}

/// A model of one square, a block wide in x and y at z 0, facing south, textured with all of [`UNIT_SPRITE`].
pub const UNIT_FACE: &str = "create:block/unit_face";
/// The same, blended with what is behind it.
pub const UNIT_FACE_TRANSLUCENT: &str = "create:block/unit_face_translucent";
pub const UNIT_SPRITE: &str = "minecraft:block/stone";

/// Where [`UNIT_FACE`] goes to become a face: scaled, turned about its corner, moved; and where its texture does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: [f32; 3],
    pub axis: [f32; 3],
    pub degrees: f32,
    pub scale: [f32; 3],
    pub uv_scale: [f32; 2],
    pub uv_offset: [f32; 2],
}

impl Place {
    pub fn of(quad: &Quad) -> Place {
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let length = |v: [f32; 3]| v.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
        let unit = |v: [f32; 3]| v.map(|c| c / length(v));
        let [top_left, corner, bottom_right, _] = quad.corners;
        let (across, up) = (sub(bottom_right, corner), sub(top_left, corner));
        // The turn that takes x to `r`, y to `u` and z to `n`, as a quaternion (its largest part first, so that a
        // half turn works too).
        let (r, u) = (unit(across), unit(up));
        let n = [r[1] * u[2] - r[2] * u[1], r[2] * u[0] - r[0] * u[2], r[0] * u[1] - r[1] * u[0]];
        let parts = [
            [1.0 + r[0] + u[1] + n[2], u[2] - n[1], n[0] - r[2], r[1] - u[0]],
            [u[2] - n[1], 1.0 + r[0] - u[1] - n[2], r[1] + u[0], n[0] + r[2]],
            [n[0] - r[2], r[1] + u[0], 1.0 - r[0] + u[1] - n[2], u[2] + n[1]],
            [r[1] - u[0], n[0] + r[2], u[2] + n[1], 1.0 - r[0] - u[1] + n[2]],
        ];
        let best = (0..4).max_by(|a, b| parts[*a][*a].total_cmp(&parts[*b][*b])).unwrap_or(0);
        let [w, x, y, z] = parts[best];
        let sine = length([x, y, z]);
        let turned = sine > 1e-5;
        let [u0, v0, u1, v1] = quad.uv.map(|c| c / 16.0);
        Place {
            at: corner,
            axis: if turned { [x / sine, y / sine, z / sine] } else { [0.0, 1.0, 0.0] },
            degrees: if turned { 2.0 * sine.atan2(w).to_degrees() } else { 0.0 },
            scale: [length(across), length(up), 1.0],
            uv_scale: [u1 - u0, v1 - v0],
            uv_offset: [u0, v0],
        }
    }
}

/// Whether a block of [`TABLE`](crate::rules::ct_blocks::TABLE) fills its whole cell with nothing to see through.
fn is_plain_cube(block: &str) -> bool {
    ["_casing", "_shingles", "_tiles", "_pillar"].iter().any(|end| block.ends_with(end)) || block.starts_with("create:layered_")
}

/// Whether the neighbour on `side` hides the face `own` has there: it fills its cell, or it is more of the same glass
/// (`WindowBlock`, `ConnectedGlassBlock`, `ConnectedGlassPaneBlock` and `IronBarsBlock.skipRendering`).
fn hides(own: &State, other: &State, side: Dir) -> bool {
    if is_plain_cube(&other.name) {
        return true;
    }
    let is_glass = |state: &State| state.name.ends_with("framed_glass");
    let is_window = |state: &State| state.name.ends_with("_window");
    if own.name.ends_with("_pane") {
        let sides = ["north", "south", "west", "east"];
        return own.name == other.name
            && if side.axis() == Axis::Y {
                sides.iter().all(|key| own.get(key) == other.get(key))
            } else {
                own.get(side.name()) == Some("true") && other.get(side.opposite().name()) == Some("true")
            };
    }
    if is_window(own) {
        return own.name == other.name || is_glass(other) && side.axis() != Axis::Y;
    }
    is_glass(own) && is_glass(other)
}

/// `uv` of a face's own sprite moved into the rectangle `[u0, v0, u1, v1]` of another, in texels.
pub fn moved(uv: [f32; 2], into: [f32; 4]) -> [f32; 2] {
    [(into[0] + uv[0] * (into[2] - into[0])) * 16.0, (into[1] + uv[1] * (into[3] - into[1])) * 16.0]
}

/// The faces of the block at `pos` of a structure (`at` gives its blocks), each with the piece of its sheet its
/// neighbours ask for, less those a neighbour hides. `None` for a block that looks as its own model does: no such block, no sprite of it joined, or
/// a face no rectangle of a sprite can cover.
pub fn joined<'a>(table: &Table, faces: &Faces, at: &'a dyn Fn(Pos) -> Option<&'a State>, pos: Pos) -> Option<Vec<Drawn>> {
    let state = at(pos)?;
    if !table.blocks.contains_key(&state.name) {
        return None;
    }
    let near = Around { at, pos };
    let see_through = !is_plain_cube(&state.name);
    let mut any = false;
    let drawn = faces.of(state)?.iter().map(|face| {
        let own = table.sprites.iter().position(|sprite| *sprite == face.sprite);
        let picked = own.and_then(|own| pick(table, &near, face.side, own as Sprite));
        let (sprite, into) = match picked {
            Some((sprite, into)) => {
                any = true;
                (table.sprites[sprite as usize].clone(), into)
            }
            None => (face.sprite.clone(), [0.0, 0.0, 1.0, 1.0]),
        };
        let hidden = face.cull.is_some_and(|side| near.state(side.normal()).is_some_and(|other| hides(state, other, side)));
        let quad = as_quad(face.corners, face.uvs.map(|uv| moved(uv, into)))?;
        Some((!hidden).then(|| Drawn { sprite, place: see_through.then(|| Place::of(&quad)), quad }))
    });
    let drawn: Option<Vec<Option<Drawn>>> = drawn.collect();
    drawn.filter(|_| any).map(|drawn| drawn.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::ct_blocks::TABLE;

    /// The top of a block whose sprite is `sprite`.
    fn top(sprite: &str) -> Face {
        Face {
            sprite: sprite.to_owned(),
            corners: [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]],
            uvs: [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
            side: Dir::Up,
            cull: Some(Dir::Up),
        }
    }

    #[test]
    fn the_unit_face_lands_on_any_face() {
        // Each side's corners, seen from outside: top left, bottom left, bottom right, top right.
        let faces = [
            [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]],
            [[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]],
            [[0.0, 1.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0]],
            [[1.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [[1.0, 1.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
            [[0.0, 0.75, 0.0], [0.0, 0.25, 0.0], [0.0, 0.25, 0.5], [0.0, 0.75, 0.5]],
        ];
        for corners in faces {
            for k in 0..4 {
                let corners = [0, 1, 2, 3].map(|i| corners[(i + k) % 4]);
                let place = Place::of(&Quad { corners, uv: [2.0, 4.0, 6.0, 12.0] });
                for (corner, unit) in corners.iter().zip([[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0f32]]) {
                    let v = [unit[0] * place.scale[0], unit[1] * place.scale[1], 0.0];
                    // Rodrigues' formula.
                    let (a, (sin, cos)) = (place.axis, place.degrees.to_radians().sin_cos());
                    let cross = [a[1] * v[2] - a[2] * v[1], a[2] * v[0] - a[0] * v[2], a[0] * v[1] - a[1] * v[0]];
                    let dot: f32 = (0..3).map(|i| a[i] * v[i]).sum();
                    for i in 0..3 {
                        let at = place.at[i] + v[i] * cos + cross[i] * sin + a[i] * dot * (1.0 - cos);
                        assert!((at - corner[i]).abs() < 1e-5, "{corners:?} {place:?}");
                    }
                }
                assert_eq!((place.uv_scale, place.uv_offset), ([0.25, 0.5], [0.125, 0.25]));
            }
        }
    }

    #[test]
    fn glass_hides_the_faces_between() {
        let window = State::new("create:oak_window");
        let glass = State::new("create:framed_glass");
        let casing = State::new("create:brass_casing");
        assert!(hides(&window, &window, Dir::Up) && hides(&window, &glass, Dir::East));
        assert!(!hides(&window, &glass, Dir::Up) && !hides(&glass, &window, Dir::East));
        assert!(hides(&window, &casing, Dir::Up) && !hides(&casing, &window, Dir::Up));
        let pane = |north, south| {
            let on = |yes| if yes { "true" } else { "false" };
            State::new("create:oak_window_pane").with("north", on(north)).with("south", on(south))
        };
        assert!(hides(&pane(true, true), &pane(true, true), Dir::North));
        assert!(!hides(&pane(true, true), &pane(true, false), Dir::North));
        assert!(!hides(&pane(true, true), &pane(true, false), Dir::Up));
    }

    #[test]
    fn every_state_is_listed_once_with_sorted_properties() {
        for block in TABLE.blocks.keys() {
            let states = states(block);
            let mut keys: Vec<String> = states.iter().map(|s| key(block, s.iter().copied())).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), states.len(), "{block}");
            assert!(states.iter().all(|s| s.is_sorted()), "{block}");
        }
        assert_eq!(states("create:andesite_casing"), [Vec::new()]);
        assert_eq!(states("create:oak_window_pane").len(), 16);
        assert_eq!(states("create:fluid_tank").len(), 384);
    }

    #[test]
    fn a_state_is_found_however_its_properties_are_ordered() {
        let mut faces = Faces::default();
        faces.insert("create:oak_window_pane", &[("east", "true"), ("north", "false"), ("waterlogged", "false")], vec![]);
        let state = State::new("create:oak_window_pane")
            .with("waterlogged", "true")
            .with("north", "false")
            .with("east", "true");
        assert!(faces.of(&state).is_some());
        assert!(faces.of(&state.with("east", "false")).is_none());
    }

    #[test]
    fn casings_of_a_structure_join() {
        const CASING: &str = "create:andesite_casing";
        let mut faces = Faces::default();
        faces.insert(CASING, &[], vec![top("create:block/andesite_casing"), Face { cull: None, ..top("create:block/other") }]);
        let (casing, stone) = (State::new(CASING), State::new("minecraft:stone"));
        let shown = |blocks: &[(Pos, &State)], pos: Pos| {
            joined(&TABLE, &faces, &|at| blocks.iter().find(|(p, _)| *p == at).map(|(_, s)| *s), pos)
        };
        let alone = shown(&[([0; 3], &casing)], [0; 3]).unwrap();
        let two = shown(&[([0; 3], &casing), ([1, 0, 0], &casing)], [0; 3]).unwrap();
        assert_eq!(alone[0].sprite, "create:block/andesite_casing_connected");
        assert_ne!(alone[0].quad.uv, two[0].quad.uv);
        // A tile is an eighth of the sheet: two texels.
        assert_eq!((two[0].quad.uv[2] - two[0].quad.uv[0]).abs(), 2.0);
        // Another sprite of the model stays whole.
        assert_eq!((two[1].sprite.as_str(), two[1].quad.uv), ("create:block/other", [0.0, 0.0, 16.0, 16.0]));
        assert_eq!(shown(&[([0; 3], &stone)], [0; 3]), None);
        assert_eq!(shown(&[], [0; 3]), None);
    }
}
