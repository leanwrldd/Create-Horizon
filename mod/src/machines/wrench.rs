//! The Wrench on a block no machine answers for (`WrenchItem.useOn`): sneaking picks it up, and a few turn. The machines before
//! this one in the list take the clicks they have a use for; the blocks are in `rules::wrench`.

use create_kinetics::rules::wrench as rules;
use create_kinetics::Axis;

use crate::compat::{Flow, Hooks, Host, UseItemOnEvent};
use crate::util;

struct Wrench;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Wrench)
}

impl Hooks for Wrench {
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        if &*event.stack.item != util::WRENCH {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player().filter(|p| matches!(p.game_mode, util::SURVIVAL | util::CREATIVE)) else {
            return Flow::Continue;
        };
        let (pos, face) = (event.pos, event.face);
        let block = host.block(pos);
        if !rules::is_plain(&block) {
            // `WrenchItem.onItemUseOnOther`.
            let taken = player.sneaking && host.block_name_in_tag(&block, rules::PICKUP_TAG).unwrap_or(false);
            return if taken { util::wrench(host, pos, |_| {}) } else { Flow::Continue };
        }
        util::wrench(host, pos, |host| {
            if rules::turns(&block)
                && face[1] != 0
                && let Some(facing) = util::facing(host, pos, "facing")
            {
                host.set_block_property(pos, "facing", facing.clockwise_about(Axis::Y).name());
            }
        })
    }
}
