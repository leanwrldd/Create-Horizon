//! Create's connected textures (client): casings, windows, glass, palette stones, scaffolding, copper
//! roofs, chassis, crafters, tunnels and tanks show the piece of their connected sheet their neighbours
//! ask for (`ConnectedTextureBehaviour`, `CTModel`).
//!
//! Horizon's chunk mesher asks a face sprite picker for each face of these blocks as it meshes a
//! section, on its worker threads. Which piece it is, is `create_kinetics::rules::ct_blocks`; this
//! registers the picker and reads the blocks around the face for it. The sheets are Create's art: the
//! game reads them from the player's own jar.
//!
//! Known differences from Create, besides the rules':
//! - Only the blocks of the world join. The same blocks on a contraption, in a Ponder scene or in the
//!   inventory show their plain textures.
//! - The Item Vault isn't here: its block entity draws it (`machines/item_vault.rs`).

use std::sync::Arc;

use create_kinetics::rules::ct_blocks::{Near, TABLE, pick};
use create_kinetics::{Pos, rules::ct_blocks};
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
