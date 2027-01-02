//! Moving structures made solid: Create's `ContraptionCollider.collideEntities`, on the new mod API.
//!
//! A structure that moves (the piston, the rope and elevator pulleys, the gantry, the bearing and
//! so the windmill) is a controller's block entity, not an entity: Horizon has no entity type a mod
//! can give a collider. So the collider reads the structure from the controller and runs the
//! entities against it each tick:
//!
//! - **where the structure is** is a function of game time that each controller already knows for
//!   drawing (`solid_sample` in `piston.rs`, `pulley.rs`, `gantry.rs`, `bearing.rs`, `clockwork_bearing.rs`,
//!   `elevator.rs`);
//!   this module asks it for now and a tick ago ([`Sample`]) and keeps the answer in a table
//!   ([`registry`]). The server asks after each controller's tick ([`server::observe`], called by the
//!   block entity part), a client from its own copy of the block entity's tick ([`client::observe`]):
//!   a client sees the structure where it draws it, at the same game time.
//! - **what is solid** is the collision shape of each block of the structure ([`shapes`]): the
//!   server asks the game for the shape of each distinct state (`LevelRef::block_shape`) and puts it
//!   in the controller's update tag, a client can't ask for it.
//! - **the server** ([`server::level_tick`], `level_tick_post`) runs Create's loop for every entity
//!   but players (a server player is not collided: `PlayerType.SERVER`): the entities near each
//!   structure go through `collider::collide_entities`, and what comes out is applied with the host:
//!   a teleport for the position Create sets, `set_velocity` for the motion, `reset_fall_distance`.
//!   It is applied after the tick rather than inside `entity_move`, which takes no host and is told
//!   neither the entity's position nor its box, only its id and the move it asks for. Create sets
//!   the entity's position at the end of the level tick too.
//! - **a client** collides its own player ([`client::player_tick_post`]): the client moves its player itself and the
//!   server doesn't predict it, so this is the only place the structure can push, carry and hold up the player. The
//!   clipping rescue (`safetyLock`) is there too. As in Create, it runs after the client told the server where the
//!   player went, so a message of its own says the player stands on a structure (`ClientMotionPacket`:
//!   [`server::client_motion`], `rules::client_motion`), or the server would see it fall.
//!
//! The rules are `create_kinetics::rules::{collider, collider_obb, client_motion, solid}`; this is glue.

pub mod client;
pub(crate) mod registry;
pub(crate) mod server;
pub(crate) mod shapes;

use create_kinetics::rules::collider_obb::Aabb;
use create_kinetics::rules::solid::{Solid, SolidBlock, collide_bounding_box};
use create_kinetics::rules::burner_head::shortest_angle_diff;
use create_kinetics::rules::clockwork;
use create_kinetics::rules::stabilized::Hung;
use create_kinetics::{Axis, Pos};
use std::sync::Arc;

use crate::machines::contraption as engine;

/// Where a structure is at a game time and a tick before it, as a controller reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sample {
    /// A structure that slides (piston, pulleys, gantry): the world position of the anchor cell's
    /// minimum corner, now and a tick ago.
    Slide { now: [f64; 3], prev: [f64; 3] },
    /// A structure that turns (bearing): right-handed about `axis` through the centre of the anchor
    /// cell by `now` degrees, `prev` a tick ago.
    Turn { axis: Axis, now: f32, prev: f32 },
    /// A carriage of a train (`OrientedContraptionEntity`): the entity's position (the bogey's block's bottom middle)
    /// and its yaw and pitch (`yaw`, `pitch` as the entity keeps them), now and a tick ago.
    Oriented { now: [f64; 3], prev: [f64; 3], initial_yaw: f32, yaw: f32, prev_yaw: f32, pitch: f32, prev_pitch: f32 },
}

/// The furthest (blocks) a structure is taken to have moved between two reports. Further is a jump (through a portal,
/// a train put back on another track), which carries nobody.
pub(crate) const JUMP: f64 = 8.0;

impl Sample {
    /// The step cut in two at `share` of its way: up to there, and from there on.
    pub(crate) fn split(self, share: f64) -> (Sample, Sample) {
        let between = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * share);
        let turned = |a: f32, b: f32| a + shortest_angle_diff(a, b) * share as f32;
        match self {
            Sample::Slide { now, prev } => {
                let mid = between(prev, now);
                (Sample::Slide { now: mid, prev }, Sample::Slide { now, prev: mid })
            }
            Sample::Turn { axis, now, prev } => {
                let mid = turned(prev, now);
                (Sample::Turn { axis, now: mid, prev }, Sample::Turn { axis, now, prev: mid })
            }
            Sample::Oriented { now, prev, initial_yaw, yaw, prev_yaw, pitch, prev_pitch } => {
                let (at, mid_yaw, mid_pitch) = (between(prev, now), turned(prev_yaw, yaw), turned(prev_pitch, pitch));
                (
                    Sample::Oriented { now: at, prev, initial_yaw, yaw: mid_yaw, prev_yaw, pitch: mid_pitch, prev_pitch },
                    Sample::Oriented { now, prev: at, initial_yaw, yaw, prev_yaw: mid_yaw, pitch, prev_pitch: mid_pitch },
                )
            }
        }
    }

    /// This sample, reported `ticks` after `last` of the same structure: an oriented structure's last tick is where it
    /// was last reported, as `xo = getX()` is taken before a carriage moves, not where its motion says it should have
    /// been. So what stands on it is carried by exactly as much as it moved here, news early, late or corrected.
    pub(crate) fn after(self, last: &Sample, ticks: i64) -> Sample {
        let (
            Sample::Oriented { now, initial_yaw, yaw, pitch, .. },
            Sample::Oriented { now: at, prev, yaw: last_yaw, prev_yaw, pitch: last_pitch, prev_pitch, .. },
        ) = (self, *last)
        else {
            return self;
        };
        let jumped = (0..3).any(|i| (now[i] - at[i]).abs() > JUMP);
        let (prev, prev_yaw, prev_pitch) = match ticks {
            _ if jumped => (now, yaw, pitch),
            // Reported twice in a tick: the step is still from the tick before.
            0 => (prev, prev_yaw, prev_pitch),
            1..=STAY => (at, last_yaw, last_pitch),
            _ => (now, yaw, pitch),
        };
        Sample::Oriented { now, prev, initial_yaw, yaw, prev_yaw, pitch, prev_pitch }
    }

    /// [`Self::after`] for the structure of a controller whose block entity is `id`. A clock's hand chases the time from
    /// where the last news put it, so it too was a tick ago where it was last reported.
    pub(crate) fn following(self, id: &str, last: &Sample, ticks: i64) -> Sample {
        let (Sample::Turn { axis, now, .. }, Sample::Turn { now: at, prev, .. }, true) = (self, *last, id == clockwork::ID)
        else {
            return self.after(last, ticks);
        };
        let prev = match ticks {
            0 => prev,
            1..=STAY => at,
            _ => now,
        };
        // The angle goes back to 0 past a full turn.
        Sample::Turn { axis, now, prev: now - shortest_angle_diff(prev, now) }
    }
}

/// The structures of the controller at `pos`, each by what the engine knows it by and what it is kept under here
/// ([`key_of`]). A Clockwork Bearing has two, its hands.
pub(crate) fn structures_of(id: &str, nbt: &crate::compat::Compound, pos: Pos) -> impl Iterator<Item = (Pos, Pos)> {
    let minute = (id == clockwork::ID).then(|| clockwork::minute_key(pos));
    std::iter::once((pos, key_of(id, nbt, pos))).chain(minute.map(|key| (key, key)))
}

/// Whether the structure of the controller `id` is set down as it was assembled, however it had turned (`disassemble`
/// zeroes the angle first).
pub(crate) fn lands_unturned(id: &str) -> bool {
    id == "create:windmill_bearing" || id == clockwork::ID
}

/// What a controller's structure is kept under: its block, or for a carriage its train and number, because the block a
/// carriage is drawn by changes every few blocks it runs.
pub(crate) fn key_of(id: &str, nbt: &crate::compat::Compound, pos: Pos) -> Pos {
    if id != crate::machines::train_draw::ANCHOR {
        return pos;
    }
    crate::machines::train_draw::carriage_key(nbt).unwrap_or(pos)
}

/// The block entities that are controllers of a structure, by id.
pub fn is_controller(id: &str) -> bool {
    matches!(
        id,
        "create:mechanical_piston"
            | "create:sticky_mechanical_piston"
            | "create:rope_pulley"
            | "create:elevator_pulley"
            | "create:gantry_shaft"
            | "create:mechanical_bearing"
            | "create:windmill_bearing"
            | clockwork::ID
            | "create:carriage_anchor"
    )
}

/// Ticks a structure stays solid after its controller last reported it: a controller reports each
/// tick it runs, and a structure at rest for a few ticks (the network is solved again after a load)
/// is still there.
pub(crate) const STAY: i64 = 12;

/// Where the structure of the controller at `pos` is at game time `t` and a tick before, asked of
/// the machine whose block entity it is. `entity` holds the saved scalars (the structure itself is
/// not read), `anchor` is `Contraption.anchor` and `at` says which of its structures ([`structures_of`]).
pub(crate) fn sample_of(
    host: &dyn crate::compat::Host,
    pos: Pos,
    at: Pos,
    entity: &crate::compat::ModBlockEntity,
    anchor: Pos,
    t: f64,
    side: registry::Side,
) -> Option<Sample> {
    use crate::machines::{bearing, clockwork_bearing, elevator, gantry, piston, pulley};
    piston::solid_sample(host, pos, entity, anchor, t)
        .or_else(|| clockwork_bearing::solid_sample(host, pos, at, entity, t))
        .or_else(|| pulley::solid_sample(host, pos, entity, anchor, t))
        .or_else(|| gantry::solid_sample(host, pos, entity, anchor, t))
        .or_else(|| bearing::solid_sample(host, pos, entity, anchor, t))
        .or_else(|| elevator::solid_sample(host, pos, entity, anchor, t))
        .or_else(|| crate::machines::train_draw::solid_sample(entity, t, side))
}

/// The entity's data without the structures (`Contraption`, `Minute`, the blocks): what a `solid_sample` reads.
pub(crate) fn light_copy(id: &str, nbt: &crate::compat::Compound) -> crate::compat::ModBlockEntity {
    let mut out = crate::compat::Compound::new();
    for (key, value) in nbt {
        let name = key.to_string_lossy();
        if matches!(value, crate::compat::Tag::Compound(_)) && (name.starts_with("Contraption") || name == engine::MINUTE) {
            continue;
        }
        out.insert(key.clone(), value.clone());
    }
    crate::compat::ModBlockEntity { id: id.to_owned(), nbt: out, items: Vec::new(), data: Vec::new() }
}

/// The solid of a structure, and of each thing that hangs on it.
#[derive(Clone)]
pub(crate) struct Solids {
    pub whole: Arc<Solid>,
    pub parts: Arc<[registry::Part]>,
}

/// The solid of a structure: its blocks' boxes by `shape`, widened round the axis when it turns. What hangs on it
/// doesn't.
pub(crate) fn build_solid(
    moving: &crate::machines::contraption::Moving,
    turn_axis: Option<Axis>,
    shape: &dyn Fn(&create_kinetics::rules::contraption::State) -> Arc<[Aabb]>,
) -> Solids {
    let boxes: Vec<Arc<[Aabb]>> = moving.blocks.iter().map(|b| shape(&b.state)).collect();
    let mut whole: Vec<SolidBlock<'_>> = Vec::new();
    let mut parts: Vec<Vec<SolidBlock<'_>>> = moving.hung.iter().map(|_| Vec::new()).collect();
    for ((b, boxes), hung) in moving.blocks.iter().zip(&boxes).zip(moving.hangs()) {
        hung.map_or(&mut whole, |i| &mut parts[i]).push(SolidBlock { local: b.local, name: &b.state.name, boxes });
    }
    let hanging = moving.hung.iter().zip(&parts);
    let part = |(hung, blocks): (&Hung, &Vec<_>)| registry::Part {
        bearing: hung.bearing,
        solid: Arc::new(Solid::build(blocks, None)),
    };
    Solids { whole: Arc::new(Solid::build(&whole, turn_axis)), parts: hanging.map(part).collect() }
}

/// `Entity.collideBoundingBox` against the world's blocks.
pub(crate) fn world_collide(host: &dyn mod_api::Host, level: mod_api::LevelRef, motion: [f64; 3], bb: &Aabb) -> [f64; 3] {
    let region = bb.expand_towards(motion);
    let area = [
        region.min[0] - 1.0E-3,
        region.min[1] - 1.0E-3,
        region.min[2] - 1.0E-3,
        region.max[0] + 1.0E-3,
        region.max[1] + 1.0E-3,
        region.max[2] + 1.0E-3,
    ];
    let boxes: Vec<Aabb> = level
        .collision_boxes(host, area)
        .unwrap_or_default()
        .iter()
        .map(|b| Aabb::new([b[0], b[1], b[2]], [b[3], b[4], b[5]]))
        .collect();
    collide_bounding_box(motion, bb, &boxes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oriented(x: f64, prev: f64, yaw: f32, prev_yaw: f32) -> Sample {
        Sample::Oriented { now: [x, 0.0, 0.0], prev: [prev, 0.0, 0.0], initial_yaw: 0.0, yaw, prev_yaw, pitch: 0.0, prev_pitch: 0.0 }
    }

    #[test]
    fn a_carriage_moves_from_where_it_was_last_reported() {
        let last = oriented(10.0, 9.6, 90.0, 85.0);
        // The news corrected it: it moved 0.7 here, whatever its motion says of the last tick.
        assert_eq!(oriented(10.7, 10.3, 95.0, 91.0).after(&last, 1), oriented(10.7, 10.0, 95.0, 90.0));
        // Unheard of for a few ticks (its anchor block changed): all the way it went meanwhile.
        assert_eq!(oriented(12.0, 11.6, 95.0, 91.0).after(&last, 5), oriented(12.0, 10.0, 95.0, 90.0));
        // Reported again in the same tick.
        assert_eq!(oriented(10.0, 10.0, 90.0, 90.0).after(&last, 0), last);
        // Gone for long, or somewhere else at once: nobody is carried along.
        assert_eq!(oriented(12.0, 11.6, 95.0, 91.0).after(&last, STAY + 1), oriented(12.0, 12.0, 95.0, 95.0));
        assert_eq!(oriented(90.0, 89.6, 95.0, 91.0).after(&last, 1), oriented(90.0, 90.0, 95.0, 95.0));
        // The others know their last tick themselves.
        let slide = Sample::Slide { now: [1.0; 3], prev: [0.5; 3] };
        assert_eq!(slide.after(&last, 1), slide);
    }

    #[test]
    fn the_controller_ids_are_the_machines_and_the_carriage_anchor() {
        for id in [
            "create:mechanical_piston",
            "create:sticky_mechanical_piston",
            "create:rope_pulley",
            "create:elevator_pulley",
            "create:gantry_shaft",
            "create:mechanical_bearing",
            "create:windmill_bearing",
            "create:clockwork_bearing",
        ] {
            assert!(is_controller(id), "{id}");
        }
        assert!(is_controller("create:carriage_anchor"));
        assert!(!is_controller("create:shaft"));
    }

    #[test]
    fn a_clocks_hand_moves_from_where_it_was_last_reported() {
        let turn = |now: f32, prev: f32| Sample::Turn { axis: Axis::Z, now, prev };
        let clock = clockwork::ID;
        assert_eq!(turn(12.0, 12.0).following(clock, &turn(10.0, 7.0), 1), turn(12.0, 10.0));
        assert_eq!(turn(12.0, 12.0).following(clock, &turn(12.0, 10.0), 0), turn(12.0, 10.0));
        assert_eq!(turn(12.0, 12.0).following(clock, &turn(3.0, 2.0), STAY + 1), turn(12.0, 12.0));
        // Past a full turn, either way.
        assert_eq!(turn(1.0, 1.0).following(clock, &turn(358.0, 356.0), 1), turn(1.0, -2.0));
        assert_eq!(turn(-359.0, -359.0).following(clock, &turn(-358.0, -357.0), 1), turn(-359.0, -358.0));
        assert_eq!(turn(-1.0, -1.0).following(clock, &turn(-359.0, -358.0), 1), turn(-1.0, 1.0));
        // A bearing knows its last tick itself.
        assert_eq!(turn(12.0, 9.0).following("create:mechanical_bearing", &turn(3.0, 2.0), 1), turn(12.0, 9.0));
    }

    #[test]
    fn a_clock_has_two_structures() {
        let nbt = crate::compat::Compound::new();
        let of = |id: &str| structures_of(id, &nbt, [1, 2, 3]).collect::<Vec<_>>();
        assert_eq!(of("create:mechanical_bearing"), [([1, 2, 3], [1, 2, 3])]);
        let minute = clockwork::minute_key([1, 2, 3]);
        assert_eq!(of(clockwork::ID), [([1, 2, 3], [1, 2, 3]), (minute, minute)]);
        assert_eq!(engine::saved_as([1, 2, 3]), ([1, 2, 3], "Contraption"));
        assert_eq!(engine::saved_as(minute), ([1, 2, 3], "Minute"));
        assert!(lands_unturned(clockwork::ID) && !lands_unturned("create:mechanical_bearing"));
    }
}
