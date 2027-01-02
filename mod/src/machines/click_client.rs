//! The client's half of a click a Create block takes from a block item (`useItemOn` answering SUCCESS on both sides): planks on
//! a Water Wheel, a casing on a shaft, cogwheel, belt or pipe, any item on a value box, a Bracket anywhere. Without it the
//! game predicts the item placed at the face clicked and one fewer in the hand; the server puts the block right, but not the
//! count. The rules are `rules::click::{block_takes, never_placed}` and the value boxes' own.
//!
//! `lib.rs`'s `right_click_block` calls it. The packet still goes to the server, which decides.

use create_kinetics::Dir;
use create_kinetics::rules::click::{block_takes, never_placed, skips_block as skips, state_takes, takes_sneaking};

use crate::compat::{Flow, Hooks, Host as _};
use crate::compat::adapter::Adapter;

/// The module list wants a `Hooks` of every file; this one is called from `lib.rs`.
struct Shared;
impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// `right_click_block` on a client: consumed with `Success` when the block takes the held item.
pub(crate) fn right_click_block(
    host: &mod_api::HostSide<'_>,
    event: &mut mod_api::RightClickBlockEvent<'_>,
) -> mod_api::Flow {
    let mod_api::HostSide::Client(host) = host else { return mod_api::Flow::Continue };
    let host: &dyn mod_api::ClientHost = &**host;
    if super::clipboard_values::right_click_client(&Adapter::Client(host)) {
        *event.cancellation_result = mod_api::InteractionResult::Success;
        return mod_api::Flow::Cancel;
    }
    // A box with a board waits for the button to be held (`ValueSettingsInputHandler`: `startInteractionWith`).
    if super::value_box_screen::click(&Adapter::Client(host)) {
        *event.cancellation_result = mod_api::InteractionResult::Success;
        return mod_api::Flow::Cancel;
    }
    if taken(host, event.click).unwrap_or(false) {
        *event.cancellation_result = mod_api::InteractionResult::Success;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

/// On both sides, the click of an item that never uses the block (`rules::click::skips_block`): the block isn't used, and on the
/// server only a value box and the item's own module hear it. None for any other item.
pub(crate) fn skips_block(host: &mut mod_api::HostSide<'_>, event: &mut mod_api::RightClickBlockEvent<'_>) -> Option<mod_api::Flow> {
    let base: &dyn mod_api::Host = match host {
        mod_api::HostSide::Server(host) => &**host,
        mod_api::HostSide::Client(host) => &**host,
    };
    let item = event.click.stack?.item().id(base).to_string();
    let block = base.level(base.dimension())?.block_state(base, event.click.pos)?.block().id(base).to_string();
    if !skips(&item, &block) {
        return None;
    }
    *event.use_block = mod_api::TriState::False;
    let mod_api::HostSide::Server(host) = host else { return Some(mod_api::Flow::Continue) };
    let mut click = crate::compat::RightClickBlockEvent { pos: event.click.pos, face: event.click.hit.face, empty_hand: false };
    let mut host = Adapter::Server(&mut **host);
    if let Flow::Cancel = super::value_box::right_click(&mut host, &mut click) {
        return Some(mod_api::Flow::Cancel);
    }
    let module = match item.as_str() {
        super::display_link::ID => super::display_link_select::hooks(),
        create_kinetics::rules::super_glue::ITEM => super::super_glue::hooks(),
        _ => return Some(mod_api::Flow::Continue),
    };
    Some(module.right_click_block(&mut host, &mut click))
}

fn taken(host: &dyn mod_api::ClientHost, click: &mod_api::BlockClick<'_>) -> Option<bool> {
    let item = click.stack?.item().id(host);
    if never_placed(&item) {
        return Some(true);
    }
    // A sneaking player's item skips the block's `useItemOn`.
    let block = host.level(host.dimension())?.block_state(host, click.pos)?.block().id(host);
    if host.camera_entity().and_then(|entity| entity.is_shift_key_down(host)).unwrap_or(false) {
        return Some(takes_sneaking(&block, &item));
    }
    let hit = &click.hit;
    if &*block == super::sequenced_gearshift::ID {
        return Some(super::sequenced_gearshift::takes(&Adapter::Client(host), click.pos, &item, Dir::from_normal(hit.face)));
    }
    let adapter = Adapter::Client(host);
    let local = [0, 1, 2].map(|i| hit.point[i] - f64::from(click.pos[i]));
    Some(
        block_takes(&block, &item, Dir::from_normal(hit.face))
            || state_takes(&block, &item, Dir::from_normal(hit.face), local, &|key| adapter.block_property(click.pos, key))
            || super::value_box::box_at(&Adapter::Client(host), click.pos, &block, hit.point, hit.face, item == crate::util::WRENCH),
    )
}
