//! The client half of minecart contraptions: what the carrier rides along with is drawn here, and made solid.
//! Each client tick the structures the server synced (`minecart_contraption::VIEW`, an attachment on the carrier)
//! are read, and the heading each one has turned to is worked out from how its carrier moved
//! (`OrientedContraptionEntity.updateOrientation`, `rules::cart_assembler::Heading`); `render_living_pre` of the
//! carrier then draws the blocks under a pose turned to that heading and cancels the chicken's own drawing.
//!
//! The same pose is reported to the solid module (`solid::registry`, `Side::Client`, `Sample::Oriented`), so the local
//! player stands on and is pushed by the structure as it is by a bearing's (`ContraptionCollider` for
//! `PlayerType.CLIENT`, run after the local player's tick). The shapes ride in the synced palette.
//!
//! The poses are read once a client tick, after the carts have ticked and before the local player is collided (Horizon ticks
//! the entities first): a pose from another tick than the other structures' would count as one standing still.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use mod_api::AttachmentQueries;

use create_kinetics::rules::cart_assembler::{Heading, Mode};
use create_kinetics::rules::burner_head::vector_to_local;
use create_kinetics::rules::collider_obb::Aabb;
use create_kinetics::rules::contraption::State as BlockState;
use create_kinetics::rules::trains::carriage_pose::Op;
use create_kinetics::Axis;
use crate::compat::{Adapter, BlockEntityDraw, Compound, Host, Hooks, Tag};
use crate::solid::registry::{self, Entry, Side};
use crate::solid::{self, Sample, Solids};

use super::contraption::{self as engine, Parsed};
use super::minecart_contraption::{self as carts, CARRIER};
use crate::util;

/// How far the carrier's feet are above the structure, in blocks: Create's entity sits
/// `getVehicleAttachmentPoint` = 0.19 lower on its cart than a chicken, whose own point is its feet. The structure is then
/// level with the cart, a sixteenth above its blocks. The server's collider uses the same number.
pub const CARRIER_LIFT: f32 = 0.19;
/// How often the data of a structure already known is compared, in client ticks. A new structure is seen at once: its
/// blocks have just left the world from under whoever stood on them.
const REFRESH: u64 = 5;

struct Shown {
    data: Compound,
    parsed: Arc<Parsed>,
    solid: Solids,
    initial_yaw: f32,
    mode: Mode,
    width: f32,
    heading: Heading,
    coupled: bool,
    partner: Option<u32>,
    anchor: create_kinetics::Pos,
    prev: Option<[f64; 3]>,
    /// How far it went in the last tick, for its actors' heads.
    moved: [f64; 3],
}

#[derive(Default)]
struct State {
    ticks: u64,
    /// The client tick the poses were read in.
    read_at: Option<i64>,
    shown: HashMap<u32, Shown>,
}

impl State {
    /// Whether the poses are still to be read at `now`: once a tick, whoever asks first.
    fn due(&mut self, now: i64) -> bool {
        self.read_at.replace(now) != Some(now)
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct View;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(View)
}

/// Reads the synced structures, turns each towards where its cart goes and reports its pose to the solid
/// module: once a client tick. The local player's pass asks before it collides, the client tick for a player that isn't
/// there or doesn't tick.
pub fn client_tick(host: &dyn mod_api::ClientHost) {
    let dimension = host.dimension();
    if host.level(dimension).is_none() {
        return;
    }
    let now = registry::client_now();
    let mut state = lock();
    if !state.due(now) {
        return;
    }
    state.ticks += 1;
    refresh(host, &mut state, now);
    let adapter = Adapter::Client(host);
    for (id, shown) in state.shown.iter_mut() {
        let Some(at) = adapter.entity(*id).and_then(|e| adapter.entity_position(e)) else { continue };
        let at = [at[0], at[1] - f64::from(CARRIER_LIFT), at[2]];
        let pair = shown.coupled.then(|| {
            let first = adapter.vehicle_of(*id).and_then(|cart| adapter.entity(cart).and_then(|e| adapter.entity_position(e)));
            let second = shown.partner.and_then(|p| adapter.entity(p).and_then(|e| adapter.entity_position(e)));
            first.zip(second)
        });
        match pair.flatten() {
            Some((first, second)) => shown.heading.step_coupled(first, second, true),
            None if shown.coupled => shown.heading.prev_yaw = shown.heading.yaw,
            None => {
                shown.heading.step(at, shown.width, shown.mode == Mode::RotationLocked, false);
            }
        }
        let prev = shown.prev.unwrap_or(at);
        shown.prev = Some(at);
        shown.moved = [0, 1, 2].map(|i| at[i] - prev[i]);
        let h = shown.heading;
        let sample = Sample::Oriented {
            now: at,
            prev,
            initial_yaw: shown.initial_yaw,
            yaw: h.yaw,
            prev_yaw: h.prev_yaw,
            pitch: h.pitch,
            prev_pitch: h.prev_pitch,
        };
        registry::put(
            Side::Client,
            dimension,
            carts::key_of(*id),
            Entry {
                controller: carts::key_of(*id),
                solid: shown.solid.whole.clone(),
                anchor: shown.anchor,
                sample,
                seen: now,
                token: 0,
                parts: shown.solid.parts.clone(),
                part: None,
            },
        );
        solid::client::note_dimension(dimension);
    }
}

/// Whether this entity carries a structure this client draws.
pub fn is_carrier(entity: u32) -> bool {
    lock().shown.contains_key(&entity)
}

fn refresh(host: &dyn mod_api::ClientHost, state: &mut State, now: i64) {
    let dimension = host.dimension();
    let Ok(query) = host.query(&carts::VIEW) else {
        for id in state.shown.keys() {
            registry::forget(Side::Client, dimension, carts::key_of(*id));
        }
        state.shown.clear();
        return;
    };
    let compare = state.ticks % REFRESH == 0;
    let mut seen = Vec::new();
    for row in query.iter().flatten() {
        let mod_api::AttachmentHolder::Entity(entity) = row.holder else { continue };
        let id = entity.id();
        seen.push(id);
        if !compare && state.shown.contains_key(&id) {
            continue;
        }
        let Some(carried) = carts::read(row.value) else { continue };
        let partner = carried.partner.and_then(|p| u32::try_from(p).ok());
        if let Some(known) = state.shown.get_mut(&id) {
            known.partner = partner;
            if known.data == *row.value {
                continue;
            }
        }
        let extent = carried.moving.extent();
        let start = carried.start_yaw.unwrap_or(carried.initial_yaw) as f32;
        let heading = state.shown.get(&id).map_or_else(|| Heading::new(start), |s| s.heading);
        let prev = state.shown.get(&id).and_then(|s| s.prev);
        let shapes = match util::get(row.value, "Contraption") {
            Some(Tag::Compound(contraption)) => {
                // What a click on the structure meets (`structure_click`).
                solid::client::note_clickable(dimension, carts::key_of(id), &carried.moving, contraption);
                solid::client::palette_shapes(contraption, "Shape")
            }
            _ => HashMap::new(),
        };
        let solid = solid::build_solid(&carried.moving, Some(Axis::Y), &|s: &BlockState| {
            let boxes: Option<Arc<[Aabb]>> = shapes.get(&solid::shapes::text(s)).cloned();
            boxes.unwrap_or_else(|| solid::shapes::boxes_of(s))
        });
        state.shown.insert(
            id,
            Shown {
                data: row.value.clone(),
                width: (extent[3] - extent[0] + 1) as f32,
                anchor: carried.moving.anchor,
                parsed: Arc::new(Parsed::new(carried.moving)),
                solid,
                initial_yaw: carried.initial_yaw as f32,
                mode: carried.mode,
                heading,
                coupled: carried.coupled,
                partner,
                prev,
                moved: [0.0; 3],
            },
        );
    }
    state.shown.retain(|id, _| {
        let keep = seen.contains(id);
        if !keep {
            registry::fade(Side::Client, dimension, carts::key_of(*id), now);
        }
        keep
    });
}

/// Draws the structure of a carrier in its frame and cancels the chicken's own drawing.
pub fn render_living_pre(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderLivingPreEvent<'_>) -> mod_api::Flow {
    if event.entity.kind != CARRIER {
        return mod_api::Flow::Continue;
    }
    let (parsed, outer, yaw, pitch, initial, along) = {
        let state = lock();
        let Some(shown) = state.shown.get(&event.entity.id) else { return mod_api::Flow::Continue };
        // The pose is turned with the carrier's body (R(-body)); the structure wants, in Create's order, the initial
        // yaw, then the pitch about z, then -yaw: undo the body's turn in the outermost one.
        let yaw = shown.heading.view_yaw(event.entity.partial);
        let pitch = shown.heading.prev_pitch + (shown.heading.pitch - shown.heading.prev_pitch) * event.entity.partial;
        // The cart's motion back through those turns (`reverseRotation`).
        let ops = [Op::RotateY(-yaw), Op::RotateZ(pitch), Op::RotateY(shown.initial_yaw)];
        let along = vector_to_local(shown.moved, &ops);
        (shown.parsed.clone(), event.entity.body_yaw - yaw, yaw, pitch, shown.initial_yaw, along)
    };
    // SAFETY: `draw` is dropped before this function returns, inside the borrow of `event.draw`.
    let mut draw = unsafe { BlockEntityDraw::new(&mut *event.draw) };
    let adapter = Adapter::Client(host);
    if let Some(at) = host.entity(event.entity.id).and_then(|entity| entity.position_at(host, event.entity.partial)) {
        draw.stands_at(at);
        draw.turned(-event.entity.body_yaw);
    }
    draw.push();
    draw.translate([0.0, -CARRIER_LIFT, 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], outer, [0.0; 3]);
    if pitch != 0.0 {
        draw.rotate_about([0.0, 0.0, 1.0], pitch, [0.0; 3]);
    }
    draw.rotate_about([0.0, 1.0, 0.0], initial, [0.0; 3]);
    super::actor_draw::set_motion(super::actor_draw::Motion::Along(along));
    // No block has this place: the doors of this cart's structure.
    let doors = Some([event.entity.id as i32, i32::MIN, 0]);
    // What hangs on it keeps to the world: these turns undone, the last first.
    let upright = [(Axis::Y, -initial), (Axis::Z, -pitch), (Axis::Y, yaw)];
    engine::draw_turned(&adapter, &mut draw, &parsed, [-0.5, 0.0, -0.5], doors, &upright);
    draw.pop();
    mod_api::Flow::Cancel
}

impl Hooks for View {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_poses_are_read_once_a_tick() {
        let mut state = State::default();
        assert!(state.due(10));
        // The client tick asks again after the player's pass has: a second turn would halve every step.
        assert!(!state.due(10));
        assert!(state.due(11));
    }
}
