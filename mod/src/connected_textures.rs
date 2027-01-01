//! Create's connected textures (client): casings, windows, glass, palette stones, scaffolding, copper
//! roofs, chassis, crafters, tunnels and tanks show the piece of their connected sheet their neighbours
//! ask for (`ConnectedTextureBehaviour`, `CTModel`).
//!
//! Horizon's chunk mesher asks a face sprite picker for each face of these blocks as it meshes a
//! section, on its worker threads. Which piece it is, is `create_kinetics::rules::ct_blocks`; this
//! registers the picker and reads the blocks around the face for it. The sheets are Create's art: the
//! game reads them from the player's own jar.
//!
//! A moving structure is drawn by its controller, not by the mesher: its blocks' faces, as the game baked
//! them ([`keep_faces`]), are drawn one by one with the piece its own neighbours ask for
//! (`create_kinetics::rules::ct_faces`).
//!
//! Known differences from Create, besides the rules':
//! - The same blocks in a Ponder scene show their plain textures. (In the inventory they do in Create too.)
//! - The Item Vault isn't here: its block entity draws it (`machines/item_vault.rs`).

use std::sync::{Arc, PoisonError, RwLock};

use create_kinetics::rules::ct_blocks::{Near, TABLE, pick};
use create_kinetics::rules::contraption::State;
use create_kinetics::rules::ct_faces::{self, Drawn, Face, Faces, Place};
use create_kinetics::{Pos, rules::ct_blocks};
use crate::compat::{BlockEntityDraw, Host, NativeModelMaterial, NativeModelRenderOptions, NativeModelShade, NativeModelUvShift};
use mod_api::{BlockAndTintGetter, BlockMetadata, FaceSpritePicker, PickedFace, SpritePick};

struct Picker;

/// The blocks around the face's own, as the mesher sees them.
struct Around<'a> {
    metadata: &'a dyn BlockMetadata,
    level: &'a dyn BlockAndTintGetter,
    pos: Pos,
}

impl Around<'_> {
    fn state(&self, at: Pos) -> mod_api::BlockState {
        self.level.block_state([0, 1, 2].map(|i| self.pos[i] + at[i]))
    }
}

impl Near for Around<'_> {
    fn id(&self, at: Pos) -> &str {
        self.metadata.name(self.state(at).block()).unwrap_or("minecraft:air")
    }

    fn is(&self, at: Pos, key: &str, value: &str) -> bool {
        self.state(at).property(self.metadata, key) == Ok(Some(value))
    }

    fn world(&self) -> Pos {
        self.pos
    }
}

impl FaceSpritePicker for Picker {
    fn pick(&self, face: &PickedFace<'_>, level: &dyn BlockAndTintGetter) -> SpritePick {
        let around = Around { metadata: face.metadata, level, pos: face.pos };
        match pick(&TABLE, &around, crate::dir(face.side), face.sprite) {
            Some((sprite, uv)) => SpritePick::Sprite { sprite, uv },
            None => SpritePick::Keep,
        }
    }
}

/// The picker's sprites are the rules' table in its own order, so both name them by the same index.
pub fn register(event: &mut mod_api::RegisterFaceSpritePickersEvent<'_>) {
    let table: &ct_blocks::Table = &TABLE;
    let mut blocks: Vec<String> = table.blocks.keys().cloned().collect();
    blocks.sort_unstable();
    event.pickers.register(Arc::new(Picker), blocks, table.sprites.clone());
}

static FACES: RwLock<Option<Faces>> = RwLock::new(None);

/// Keeps the faces of every block with connected textures, from the models the game just baked.
pub fn keep_faces(event: &mod_api::ModifyBakingResultEvent<'_, '_>) {
    let mut kept = Faces::default();
    for block in TABLE.blocks.keys() {
        for props in ct_faces::states(block) {
            let mut faces = Vec::new();
            let known = event.models.visit_block_state(block, &props, |_, model| {
                faces.extend(model.quads().map(|quad| Face {
                    sprite: quad.sprite.to_owned(),
                    corners: *quad.positions,
                    uvs: *quad.uvs,
                    side: crate::dir(quad.facing),
                    cull: quad.cull_face.map(crate::dir),
                }));
            });
            if known {
                kept.insert(block, &props, faces);
            }
        }
    }
    *FACES.write().unwrap_or_else(PoisonError::into_inner) = Some(kept);
}

/// How [`lay`] shows a face one can see through.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Through {
    /// Holes in it, as in glass.
    Holes,
    /// Coloured all over, as stained glass is.
    Tinted,
}

/// Lays the unit face of `sprite` at `place`, seen from its front only, its colours times `tint`. False where it can't be (in a
/// scene).
pub fn lay(host: &dyn Host, draw: &mut BlockEntityDraw, sprite: &str, place: &Place, through: Through, tint: u32) -> bool {
    let (model, material) = match through {
        Through::Holes => (ct_faces::UNIT_FACE, NativeModelMaterial::Cutout),
        Through::Tinted => (ct_faces::UNIT_FACE_TRANSLUCENT, NativeModelMaterial::Model),
    };
    draw.push();
    draw.translate(place.at);
    draw.rotate_about(place.axis, place.degrees, [0.0; 3]);
    draw.scale(place.scale);
    let options = NativeModelRenderOptions {
        material,
        tint,
        shade: NativeModelShade::Entity,
        uv_shift: Some(NativeModelUvShift {
            source_sprite: ct_faces::UNIT_SPRITE,
            target_sprite: sprite,
            scale: place.uv_scale,
            offset: place.uv_offset,
        }),
        ..Default::default()
    };
    let drawn = host.draw_terrain_model(draw, model, options);
    draw.pop();
    drawn
}

/// Draws one of those faces under the pose in force.
pub fn draw_face(host: &dyn Host, draw: &mut BlockEntityDraw, face: &Drawn) {
    let laid = face.place.is_some_and(|place| lay(host, draw, &face.sprite, &place, Through::Holes, 0xFF_FFFF));
    if !laid {
        host.draw_quad(draw, &face.sprite, face.quad.corners, face.quad.uv, 0xFF_FFFF);
    }
}

/// What the block at `pos` of a structure draws instead of its model, if its textures join.
pub fn on_structure<'a>(at: &'a dyn Fn(Pos) -> Option<&'a State>, pos: Pos) -> Option<Vec<Drawn>> {
    let faces = FACES.read().unwrap_or_else(PoisonError::into_inner);
    ct_faces::joined(&TABLE, faces.as_ref()?, at, pos)
}
