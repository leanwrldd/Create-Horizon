//! What a block being placed finds beside it, for the blocks that line up with a shaft or a pipe there
//! (`getStateForPlacement` of Create's kinetic blocks). The rules are `create_kinetics::rules::line_up`.
//!
//! Known difference from Create: the shafts come from the table of what the network knows, so one placed in the same tick
//! isn't seen, and a client of a dedicated server shows the block by the player's look until the server answers.

use create_kinetics::rules::contraption::State;
use create_kinetics::rules::encased;
use create_kinetics::rules::line_up::{Stance, preferred_facing};
use create_kinetics::rules::saw::horizontal_direction;
use create_kinetics::{Axis, Dir, Pos, looking};

use crate::compat::{Host, LevelDimension, LevelHost, StateForPlacementEvent};
use crate::machines::fluid_pipe;
use crate::{kinetic, util};

/// The player's side of a placement.
pub(crate) fn stance(yaw: f32, pitch: f32, sneaking: bool) -> Stance {
    Stance { look: looking(yaw, pitch), horizontal: horizontal_direction(yaw), sneaking }
}

/// A block on its way into the world.
pub(crate) struct Placing {
    pub pos: Pos,
    pub stance: Stance,
    /// The face clicked.
    pub clicked: Dir,
    /// The sides a shaft end points in from (`IRotate.hasShaftTowards`).
    shafts: [bool; 6],
}

impl Placing {
    pub(crate) fn at(stance: Stance, clicked: Dir, dimension: &str, pos: Pos) -> Self {
        let networks = kinetic::networks();
        let shafts = Dir::ALL.map(|side| {
            let kind = networks.kind_at(dimension, util::add(pos, side.normal()));
            kind.is_some_and(|kind| kind.has_shaft(side.opposite()))
        });
        Self { pos, stance, clicked, shafts }
    }

    pub(crate) fn of(event: &StateForPlacementEvent<'_>) -> Self {
        let context = event.context;
        // (A mod's own level isn't named by the event.)
        let dimension = match event.dimension {
            LevelDimension::Nether => "minecraft:the_nether",
            LevelDimension::End => "minecraft:the_end",
            _ => "minecraft:overworld",
        };
        let pos = [context.pos.x, context.pos.y, context.pos.z];
        Self::at(stance(context.yaw, context.pitch, context.sneaking), util::dir(context.face), dimension, pos)
    }

    /// For the block a player has just put at `pos`: what only a `Host` can read is looked at then ([`pipes`]). The face
    /// clicked isn't known any more.
    pub(crate) fn placed(host: &dyn Host, pos: Pos) -> Option<Self> {
        let player = host.acting_player()?;
        Some(Self::at(stance(player.yaw, player.pitch, player.sneaking), Dir::Up, host.dimension(), pos))
    }

    pub(crate) fn shaft(&self) -> impl Fn(Dir) -> bool + Copy + use<> {
        sides(self.shafts)
    }

    /// `RotatedPillarKineticBlock.getStateForPlacement`.
    pub(crate) fn pillar(&self) -> Axis {
        let beside = preferred_facing(self.shaft()).map(Dir::axis);
        encased::placement_axis(beside, self.stance.sneaking, self.clicked.axis(), self.stance.look.axis())
    }
}

/// The block at `pos` of the level a hook is lent.
pub(crate) fn state_at(level: &dyn LevelHost, pos: Pos) -> Option<State> {
    let level = level.inner()?;
    Some(State::parse(&level.state_string(level.block_state(pos)?)?))
}

fn sides(there: [bool; 6]) -> impl Fn(Dir) -> bool + Copy + use<> {
    move |side| there[side as usize]
}

/// The sides of `pos` a pipe there would join (`FluidPipeBlock.canConnectTo`).
pub(crate) fn pipes(host: &mut dyn Host, pos: Pos) -> impl Fn(Dir) -> bool + Copy + use<> {
    sides(Dir::ALL.map(|side| fluid_pipe::connects(&mut *host, pos, side)))
}

/// Sets a property that isn't so yet.
pub(crate) fn set(host: &mut dyn Host, pos: Pos, key: &str, value: &str) {
    if host.block_property(pos, key).as_deref() != Some(value) {
        host.set_block_property(pos, key, value);
    }
}
