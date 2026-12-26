//! The Toolbox's screen (`ToolboxMenu`, `ToolboxScreen`) and its open lid. The menu is the mod's own type with a slot for
//! each compartment; the layout, the clicks and the opening are `create_kinetics::rules::toolbox_screen`, this is the glue.
//!
//! - **Server**: `open` opens the menu for a player. Every click is worked out on the box's 32 slots and written to the box
//!   and the player's own slots, then every player looking into that box is sent what it shows now (`refresh`).
//! - **Client**: Horizon draws the slots' items and tooltips; the menu part draws Create's sheet under them, and the counts,
//!   the buttons and the box itself over them. The lid and drawers in the world follow `OpenCount` in the update tag.
//!
//! Known differences from Create, for the README:
//! - A player who quits with the box open leaves it open for up to a tick longer; the sounds come from the server.
//! - The count has no compact form (Create has none either): 256 is the most a compartment holds.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::gui_textures_screens::PLAYER_INVENTORY;
use create_kinetics::rules::menu_input::Drag;
use create_kinetics::rules::toolbox::{self as boxes, COMPARTMENTS};
use create_kinetics::rules::toolbox_radial::I_TOOLBOX;
use create_kinetics::rules::toolbox_screen::{self as rules, Hands, Opening, View};

use crate::compat::client::with_batch;
use crate::compat::{
    Adapter, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, Compound, Hooks, Host, HudBatch, LevelTickPostEvent,
    MenuClickedEvent, MenuClosedEvent, ModBlockEntity, NativeSceneBlock, NativeSceneView, NetFromServerEvent, Tag, Text,
};
use crate::util;

use super::screen_kit::Ctx;
use super::toolbox::{self as machine, to_real, to_rules};

/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;
/// In the update tag: how many players have the box open.
const OPEN_COUNT: &str = "OpenCount";
/// In the block entity of the box the screen draws: how far it is open.
const SCREEN_LID: &str = "ScreenLid";
const SCREEN_DRAWERS: &str = "ScreenDrawers";
const WHITE: u32 = 0xFF_FFFF;

struct Screens;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Screens)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- the server ---------------------------------------------------------------------------------------------------

/// A player with a Toolbox open.
struct Viewer {
    window: i32,
    pos: [i32; 3],
    dimension: &'static str,
    drag: Drag,
    /// The confirm button was pressed.
    leaving: bool,
}

static VIEWERS: Mutex<BTreeMap<u128, Viewer>> = Mutex::new(BTreeMap::new());
/// Iron door sounds still to come from boxes that closed: position, dimension, game time.
static CLOSING: Mutex<Vec<([i32; 3], &'static str, i64)>> = Mutex::new(Vec::new());

fn count(pos: [i32; 3], dimension: &str) -> usize {
    lock(&VIEWERS).values().filter(|viewer| viewer.pos == pos && viewer.dimension == dimension).count()
}

/// `ToolboxBlockEntity.isOpenInContainer`: this player is looking into this box.
pub(super) fn is_open_for(uuid: u128, pos: [i32; 3], dimension: &str) -> bool {
    lock(&VIEWERS).get(&uuid).is_some_and(|viewer| viewer.pos == pos && viewer.dimension == dimension)
}

/// `ToolboxBlock.useWithoutItem`.
pub(super) fn open(host: &mut dyn Host, uuid: u128, pos: [i32; 3]) {
    let block = host.block(pos);
    let Some(colour) = boxes::colour_of(&block) else { return };
    let title = match machine::name_at(&*host, pos) {
        Some(name) => Text::literal(name),
        None => Text::translate_with_fallback(&format!("block.create.{colour}_toolbox"), "Toolbox", vec![]),
    };
    // Whatever was open closes first, which ends an older view here too.
    let Some(window) = host.open_mod_menu(uuid, rules::MENU, title, pos) else { return };
    let dimension = host.dimension();
    let first = count(pos, dimension) == 0;
    lock(&VIEWERS).insert(uuid, Viewer { window, pos, dimension, drag: Drag::default(), leaving: false });
    refresh(host, pos);
    host.block_entity_sync(pos);
    if first {
        lock(&CLOSING).retain(|(at, level, _)| !(*at == pos && *level == dimension));
        sound(host, pos, "minecraft:block.iron_door.open", 0.25, 1.2);
        sound(host, pos, "minecraft:block.chest.open", 0.1, 1.1);
    }
}

/// `tickAudio`'s sounds, a tenth higher at random.
fn sound(host: &mut dyn Host, pos: [i32; 3], id: &str, volume: f32, pitch: f32) {
    host.play_sound(id, util::centre(pos), BLOCKS, volume, pitch + util::random_unit() * 0.1);
}

/// Sends everyone looking into the box at `pos` (in the host's level) what it holds now.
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
    let Some((toolbox, palette)) = machine::read_box(&*host, pos) else { return };
    let block = host.block(pos);
    let name = machine::name_at(&*host, pos).unwrap_or_default();
    let view = View::of(boxes::colour_of(&block).unwrap_or("brown"), &name, &toolbox).encode();
    let shown: Vec<_> = rules::shown(&toolbox).iter().map(|slot| slot.as_ref().and_then(|stack| to_real(&palette, stack))).collect();
    for (uuid, window) in viewers {
        host.menu_set_items(uuid, window, shown.clone());
        let _ = host.net_send_to_player(uuid, rules::VIEW_CHANNEL, view.as_bytes());
    }
}

/// A view ended: the lid shuts with the last one.
fn left(host: &mut dyn Host, viewer: &Viewer) {
    if viewer.dimension != host.dimension() || !boxes::is_toolbox(&host.block(viewer.pos)) {
        return;
    }
    host.block_entity_sync(viewer.pos);
    if count(viewer.pos, viewer.dimension) == 0 {
        sound(host, viewer.pos, "minecraft:block.chest.close", 0.1, 1.1);
        let at = util::game_time(&*host) + rules::CLOSE_SOUND_AFTER;
        lock(&CLOSING).push((viewer.pos, viewer.dimension, at));
    }
}

/// A press of one of the menu's buttons (`menu_button_click`).
fn pressed(player: u128, id: i32) {
    let mut viewers = lock(&VIEWERS);
    let Some(viewer) = viewers.get_mut(&player) else { return };
    match id {
        rules::CONFIRM_BUTTON => viewer.leaving = true,
        // The player's slots can't be written from their own press: the level's tick does it.
        rules::DISPOSE_BUTTON => super::toolbox_radial::ask_dispose(player, viewer.pos),
        _ => {}
    }
}

impl Hooks for Screens {
    /// `ToolboxMenu.clicked`.
    fn menu_clicked(&self, host: &mut dyn Host, event: &mut MenuClickedEvent) {
        let (pos, drag) = match lock(&VIEWERS).get(&event.uuid) {
            Some(viewer) if viewer.window == event.window => (viewer.pos, viewer.drag.clone()),
            _ => return,
        };
        let Some(before) = host.menu_hands(event.uuid, event.window, COMPARTMENTS) else { return };
        let Some((mut toolbox, mut palette)) = machine::read_box(&*host, pos) else { return };
        let old = toolbox.clone();
        let mut hands = Hands {
            player: before.slots.iter().map(|slot| slot.as_ref().map(|stack| to_rules(&*host, &mut palette, stack))).collect(),
            cursor: before.cursor.as_ref().map(|stack| to_rules(&*host, &mut palette, stack)),
            drag,
        };
        let was = hands.clone();
        let creative = host.server_players().iter().any(|p| p.uuid == event.uuid && p.game_mode == util::CREATIVE);
        let dropped = rules::click(&mut toolbox, &mut hands, event.slot, event.button, event.mode, creative);
        if let Some(viewer) = lock(&VIEWERS).get_mut(&event.uuid) {
            viewer.drag = hands.drag.clone();
        }
        // What the click left alone stays the very stack it was.
        let mut after = before.clone();
        for (slot, (new, old)) in hands.player.iter().zip(&was.player).enumerate() {
            if new != old {
                after.slots[slot] = new.as_ref().and_then(|stack| to_real(&palette, stack));
            }
        }
        if hands.cursor != was.cursor {
            after.cursor = hands.cursor.as_ref().and_then(|stack| to_real(&palette, stack));
        }
        if after == before || host.set_menu_hands(event.uuid, event.window, &before, &after) {
            if toolbox != old {
                // It tells everyone looking, this player too.
                machine::write_box(host, pos, &toolbox, &palette);
            } else {
                refresh(host, pos);
            }
            for stack in dropped.iter().filter_map(|stack| to_real(&palette, stack)) {
                host.throw_stack(event.uuid, stack);
            }
        } else {
            // The client guessed at the click, and the game has answered it with the menu as it was.
            refresh(host, pos);
        }
    }

    fn menu_closed(&self, host: &mut dyn Host, event: &mut MenuClosedEvent) {
        let viewer = {
            let mut viewers = lock(&VIEWERS);
            match viewers.get(&event.uuid) {
                Some(viewer) if viewer.window == event.window => viewers.remove(&event.uuid),
                _ => None,
            }
        };
        if let Some(viewer) = viewer {
            left(host, &viewer);
        }
    }

    /// `ToolboxMenu.stillValid`, the confirm button, and the last sound of a lid shutting.
    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        let dimension = host.dimension();
        let here: Vec<(u128, i32, [i32; 3], bool)> = lock(&VIEWERS)
            .iter()
            .filter(|(_, viewer)| viewer.dimension == dimension)
            .map(|(uuid, viewer)| (*uuid, viewer.window, viewer.pos, viewer.leaving))
            .collect();
        if !here.is_empty() {
            let players = host.server_players();
            for (uuid, window, pos, leaving) in here {
                let player = players.iter().find(|player| player.uuid == uuid);
                let near = player.is_some_and(|player| player.dimension == dimension && rules::in_reach(player.position, pos));
                if near && !leaving && boxes::is_toolbox(&host.block(pos)) {
                    continue;
                }
                if player.is_some() {
                    host.close_menu(uuid, window);
                }
                // `menu_closed` has come by now, unless the player is gone.
                let viewer = lock(&VIEWERS).remove(&uuid);
                if let Some(viewer) = viewer {
                    left(host, &viewer);
                }
            }
        }
        let now = util::game_time(&*host);
        let due: Vec<[i32; 3]> = {
            let mut closing = lock(&CLOSING);
            let (due, rest): (Vec<_>, Vec<_>) =
                std::mem::take(&mut *closing).into_iter().partition(|(_, level, at)| *level == dimension && *at <= now);
            *closing = rest;
            due.into_iter().map(|(pos, ..)| pos).collect()
        };
        for pos in due {
            sound(host, pos, "minecraft:block.iron_door.close", 0.25, 1.2);
        }
    }

    /// `openTracker.openCount`, which Create puts in the client's packet only.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        boxes::is_toolbox(&event.entity.id).then(|| {
            let open = lock(&VIEWERS).values().filter(|viewer| viewer.pos == event.pos).count();
            Compound::from([(OPEN_COUNT.into(), Tag::Int(open as i32))])
        })
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == rules::VIEW_CHANNEL
            && let Some(view) = std::str::from_utf8(event.data).ok().and_then(View::decode)
        {
            *lock(&VIEW) = Some(view);
        }
    }
}

// ---- the client: the lid ------------------------------------------------------------------------------------------

/// What the open menu's box holds (`ToolboxMenu.totalCountInCompartment`, `getFilter`).
static VIEW: Mutex<Option<View>> = Mutex::new(None);
/// Each box's lid and drawers when it last opened or closed, and when that was.
static OPENINGS: Mutex<BTreeMap<[i32; 3], (Opening, f64)>> = Mutex::new(BTreeMap::new());
/// Boxes remembered at most: one that is forgotten is taken for shut.
const REMEMBERED: usize = 512;

/// How far the box being drawn is open, and how far its lid turns when it is open all the way.
pub(super) fn opening(event: &BlockEntitySubmitEvent<'_>) -> (Opening, f32) {
    let nbt = &event.entity.nbt;
    if let (Some(lid), Some(drawers)) = (util::float(nbt, SCREEN_LID), util::float(nbt, SCREEN_DRAWERS)) {
        return (Opening { open: true, lid, drawers }, rules::SCREEN_LID_ANGLE);
    }
    let open = util::int(nbt, OPEN_COUNT) > 0;
    let now = event.draw.game_time as f64 + f64::from(event.draw.partial);
    let mut openings = lock(&OPENINGS);
    if openings.len() > REMEMBERED {
        openings.retain(|_, (opening, _)| opening.open);
    }
    let (opening, since) = openings.entry(event.pos).or_insert((Opening::default(), now));
    if opening.open != open {
        *opening = opening.set((now - *since) as f32, open);
        *since = now;
    }
    (opening.after((now - *since) as f32), rules::LID_ANGLE)
}

// ---- the client: the screen ----------------------------------------------------------------------------------------

/// The menu type's part (`Registrar::menu_part`).
pub struct Part;

fn say(host: &dyn Host, key: &str) -> String {
    super::goggles::lang(host).tr(key, &[])
}

#[mod_api::horizon_part]
impl mod_api::MenuPart for Part {
    fn menu_button_click(&self, _: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuButtonClickEvent<'_>) {
        pressed(event.context.player, event.context.id);
    }

    fn menu_screen(&self, _: &dyn mod_api::ClientHost, _: &mut mod_api::MenuScreenEvent<'_>) -> Option<mod_api::Screen> {
        let mut screen = mod_api::Screen::default();
        screen.width = rules::WIDTH as f32;
        screen.height = rules::HEIGHT as f32;
        screen.slots = (0..COMPARTMENTS)
            .map(|compartment| {
                let (x, y) = rules::slot_at(compartment);
                Some([x as f32, y as f32])
            })
            .collect();
        screen.inventory_x = rules::INVENTORY_SLOTS.0 as f32;
        screen.inventory_y = rules::INVENTORY_SLOTS.1 as f32;
        screen.own_labels = true;
        screen.own_background = true;
        Some(screen)
    }

    /// `renderBg`: the sheets, the titles, and what an empty compartment is kept for.
    fn menu_screen_draw(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenDrawEvent<'_>) {
        let (left, top) = (event.origin[0] as i32, event.origin[1] as i32);
        with_batch(host, &mut *event.draw, |host, batch| {
            let mut c = Ctx::new(host, batch, [-1.0; 2]);
            let view = lock(&VIEW).clone().unwrap_or_default();
            if !c.gui(&rules::BACKGROUND, left + rules::LEFT, top) {
                c.fill(left + rules::LEFT, top, rules::BACKGROUND.w, rules::BACKGROUND.h, 0xFF_8C7A5E);
                for (x, y) in (0..COMPARTMENTS).map(rules::slot_at) {
                    c.fill(left + x, top + y, 16, 16, 0xFF_5A4A38);
                }
            }
            let title = if view.name.is_empty() {
                super::goggles::lang(host).item_name(&format!("create:{}_toolbox", view.colour))
            } else {
                view.name.clone()
            };
            c.text(&title, left + rules::TITLE.0, top + rules::TITLE.1, rules::TITLE_COLOUR, false);
            let (x, y) = (left + rules::INVENTORY.0, top + rules::INVENTORY.1);
            if !c.gui(&PLAYER_INVENTORY, x, y) {
                c.fill(x, y, PLAYER_INVENTORY.w, PLAYER_INVENTORY.h, 0xFF_C6C6C6);
            }
            let title = super::goggles::lang(host).translate("container.inventory", &[]);
            c.text(&title, left + rules::INVENTORY_TITLE.0, top + rules::INVENTORY_TITLE.1, rules::INVENTORY_TITLE_COLOUR, false);
            for compartment in 0..COMPARTMENTS {
                if let (0, Some(filter)) = (view.counts[compartment], &view.filters[compartment]) {
                    let (x, y) = rules::slot_at(compartment);
                    c.item(filter, left + x, top + y);
                }
            }
        });
    }

    fn menu_screen_click(&self, _: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenClickEvent<'_>) -> Option<i32> {
        if event.right { None } else { rules::button_at(event.at) }
    }

    fn menu_screen_tooltip(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenTooltipEvent<'_>) {
        if rules::button_at(event.at) == Some(rules::DISPOSE_BUTTON) {
            event.lines.push(say(&Adapter::Client(host), "toolbox.depositBox"));
        }
    }
}

/// `screen_render_foreground`: over the slots' items, under the tooltip and the stack on the cursor.
pub fn foreground(host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenRenderForegroundEvent<'_>) {
    if event.screen.menu != Some(rules::MENU) {
        return;
    }
    let (left, top) = (event.screen.rect[0] as i32, event.screen.rect[1] as i32);
    let (mouse, partial) = (event.screen.mouse, event.screen.partial_tick);
    let pos = host.screen_pos();
    with_batch(host, &mut *event.draw, |host, batch| {
        let Some(view) = lock(&VIEW).clone() else { return };
        draw_box(host, batch, (left, top), &view.colour, pos, partial);
        let mut c = Ctx::new(host, batch, mouse);
        c.icon_button(left + rules::DISPOSE.x, top + rules::DISPOSE.y, &I_TOOLBOX, true, false, "\u{2193}");
        c.icon_button(left + rules::CONFIRM.x, top + rules::CONFIRM.y, &tex::I_CONFIRM, true, false, "OK");
        for compartment in 0..COMPARTMENTS {
            if view.counts[compartment] == 0 && view.filters[compartment].is_none() {
                continue;
            }
            let text = view.counts[compartment].to_string();
            let (x, y) = rules::slot_at(compartment);
            let (x, y) = rules::count_at(x, y, c.text_width(&text) as i32);
            c.text(&text, left + x, top + y, WHITE, true);
        }
    });
}

/// `renderToolbox`: the box itself beside the window, as far open as the one in the world.
fn draw_box(host: &dyn Host, batch: &mut HudBatch, (left, top): (i32, i32), colour: &str, pos: Option<[i32; 3]>, partial: f32) {
    let id = format!("create:{colour}_toolbox");
    let Some(state) = host.default_state(&id) else { return };
    let now = util::game_time(host) as f64 + f64::from(partial);
    let opening = pos.and_then(|pos| lock(&OPENINGS).get(&pos).copied()).map_or(
        Opening { open: true, lid: 1.0, drawers: 1.0 },
        |(opening, since)| opening.after((now - since) as f32),
    );
    let mut entity = ModBlockEntity::default();
    entity.id = id;
    util::set_float(&mut entity.nbt, SCREEN_LID, opening.lid);
    util::set_float(&mut entity.nbt, SCREEN_DRAWERS, opening.drawers);
    let picture = rules::PICTURE;
    let (x, y) = ((left + picture.x) as f32, (top + picture.y) as f32);
    let rect = [x, y, x + picture.w as f32, y + picture.h as f32];
    let view = NativeSceneView {
        center: rules::PICTURE_CENTRE,
        yaw: rules::PICTURE_YAW,
        pitch: rules::PICTURE_PITCH,
        scale: rules::PICTURE_SCALE,
    };
    host.draw_scene(batch, rect, &[NativeSceneBlock { pos: [0; 3], state, entity: Some(&entity) }], view);
}
