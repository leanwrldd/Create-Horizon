//! The Postboxes (`create:<colour>_postbox`, sixteen colours) (`PostboxBlock`,
//! `PostboxBlockEntity`, `PostboxRenderer`, `PackagePortBlockEntity`): a barrel-sized box that
//! holds up to 18 packages and has an address. In Create it is the end of a train line (a
//! Train Station links it, and trains carry packages to it); trains come last in this port, so
//! only the block, its inventory and its address are here.
//!
//! How it works here: the inventory is the block's container, so hoppers, funnels and chutes put
//! packages in (only those that don't match its own address, as the port's automation wrapper
//! lets) and take them out. A click opens its screen (`package_port_screen.rs`), where its packages and
//! its address are set, and its door with it; a Clipboard takes the address down. The flag goes up while
//! it holds packages.
//!
//! The station link is `train_mail.rs` (a Postbox picks a Track Station with a click and is linked when placed; its tick registers
//! it with the station).
//!
//! The flag goes up with a wiggle and comes down (`rules/postbox_flag.rs`). Known difference from Create: the server times it, so
//! a box that comes into view with its flag up doesn't raise it again.

use create_kinetics::rules::frogport as rules;
use create_kinetics::rules::package as package_rules;
use create_kinetics::rules::postbox_flag::{Cue, Flag};
use crate::compat::{
    BlockEntityContainerEvent, BlockEntityEvent, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, Compound, ContainerAcceptsEvent, Flow, Hooks, Host,
    ModBlockEntity, ModContainer, RightClickBlockEvent, StandaloneModelsEvent, Tag,
};

use super::package as items;
use crate::util;

const ADDRESS: &str = "AddressFilter";
const FLAG: &str = "create:block/package_postbox/flag";

/// The dye colours, in Create's `DyeColor` order.
pub const COLOURS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
    "blue", "brown", "green", "red", "black",
];

struct Postboxes;

/// `flag`: whether it is or goes up, from where and since when.
const FLAG_UP: &str = "FlagUp";
const FLAG_FROM: &str = "FlagFrom";
const FLAG_AT: &str = "FlagAt";

/// The postboxes that have ticked since they were loaded.
static LOADED: std::sync::Mutex<std::collections::BTreeSet<(String, [i32; 3])>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

fn flag_of(nbt: &Compound) -> Flag {
    Flag { up: util::boolean(nbt, FLAG_UP), from: crate::float(nbt, FLAG_FROM).unwrap_or(0.0), at: util::long(nbt, FLAG_AT) }
}

fn write_flag(nbt: &mut Compound, flag: Flag) {
    util::put(nbt, FLAG_UP, Tag::Byte(i8::from(flag.up)));
    util::put(nbt, FLAG_FROM, Tag::Float(flag.from.to_bits()));
    util::put(nbt, FLAG_AT, Tag::Long(flag.at));
}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Postboxes)
}

pub fn is_postbox(block: &str) -> bool {
    block.strip_prefix("create:").and_then(|b| b.strip_suffix("_postbox")).is_some_and(|c| COLOURS.contains(&c))
}

fn address(nbt: &Compound) -> String {
    match util::get(nbt, ADDRESS) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        _ => String::new(),
    }
}

fn matches_own(nbt: &Compound, stack: &crate::compat::ItemStack) -> Option<bool> {
    Some(package_rules::match_address(&items::address(stack), &address(nbt)))
}

fn filled(entity: &ModBlockEntity) -> usize {
    entity.items.iter().flatten().count()
}

impl Hooks for Postboxes {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        if !event.models.iter().any(|m| m == FLAG) {
            event.models.push(FLAG.to_owned());
        }
    }

    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        is_postbox(event.block).then(|| (event.block.to_owned(), Compound::new()))
    }

    /// `PackagePortBlockEntity.lazyTick`: a linked Postbox registers with its station (`train_mail.rs`).
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if is_postbox(event.block) {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if is_postbox(&event.entity.id) {
            let now = util::game_time(&*host);
            let key = (host.dimension().to_owned(), event.pos);
            if LOADED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key) {
                super::package_port_screen::loaded(host, event.pos);
            }
            let (flag, cue) = flag_of(&event.entity.nbt).tick(filled(event.entity) > 0, now);
            if let Some(flag) = flag {
                write_flag(&mut event.entity.nbt, flag);
                host.block_entity_sync(event.pos);
            }
            match cue {
                Some(Cue::Up) => util::create_sound_at(host, "contraption_assemble", event.pos, 1.0, 2.0),
                Some(Cue::Down) => util::create_sound_at(host, "contraption_disassemble", event.pos, 0.75, 1.5),
                None => {}
            }
            super::train_mail::tick_postbox(host, event.pos, event.entity, now);
        }
    }

    fn block_entity_container(&self, _: &dyn Host, event: &mut BlockEntityContainerEvent<'_>) -> Option<ModContainer> {
        is_postbox(event.block).then(|| {
            let all: Vec<usize> = (0..rules::SLOTS).collect();
            ModContainer { slots: rules::SLOTS, faces: [(); 6].map(|()| all.clone()), inputs: all.clone(), outputs: all, menu: None }
        })
    }

    /// `PackagePortAutomationInventoryWrapper.insertItem`.
    fn container_accepts(&self, _: &dyn Host, event: &mut ContainerAcceptsEvent<'_>) -> Flow {
        if !is_postbox(&event.entity.id) {
            return Flow::Continue;
        }
        let stack = event.stack;
        if rules::automation_can_insert(items::is_package(stack), matches_own(&event.entity.nbt, stack)) {
            Flow::Continue
        } else {
            Flow::Cancel
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        if !is_postbox(&event.entity.id) {
            return None;
        }
        let mut tag = Compound::new();
        tag.insert(ADDRESS.into(), Tag::String(address(&event.entity.nbt).as_str().into()));
        write_flag(&mut tag, flag_of(&event.entity.nbt));
        Some(tag)
    }

    /// `PostboxRenderer`: the flag.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if !is_postbox(event.block) {
            return;
        }
        let flag = flag_of(&event.entity.nbt);
        let Some(facing) = util::facing(host, event.pos, "facing") else {
            return;
        };
        // `180 - facing.toYRot()`.
        let angle = match facing {
            create_kinetics::Dir::South => 180.0,
            create_kinetics::Dir::West => 90.0,
            create_kinetics::Dir::North => 0.0,
            create_kinetics::Dir::East => -90.0,
            _ => 0.0,
        };
        let draw = &mut *event.draw;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], angle, [0.5; 3]);
        let (now, partial) = (draw.game_time as i64, draw.partial);
        draw.rotate_about([1.0, 0.0, 0.0], -flag.angle(now, partial), [0.5, 10.0 / 16.0, 2.0 / 16.0]);
        host.draw_model(draw, FLAG, 0xFF_FFFF);
        draw.pop();
        if flag.rests(now) {
            draw.still();
        }
    }

    /// `PackagePortBlockEntity.use`: a Clipboard takes its address, anything else opens its screen.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        if !is_postbox(&host.block(event.pos)) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let held = host.held_stack(player.uuid);
        super::package_port_screen::used(host, event.pos, &player, held)
    }
}

/// `PackagePortConfigurationPacket.applySettings`: the station's record takes the new address.
pub(super) fn configure(host: &mut dyn Host, pos: [i32; 3], address: &str, accepts: bool) {
    host.change_mod_block_entity(pos, &mut |e| super::frogport::set_settings(&mut e.nbt, address, accepts));
    host.block_entity_sync(pos);
    super::train_mail::filter_changed(host, pos);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_sixteen_colours_are_postboxes() {
        assert!(is_postbox("create:red_postbox"));
        assert!(is_postbox("create:light_blue_postbox"));
        assert!(!is_postbox("create:plaid_postbox"));
        assert!(!is_postbox("create:package_postbox"));
        assert!(!is_postbox("minecraft:red_postbox"));
    }
}
