//! Entities thrown back by a sail, an upright Sticker or a taken seat (`updateEntityAfterFallOn`), and the falls a sail
//! catches (`SailBlock.fallOn`). The numbers are `create_kinetics::rules::bounce`. Asked on both sides: a client works out
//! its own player's bounce.
//!
//! Known differences from Create:
//! - Dropped items don't bounce: Horizon asks a block only for players and mobs.
//! - An upright Sticker doesn't slow whoever walks on it (`stepOn`), and no slime crumbs fly where one lands on it
//!   (`addLandingEffects`): Horizon tells a mod of the step without its speed, and has no landing effect of a mod's.
//! - A seat asks who sits there on the server only, where mobs move. A player stands on a seat's low box, so the game asks
//!   the block under it, as in Create.

use create_kinetics::rules::bounce as rules;
use mod_api::LevelSide;

use crate::compat::Hooks;

struct Shared;

impl Hooks for Shared {}

/// Asked by the blocks' part (`parts.rs`): no hooks of its own.
pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// `updateEntityAfterFallOn`: the share of its speed the entity keeps.
pub(crate) fn restitution(level: &LevelSide<'_>, event: &mut mod_api::BounceRestitutionEvent<'_>) {
    let (host, server) = match level {
        LevelSide::Server(host) => (*host, true),
        LevelSide::Client(host) => (*host, false),
    };
    let Some(block) = host.state_block(event.state) else { return };
    let faces_up = host.state_property(event.state, "facing") == Some("up");
    let seated = server && super::seat::turns_away([event.pos.x, event.pos.y, event.pos.z], event.kind);
    if let Some(factor) = rules::restitution(block, faces_up, seated) {
        event.factor = factor;
    }
}

/// `SailBlock.fallOn`.
pub(crate) fn fall_on(level: &dyn mod_api::LevelRandomHost, event: &mut mod_api::FallOnEvent<'_>) {
    if level.state_block(event.state).is_some_and(rules::breaks_the_fall) {
        event.damage = 0.0;
    }
}
