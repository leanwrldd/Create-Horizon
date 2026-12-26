//! Striated ores in new chunks (`LayeredOreFeature`): the feature type `create:layered_ore`, which
//! `data/create/worldgen/feature/striated_ores_*.json` name. The layers are `rules::layered_ore`.
//!
//! Create's own file holds the patterns; ours only names them (`"patterns": "overworld"` or `"nether"`), so a data pack can
//! move, thin out or remove the blobs, not write new layers.

use create_kinetics::rules::layered_ore::{self, Dice, Ground, Pair};
use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, DatapackField, DatapackFieldKind, DatapackValue, FeatureContext, FeatureError,
    FeatureType, HeightmapType, Registrar, TagKey,
};
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::compat::Hooks;

struct Nothing;

impl Hooks for Nothing {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Nothing)
}

/// `layered_ore::REPLACES` with the tags looked up: only a host can, and features get none. A tag keeps its key for good.
static REPLACES: OnceLock<Vec<(TagKey, usize)>> = OnceLock::new();

/// Before any chunk is made.
pub(crate) fn server_about_to_start(host: &dyn mod_api::Host) {
    REPLACES.get_or_init(|| {
        let key = |tag: &str| host.tags().key(&mod_api::Identifier::parse(tag).ok()?);
        layered_ore::REPLACES.iter().filter_map(|(tag, which)| Some((key(tag)?, *which))).collect()
    });
}

struct LayeredOre {
    blocks: HashMap<&'static str, BlockKey>,
}

/// One placement: the game's context with the states and tags it needs.
struct Placing<'a> {
    context: &'a mut dyn FeatureContext,
    states: HashMap<&'static str, BlockState>,
    /// What each block of a pair replaces.
    replaces: &'a [(TagKey, usize)],
    placed: bool,
}

impl Dice for Placing<'_> {
    fn int(&mut self, bound: i32) -> i32 {
        self.context.random().next_int_bound(bound)
    }
    fn float(&mut self) -> f32 {
        self.context.random().next_float()
    }
    fn double(&mut self) -> f64 {
        self.context.random().next_double()
    }
}

impl Ground for Placing<'_> {
    fn put(&mut self, pos: [i32; 3], pair: Pair) {
        if !self.context.ensure_can_write(pos) {
            return;
        }
        let Some(&(_, which)) = self.replaces.iter().find(|(tag, _)| self.context.block_in_tag(pos, *tag) == Some(true)) else {
            return;
        };
        if let Some(&state) = self.states.get(pair[which]) {
            self.placed |= self.context.set_block(pos, state, BlockUpdateFlags::CLIENTS);
        }
    }
}

impl FeatureType for LayeredOre {
    fn place(&self, context: &mut dyn FeatureContext, origin: [i32; 3]) -> Result<bool, FeatureError> {
        let (patterns, size) = match (context.config().get("patterns"), context.config().get("size")) {
            (Some(DatapackValue::Text(name)), Some(&DatapackValue::Int(size))) => (name.clone(), size as i32),
            _ => return Ok(false),
        };
        let Some(patterns) = layered_ore::patterns(&patterns) else {
            return Ok(false);
        };
        if context.height(HeightmapType::OceanFloorWg, origin[0], origin[2]).is_none_or(|floor| origin[1] >= floor) {
            return Ok(false);
        }
        let states = self.blocks.iter().map(|(name, key)| (*name, context.state(*key))).collect();
        let Some(replaces) = REPLACES.get() else {
            return Ok(false);
        };
        let mut placing = Placing { context, states, replaces, placed: false };
        layered_ore::place(patterns, size, origin, &mut placing);
        Ok(placing.placed)
    }
}

pub fn register(r: &mut dyn Registrar) {
    let blocks = layered_ore::blocks().into_iter().map(|name| (name, r.block_key(name))).collect();
    let config = vec![
        DatapackField::required("patterns", DatapackFieldKind::Text { max_len: 32 }),
        DatapackField::with_default("size", DatapackFieldKind::Int { min: 1, max: 64 }, DatapackValue::Int(32)),
    ];
    r.register_feature_type("create:layered_ore", config, LayeredOre { blocks });
}
