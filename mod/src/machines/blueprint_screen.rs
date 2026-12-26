//! The Crafting Blueprint's screen (`BlueprintMenu`, `BlueprintScreen`): Create's sheet over a menu of ghost slots, with
//! the player's own inventory under it. The layout, the clicks and what the result slot becomes are
//! `create_kinetics::rules::blueprint_screen`; this is the glue, written the way `toolbox_screen.rs` is.
//!
//! Known differences from Create, for the README:
//! - Two players may have the same cell open; each sees the other's changes at once (Create's menus keep a copy each, and
//!   the last one closed is what is saved).

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::blueprint_screen::{self as rules, Click, SLOTS};
use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::gui_textures_screens::PLAYER_INVENTORY;
use create_kinetics::rules::menu_input::{Drag, Menu};

use crate::compat::client::with_batch;
use crate::compat::{
    Adapter, Hooks, Host, HudBatch, ItemStack, LevelTickPostEvent, MenuClickedEvent, MenuClosedEvent, ModBlockEntity,
    NativeSceneBlock, NativeSceneView, NetFromServerEvent, Text,
};
use crate::util;

use super::blueprint::{self as machine, Section};
use super::screen_kit::Ctx;
use super::toolbox::{to_real, to_rules};

const GOLD: u32 = 0xFF_FFAA00;
const GRAY: u32 = 0xFF_AAAAAA;

struct Screens;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Screens)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- the server ---------------------------------------------------------------------------------------------------

/// A player with a cell open.
struct Viewer {
    window: i32,
    pos: [i32; 3],
    dimension: &'static str,
    drag: Drag,
    /// The confirm button was pressed.
    leaving: bool,
    /// The trash button was pressed.
    reset: bool,
}

static VIEWERS: Mutex<BTreeMap<u128, Viewer>> = Mutex::new(BTreeMap::new());

/// `player.openMenu(section, ..)`.
pub(super) fn open(host: &mut dyn Host, uuid: u128, pos: [i32; 3]) {
    let title = Text::translate_with_fallback("item.create.crafting_blueprint", "Crafting Blueprint", vec![]);
    let Some(window) = host.open_mod_menu(uuid, rules::MENU, title, pos) else { return };
    let dimension = host.dimension();
    lock(&VIEWERS)
        .insert(uuid, Viewer { window, pos, dimension, drag: Drag::default(), leaving: false, reset: false });
    refresh(host, pos);
}

/// Sends everyone looking into the cell at `pos` what it holds now.
pub(super) fn refresh(host: &mut dyn Host, pos: [i32; 3]) {
    let dimension = host.dimension();
    let viewers: Vec<(u128, i32)> = lock(&VIEWERS)
        .iter()
        .filter(|(_, viewer)| viewer.pos == pos && viewer.dimension == dimension)
        .map(|(uuid, viewer)| (*uuid, viewer.window))
        .collect();
    if viewers.is_empty() {
        return;
    }
    let Some(section) = Section::read(&*host, pos) else { return };
    for (uuid, window) in viewers {
        host.menu_set_items(uuid, window, section.slots.to_vec());
        let _ = host.net_send_to_player(uuid, rules::VIEW_CHANNEL, &[u8::from(section.inferred)]);
    }
}

/// `GhostItemMenu.clicked` on a ghost slot: it holds this now, and the result follows the grid.
fn set_ghost(host: &mut dyn Host, pos: [i32; 3], slot: usize, stack: Option<ItemStack>) {
    let Some(mut section) = Section::read(&*host, pos) else { return };
    section.slots[slot] = stack;
    let made = if slot < rules::GRID { machine::makes(&*host, &section.slots[..rules::GRID]) } else { None };
    let result = rules::settle(slot, section.slots[rules::RESULT].take(), section.inferred, made);
    section.slots[rules::RESULT] = result.stack;
    section.inferred = result.inferred;
    section.write(host, pos);
    refresh(host, pos);
}

impl Hooks for Screens {
    fn menu_clicked(&self, host: &mut dyn Host, event: &mut MenuClickedEvent) {
        let (pos, drag) = match lock(&VIEWERS).get(&event.uuid) {
            Some(viewer) if viewer.window == event.window => (viewer.pos, viewer.drag.clone()),
            _ => return,
        };
        let Some(before) = host.menu_hands(event.uuid, event.window, SLOTS) else { return };
        let Some(section) = Section::read(&*host, pos) else { return };
        let creative = host.server_players().iter().any(|p| p.uuid == event.uuid && p.game_mode == util::CREATIVE);
        let under = usize::try_from(event.slot)
            .ok()
            .and_then(|slot| slot.checked_sub(SLOTS))
            .and_then(|own| before.slots.get(own))
            .and_then(Option::as_ref);
        let one_of = |stack: &ItemStack| ItemStack { count: 1, ..stack.clone() };
        let clicked =
            rules::click(&section.slots, under, before.cursor.as_ref(), event.slot, event.mode, creative, one_of);
        match clicked {
            Click::Set(slot, stack) => set_ghost(host, pos, slot, stack),
            Click::Carry(mut stack) => {
                stack.count = host.max_stack_size(&stack.item).unwrap_or(64).max(1);
                let mut after = before.clone();
                after.cursor = Some(stack);
                host.set_menu_hands(event.uuid, event.window, &before, &after);
                refresh(host, pos);
            }
            Click::Nothing => refresh(host, pos),
            Click::Own => {
                let mut palette = Vec::new();
                let mut own = |stack: &Option<ItemStack>| stack.as_ref().map(|stack| to_rules(&*host, &mut palette, stack));
                let player: Vec<_> = before.slots.iter().map(&mut own).collect();
                let cursor = own(&before.cursor);
                // The ghost slots stand empty here: a click on the player's own never reaches them.
                let mut menu = Menu::new(vec![None; SLOTS], player.clone(), 0..0);
                menu.cursor = cursor.clone();
                menu.drag = drag;
                menu.creative = creative;
                menu.click(event.slot, event.button, event.mode);
                if let Some(viewer) = lock(&VIEWERS).get_mut(&event.uuid) {
                    viewer.drag = menu.drag.clone();
                }
                // What the click left alone stays the very stack it was.
                let mut after = before.clone();
                for (slot, (new, old)) in menu.slots[SLOTS..].iter().zip(&player).enumerate() {
                    if new != old {
                        after.slots[slot] = new.as_ref().and_then(|stack| to_real(&palette, stack));
                    }
                }
                if menu.cursor != cursor {
                    after.cursor = menu.cursor.as_ref().and_then(|stack| to_real(&palette, stack));
                }
                if after == before || host.set_menu_hands(event.uuid, event.window, &before, &after) {
                    for stack in menu.dropped.iter().filter_map(|stack| to_real(&palette, stack)) {
                        host.throw_stack(event.uuid, stack);
                    }
                }
                refresh(host, pos);
            }
        }
    }

    fn menu_closed(&self, _: &mut dyn Host, event: &mut MenuClosedEvent) {
        let mut viewers = lock(&VIEWERS);
        if viewers.get(&event.uuid).is_some_and(|viewer| viewer.window == event.window) {
            viewers.remove(&event.uuid);
        }
    }

    /// `BlueprintMenu.stillValid` and the two buttons.
    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        let dimension = host.dimension();
        let here: Vec<(u128, i32, [i32; 3], bool, bool)> = lock(&VIEWERS)
            .iter_mut()
            .filter(|(_, viewer)| viewer.dimension == dimension)
            .map(|(uuid, v)| (*uuid, v.window, v.pos, v.leaving, std::mem::take(&mut v.reset)))
            .collect();
        if here.is_empty() {
            return;
        }
        let players = host.server_players();
        for (uuid, window, pos, leaving, reset) in here {
            if reset {
                Section::default().write(host, pos);
                refresh(host, pos);
            }
            let player = players.iter().find(|player| player.uuid == uuid);
            let near = player.is_some_and(|player| {
                player.dimension == dimension && create_kinetics::rules::toolbox_screen::in_reach(player.position, pos)
            });
            if near && !leaving && host.block(pos) == machine::ID {
                continue;
            }
            if player.is_some() {
                host.close_menu(uuid, window);
            }
            lock(&VIEWERS).remove(&uuid);
        }
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == rules::VIEW_CHANNEL {
            *lock(&INFERRED) = event.data.first() == Some(&1);
        }
    }
}

// ---- the client ---------------------------------------------------------------------------------------------------

/// Whether the open menu's result was worked out from its grid.
static INFERRED: Mutex<bool> = Mutex::new(false);
/// The filled ghost slot under the pointer, for the lines its item's tooltip ends with.
static HOVERED: Mutex<Option<usize>> = Mutex::new(None);

/// The menu type's part (`Registrar::menu_part`).
pub struct Part;

fn say(host: &dyn Host, key: &str) -> String {
    super::goggles::lang(host).tr(&format!("crafting_blueprint.{key}"), &[])
}

#[mod_api::horizon_part]
impl mod_api::MenuPart for Part {
    fn menu_button_click(&self, _: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuButtonClickEvent<'_>) {
        if let Some(viewer) = lock(&VIEWERS).get_mut(&event.context.player) {
            match event.context.id {
                rules::RESET_BUTTON => viewer.reset = true,
                rules::CONFIRM_BUTTON => viewer.leaving = true,
                _ => {}
            }
        }
    }

    fn menu_screen(&self, _: &dyn mod_api::ClientHost, _: &mut mod_api::MenuScreenEvent<'_>) -> Option<mod_api::Screen> {
        let mut screen = mod_api::Screen::default();
        screen.width = rules::WIDTH as f32;
        screen.height = rules::HEIGHT as f32;
        screen.slots = (0..SLOTS)
            .map(|slot| {
                let (x, y) = rules::slot_at(slot);
                Some([x as f32, y as f32])
            })
            .collect();
        screen.inventory_x = rules::INVENTORY_SLOTS.0 as f32;
        screen.inventory_y = rules::INVENTORY_SLOTS.1 as f32;
        screen.own_labels = true;
        screen.own_background = true;
        Some(screen)
    }

    /// `renderBg`.
    fn menu_screen_draw(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenDrawEvent<'_>) {
        let (left, top) = (event.origin[0] as i32, event.origin[1] as i32);
        with_batch(host, &mut *event.draw, |host, batch| {
            let mut c = Ctx::new(host, batch, [-1.0; 2]);
            if !c.gui(&rules::BACKGROUND, left + rules::LEFT, top) {
                c.fill(left + rules::LEFT, top, rules::BACKGROUND.w, rules::BACKGROUND.h, 0xFF_4A6A8C);
                for (x, y) in (0..SLOTS).map(rules::slot_at) {
                    c.fill(left + x, top + y, 16, 16, 0xFF_2E445C);
                }
            }
            let title = super::goggles::lang(host).item_name(machine::ID);
            c.text(&title, left + rules::TITLE.0, top + rules::TITLE.1, rules::TITLE_COLOUR, false);
            let (x, y) = (left + rules::INVENTORY.0, top + rules::INVENTORY.1);
            if !c.gui(&PLAYER_INVENTORY, x, y) {
                c.fill(x, y, PLAYER_INVENTORY.w, PLAYER_INVENTORY.h, 0xFF_C6C6C6);
            }
            let title = super::goggles::lang(host).translate("container.inventory", &[]);
            c.text(&title, left + rules::INVENTORY_TITLE.0, top + rules::INVENTORY_TITLE.1, rules::INVENTORY_TITLE_COLOUR, false);
        });
    }

    fn menu_screen_click(&self, _: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenClickEvent<'_>) -> Option<i32> {
        if event.right { None } else { rules::button_at(event.at) }
    }

    /// `addToTooltip` over an empty slot; a filled one's lines come with its item's ([`item_tooltip`]).
    fn menu_screen_tooltip(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenTooltipEvent<'_>) {
        if let Some(slot) = rules::slot_under(event.at) {
            let lines = rules::tooltip(slot, false, false);
            event.lines.extend(lines.into_iter().map(|(key, _)| say(&Adapter::Client(host), key)));
        }
    }
}

/// `addToTooltip` over a filled slot.
pub fn item_tooltip(host: &dyn mod_api::ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
    let Some(slot) = *lock(&HOVERED) else { return };
    let inferred = *lock(&INFERRED);
    event.lines.extend(
        rules::tooltip(slot, true, inferred)
            .into_iter()
            .map(|(key, gold)| (Text::literal(say(&Adapter::Client(host), key)), if gold { GOLD } else { GRAY })),
    );
}

/// `screen_render_foreground`: the buttons and the plate beside the window, and which ghost slot the pointer is on.
pub fn foreground(host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenRenderForegroundEvent<'_>) {
    *lock(&HOVERED) = None;
    if event.screen.menu != Some(rules::MENU) {
        return;
    }
    let (left, top) = (event.screen.rect[0] as i32, event.screen.rect[1] as i32);
    let mouse = event.screen.mouse;
    *lock(&HOVERED) = rules::slot_under([mouse[0] - left as f32, mouse[1] - top as f32]);
    with_batch(host, &mut *event.draw, |host, batch| {
        draw_plate(host, batch, (left, top));
        let mut c = Ctx::new(host, batch, mouse);
        c.icon_button(left + rules::RESET.x, top + rules::RESET.y, &tex::I_TRASH, true, false, "X");
        c.icon_button(left + rules::CONFIRM.x, top + rules::CONFIRM.y, &tex::I_CONFIRM, true, false, "OK");
    });
}

/// `GuiGameElement.of(AllPartialModels.CRAFTING_BLUEPRINT_1x1)`.
fn draw_plate(host: &dyn Host, batch: &mut HudBatch, (left, top): (i32, i32)) {
    // Its own state is a plate lying on a floor.
    let Some(state) = host.default_state(machine::ID) else { return };
    let mut entity = ModBlockEntity::default();
    entity.id = machine::ID.to_owned();
    let picture = rules::PICTURE;
    let (x, y) = ((left + picture.x) as f32, (top + picture.y) as f32);
    let rect = [x, y, x + picture.w as f32, y + picture.h as f32];
    let view = NativeSceneView {
        center: [0.5, 1.0 / 32.0, 0.5],
        yaw: rules::PICTURE_YAW,
        pitch: rules::PICTURE_PITCH,
        scale: rules::PICTURE_SCALE,
    };
    host.draw_scene(batch, rect, &[NativeSceneBlock { pos: [0; 3], state, entity: Some(&entity) }], view);
}
