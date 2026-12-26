//! Create's advancements (`CreateAdvancement.awardTo`, `AdvancementBehaviour`): who placed a machine is kept in its block
//! entity (`Owner`), and what a machine or a player achieves is told here and awarded at the end of the tick, once the
//! block entity is back in the world. What each block can award is `create_kinetics::rules::advancements`.
//!
//! Known differences from Create, for the README: a player in another dimension than their machine is awarded too, and a
//! machine keeps its owner once everything it can award is won.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::Axis;
use create_kinetics::rules::advancements as rules;

use crate::compat::{Compound, Hooks, Host, LevelTickPostEvent, Tag};
use crate::util;

const SMALL_COG: &str = "create:cogwheel";
const LARGE_COG: &str = "create:large_cogwheel";
/// `AdvancementBehaviour.write`.
pub(crate) const OWNER: &str = "Owner";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum To {
    /// Whoever placed the block here, if they are within so many blocks (0: anywhere).
    Owner([i32; 3], u32),
    Player(u128),
}

/// What was achieved since the last tick ended: the dimension, for whom, and which advancement.
static ACHIEVED: Mutex<BTreeSet<(&'static str, To, &'static str)>> = Mutex::new(BTreeSet::new());

fn achieved() -> MutexGuard<'static, BTreeSet<(&'static str, To, &'static str)>> {
    ACHIEVED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `blockEntity.award`: the machine at `pos` did it. Cheap enough to call each time it does.
pub fn award(host: &dyn Host, pos: [i32; 3], id: &'static str) {
    achieved().insert((host.dimension(), To::Owner(pos, 0), id));
}

/// [`award`] for a block that is about to go: its owner is read now.
pub fn award_now(host: &dyn Host, pos: [i32; 3], id: &'static str) {
    if let Some(uuid) = host.mod_block_entity(pos).and_then(|entity| owner(&entity.nbt)) {
        award_player(host, uuid, id);
    }
}

/// `awardIfNear`.
pub fn award_if_near(host: &dyn Host, pos: [i32; 3], id: &'static str, within: u32) {
    achieved().insert((host.dimension(), To::Owner(pos, within), id));
}

/// `CreateAdvancement.awardTo`.
pub fn award_player(host: &dyn Host, uuid: u128, id: &'static str) {
    achieved().insert((host.dimension(), To::Player(uuid), id));
}

/// `awardTo` whoever is clicking.
pub fn award_acting(host: &dyn Host, id: &'static str) {
    if let Some(player) = host.acting_player() {
        award_player(host, player.uuid, id);
    }
}

/// A mover at `pos` took `moving` along (`contraption.containsBlockBreakers()`).
pub fn assembled(host: &dyn Host, pos: [i32; 3], moving: &super::contraption::Moving) {
    if moving.blocks.iter().any(|block| rules::breaks_blocks(&block.state.name)) {
        award(host, pos, rules::CONTRAPTION_ACTORS);
    }
}

/// Whoever placed the block this data is of.
pub(crate) fn owner(nbt: &Compound) -> Option<u128> {
    match util::get(nbt, OWNER) {
        Some(Tag::IntArray(ints)) => {
            let &[a, b, c, d] = ints.as_slice() else { return None };
            Some([a, b, c, d].iter().fold(0, |id, part| id << 32 | u128::from(*part as u32)))
        }
        _ => None,
    }
}

fn owner_tag(uuid: u128) -> Tag {
    Tag::IntArray((0..4).rev().map(|part| (uuid >> (32 * part)) as u32 as i32).collect())
}

/// `AdvancementBehaviour.setPlacedBy`.
pub(crate) fn placed(host: &mut dyn Host, block: &str, pos: [i32; 3], placer: u128) {
    if !rules::awards_of(block).is_empty() {
        host.change_mod_block_entity(pos, &mut |entity| {
            entity.nbt.insert(OWNER.into(), owner_tag(placer));
        });
    }
    let other = match block {
        SMALL_COG => LARGE_COG,
        LARGE_COG => SMALL_COG,
        _ => return,
    };
    let axis_at = |at| host.block_property(at, "axis").as_deref().and_then(Axis::from_name);
    let Some(axis) = axis_at(pos) else { return };
    let meshes = rules::meshing_corners(axis).into_iter().any(|by| {
        let at = [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]];
        host.block(at) == other && axis_at(at) == Some(axis)
    });
    if meshes {
        award_player(host, placer, rules::COGS);
    }
}

/// The advancement itself, now.
pub(crate) fn give(server: &mut dyn mod_api::ServerHost, uuid: u128, id: &str) {
    let Some(player) = server.player(uuid) else { return };
    if let Ok(id) = mod_api::Identifier::parse(&format!("create:{id}")) {
        player.award_advancement(server, &id, None);
    }
}

struct Advancements;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Advancements)
}

impl Hooks for Advancements {
    fn level_tick_post(&self, host: &mut dyn Host, event: &mut LevelTickPostEvent<'_>) {
        let mine: Vec<(To, &'static str)> = {
            let mut achieved = achieved();
            if achieved.is_empty() {
                return;
            }
            let mine = achieved.iter().filter(|(dimension, ..)| *dimension == event.dimension).map(|(_, to, id)| (to.clone(), *id)).collect();
            achieved.retain(|(dimension, ..)| *dimension != event.dimension);
            mine
        };
        for (to, id) in mine {
            let (uuid, near) = match to {
                To::Player(uuid) => (Some(uuid), None),
                To::Owner(pos, within) => {
                    (host.mod_block_entity(pos).and_then(|entity| owner(&entity.nbt)), (within > 0).then_some((pos, f64::from(within))))
                }
            };
            let Some(uuid) = uuid else { continue };
            let server = host.new_server();
            let Some(player) = server.player(uuid) else { continue };
            let away = |(pos, within): ([i32; 3], f64)| {
                let Some(at) = player.entity().position(server) else { return true };
                (0..3).map(|axis| (at[axis] - f64::from(pos[axis]) - 0.5).powi(2)).sum::<f64>() > within * within
            };
            if near.is_some_and(away) {
                continue;
            }
            give(server, uuid, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_is_read_back() {
        let id = 0x4daf_091f_f79e_41fb_8dfd_57a9_d8e5_c12b;
        let mut nbt = Compound::new();
        assert_eq!(owner(&nbt), None);
        nbt.insert(OWNER.into(), owner_tag(id));
        assert_eq!(owner(&nbt), Some(id));
    }
}
