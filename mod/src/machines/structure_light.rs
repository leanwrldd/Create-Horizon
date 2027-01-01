//! The light on what a moving structure draws: the world's where each block is, and its own lamps' (`rules/structure_light.rs`).
//!
//! The draw knows where its pose stands in the world ([`BlockEntityDraw::place`]), so whoever draws a structure only draws it. A
//! Ponder scene's has no place: it keeps the scene's light.

use create_kinetics::Pos;
use create_kinetics::rules::structure_light::{self as rules, Cell, Read};

use mod_api::HostBlockStates;

use super::contraption::Parsed;
use crate::compat::{BlockEntityDraw, Hooks, Host};
use crate::solid::shapes::text;

struct StructureLight;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(StructureLight)
}

impl Hooks for StructureLight {}

/// The light of a cell, block then sky; `None` where nothing is loaded.
pub(super) fn level(host: &dyn Host, at: Pos) -> Option<(u8, u8)> {
    let host = host.new_client()?;
    let level = host.level(host.dimension())?;
    let read = |layer| Some(level.brightness(host, layer, at)?.clamp(0, 15) as u8);
    Some((read(mod_api::LightLayer::Block)?, read(mod_api::LightLayer::Sky)?))
}

/// The light the structure's own lamps give each of its blocks.
pub(super) fn glow(host: &dyn Host, parsed: &Parsed) -> Vec<u8> {
    let blocks = &parsed.moving.blocks;
    let Some(client) = host.new_client() else { return vec![0; blocks.len()] };
    let states = client.block_states();
    let cells: Vec<Cell> = blocks
        .iter()
        .map(|block| {
            let state = client.block_state_id(&text(&block.state));
            let of = |read: &dyn Fn(mod_api::BlockState) -> Option<u8>| state.and_then(read).unwrap_or(0);
            Cell {
                at: block.local,
                emission: of(&|state| states.light_emission(state)),
                dampening: of(&|state| states.light_dampening(state)),
            }
        })
        .collect();
    rules::glow(&cells)
}

/// Lights what is drawn next by the world where `middle`, a point of the pose in force, is; at least as bright as `glow`.
/// Where the world isn't loaded the light stays, and the draw isn't kept.
pub(super) fn light(host: &dyn Host, draw: &mut BlockEntityDraw, middle: [f32; 3], glow: u8) {
    remembered(host, draw, middle, glow, &mut None);
}

/// [`light`], with what was read last: the world is read once a tick, not once a frame.
pub(super) fn remembered(host: &dyn Host, draw: &mut BlockEntityDraw, middle: [f32; 3], glow: u8, last: &mut Option<Read>) {
    let Some((middle, turning)) = draw.place(middle) else { return };
    let tick = draw.game_time;
    if let Some(read) = last.filter(|read| read.holds(tick, middle)) {
        draw.set_light(rules::packed((read.light.0.max(glow), read.light.1)));
        return;
    }
    let lights: Option<Vec<_>> = rules::cells(middle, turning).into_iter().map(|at| level(host, at)).collect();
    match lights {
        Some(lights) => {
            let (block, sky) = rules::mean(&lights);
            *last = Some(Read { tick, middle, light: (block, sky) });
            draw.set_light(rules::packed((block.max(glow), sky)));
        }
        None => draw.keep_nothing(),
    }
}
