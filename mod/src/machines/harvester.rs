//! The Mechanical Harvester and the placement the three attached actors share (`HarvesterBlock`,
//! `PloughBlock`, `RollerBlock`: `AttachedActorBlock`; `HarvesterBlockEntity`, `HarvesterRenderer`).
//! On their own they are blocks you place against a wall; what they do is done on a moving
//! structure (`actor.rs`, `actor_tools.rs`). The rules are `create_kinetics::rules::harvester`.
//!
//! Known differences from Create:
//! - `AttachedActorBlock`'s waterlogging is not ported. (Where one may stand is `standing.rs`'s.)
//! - The Wrench only picks them up (`onWrenched` fails in Create, too).
//! - The stationary Harvester's blade stands still (`getAnimatedSpeed` is a Ponder detail: a scene sets it, see
//!   `ponder::ANIMATED_SPEED`).

use create_kinetics::Dir;
use crate::compat::{
    BlockEntityEvent, BlockEntitySubmitEvent, Compound, Flow, Hooks, Host,
    StandaloneModelsEvent, UseItemOnEvent,
};

use crate::util;

pub const HARVESTER: &str = "create:mechanical_harvester";
pub const PLOUGH: &str = "create:mechanical_plough";
pub const ROLLER: &str = "create:mechanical_roller";
const BLADE: &str = "create:block/mechanical_harvester/blade";

struct Harvesters;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Harvesters)
}

fn is_attached_actor(id: &str) -> bool {
    matches!(id, HARVESTER | PLOUGH | ROLLER)
}

impl Hooks for Harvesters {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.push(BLADE.to_owned());
    }

    fn block_entity(
        &self,
        _: &mut dyn Host,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<(String, Compound)> {
        (event.block == HARVESTER).then(|| (HARVESTER.to_owned(), Compound::new()))
    }

    /// `HarvesterRenderer`: the blade, at rest.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if event.block != HARVESTER {
            return;
        }
        let Some(facing) = host.block_state_property(event.state, "facing").and_then(Dir::from_name) else {
            return;
        };
        // `HarvesterRenderer.transform`: `(renderTime / 20 * speed) % 360` degrees, as a rate; a scene sets the speed.
        let angle = crate::ponder::animated_rate(&event.entity.nbt);
        super::actor_draw::draw_blade(host, &mut *event.draw, facing, angle.unwrap_or(0.0));
        if angle.is_none() {
            event.draw.keep();
        }
    }

    /// `IWrenchable.onWrenched` fails for these; sneaking still picks them up.
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        if &*event.stack.item != util::WRENCH || !is_attached_actor(&host.block(event.pos)) {
            return Flow::Continue;
        }
        util::wrench(host, event.pos, |_| {})
    }
}
