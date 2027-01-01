//! The Mechanical Pump (`PumpBlock`, `PumpBlockEntity`, `PumpRenderer`): a small cogwheel turning
//! about its `facing` axis that pulls fluid in from the tank behind it and pushes it out to the
//! one in front, through the pipes between. Which pipes and tanks it reaches is
//! `create_kinetics::rules::pump`; what flows through them, for all pumps together, is `pipe_flow.rs`.
//!
//! It costs 4 su per RPM (`CStress.setImpact(4.0)`) and, being an `ICogWheel` with no shaft ends
//! of its own, turns only with a small cogwheel beside it (`Kind::encased_cog` with no shaft).
//! Its direction is its `facing`, not the rotation (`PumpBlockEntity.isPullingOnSide`): the
//! Wrench turns it round.
//!
//! Known differences from Create: what it reaches is looked at every second rather than on each neighbour's update.

use std::collections::HashMap;

use create_kinetics::rules::pump::{
    self as rules, Cell, Side, solve_side,
};
use create_kinetics::{Dir, Kind, Node};
use crate::compat::{
    BlockEntityEvent, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockStateId, Compound, Flow, Hooks, Host, LevelHost,
    StandaloneModelsEvent, PlaceBlockEvent, StateForPlacementEvent, UseItemOnEvent,
};

use super::fluids::{self, MECHANICAL_PUMP};
use super::pipe_flow;
use crate::line_up::Placing;
use create_kinetics::rules::line_up;
use crate::{kinetic, util};

type Pos = [i32; 3];

/// `AllPartialModels.MECHANICAL_PUMP_COG`.
const COG: &str = "create:block/mechanical_pump/cog";
const CENTRE: [f32; 3] = [0.5; 3];

struct Pump;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Pump)
}

fn node(facing: Dir) -> Node {
    Node {
        impact: rules::IMPACT,
        ..Node::passive(Kind::encased_cog(facing.axis(), false, false, false))
    }
}

/// `distributePressureTo` for both sides of the pump.
fn solve(host: &mut dyn Host, pos: Pos, facing: Dir, speed: f32) -> (Side, Side) {
    let mut memo: HashMap<Pos, Cell> = HashMap::new();
    let mut cells = |p: Pos| {
        *memo.entry(p).or_insert_with(|| {
            if host.chunk_is_loaded(host.dimension(), [p[0] >> 4, p[2] >> 4]) {
                fluids::classify(&mut *host, p)
            } else {
                Cell::Nothing
            }
        })
    };
    let pull = solve_side(&mut cells, pos, facing.opposite(), true, speed, rules::RANGE);
    let push = solve_side(&mut cells, pos, facing, false, speed, rules::RANGE);
    (pull, push)
}

fn flow(host: &mut dyn Host, pos: Pos, facing: Dir, rpm: f32, nbt: &mut Compound) {
    let now = util::game_time(host);
    let speed = rpm.abs();
    // `PumpFluidTransferBehaviour`: no pressure, no flow, at rest.
    if speed == 0.0 {
        pipe_flow::stop(host, pos);
        pipe_flow::drip(host, pos, nbt, Vec::new());
        return;
    }
    if pipe_flow::wants_look(host.dimension(), pos, facing, speed, now) {
        let sides = solve(&mut *host, pos, facing, speed);
        pipe_flow::reach(host, pos, facing, speed, now, sides, nbt);
    }
    pipe_flow::run(host, pos, now, nbt);
}

/// `KineticBlockEntityRenderer.getRotationOffsetForPosition`: a cog is turned 22.5 degrees where
/// the two other coordinates add up even, so neighbours mesh.
fn phase(pos: Pos, axis: create_kinetics::Axis) -> f32 {
    let sum: i32 = (0..3).filter(|i| *i != axis.index()).map(|i| pos[i]).sum();
    if sum.rem_euclid(2) == 0 { 22.5 } else { 0.0 }
}

impl Hooks for Pump {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.push(COG.to_owned());
    }

    fn block_entity(
        &self,
        _: &mut dyn Host,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<(String, Compound)> {
        (event.block == MECHANICAL_PUMP).then(|| (MECHANICAL_PUMP.to_owned(), kinetic::new_entity()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == MECHANICAL_PUMP {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != MECHANICAL_PUMP {
            return;
        }
        let pos = event.pos;
        let Some(facing) = util::facing(&*host, pos, "facing") else {
            return;
        };
        let Some((rpm, changed)) = kinetic::tick(host, pos, event.entity, node(facing)) else {
            // The network jammed and the pump broke.
            pipe_flow::stop(host, pos);
            return;
        };
        if changed {
            if rpm != 0.0 {
                super::advancements::award(host, pos, create_kinetics::rules::advancements::PUMP);
            }
            host.block_entity_sync(pos);
        }
        flow(host, pos, facing, rpm, &mut event.entity.nbt);
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        (event.entity.id == MECHANICAL_PUMP).then(|| {
            let mut tag = kinetic::update_tag(event.entity);
            // `PipeAttachmentModel`: the drain (`fluid_pipe_attachments.rs`).
            super::fluid_pipe_attachments::copy_rims(&mut tag, &event.entity.nbt);
            super::pipe_flow::copy_drips(&mut tag, &event.entity.nbt);
            tag
        })
    }

    /// `PumpRenderer`: the casing is in the chunk mesh; the cog turns about the facing axis.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if event.block != MECHANICAL_PUMP {
            return;
        }
        let Some(facing) = host
            .block_state_property(event.state, "facing")
            .and_then(Dir::from_name)
        else {
            return;
        };
        let rpm = kinetic::speed(event.entity);
        let axis = facing.axis();
        let draw = &mut *event.draw;
        draw.spin(axis.unit(), CENTRE, rpm * 0.3, phase(event.pos, axis));
        draw.push();
        crate::draw::face_south(draw, facing);
        host.draw_model(draw, COG, 0xFF_FFFF);
        draw.pop();
        draw.still();
        draw.keep();
    }

    /// `DirectionalKineticBlock.getStateForPlacement`: facing away from the player, towards them
    /// when sneaking (Create first looks for a shaft beside it, which a placement hook can't see).
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        if &*event.context.item != MECHANICAL_PUMP {
            return None;
        }
        let it = Placing::of(event);
        let facing = line_up::directional(it.stance, it.shaft());
        level.state_with_property(event.state, "facing", facing.name()).map(Some)
    }

    /// `PumpBlock.getStateForPlacement`: towards a pipe beside it, which only a `Host` can tell.
    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        if &*event.stack.item != MECHANICAL_PUMP {
            return;
        }
        let Some(it) = Placing::placed(host, event.pos) else { return };
        let pipe = crate::line_up::pipes(host, event.pos);
        crate::line_up::set(host, event.pos, "facing", line_up::pump(it.stance, it.shaft(), pipe).name());
    }

    /// The Wrench: sneak-click picks the pump up; a click reverses it (`PumpBlock.getRotatedBlockState`).
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        if &*event.stack.item != util::WRENCH || host.block(event.pos) != MECHANICAL_PUMP {
            return Flow::Continue;
        }
        let pos = event.pos;
        util::wrench(host, pos, |host| {
            if let Some(facing) = util::facing(&*host, pos, "facing") {
                host.set_block_property(pos, "facing", facing.opposite().name());
            }
        })
    }
}
