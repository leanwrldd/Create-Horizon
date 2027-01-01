//! The item handler of a belt (`ItemHandlerBeltSegment`), an Andesite Tunnel (the belt's under it) and a Brass Tunnel
//! (`BrassTunnelItemHandler`): one slot, what lies on that block of the belt. Hoppers and other mods ask it through the
//! game's capability ([`SegmentItems`]), Create's own blocks through `chute_inv`.

use create_kinetics::{Dir, Pos};
use mod_api::{BlockSide, ItemResource, ResourceHandler, ServerHost, Transaction};

use super::tunnel_distribute as distribute;
use super::tunnel_world::{self as world, ANDESITE, BRASS};
use crate::belt;
use crate::compat::events::{stack_new, stack_old};
use crate::compat::{Adapter, Hooks, Host, ItemStack};
use crate::util;

/// A module of shared code: no hooks of its own.
struct Shared;

impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// Whether `block` has this handler.
pub(crate) fn serves(block: &str) -> bool {
    block == belt::ID || is_tunnel(block)
}

pub(super) fn is_tunnel(block: &str) -> bool {
    block == ANDESITE || block == BRASS
}

/// The belt block whose items the handler at `pos` gives out.
fn belt_of(host: &dyn Host, pos: Pos) -> Option<Pos> {
    let block = host.block(pos);
    let at = if is_tunnel(&block) { util::add(pos, Dir::Down.normal()) } else { pos };
    belt::seg(host, at).filter(|s| s.slope.transports()).map(|_| at)
}

/// Whether there is a handler at `pos`: none over a belt that only turns.
pub(super) fn exists(host: &dyn Host, pos: Pos) -> bool {
    belt_of(host, pos).is_some()
}

/// The stack in the handler's slot.
pub(super) fn held(host: &dyn Host, pos: Pos) -> Option<ItemStack> {
    belt::stack_on(host, belt_of(host, pos)?).flatten()
}

/// `insertItem`: what is left of `stack`, None where there is no handler.
pub(super) fn insert(host: &mut dyn Host, pos: Pos, stack: &ItemStack, simulate: bool) -> Option<ItemStack> {
    let belt = belt_of(&*host, pos)?;
    if host.block(pos) == BRASS {
        let axis = world::view(&*host, pos)?.axis;
        let nbt = host.mod_block_entity(pos)?.nbt;
        if world::distributes(&nbt, axis) {
            let limit = host.max_stack_size(&stack.item).unwrap_or(64);
            let taken = world::read_state(pos, &nbt).0.handler_takes(stack.count, limit);
            if taken > 0 && !simulate {
                distribute::give_stack(host, pos, &ItemStack { count: taken, ..stack.clone() }, None);
            }
            return Some(ItemStack { count: stack.count - taken, ..stack.clone() });
        }
    }
    belt::handler_insert(host, belt, stack, simulate)
}

/// `extractItem`: up to `count` off the belt.
pub(super) fn extract(host: &mut dyn Host, pos: Pos, count: u32) -> Option<ItemStack> {
    let belt = belt_of(&*host, pos)?;
    belt::handler_extract(host, belt, count)
}

/// The handler as the game's capability.
pub(crate) struct SegmentItems {
    at: BlockSide,
}

impl SegmentItems {
    /// None on a belt that only turns, as in Create.
    pub(crate) fn of(host: &dyn mod_api::Host, at: BlockSide) -> Option<Self> {
        if host.level(host.dimension()) != Some(at.level) {
            return None;
        }
        belt_of(&Adapter::Base(host), at.pos).map(|_| Self { at })
    }

    fn held(&self, host: &dyn mod_api::Host) -> Option<mod_api::ItemStack> {
        stack_new(host, &held(&Adapter::Base(host), self.at.pos)?)
    }
}

impl ResourceHandler<ItemResource> for SegmentItems {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, _: usize) -> Option<ItemResource> {
        self.held(&*host).map(|stack| ItemResource::of(&stack))
    }

    fn amount(&self, host: &mut dyn ServerHost, _: usize) -> u32 {
        self.held(&*host).map_or(0, |stack| stack.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, _: usize, resource: &ItemResource) -> u32 {
        host.max_stack_size(resource.item()).unwrap_or(64)
    }

    fn is_valid(&self, _: &mut dyn ServerHost, _: usize, _: &ItemResource) -> bool {
        true
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if index != 0 || amount == 0 {
            return 0;
        }
        let Some(mut stack) = resource.to_stack(1).and_then(|stack| stack_old(&*host, &stack)) else { return 0 };
        stack.count = amount;
        insert(&mut Adapter::Server(host), self.at.pos, &stack, false).map_or(0, |rest| amount - rest.count)
    }

    fn extract(&self, host: &mut dyn ServerHost, _: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if index != 0 || amount == 0 || !self.held(&*host).is_some_and(|held| resource.matches(&held)) {
            return 0;
        }
        extract(&mut Adapter::Server(host), self.at.pos, amount).map_or(0, |taken| taken.count)
    }
}
