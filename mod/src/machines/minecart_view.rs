//! The client half of minecart contraptions: what the carrier rides along with is drawn here. Each client tick
//! the structures the server synced (`minecart_contraption::VIEW`, an attachment on the carrier) are read, and
//! the heading each one has turned to is worked out from how its carrier moved
//! (`OrientedContraptionEntity.updateOrientation`, `rules::cart_assembler::orient`); `render_living_pre` of the
//! carrier then draws the blocks under a pose turned to that heading and cancels the chicken's own drawing.
//!
//! Unverified in game: that the pose starts where the structure's anchor should be (`CARRIER_LIFT`), that
//! `render_living_pre` is heard for a mob that rides, and the sign of the turn.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use mod_api::AttachmentQueries;

use create_kinetics::rules::cart_assembler::{self as rules, Mode};
use crate::compat::{Adapter, BlockEntityDraw, Compound, Host, Hooks};

use super::contraption::{self as engine, Parsed};
use super::minecart_contraption::{self as carts, CARRIER};

/// How far the carrier's feet are above where the structure's anchor cell starts (the cart's own height and the
/// passenger offset), in blocks. A guess, to be measured in game.
const CARRIER_LIFT: f32 = 0.0;
/// How often the set of structures is read again, in client ticks.
const REFRESH: u64 = 5;

struct Shown {
    data: Compound,
    parsed: Arc<Parsed>,
    initial_yaw: f32,
    mode: Mode,
    width: f32,
    yaw: f32,
    prev_yaw: f32,
    target: f32,
    last: Option<[f64; 3]>,
}

#[derive(Default)]
struct State {
    ticks: u64,
    shown: HashMap<u32, Shown>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct View;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(View)
}

/// Reads the synced structures and turns each towards where its cart goes: once a client tick.
pub fn client_tick(host: &dyn mod_api::ClientHost) {
    let mut state = lock();
    state.ticks += 1;
    if state.ticks % REFRESH == 0 {
        refresh(host, &mut state);
    }
    let adapter = Adapter::Client(host);
    for (id, shown) in state.shown.iter_mut() {
        let Some(at) = adapter.entity(*id).and_then(|e| adapter.entity_position(e)) else { continue };
        let moved = shown.last.map_or([0.0, 0.0], |last| [at[0] - last[0], at[2] - last[2]]);
        shown.last = Some(at);
        shown.prev_yaw = shown.yaw;
        let (yaw, target) = rules::orient(
            shown.yaw,
            shown.target,
            moved,
            moved,
            shown.width,
            shown.mode == Mode::RotationLocked,
        );
        shown.yaw = yaw;
        shown.target = target;
    }
}

fn refresh(host: &dyn mod_api::ClientHost, state: &mut State) {
    let Ok(query) = host.query(&carts::VIEW) else {
        state.shown.clear();
        return;
    };
    let mut seen = Vec::new();
    for row in query.iter().flatten() {
        let mod_api::AttachmentHolder::Entity(entity) = row.holder else { continue };
        let id = entity.id();
        seen.push(id);
        if state.shown.get(&id).is_some_and(|s| s.data == *row.value) {
            continue;
        }
        let Some(carried) = carts::read(row.value) else { continue };
        let extent = carried.moving.extent();
        let start = carried.start_yaw.unwrap_or(carried.initial_yaw) as f32;
        let (yaw, prev_yaw, target, last) = state
            .shown
            .get(&id)
            .map_or((start, start, start, None), |s| (s.yaw, s.prev_yaw, s.target, s.last));
        state.shown.insert(
            id,
            Shown {
                data: row.value.clone(),
                width: (extent[3] - extent[0] + 1) as f32,
                parsed: Arc::new(Parsed { extent, moving: carried.moving }),
                initial_yaw: carried.initial_yaw as f32,
                mode: carried.mode,
                yaw,
                prev_yaw,
                target,
                last,
            },
        );
    }
    state.shown.retain(|id, _| seen.contains(id));
}

/// `OrientedContraptionEntity.getViewYRot`: the heading at the frame's `partial`.
fn heading(shown: &Shown, partial: f32) -> f32 {
    shown.prev_yaw + rules::shortest_angle_diff(shown.prev_yaw, shown.yaw) * partial
}

/// Draws the structure of a carrier in its frame and cancels the chicken's own drawing.
pub fn render_living_pre(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderLivingPreEvent<'_>) -> mod_api::Flow {
    if event.entity.kind != CARRIER {
        return mod_api::Flow::Continue;
    }
    let (parsed, turn) = {
        let state = lock();
        let Some(shown) = state.shown.get(&event.entity.id) else { return mod_api::Flow::Continue };
        // The pose is turned with the carrier's body (R(-body)); the structure wants R(-(heading - initial)) from
        // the world: undo the body's turn, then turn by the difference.
        (shown.parsed.clone(), event.entity.body_yaw - (heading(shown, event.entity.partial) - shown.initial_yaw))
    };
    // SAFETY: `draw` is dropped before this function returns, inside the borrow of `event.draw`.
    let mut draw = unsafe { BlockEntityDraw::new(&mut *event.draw) };
    let adapter = Adapter::Client(host);
    draw.push();
    draw.translate([0.0, -CARRIER_LIFT, 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], turn, [0.0; 3]);
    engine::draw_blocks(&adapter, &mut draw, &parsed, [-0.5, 0.0, -0.5]);
    draw.pop();
    mod_api::Flow::Cancel
}

impl Hooks for View {}
