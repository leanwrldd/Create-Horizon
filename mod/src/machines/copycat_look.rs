//! A Copycat's look (`CopycatModel`, `CopycatStepModel`, `CopycatPanelModel`, `CopycatBarsModel`): the faces of its material,
//! which the game hands out (`block_sprites`), cut and put together as `create_kinetics::rules::copycat_faces` says, in the
//! colours the material has at that place. Glass and its like leave out the sides another Copycat of them covers.
//!
//! The drawing is kept until the block entity changes, which a block put beside it doesn't do: the server sends a Copycat that
//! looks around itself again when something beside it changed ([`neighbour_changed`], [`resend`]).
//!
//! A material with connected textures joins them with those beside it, Copycats or whole blocks.
//!
//! Known differences from Create:
//! - A whole block doesn't join its texture with a Copycat's beside it: the game's mesher, which draws it, sees no material.
//! - On a moving structure and in Ponder no side is left out and no texture joined.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::connected_textures::Quad;
use create_kinetics::rules::contraption::State;
use create_kinetics::rules::copycat::{Material, PANEL, STEP, is_bars, is_trapdoor};
use create_kinetics::rules::copycat_faces::{self as rules, Beside, SIDES, Shape};
use create_kinetics::rules::ct_blocks::{Near, Sprite, TABLE, pick};
use create_kinetics::rules::ct_faces::{Place, moved};
use create_kinetics::{Dir, Pos};
use mod_api::{BlockSprites, BlockState, ClientHost};

use super::copycat::material_of;
use crate::compat::{BlockEntityDraw, Hooks, Host, LevelTickPostEvent, Tag};
use crate::connected_textures::{Through, lay};
use crate::util;

struct Looks;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Looks)
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The shape of the Copycat `block` with these properties.
pub(super) fn shape_of(block: &str, get: impl Fn(&str) -> Option<String>) -> Option<Shape> {
    let facing = || get("facing").as_deref().and_then(Dir::from_name);
    match block {
        PANEL => Some(Shape::Panel { facing: facing()? }),
        STEP => Some(Shape::Step { facing: facing()?, top: get("half").as_deref() == Some("top") }),
        _ => None,
    }
}

// --- the material's faces ---------------------------------------------------------------------------------

type Faces = Option<Arc<(BlockState, BlockSprites)>>;

/// The faces of the materials seen so far, until the textures are loaded anew.
static FACES: LazyLock<Mutex<(u64, HashMap<String, Faces>)>> = LazyLock::new(Mutex::default);

fn faces(client: &dyn ClientHost, material: &Material) -> Faces {
    let (version, name) = (client.block_sprites_version(), super::copycat_props::name_of(material));
    let mut known = lock(&FACES);
    if known.0 != version {
        *known = (version, HashMap::new());
    }
    if let Some(found) = known.1.get(&name) {
        return found.clone();
    }
    let found = client
        .block_state_id(&name)
        .and_then(|state| Some(Arc::new((state, client.block_sprites(&[state]).pop()??))))
        .filter(|found| found.1.sides.iter().all(|side| !side.is_empty()));
    known.1.insert(name, found.clone());
    found
}

/// A texture's whole name: the game leaves out its own namespace here.
fn whole(texture: &str) -> String {
    if texture.contains(':') { texture.to_owned() } else { format!("minecraft:{texture}") }
}

/// The name `draw_quad` takes: without the game's own namespace.
fn short(texture: &str) -> &str {
    texture.strip_prefix("minecraft:").unwrap_or(texture)
}

// --- what is beside it ------------------------------------------------------------------------------------

/// The sides another block covers, or `None` while one of them can't be told yet.
fn hidden(host: &dyn Host, pos: Pos, shape: Shape, material: &Material) -> Option<Vec<Dir>> {
    let mut hidden = Vec::new();
    for side in SIDES {
        let n = side.normal();
        let at = [0, 1, 2].map(|i| pos[i] + n[i]);
        let block = host.block(at);
        let covered = match shape_of(&block, |key| host.block_property(at, key).map(|value| value.to_string())) {
            Some(other) => {
                let others = material_of(&host.mod_block_entity(at)?.nbt);
                rules::is_hidden(shape, material, side, Beside::Copycat(other, &others))
            }
            None => rules::is_hidden(shape, material, side, Beside::Block(&block)),
        };
        if covered {
            hidden.push(side);
        }
    }
    Some(hidden)
}

/// The places around a block, by their offsets.
fn around() -> impl Iterator<Item = Pos> {
    (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z])))
}

/// One of the blocks the textures of a Copycat may join: its state, and a Copycat's shape and material.
struct Cell {
    state: State,
    copycat: Option<(Shape, State)>,
}

/// What the textures on `face` of the Copycat `own` at `pos` see around it.
struct Around<'a> {
    cells: &'a HashMap<Pos, Cell>,
    own: Shape,
    pos: Pos,
    face: Dir,
}

impl Around<'_> {
    fn state(&self, at: Pos) -> Option<&State> {
        let cell = self.cells.get(&at)?;
        Some(match &cell.copycat {
            Some((shape, material)) if at == [0; 3] || !rules::shows_itself(*shape, self.own, at, self.face) => material,
            _ => &cell.state,
        })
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

/// The blocks around the Copycat `own` of `material` at `pos` its textures may join.
fn cells(host: &dyn Host, client: &dyn ClientHost, pos: Pos, own: Shape, material: &Material) -> HashMap<Pos, Cell> {
    let whole = |material: &Material| {
        let name = super::copycat_props::name_of(material);
        State::parse(&client.block_state_id(&name).and_then(|state| client.block_state_string(state)).unwrap_or(name))
    };
    let mut cells = HashMap::new();
    for offset in around() {
        let at = [0, 1, 2].map(|i| pos[i] + offset[i]);
        let block = host.block(at);
        let other = shape_of(&block, |key| host.block_property(at, key).map(|value| value.to_string()));
        if offset != [0; 3] && !rules::joins_towards(own, offset, other) {
            continue;
        }
        let copycat = if offset == [0; 3] {
            Some((own, whole(material)))
        } else {
            other.map(|shape| (shape, whole(&host.mod_block_entity(at).map_or_else(Material::base, |entity| material_of(&entity.nbt)))))
        };
        let text = host.level(host.dimension()).and_then(|level| crate::compat::state_text(host, level, at));
        let state = text.map_or_else(|| State::new(&block), |text| State::parse(&text));
        cells.insert(offset, Cell { state, copycat });
    }
    cells
}

// --- drawing ----------------------------------------------------------------------------------------------

/// Draws the Copycat's material. False, with nothing drawn, for one whose faces can't be had: it is drawn whole then.
pub(super) fn draw(host: &dyn Host, draw: &mut BlockEntityDraw, pos: Pos, shape: Shape, material: &Material) -> bool {
    let panel = match shape {
        Shape::Panel { facing } => Some(facing),
        Shape::Step { .. } => None,
    };
    // `CopycatPanelModel`: a trapdoor is drawn as it is.
    if panel.is_some() && is_trapdoor(&material.block) {
        return false;
    }
    let Some(client) = host.new_client() else { return false };
    let bars = panel.filter(|_| is_bars(&material.block));
    let found = if bars.is_some() { None } else { faces(client, material) };
    if bars.is_none() && found.is_none() {
        return false;
    }
    let mut left_out = Vec::new();
    if rules::looks_around(shape, material) && !draw.carried && !draw.in_scene {
        match hidden(host, pos, shape, material) {
            Some(hidden) => left_out = hidden,
            None => draw.keep_nothing(),
        }
    }
    if let Some(facing) = bars {
        let sprite = rules::bars_sprite(&material.block);
        for (side, quad) in rules::bars(facing) {
            if !side.is_some_and(|side| left_out.contains(&side)) {
                host.draw_quad(draw, short(&sprite), quad.corners, quad.uv, 0xFF_FFFF);
            }
        }
        return true;
    }
    let Some(found) = found else { return false };
    let (state, sprites) = &*found;
    let cells = (rules::joins(&material.block) && !draw.carried && !draw.in_scene).then(|| cells(host, client, pos, shape, material));
    // The sheet a face shows instead of its own sprite, and the part of it.
    let sheet = |side: Dir, texture: &str| {
        let sprite = TABLE.sprites.iter().position(|sprite| sprite == texture)?;
        let (sprite, into) = pick(&TABLE, &Around { cells: cells.as_ref()?, own: shape, pos, face: side }, side, sprite as Sprite)?;
        Some((TABLE.sprites[sprite as usize].clone(), into))
    };
    let shown: Vec<Vec<(String, Option<[f32; 4]>)>> = SIDES
        .into_iter()
        .zip(&sprites.sides)
        .map(|(side, faces)| {
            let named = faces.iter().map(|face| whole(&face.texture));
            named
                .map(|texture| match sheet(side, &texture) {
                    Some((sheet, into)) => (sheet, Some(into)),
                    None => (texture, None),
                })
                .collect()
        })
        .collect();
    let light = draw.light();
    if rules::shines(&material.block) {
        draw.set_light(0xF000F0);
    }
    for piece in rules::pieces(shape) {
        for ((side, faces), shown) in SIDES.into_iter().zip(&sprites.sides).zip(&shown) {
            if !piece.sides.contains(&side) || left_out.contains(&side) {
                continue;
            }
            for (layer, (face, (texture, into))) in faces.iter().zip(shown).enumerate() {
                let Some((corners, uv)) = face.quad_on(util::direction(side), piece.from, piece.to) else { continue };
                let uv = into.map_or(uv, |into| {
                    let ([u0, v0], [u1, v1]) = (moved([uv[0] / 16.0, uv[1] / 16.0], into), moved([uv[2] / 16.0, uv[3] / 16.0], into));
                    [u0, v0, u1, v1]
                });
                // A face over another (grass over dirt) stands off it by a hair.
                let off = layer as f32 * 0.0005;
                let n = side.normal();
                let corners = corners.map(|corner| [0, 1, 2].map(|i| corner[i] + piece.moved[i] + n[i] as f32 * off));
                let tint = client.block_tint_color(*state, face.tint_index, pos).unwrap_or(0xFF_FFFF);
                let through = if face.translucent {
                    Some(Through::Tinted)
                } else {
                    face.sprite.cutout.then_some(Through::Holes)
                };
                let place = Place::of(&Quad { corners, uv });
                if !through.is_some_and(|through| lay(host, draw, texture, &place, through, tint)) {
                    host.draw_quad(draw, short(texture), corners, uv, tint);
                }
            }
        }
    }
    draw.set_light(light);
    true
}

// --- a change beside it -----------------------------------------------------------------------------------

/// Not Create's: how many times something changed beside the Copycat.
pub(super) const BESIDE: &str = "Beside";

/// The Copycats something changed beside, to be sent to the clients again.
static CHANGED: LazyLock<Mutex<Vec<(&'static str, Pos)>>> = LazyLock::new(Mutex::default);

/// A block beside the Copycat of `state` at `pos` changed (server).
pub(crate) fn neighbour_changed(level: &dyn mod_api::LevelHost, dimension: &'static str, state: BlockState, pos: Pos) {
    let Some(block @ (PANEL | STEP)) = level.state_block(state) else { return };
    let shape = shape_of(block, |key| level.state_property(state, key).map(str::to_owned));
    let material = level.block_entity_data_at(pos).map(|data| material_of(&data));
    if shape.zip(material).is_some_and(|(shape, material)| rules::looks_around(shape, &material)) {
        let mut changed = lock(&CHANGED);
        if !changed.contains(&(dimension, pos)) {
            changed.push((dimension, pos));
        }
    }
}

/// Sends the Copycat that looks around itself at `pos`, if there is one, to the clients again.
fn resend(host: &mut dyn Host, pos: Pos) {
    let block = host.block(pos);
    let Some(shape) = shape_of(&block, |key| host.block_property(pos, key).map(|value| value.to_string())) else { return };
    let material = host.mod_block_entity(pos).map(|entity| material_of(&entity.nbt));
    if material.is_some_and(|material| rules::looks_around(shape, &material)) {
        // A client that gets what it has keeps its drawing.
        host.change_mod_block_entity(pos, &mut |entity| {
            let seen = util::int(&entity.nbt, BESIDE).wrapping_add(1);
            entity.nbt.insert(BESIDE.into(), Tag::Int(seen));
        });
        host.block_entity_sync(pos);
    }
}

/// The Copycat at `pos` got another material: those beside it may show more or less of themselves.
pub(super) fn resend_beside(host: &mut dyn Host, pos: Pos) {
    for offset in around().filter(|offset| *offset != [0; 3]) {
        resend(host, [0, 1, 2].map(|i| pos[i] + offset[i]));
    }
}

impl Hooks for Looks {
    fn level_tick_post(&self, host: &mut dyn Host, event: &mut LevelTickPostEvent<'_>) {
        let here: Vec<Pos> = {
            let mut changed = lock(&CHANGED);
            if changed.is_empty() {
                return;
            }
            let here = changed.iter().filter(|(dimension, _)| *dimension == event.dimension).map(|(_, pos)| *pos).collect();
            changed.retain(|(dimension, _)| *dimension != event.dimension);
            here
        };
        // A texture joins across corners too, and a corner tells no one of its change.
        let asked: HashSet<Pos> =
            here.iter().flat_map(|pos| around().map(|offset| [0, 1, 2].map(|i| pos[i] + offset[i]))).collect();
        for pos in asked {
            resend(host, pos);
        }
    }
}
