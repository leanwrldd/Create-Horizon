//! The screen of a Postbox and a Package Frogport (`PackagePortMenu`, `PackagePortScreen`): the port's 18 slots, its address
//! over the window and, for a port that serves something, whether it takes packages in. The layout, the clicks and the texts
//! are `create_kinetics::rules::package_port_screen`, this is the glue.
//!
//! - **Server**: [`open`] opens the menu for a player. A click is worked out on the slots as they are then, so the port works
//!   on while somebody looks into it; whoever looks is sent the slots when they change.
//! - **Client**: Horizon draws the slots' items and tooltips, the menu part Create's sheets under them, [`foreground`] the
//!   buttons and the address. The address and the switch go to the server when the screen closes, as in Create.
//!
//! Known differences from Create, for the README:
//! - The address box has no selection or clipboard keys.
//! - The Frogport's opening sound reaches everybody near it, not only the player who opens it.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::clipboard::add_address;
use create_kinetics::rules::frogport::{close_pitch, SLOTS as PORT_SLOTS};
use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::gui_textures_screens::PLAYER_INVENTORY;
use create_kinetics::rules::menu_input::Drag;
use create_kinetics::rules::package_port_screen::{self as rules, Edit, Hands, Screen, View};

use crate::compat::client::with_batch;
use crate::compat::{
    BlockEntitySubmitEvent, Flow, Hooks, Host, ItemStack, LevelTickPostEvent,
    MenuClickedEvent, MenuClosedEvent, NativeServerPlayer, NetFromClientEvent, NetFromServerEvent, ScreenCharTypedPreEvent, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, Text, TextExt as _,
};
use crate::util;

use super::screen_kit::{self as kit, Ctx};
use super::toolbox::{to_real, to_rules, Palette};
use super::{frogport, postbox};

/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;
/// `Player.gameMode` of an adventure player, who can't set a block.
const ADVENTURE: i32 = 2;
/// In the update tag: how many players look into the port (`AnimatedContainerBehaviour`).
pub(super) const OPEN_COUNT: &str = "OpenCount";
/// The Postbox's door.
const OPEN: &str = "open";

struct Ports;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Ports)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_port(block: &str) -> bool {
    block == frogport::ID || postbox::is_postbox(block)
}

// ---- the server ---------------------------------------------------------------------------------------------------

/// A player looking into a port.
struct Viewer {
    window: i32,
    pos: [i32; 3],
    dimension: &'static str,
    drag: Drag,
    /// The slots as the player was last sent them.
    shown: Vec<Option<ItemStack>>,
    /// The confirm button was pressed.
    leaving: bool,
}

static VIEWERS: Mutex<BTreeMap<u128, Viewer>> = Mutex::new(BTreeMap::new());
/// The port each player opened last: the one their screen may set when it closes, which is after the menu did.
static SESSIONS: Mutex<BTreeMap<u128, ([i32; 3], &'static str)>> = Mutex::new(BTreeMap::new());
/// What closing screens said, for the level's tick.
static EDITS: Mutex<Vec<(u128, Edit)>> = Mutex::new(Vec::new());
/// Frogs about to shut their mouths: position, dimension, game time.
static CLOSING: Mutex<Vec<([i32; 3], &'static str, i64)>> = Mutex::new(Vec::new());

fn count(pos: [i32; 3], dimension: &str) -> usize {
    lock(&VIEWERS).values().filter(|viewer| viewer.pos == pos && viewer.dimension == dimension).count()
}

fn slots(host: &dyn Host, pos: [i32; 3]) -> Option<Vec<Option<ItemStack>>> {
    let mut items = host.mod_block_entity(pos).filter(|entity| is_port(&entity.id))?.items.clone();
    items.resize(PORT_SLOTS, None);
    Some(items)
}

/// `PackagePortBlockEntity.use`, for a click with `held` in the main hand.
pub(super) fn used(host: &mut dyn Host, pos: [i32; 3], player: &NativeServerPlayer, held: Option<ItemStack>) -> Flow {
    if player.fake || player.sneaking || player.game_mode == util::SPECTATOR {
        return Flow::Continue;
    }
    if !util::first_click(host, player.uuid, pos) {
        return Flow::Cancel;
    }
    match held.filter(super::clipboard::is_clipboard_item) {
        Some(clipboard) => note_address(host, pos, player.uuid, &clipboard),
        None => open(host, player.uuid, pos),
    }
    Flow::Cancel
}

/// `addAddressToClipboard`.
fn note_address(host: &mut dyn Host, pos: [i32; 3], uuid: u128, clipboard: &ItemStack) {
    let Some((address, _)) = host.mod_block_entity(pos).map(|entity| frogport::settings(&entity.nbt)) else { return };
    let mut content = super::clipboard::content_of_stack(clipboard);
    if add_address(&mut content, &address) {
        super::clipboard::store_held(uuid, &content);
        let line = format!("Address '{address}' added to Clipboard");
        host.action_bar(uuid, Text::translate_with_fallback("create.clipboard.address_added", &line, vec![Text::literal(address)]));
    }
}

/// How many look into the port at `pos`, for the frog's update tag: the first module to answer with a tag is the only one heard.
pub(super) fn looked_into(pos: [i32; 3]) -> i32 {
    lock(&VIEWERS).values().filter(|viewer| viewer.pos == pos).count() as i32
}

/// Opens the port's menu for a player.
fn open(host: &mut dyn Host, uuid: u128, pos: [i32; 3]) {
    let block = host.block(pos);
    let Some(entity) = host.mod_block_entity(pos).filter(|entity| is_port(&entity.id)) else { return };
    let Some(shown) = slots(&*host, pos) else { return };
    let (address, accepts) = frogport::settings(&entity.nbt);
    let frog = block == frogport::ID;
    let target = if frog {
        frogport::target_of(&entity.nbt).map(|_| "create:chain_conveyor")
    } else {
        super::train_mail::has_target(&entity.nbt).then_some("create:track_station")
    };
    // Whatever was open closes first, which ends an older view here too. `getDisplayName` is empty.
    let Some(window) = host.open_mod_menu(uuid, rules::MENU, Text::literal(String::new()), pos) else { return };
    let dimension = host.dimension();
    let first = count(pos, dimension) == 0;
    lock(&SESSIONS).insert(uuid, (pos, dimension));
    lock(&VIEWERS).insert(uuid, Viewer { window, pos, dimension, drag: Drag::default(), shown: shown.clone(), leaving: false });
    host.menu_set_items(uuid, window, shown);
    let view = View { pos, item: block, target: target.map(str::to_owned), accepts, address };
    let _ = host.net_send_to_player(uuid, rules::VIEW_CHANNEL, view.encode().as_bytes());
    if frog {
        // `FrogportSounds.open`, which the player's own client plays.
        util::create_sound_at(host, "frogport_open", pos, 0.5, 1.0);
        lock(&CLOSING).retain(|(at, level, _)| !(*at == pos && *level == dimension));
    } else if first {
        door(host, pos, true);
    }
    host.block_entity_sync(pos);
}

/// `PostboxBlockEntity.onOpenChange`.
fn door(host: &mut dyn Host, pos: [i32; 3], open: bool) {
    host.set_block_property(pos, OPEN, if open { "true" } else { "false" });
    let sound = if open { "minecraft:block.barrel.open" } else { "minecraft:block.barrel.close" };
    host.play_sound(sound, util::centre(pos), BLOCKS, 1.0, 1.0);
}

/// A Postbox saved with its door open has nobody looking into it when it loads (`updateOpenCount`).
pub(super) fn loaded(host: &mut dyn Host, pos: [i32; 3]) {
    if host.block_property(pos, OPEN).as_deref() == Some("true") && count(pos, host.dimension()) == 0 {
        host.set_block_property(pos, OPEN, "false");
    }
}

/// A view ended: the door or the mouth shuts with the last one (`stopOpen`).
fn left(host: &mut dyn Host, viewer: &Viewer) {
    let block = host.block(viewer.pos);
    if viewer.dimension != host.dimension() || !is_port(&block) {
        return;
    }
    if count(viewer.pos, viewer.dimension) == 0 {
        if block == frogport::ID {
            let at = util::game_time(&*host) + rules::MOUTH_SHUT_AFTER;
            lock(&CLOSING).push((viewer.pos, viewer.dimension, at));
        } else {
            door(host, viewer.pos, false);
        }
    }
    host.block_entity_sync(viewer.pos);
}

/// A press of one of the menu's buttons (`menu_button_click`): the switches are the screen's own until it closes.
fn pressed(player: u128, id: i32) {
    if id == rules::CONFIRM_BUTTON
        && let Some(viewer) = lock(&VIEWERS).get_mut(&player)
    {
        viewer.leaving = true;
    }
}

/// Sends a player what the port holds now.
fn show(host: &mut dyn Host, uuid: u128, window: i32, pos: [i32; 3]) {
    let Some(now) = slots(&*host, pos) else { return };
    host.menu_set_items(uuid, window, now.clone());
    if let Some(viewer) = lock(&VIEWERS).get_mut(&uuid) {
        viewer.shown = now;
    }
}

/// `PackagePortConfigurationPacket.applySettings`.
fn apply(host: &mut dyn Host, edit: &Edit) {
    let Some(entity) = host.mod_block_entity(edit.pos).filter(|entity| is_port(&entity.id)) else { return };
    if frogport::settings(&entity.nbt) == (edit.address.clone(), edit.accepts) {
        return;
    }
    if entity.id == frogport::ID {
        frogport::configure(host, edit.pos, &edit.address, edit.accepts);
    } else {
        postbox::configure(host, edit.pos, &edit.address, edit.accepts);
    }
}

impl Hooks for Ports {
    /// `PackagePortMenu.clicked`.
    fn menu_clicked(&self, host: &mut dyn Host, event: &mut MenuClickedEvent) {
        let (pos, drag) = match lock(&VIEWERS).get(&event.uuid) {
            Some(viewer) if viewer.window == event.window => (viewer.pos, viewer.drag.clone()),
            _ => return,
        };
        let Some(before) = host.menu_hands(event.uuid, event.window, PORT_SLOTS) else { return };
        let Some(held) = slots(&*host, pos) else { return };
        let mut palette = Palette::new();
        let mut port: Vec<_> =
            held.iter().map(|slot| slot.as_ref().map(|stack| to_rules(&*host, &mut palette, stack))).collect();
        let mut hands = Hands {
            player: before.slots.iter().map(|slot| slot.as_ref().map(|stack| to_rules(&*host, &mut palette, stack))).collect(),
            cursor: before.cursor.as_ref().map(|stack| to_rules(&*host, &mut palette, stack)),
            drag,
        };
        let (old, was) = (port.clone(), hands.clone());
        let creative = host.server_players().iter().any(|p| p.uuid == event.uuid && p.game_mode == util::CREATIVE);
        let dropped = rules::click(&mut port, &mut hands, event.slot, event.button, event.mode, creative);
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
            if port != old {
                let mut now = held;
                for (slot, (new, old)) in port.iter().zip(&old).enumerate() {
                    if new != old {
                        now[slot] = new.as_ref().and_then(|stack| to_real(&palette, stack));
                    }
                }
                host.change_mod_block_entity(pos, &mut |entity| entity.items = now.clone());
                host.block_entity_sync(pos);
            }
            for stack in dropped.iter().filter_map(|stack| to_real(&palette, stack)) {
                host.throw_stack(event.uuid, stack);
            }
        }
        // The client guessed at the click, and the game has answered it with the menu as it was.
        show(host, event.uuid, event.window, pos);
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

    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != rules::EDIT_CHANNEL || event.data.len() > 1_000 {
            return;
        }
        let Some(edit) = std::str::from_utf8(event.data).ok().and_then(Edit::decode) else { return };
        if lock(&SESSIONS).get(&event.player).is_some_and(|(pos, _)| *pos == edit.pos) {
            let mut edits = lock(&EDITS);
            edits.retain(|(player, _)| *player != event.player);
            edits.push((event.player, edit));
        }
    }

    /// `stillValid`, the confirm button, slots that changed, what closing screens said and the last sound of a shut mouth.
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
                let near = player.is_some_and(|player| {
                    player.dimension == dimension && create_kinetics::rules::toolbox_screen::in_reach(player.position, pos)
                });
                if near && !leaving && is_port(&host.block(pos)) {
                    let now = slots(&*host, pos);
                    if now.is_some() && lock(&VIEWERS).get(&uuid).map(|viewer| &viewer.shown) != now.as_ref() {
                        show(host, uuid, window, pos);
                    }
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
        let edits: Vec<(u128, Edit)> = {
            let sessions = lock(&SESSIONS);
            let mut edits = lock(&EDITS);
            let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *edits)
                .into_iter()
                .partition(|(player, _)| sessions.get(player).is_none_or(|(_, level)| *level == dimension));
            *edits = rest;
            due
        };
        if !edits.is_empty() {
            let players = host.server_players();
            for (uuid, edit) in edits {
                let allowed = players.iter().any(|player| {
                    player.uuid == uuid
                        && player.dimension == dimension
                        && player.game_mode != util::SPECTATOR
                        && player.game_mode != ADVENTURE
                        && rules::can_configure(player.position.map(|v| v.floor() as i32), edit.pos)
                });
                if allowed {
                    apply(host, &edit);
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
            let pitch = close_pitch(util::random_unit());
            util::create_sound_at(host, "frogport_close", pos, 1.0, pitch);
        }
    }

    // ---- the client -------------------------------------------------------------------------------------------------

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == rules::VIEW_CHANNEL
            && let Some(view) = std::str::from_utf8(event.data).ok().and_then(View::decode)
        {
            *lock(&SCREEN) = Some(Screen::new(view));
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn Host, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if event.screen.menu != Some(rules::MENU) {
            return Flow::Continue;
        }
        let at = [event.screen.mouse[0] - event.screen.rect[0], event.screen.mouse[1] - event.screen.rect[1]];
        let taken = lock(&SCREEN).as_mut().is_some_and(|screen| screen.press(at, event.button, &|text| host.text_width(text)));
        if taken { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_char_typed_pre(&self, _: &dyn Host, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if event.screen.menu != Some(rules::MENU) {
            return Flow::Continue;
        }
        match lock(&SCREEN).as_mut() {
            Some(screen) if screen.address.focused => {
                screen.address.insert(event.c);
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn screen_key_pressed_pre(&self, _: &dyn Host, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if event.screen.menu == Some(rules::MENU) && lock(&SCREEN).as_mut().is_some_and(|screen| screen.key(event.key)) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// `PackagePortScreen.removed`.
    fn screen_closing(&self, _: &dyn Host, event: &mut ScreenClosingEvent<'_>) {
        // The menu's name is gone by the time a container's window closes.
        let ours = match event.screen.menu {
            Some(menu) => menu == rules::MENU,
            None => event.screen.id == "inventory",
        };
        if ours && let Some(screen) = lock(&SCREEN).take() {
            kit::send(rules::EDIT_CHANNEL, screen.edit().encode());
        }
    }
}

/// The open screen.
static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
/// Each frog's mouth when it last began to open or to shut: whether it opens, how far it stood open, when that was.
static MOUTHS: Mutex<BTreeMap<[i32; 3], (bool, f32, f64)>> = Mutex::new(BTreeMap::new());
/// Frogs remembered at most: one that is forgotten is taken for shut.
const REMEMBERED: usize = 512;

/// `manualOpenAnimationProgress` of the frog being drawn.
pub(super) fn mouth(event: &BlockEntitySubmitEvent<'_>) -> f32 {
    let open = util::int(&event.entity.nbt, OPEN_COUNT) > 0;
    let now = event.draw.game_time as f64 + f64::from(event.draw.partial);
    let mut mouths = lock(&MOUTHS);
    if !open && !mouths.contains_key(&event.pos) {
        return 0.0;
    }
    if mouths.len() > REMEMBERED {
        mouths.retain(|_, (open, ..)| *open);
    }
    let (opens, from, since) = mouths.entry(event.pos).or_insert((open, 0.0, now));
    if *opens != open {
        *from = rules::mouth(*from, *opens, (now - *since) as f32);
        (*opens, *since) = (open, now);
    }
    rules::mouth(*from, *opens, (now - *since) as f32)
}

/// The menu type's part (`Registrar::menu_part`).
pub struct Part;

#[mod_api::horizon_part]
impl mod_api::MenuPart for Part {
    fn menu_button_click(&self, _: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuButtonClickEvent<'_>) {
        pressed(event.context.player, event.context.id);
    }

    fn menu_screen(&self, _: &dyn mod_api::ClientHost, _: &mut mod_api::MenuScreenEvent<'_>) -> Option<mod_api::Screen> {
        let mut screen = mod_api::Screen::default();
        screen.width = rules::WIDTH as f32;
        screen.height = rules::HEIGHT as f32;
        screen.slots = (0..rules::SLOTS)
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

    /// `renderBg`: the sheets, the port beside them and the slot of what it serves.
    fn menu_screen_draw(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenDrawEvent<'_>) {
        let (left, top) = (event.origin[0] as i32, event.origin[1] as i32);
        with_batch(host, &mut *event.draw, |host, batch| {
            let mut c = Ctx::new(host, batch, [-1.0; 2]);
            let screen = lock(&SCREEN);
            let item = screen.as_ref().map_or("", |screen| screen.view.item.as_str());
            let header = if item == frogport::ID { rules::FROGPORT_HEADER } else { rules::POSTBOX_HEADER };
            if !c.gui(&header, left, top - header.h) {
                c.fill(left, top - header.h, header.w, header.h, 0xFF_B3A488);
            }
            if !c.gui(&rules::BACKGROUND, left, top) {
                c.fill(left, top, rules::BACKGROUND.w, rules::BACKGROUND.h, 0xFF_8C7A5E);
                for (x, y) in (0..rules::SLOTS).map(rules::slot_at) {
                    c.fill(left + x, top + y, 16, 16, 0xFF_5A4A38);
                }
            }
            let (x, y) = (left + rules::INVENTORY.0, top + rules::INVENTORY.1);
            if !c.gui(&PLAYER_INVENTORY, x, y) {
                c.fill(x, y, PLAYER_INVENTORY.w, PLAYER_INVENTORY.h, 0xFF_C6C6C6);
            }
            let title = super::goggles::lang(host).translate("container.inventory", &[]);
            let (x, y) = rules::INVENTORY_TITLE;
            c.text(&title, left + x, top + y, rules::INVENTORY_TITLE_COLOUR, false);
            let Some(screen) = screen.as_ref() else { return };
            let (x, y) = rules::PICTURE;
            c.host.item(c.batch, item, [(left + x) as f32, (top + y) as f32], rules::PICTURE_SIZE as f32);
            if let Some(target) = &screen.view.target {
                let (x, y) = (left + rules::TARGET.0, top + rules::TARGET.1);
                c.gui(&rules::TARGET_SLOT, x, y);
                c.item(target, x + 1, y + 1);
            }
        });
    }

    fn menu_screen_click(&self, _: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenClickEvent<'_>) -> Option<i32> {
        if event.right {
            return None;
        }
        let mut screen = lock(&SCREEN);
        let screen = screen.as_mut()?;
        let button = screen.button_at(event.at)?;
        screen.pressed(button);
        Some(button)
    }

    fn menu_screen_tooltip(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenTooltipEvent<'_>) {
        let key = match lock(&SCREEN).as_ref().and_then(|screen| screen.button_at(event.at)) {
            Some(rules::RECEIVE_BUTTON) => "gui.package_port.send_and_receive",
            Some(rules::SEND_ONLY_BUTTON) => "gui.package_port.send_only",
            _ => return,
        };
        event.lines.push(super::goggles::lang(&crate::compat::Adapter::Client(host)).tr(key, &[]));
    }
}

/// `screen_render_foreground`: the buttons and the address line.
pub fn foreground(host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenRenderForegroundEvent<'_>) {
    if event.screen.menu != Some(rules::MENU) {
        return;
    }
    let (left, top) = (event.screen.rect[0] as i32, event.screen.rect[1] as i32);
    let mouse = event.screen.mouse;
    with_batch(host, &mut *event.draw, |host, batch| {
        let screen = lock(&SCREEN);
        let Some(screen) = screen.as_ref() else { return };
        let mut c = Ctx::new(host, batch, mouse);
        let confirm = rules::CONFIRM;
        c.icon_button(left + confirm.x, top + confirm.y, &tex::I_CONFIRM, true, false, "OK");
        if screen.view.target.is_some() {
            let (on, off) = (rules::RECEIVE, rules::SEND_ONLY);
            c.icon_button(left + on.x, top + on.y, &rules::ICON_RECEIVE, true, screen.accepts, "R");
            c.icon_button(left + off.x, top + off.y, &rules::ICON_SEND_ONLY, true, !screen.accepts, "S");
        }
        // The address, or the port's name while there is none, and a pencil behind it.
        let typed = screen.address.value();
        let focused = screen.address.focused;
        let text = if typed.is_empty() && !focused { super::goggles::lang(host).item_name(&screen.view.item) } else { typed.clone() };
        let width = c.text_width(&text);
        let x = left + Screen::address_x(width);
        c.text(&text, x, top + rules::ADDRESS_Y, rules::ADDRESS_COLOUR, false);
        if focused {
            let before: String = typed.chars().take(screen.address.cursor()).collect();
            let at = x + c.text_width(&before) as i32;
            c.fill(at, top + rules::ADDRESS_Y - 1, 1, 10, 0xFF00_0000 | rules::ADDRESS_COLOUR);
        } else {
            c.gui(&rules::PENCIL, x + width as i32 + 5, top + rules::PENCIL_Y);
        }
        let at = [mouse[0] - left as f32, mouse[1] - top as f32];
        if screen.view.target.is_some() && screen.over_address(at, &|text| host.text_width(text)) {
            let lang = super::goggles::lang(host);
            let lines: Vec<Text> = rules::ADDRESS_TIPS
                .iter()
                .enumerate()
                .map(|(i, key)| {
                    let colour = if i == 0 { rules::HEADER_COLOUR } else { rules::HINT_COLOUR };
                    Text::literal(lang.tr(key, &[])).with_color(colour)
                })
                .collect();
            host.gui_tooltip(c.batch, &lines, mouse);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Through every module, as the game asks: the client hears that somebody looks into a frog.
    #[test]
    fn a_frog_tells_that_somebody_looks_into_it() {
        let pos = [9_001, 64, 9_001];
        let count = || {
            let entity = crate::compat::ModBlockEntity { id: frogport::ID.to_owned(), nbt: crate::compat::Compound::new(), items: Vec::new(), data: Default::default() };
            let tag = crate::create().block_entity_update_tag(&mut crate::compat::BlockEntityUpdateTagEvent { pos, entity: &entity });
            util::int(&tag.expect("a frog has a tag"), OPEN_COUNT)
        };
        assert_eq!(count(), 0);
        let viewer = Viewer { window: 1, pos, dimension: "minecraft:overworld", drag: Drag::default(), shown: Vec::new(), leaving: false };
        lock(&VIEWERS).insert(9_001, viewer);
        assert_eq!(count(), 1);
        lock(&VIEWERS).remove(&9_001);
        assert_eq!(count(), 0);
    }
}
