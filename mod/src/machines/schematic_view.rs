//! The hologram of a positioned Schematic in hand (`SchematicRenderer`), from the client's own `schematics/` folder. It is
//! built once for a file, unturned, and drawn wherever `schematic_client.rs` has it, gliding with it.
//!
//! Every block is drawn by its model, in full light, without the sides another block covers; mirrored, by the mirrored state's
//! (`create_kinetics::rules::schematic_hologram`).
//!
//! Known differences from Create, for the README: a block that only its block entity draws (a chest, a sign, a belt) is a
//! **translucent box in its map colour**, and the moving parts of the others are missing; at most 12,000 blocks within 64 blocks
//! are drawn.

use std::sync::{Arc, Mutex};

use create_kinetics::rules::contraption::State;
use create_kinetics::Pos;
use create_kinetics::rules::map_color;
use create_kinetics::rules::schematic_hologram::{self as rules, MIRRORS};
use create_kinetics::rules::schematic_printer::Layout;
use create_kinetics::rules::schematic_pose::Pose;
use create_kinetics::rules::schematic_transform::{Mirror, Rotation, transform_state};
use crate::compat::{Adapter, Hooks, WorldPrimitivesEvent};

use crate::solid::shapes;
use mod_api::HostBlockStates;

use super::schematic_files as files;

/// Hologram boxes: the block's colour at about half strength.
const ALPHA: u32 = 0x78;
/// The most models and boxes drawn in a frame, and how far from the camera.
const MAX_MODELS: usize = 12_000;
const MAX_BOXES: usize = 150;
const RANGE: f64 = 64.0;

/// A block with no map colour, or one the client doesn't know.
const GREY: u32 = 0x0090_9090;

struct View;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(View)
}

impl Hooks for View {}

/// One block of the hologram, in the file's own coordinates.
#[derive(Clone, Copy)]
enum Cell {
    /// Its state and the sides that are covered, for each of [`MIRRORS`]; `whole`: it is nothing but its sides.
    Model { at: Pos, whole: bool, mirrored: [(mod_api::BlockStateId, u8); 3] },
    Box { min: [f64; 3], max: [f64; 3], colour: u32 },
}

struct Shown {
    /// The file whose hologram is wanted.
    file: Option<String>,
    /// Another file is wanted since the last tick: `client_tick` builds it.
    stale: bool,
    cells: Option<Arc<Vec<Cell>>>,
}

static STATE: Mutex<Shown> = Mutex::new(Shown { file: None, stale: false, cells: None });

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The file to have a hologram of.
pub(super) fn want(file: Option<&str>) {
    let mut state = lock(&STATE);
    if state.file.as_deref() != file {
        *state = Shown { file: file.map(str::to_owned), stale: file.is_some(), cells: None };
    }
}

/// What a state looks like to the hologram.
#[derive(Clone, Copy)]
enum Look {
    Nothing,
    Model([mod_api::BlockStateId; 3]),
    /// The colour and the block-local box of what it fills.
    Box(u32, [f64; 6]),
}

/// The box a state draws as: its map colour and the box round its outline.
fn box_of(map_colour: Option<u8>, outline: &[[f64; 6]]) -> Look {
    let colour = map_colour.and_then(map_color::rgb).unwrap_or(GREY);
    let Some(&first) = outline.first() else { return Look::Nothing };
    let round = outline.iter().fold(first, |round, part| {
        std::array::from_fn(|i| if i < 3 { round[i].min(part[i]) } else { round[i].max(part[i]) })
    });
    Look::Box(colour, round)
}

/// The looks of the states a schematic uses, by the state's text, asked of the game once each; and whether it covers its
/// neighbours' sides (`isSolidRender`).
fn looks<'a>(
    host: &dyn mod_api::ClientHost,
    states: impl Iterator<Item = &'a State>,
) -> std::collections::HashMap<String, (Look, bool)> {
    let id_of = |state: &State| host.block_state_id(&shapes::text(state)).or_else(|| host.block_state_id(&state.name));
    // Without them every block is a box.
    let numbers = crate::compat::client::StateNumbers::of(host);
    let model = |id| numbers.as_ref()?.get(id);
    let mut table = std::collections::HashMap::new();
    for state in states {
        if state.is_air() {
            continue;
        }
        table.entry(shapes::text(state)).or_insert_with(|| {
            // A block the client doesn't know: a grey cube.
            let Some(id) = id_of(state) else { return (Look::Box(GREY, [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]), false) };
            let boxed = || box_of(host.block_states().map_color(id), &host.state_outline(id).unwrap_or_default());
            let look = match (rules::look(&state.name), model(id)) {
                (rules::Look::Nothing, _) => Look::Nothing,
                (rules::Look::Model, Some(plain)) => Look::Model(MIRRORS.map(|mirror| match mirror {
                    Mirror::None => plain,
                    _ => id_of(&transform_state(state, mirror, Rotation::None)).and_then(model).unwrap_or(plain),
                })),
                _ => boxed(),
            };
            (look, matches!(look, Look::Model(_)) && host.block_states().is_solid_render(id).unwrap_or(false))
        });
    }
    table
}

/// Builds the hologram wanted since the last tick; false when its file can't be read.
pub(super) fn client_tick(host: &dyn mod_api::ClientHost) -> bool {
    let file = {
        let mut state = lock(&STATE);
        if !std::mem::take(&mut state.stale) {
            return true;
        }
        state.file.clone()
    };
    let cells = file.and_then(|file| build(host, &file)).map(Arc::new);
    let read = cells.is_some();
    lock(&STATE).cells = cells;
    read
}

fn build(host: &dyn mod_api::ClientHost, file: &str) -> Option<Vec<Cell>> {
    let template = files::load(&Adapter::Client(host), file).ok()?;
    let layout = Layout::new(&template, Rotation::None, Mirror::None);
    let states: Vec<_> = layout.positions().map(|rel| (rel, layout.state(rel))).collect();
    let looks = looks(host, states.iter().map(|(_, state)| state));
    let of = |state: &State| looks.get(&shapes::text(state)).copied();
    let solid: std::collections::HashSet<Pos> =
        states.iter().filter(|(_, state)| of(state).is_some_and(|(_, solid)| solid)).map(|(rel, _)| *rel).collect();
    let mut cells = Vec::new();
    for (at, state) in &states {
        match of(state) {
            // Air has no look.
            None | Some((Look::Nothing, _)) => {}
            Some((Look::Model(ids), whole)) => {
                let covered = MIRRORS.map(|mirror| rules::hidden(*at, |p| solid.contains(&p), mirror));
                if !(whole && covered[0] == 0x3F) {
                    cells.push(Cell::Model { at: *at, whole, mirrored: std::array::from_fn(|i| (ids[i], covered[i])) });
                }
            }
            Some((Look::Box(colour, shape), _)) => {
                // A hair inside the cell so it doesn't fight the block that may stand there.
                const INSET: f64 = 0.01;
                cells.push(Cell::Box {
                    min: std::array::from_fn(|i| f64::from(at[i]) + shape[i] + INSET),
                    max: std::array::from_fn(|i| f64::from(at[i]) + shape[i + 3] - INSET),
                    colour: (ALPHA << 24) | (colour & 0x00FF_FFFF),
                });
            }
        }
    }
    Some(cells)
}

/// The eight corners of a box by the bits of their number, and its faces.
const FACES: [[usize; 4]; 6] = [[0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6], [0, 4, 6, 2], [1, 3, 7, 5]];

/// Draws the hologram of `file`, if it is built, where `pose` has it.
pub(super) fn draw(event: &mut WorldPrimitivesEvent<'_>, file: &str, pose: &Pose) {
    let cells = {
        let state = lock(&STATE);
        match &state.cells {
            Some(cells) if state.file.as_deref() == Some(file) => Arc::clone(cells),
            _ => return,
        }
    };
    let eye = pose.to_local(event.camera);
    let near = |middle: [f64; 3]| (0..3).map(|i| (middle[i] - eye[i]).powi(2)).sum::<f64>() <= RANGE * RANGE;
    let renderer = rules::renderer(pose);
    let (mut models, mut boxes) = (0, 0);
    for cell in cells.iter() {
        match *cell {
            Cell::Model { at, whole, mirrored } if models < MAX_MODELS && near(at.map(|n| f64::from(n) + 0.5)) => {
                let (state, covered) = mirrored[renderer];
                let hidden = covered | rules::behind(at, eye, MIRRORS[renderer]);
                if whole && hidden == 0x3F {
                    continue;
                }
                models += 1;
                let (origin, turn) = rules::copy(pose, at);
                event.primitives.block(state, origin, turn, hidden);
            }
            Cell::Box { min, max, colour } if boxes < MAX_BOXES && near(std::array::from_fn(|i| (min[i] + max[i]) / 2.0)) => {
                boxes += 1;
                let corners: [[f64; 3]; 8] = std::array::from_fn(|n| {
                    pose.to_world([0, 1, 2].map(|i| if n >> i & 1 == 0 { min[i] } else { max[i] }))
                });
                for face in FACES {
                    event.primitives.quad(face.map(|n| corners[n]), colour);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_the_one_round_the_outline_in_the_map_colour() {
        let parts = [[0.0, 0.0, 0.0, 1.0, 0.5, 1.0], [0.5, 0.5, 0.0, 1.0, 1.0, 1.0]];
        let Look::Box(colour, shape) = box_of(Some(11), &parts) else { panic!() };
        assert_eq!((colour, shape), (0x70_7070, [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]));
        assert!(matches!(box_of(Some(0), &parts), Look::Box(GREY, _)));
        assert!(matches!(box_of(Some(11), &[]), Look::Nothing));
    }
}
