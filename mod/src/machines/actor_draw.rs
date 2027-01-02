//! What the actors on a structure draw besides their block's model: a Drill's turning head, a
//! Saw's blade, a Harvester's blade (`DrillRenderer.renderInContraption`,
//! `SawRenderer.renderInContraption`, `HarvesterRenderer.renderInContraption`, `RollerRenderer.renderInContraption`),
//! and a Deployer's shaft, pole and hand.
//! A controller says
//! how its structure moves ([`set_motion`]) just before it draws the blocks, and
//! `contraption::draw_blocks` asks [`draw_actor`] for each block.
//!
//! Create turns each at the actor's `MovementContext.getAnimationSpeed()`: its motion in blocks a
//! tick (the length in thousandths, rounded to hundreds, negative), `angle = renderTime / 20 *
//! speed` degrees, 700 while the structure is stalled. The client has no contexts, so the motion
//! is worked out from the controller's own speed: the way a piston, a gantry, a pulley, a cart or a carriage slides, the
//! angle a bearing turns a tick. `rules::actor::Seen` says from that which parts turn: not with the structure's back
//! first, nor those the Contraption Controls switched off. An elevator's cabin doesn't say which way it goes, so its
//! actors turn both ways.

use std::cell::Cell;

use create_kinetics::rules::actor::{self, Seen};
use create_kinetics::rules::portable_interface::rotate_vec;
use super::contraption::MovedBlock;
use create_kinetics::{Axis, Dir, Pos};
use crate::compat::{BlockEntityDraw, Hooks, Host};

struct Shared;

impl Hooks for Shared {}

/// A module of shared code: no hooks of its own.
pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// How the structure being drawn moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Still,
    /// Held still by an actor (`contraption.stalled` on the client).
    Stalled,
    /// Slides, this many blocks a tick, its way not known.
    Slide(f32),
    /// Slides by this much a tick, in the structure's own frame (`relativeMotion`).
    Along([f64; 3]),
    /// Turns about the axis through its anchor, this many radians a tick, right-handed.
    Turn { axis: Axis, radians: f32 },
}

impl Motion {
    /// What slides along `facing`, `speed` blocks a tick.
    pub fn along(facing: Dir, speed: f32) -> Motion {
        Motion::Along(facing.normal().map(|n| f64::from(n) * f64::from(speed)))
    }

    /// How what hangs from the bearing at `bearing` of a structure that moves like this does, in its own frame, which
    /// `upright` turns back from the structure's.
    pub fn hung(self, bearing: Pos, upright: &[(Axis, f32)]) -> Motion {
        let way = match self {
            Motion::Turn { axis, radians } => actor::turning_motion(axis, radians, bearing),
            Motion::Along(way) => way,
            _ => return self,
        };
        Motion::Along(upright.iter().fold(way, |way, (axis, degrees)| rotate_vec(way, *axis, -f64::from(*degrees))))
    }

    /// How the actor at `local` that faces `facing` moves with it.
    fn seen(self, local: Pos, facing: Dir, disabled: bool) -> Seen {
        let by = |v: [f64; 3]| {
            let speed = v.iter().map(|c| c * c).sum::<f64>().sqrt() as f32;
            (speed, actor::pointing_towards(v, facing.opposite()))
        };
        let (speed, backwards) = match self {
            Motion::Still | Motion::Stalled => (0.0, false),
            Motion::Slide(blocks) => (blocks, false),
            Motion::Along(v) => by(v),
            Motion::Turn { axis, radians } => by(actor::turning_motion(axis, radians, local)),
        };
        Seen { stalled: matches!(self, Motion::Stalled), speed, backwards, disabled }
    }
}

thread_local! {
    static MOTION: Cell<Motion> = const { Cell::new(Motion::Still) };
}

/// The motion of the structure about to be drawn. Taken by the next `draw_blocks`.
pub fn set_motion(motion: Motion) {
    MOTION.with(|m| m.set(motion));
}

/// Takes the motion `draw_blocks` draws with, leaving none for whatever draws next.
pub(super) fn take_motion() -> Motion {
    MOTION.with(|m| m.replace(Motion::Still))
}

/// How far a part that turns `rate` degrees a tick has turned on this frame (`AnimationTickHolder.getRenderTime`).
///
/// Turned by the pose, not by the game's `spin`: that takes one turn at a time, about a point of the *controller's* cell
/// whatever the pose, so a head on a structure circled the controller, and `still` after it ended the bearing's own turn
/// for every block that came later. What draws it is drawn again each frame (`Parsed::has_turning_part`).
pub(super) fn turned(draw: &BlockEntityDraw, rate: f32) -> f32 {
    create_kinetics::rules::carried_block::turned(0.0, f64::from(rate), draw.animation)
}

const CENTRE: [f32; 3] = [0.5; 3];
const BLADE: &str = "create:block/mechanical_harvester/blade";
/// `HarvesterRenderer.PIVOT` in pixels.
const HARVESTER_PIVOT: [f32; 3] = [0.0, 6.0 / 16.0, 9.0 / 16.0];

/// Draws the moving parts of `block`, under the pose in force. `disabled`: the filters the structure's Contraption Controls
/// switched off.
pub(super) fn draw_actor(host: &dyn Host, draw: &mut BlockEntityDraw, block: &MovedBlock, motion: Motion, disabled: &[String]) {
    let state = &block.state;
    let Some(kind) = actor::kind_of(&state.name) else { return };
    let Some(facing) = state.dir("facing") else { return };
    let seen = motion.seen(block.local, facing, actor::is_disabled(disabled, &state.name));
    // Degrees a tick: `angle = renderTime / 20 * speed`.
    let rate = seen.part_speed(kind) / 20.0;
    match kind {
        actor::Kind::Drill => {
            draw.push();
            draw.rotate_about(facing.axis().unit(), turned(draw, rate), CENTRE);
            super::drill::draw_facing(host, draw, super::drill::HEAD, facing);
            draw.pop();
        }
        actor::Kind::Saw => {
            let horizontal = create_kinetics::rules::saw::is_horizontal(facing);
            super::saw::draw_blade(host, draw, facing, state.flag("axis_along_first"), i8::from(seen.saw_runs(horizontal)));
        }
        actor::Kind::Harvester => draw_blade(host, draw, facing, rate),
        actor::Kind::Roller => {
            // `RollerRenderer.renderInContraption`: the wheel and the frame. Its `translate(0, -.25, 0)` is in world
            // space there, here along the structure's own down.
            super::roller::draw_wheel(host, draw, facing, rate);
            super::roller::draw_frame(host, draw, facing);
        }
        actor::Kind::Deployer => {
            // `context.position`: the cell two in front (`getActiveAreaOffset`). A Ponder scene's has none, and knocks.
            let point = facing.normal().map(|n| n as f32 * 2.0 + 0.5);
            let place = draw.place(point).filter(|_| !seen.stalled && !draw.in_scene);
            let off_centre = place.map(|(at, _)| at.iter().map(|v| (v - v.floor() - 0.5).powi(2)).sum::<f64>().sqrt());
            let distance = match seen.disabled {
                true => 0.0,
                false => create_kinetics::rules::deployer::moving_hand_offset(off_centre, draw.animation),
            };
            let along_first = state.flag("axis_along_first");
            super::deployer::draw_on_structure(host, draw, block.data.as_ref(), (facing, along_first), turned(draw, rate), distance);
        }
        _ => {}
    }
}

/// `HarvesterRenderer.transform`: the blade turned to its facing, then about the pivot.
pub(super) fn draw_blade(host: &dyn Host, draw: &mut BlockEntityDraw, facing: Dir, rate: f32) {
    draw.push();
    crate::draw::face_south(draw, facing);
    // About `Direction.WEST`.
    draw.rotate_about([-1.0, 0.0, 0.0], turned(draw, rate), HARVESTER_PIVOT);
    host.draw_model(draw, BLADE, 0xFF_FFFF);
    draw.pop();
}
