//! The Schematic Table's and the Schematicannon's menus (`SchematicTableMenu`, `SchematicannonMenu` and their screens,
//! `ConfigureSchematicannonPacket`, `ClientSchematicLoader`). The layout, the buttons, the tooltips, the wire and the picker are
//! `create_kinetics::rules::schematic_screen`, this is the glue.
//!
//! - **Server**: a click opens the block's menu, whatever is held. A click in it is worked out on the slots as they are then,
//!   so the cannon works on while somebody looks into it. Whoever looks is sent the slots when they change, and the screen's
//!   view (what the block does).
//! - **Client**: Horizon draws the slots' items and tooltips, the menus' part Create's sheets under them, [`foreground`] the
//!   buttons, the lamps and the tooltips.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::gui_textures_logistics as gui;
use create_kinetics::rules::gui_textures_screens::PLAYER_INVENTORY;
use create_kinetics::rules::menu_input::Drag;
use create_kinetics::rules::schematic_screen::{
    self as rules, action_of, button, cannon_at, table_at, CannonView, Layout, Screen, TableView, View,
};

use crate::compat::client::with_batch;
use crate::compat::{
    Flow, Hooks, Host, ItemStack, LevelTickPostEvent, MenuClickedEvent, MenuClosedEvent, NetFromClientEvent, NetFromServerEvent,
    RightClickBlockEvent, ScreenClosingEvent, ScreenMouseScrolledPreEvent, Text,
};
use crate::util;

use super::schematic_cannon as cannon;
use super::schematic_table as table;
use super::screen_kit::{self as kit, Ctx};

/// The view a menu opens with, and the newer ones after it.
const OPEN: &str = "create:schematic_open";
const VIEW: &str = "create:schematic_view";
/// The table's upload button, with the file.
const EDIT: &str = "create:schematic_edit";
const TABLE: &str = "create:schematic_table";
const CANNON: &str = "create:schematicannon";
/// How often (in ticks) an open screen's view is looked at again. What a click did is shown at once.
const VIEW_EVERY: i64 = 5;
/// Presses and uploads of one player that may wait for the next tick.
const WAITING: usize = 16;

struct Screens;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Screens)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many slots the block has, for the two blocks.
fn size_of(block: &str) -> Option<usize> {
    match block {
        TABLE => Some(table::SLOTS),
        CANNON => Some(cannon::SLOTS),
        _ => None,
    }
}

// ---- the server ---------------------------------------------------------------------------------------------------

/// A player looking into a table or a cannon.
struct Viewer {
    window: i32,
    pos: [i32; 3],
    dimension: &'static str,
    block: String,
    drag: Drag,
    /// The slots and the view as the player was last sent them.
    shown: Vec<Option<ItemStack>>,
    sent: String,
    /// The table's files, listed when the screen opens and by its refresh button.
    files: Vec<String>,
    /// The buttons pressed and the files to upload, for the level's tick.
    presses: Vec<i32>,
    uploads: Vec<String>,
}

static VIEWERS: Mutex<BTreeMap<u128, Viewer>> = Mutex::new(BTreeMap::new());

fn slots(host: &dyn Host, pos: [i32; 3]) -> Option<Vec<Option<ItemStack>>> {
    let entity = host.mod_block_entity(pos)?;
    let size = size_of(&entity.id)?;
    let mut items = entity.items.clone();
    items.resize(size, None);
    Some(items)
}

fn view_of(host: &mut dyn Host, pos: [i32; 3], files: &[String]) -> Option<View> {
    let block = host.block(pos);
    match &*block {
        TABLE => table::screen_view(&*host, pos, files).map(View::Table),
        CANNON => cannon::screen_view(host, pos).map(View::Cannon),
        _ => None,
    }
}

/// Opens the block's menu for a player.
fn open(host: &mut dyn Host, uuid: u128, pos: [i32; 3]) {
    let block = host.block(pos);
    let files = if block == TABLE {
        table::opened(&*host, uuid, pos);
        super::schematic_files::list(&*host)
    } else {
        cannon::opened(uuid, pos);
        Vec::new()
    };
    let (Some(shown), Some(view)) = (slots(&*host, pos), view_of(host, pos, &files)) else { return };
    // Whatever was open closes first, which ends an older view here too. The screen writes its own title.
    let Some(window) = host.open_mod_menu(uuid, &block, Text::literal(String::new()), pos) else { return };
    let sent = rules::encode_view(pos, &view);
    let _ = host.net_send_to_player(uuid, OPEN, sent.as_bytes());
    host.menu_set_items(uuid, window, shown.clone());
    let viewer = Viewer {
        window,
        pos,
        dimension: host.dimension(),
        block,
        drag: Drag::default(),
        shown,
        sent,
        files,
        presses: Vec::new(),
        uploads: Vec::new(),
    };
    lock(&VIEWERS).insert(uuid, viewer);
}

/// Sends a player what the block holds now.
fn show(host: &mut dyn Host, uuid: u128, window: i32, pos: [i32; 3]) {
    let Some(now) = slots(&*host, pos) else { return };
    host.menu_set_items(uuid, window, now.clone());
    if let Some(viewer) = lock(&VIEWERS).get_mut(&uuid) {
        viewer.shown = now;
    }
}

/// Sends a player the view if it changed.
fn show_view(host: &mut dyn Host, uuid: u128, pos: [i32; 3]) {
    let files = lock(&VIEWERS).get(&uuid).map(|viewer| viewer.files.clone()).unwrap_or_default();
    let Some(view) = view_of(host, pos, &files) else { return };
    let text = rules::encode_view(pos, &view);
    if lock(&VIEWERS).get(&uuid).is_some_and(|viewer| viewer.sent != text)
        && host.net_send_to_player(uuid, VIEW, text.as_bytes()).is_ok()
        && let Some(viewer) = lock(&VIEWERS).get_mut(&uuid)
    {
        viewer.sent = text;
    }
}

/// One button of the open screen, on the server. True when it closes the menu.
fn pressed(host: &mut dyn Host, uuid: u128, pos: [i32; 3], id: i32) -> bool {
    let block = host.block(pos);
    if block == CANNON {
        if id == button::CONFIRM {
            return true;
        }
        if let Some(action) = cannon::screen_view(host, pos).and_then(|view| action_of(id, &view)) {
            cannon::screen_act(host, pos, action);
        }
    } else if block == TABLE && id == button::REFRESH {
        let files = super::schematic_files::list(&*host);
        if let Some(viewer) = lock(&VIEWERS).get_mut(&uuid) {
            viewer.files = files;
        }
    }
    false
}

impl Hooks for Screens {
    /// `SchematicTableBlock.useWithoutItem`, `SchematicannonBlock.useWithoutItem`: a sneaking player's item skips them.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        if size_of(&host.block(event.pos)).is_none() {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else { return Flow::Continue };
        if player.fake || player.game_mode == util::SPECTATOR || player.sneaking && host.held_stack(player.uuid).is_some() {
            return Flow::Continue;
        }
        if util::first_click(&*host, player.uuid, event.pos) {
            open(host, player.uuid, event.pos);
        }
        Flow::Cancel
    }

    fn menu_clicked(&self, host: &mut dyn Host, event: &mut MenuClickedEvent) {
        let (pos, layout, mut drag) = match lock(&VIEWERS).get(&event.uuid) {
            Some(viewer) if viewer.window == event.window => (viewer.pos, Layout::of(&viewer.block), viewer.drag.clone()),
            _ => return,
        };
        let (Some(layout), Some(held)) = (layout, slots(&*host, pos)) else { return };
        let now = kit::menu_click(host, event, &held, &mut drag, |view, hands, click| layout.click(view, hands, click));
        if let Some(viewer) = lock(&VIEWERS).get_mut(&event.uuid) {
            viewer.drag = drag;
        }
        if let Some(now) = now {
            host.change_mod_block_entity(pos, &mut |entity| entity.items = now.clone());
            host.block_entity_sync(pos);
        }
        // The client guessed at the click, and the game has answered it with the menu as it was.
        show(host, event.uuid, event.window, pos);
        show_view(host, event.uuid, pos);
    }

    fn menu_closed(&self, _: &mut dyn Host, event: &mut MenuClosedEvent) {
        let mut viewers = lock(&VIEWERS);
        if viewers.get(&event.uuid).is_some_and(|viewer| viewer.window == event.window) {
            viewers.remove(&event.uuid);
        }
    }

    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != EDIT || event.data.len() > 1_000 {
            return;
        }
        let Some((pos, file)) = std::str::from_utf8(event.data).ok().and_then(rules::decode_upload) else { return };
        if let Some(viewer) = lock(&VIEWERS).get_mut(&event.player)
            && viewer.pos == pos
            && viewer.uploads.len() < WAITING
        {
            viewer.uploads.push(file);
        }
    }

    /// `stillValid`, the buttons, and what changed for whoever looks.
    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        let dimension = host.dimension();
        let here: Vec<(u128, i32, [i32; 3], Vec<i32>, Vec<String>)> = lock(&VIEWERS)
            .iter_mut()
            .filter(|(_, viewer)| viewer.dimension == dimension)
            .map(|(uuid, viewer)| {
                (*uuid, viewer.window, viewer.pos, std::mem::take(&mut viewer.presses), std::mem::take(&mut viewer.uploads))
            })
            .collect();
        if here.is_empty() {
            return;
        }
        let players = host.server_players();
        let due = util::game_time(&*host) % VIEW_EVERY == 0;
        for (uuid, window, pos, presses, uploads) in here {
            let player = players.iter().find(|player| player.uuid == uuid);
            let near = player.is_some_and(|player| {
                player.dimension == dimension && create_kinetics::rules::toolbox_screen::in_reach(player.position, pos)
            });
            let acted = !presses.is_empty() || !uploads.is_empty();
            let stays = near
                && lock(&VIEWERS).get(&uuid).is_some_and(|viewer| host.block(pos) == viewer.block)
                && !presses.into_iter().any(|id| pressed(host, uuid, pos, id));
            if !stays {
                if player.is_some() {
                    host.close_menu(uuid, window);
                }
                // `menu_closed` has come by now, unless the player is gone.
                lock(&VIEWERS).remove(&uuid);
                continue;
            }
            for file in uploads {
                let reply = table::screen_upload(host, uuid, pos, &file);
                if !reply.is_empty() {
                    host.tell(uuid, Text::literal(reply));
                }
            }
            let now = slots(&*host, pos);
            let changed = now.is_some() && lock(&VIEWERS).get(&uuid).map(|viewer| &viewer.shown) != now.as_ref();
            if changed {
                show(host, uuid, window, pos);
            }
            if changed || acted || due {
                show_view(host, uuid, pos);
            }
        }
    }

    // ---- the client -------------------------------------------------------------------------------------------------

    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != OPEN && event.channel != VIEW {
            return;
        }
        let Some((pos, view)) = std::str::from_utf8(event.data).ok().and_then(rules::decode_view) else { return };
        let mut screen = lock(&SCREEN);
        if event.channel == OPEN {
            let folder = super::schematic_files::folder(&*host).display().to_string();
            *screen = Some(Screen::new(pos, view, folder));
        } else if let Some(screen) = screen.as_mut().filter(|screen| screen.pos == pos) {
            screen.update(view);
        }
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn Host, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if event.screen.menu != Some(rules::TABLE_MENU) {
            return Flow::Continue;
        }
        let at = [event.screen.mouse[0] - event.screen.rect[0], event.screen.mouse[1] - event.screen.rect[1]];
        let shift = host.has_shift_down();
        if lock(&SCREEN).as_mut().is_some_and(|screen| screen.scroll(at, event.scroll[1], shift)) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_closing(&self, _: &dyn Host, event: &mut ScreenClosingEvent<'_>) {
        // The menu's name is gone by the time a container's window closes.
        if event.screen.menu.map_or(event.screen.id == "inventory", |menu| Layout::of(menu).is_some()) {
            *lock(&SCREEN) = None;
        }
    }
}

/// The open screen.
static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);

fn draw_table(c: &mut Ctx<'_>, (x, y): (i32, i32), view: &TableView, screen: &Screen) {
    if !c.gui(&gui::SCHEMATIC_TABLE, x, y) {
        c.fill(x, y, rules::TABLE_SIZE.0, rules::TABLE_SIZE.1, 0xFF_D8CCB4);
    }
    if view.files.is_empty() {
        let text = super::goggles::lang(c.host).tr("gui.schematicTable.noSchematics", &[]);
        c.text(&text, x + table_at::NO_SCHEMATICS.0, y + table_at::NO_SCHEMATICS.1, 0xD3_D3D3, true);
    } else if let Some(file) = screen.picker.file(&view.files).filter(|_| !view.finished) {
        c.text(file, x + table_at::LABEL.0, y + table_at::LABEL.1, 0xFF_FFFF, true);
    }
    if view.finished {
        c.gui(&gui::SCHEMATIC_TABLE_PROGRESS, x + table_at::PROGRESS.0, y + table_at::PROGRESS.1);
    }
}

fn draw_cannon(c: &mut Ctx<'_>, (x, y): (i32, i32), view: &CannonView) {
    let (top, bottom) = (rules::CANNON_TOP, rules::CANNON_BOTTOM);
    if !c.gui(&gui::SCHEMATICANNON_TOP, x, y) {
        c.fill(x, y, top.0, top.1 + bottom.1, 0xFF_D8CCB4);
    }
    c.gui(&gui::SCHEMATICANNON_BOTTOM, x, y + top.1);
    c.gui(&gui::SCHEMATIC_TITLE, x, y - 2);
    let mut bar = |sheet: &create_kinetics::rules::gui_textures::Gui, at: (i32, i32), share: f32| {
        let width = rules::bar_width(sheet.w, share);
        if width > 0 {
            c.blit(&sheet.cropped(x + at.0, y + at.1, width, sheet.h));
        }
    };
    bar(&gui::SCHEMATICANNON_PROGRESS, cannon_at::PROGRESS, rules::progress_share(view.placed, view.total));
    if view.creative {
        bar(&gui::SCHEMATICANNON_FUEL_CREATIVE, cannon_at::FUEL, 1.0);
    } else {
        bar(&gui::SCHEMATICANNON_FUEL, cannon_at::FUEL, rules::fuel_share(view.fuel, view.shots_per_gunpowder));
    }
    bar(&gui::SCHEMATICANNON_CHECKLIST_PROGRESS, cannon_at::PAPER_PROGRESS, view.paper as f32 / 100.0);
    if view.slots.first().is_some_and(Option::is_some) {
        c.gui(&gui::SCHEMATICANNON_HIGHLIGHT, x + cannon_at::HIGHLIGHT.0, y + cannon_at::HIGHLIGHT.1);
    }
    // The status, with the item the cannon waits for.
    let lang = super::goggles::lang(c.host);
    let status = rules::status_line(&view.status, &lang);
    let mut width = c.text_width(&status) as i32;
    if let Some(item) = &view.missing_item {
        width += 16;
        c.item(item, x + cannon_at::MISSING_ITEM.0, y + cannon_at::MISSING_ITEM.1);
    }
    let left = x + cannon_at::STATUS_CENTRE.0 - width / 2;
    c.text(&status, left, y + cannon_at::STATUS_CENTRE.1, 0xDD_EEFF, true);
    if view.status == "schematicErrored" {
        c.text(&rules::status_line("schematicErroredCheckLogs", &lang), left, y + cannon_at::ERROR_Y, 0xDD_EEFF, true);
    }
}

/// Both menu types' part (`Registrar::menu_part`).
pub struct Part;

#[mod_api::horizon_part]
impl mod_api::MenuPart for Part {
    fn menu_button_click(&self, _: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuButtonClickEvent<'_>) {
        if let Some(viewer) = lock(&VIEWERS).get_mut(&event.context.player)
            && viewer.presses.len() < WAITING
        {
            viewer.presses.push(event.context.id);
        }
    }

    fn menu_screen(&self, _: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenEvent<'_>) -> Option<mod_api::Screen> {
        let layout = Layout::of(&event.menu.to_string())?;
        let mut screen = mod_api::Screen::default();
        screen.width = layout.size.0 as f32;
        screen.height = layout.size.1 as f32;
        screen.slots = (0..layout.slots.len())
            .map(|slot| {
                let (x, y) = layout.slot(slot);
                Some([x as f32, y as f32])
            })
            .collect();
        let (x, y) = layout.inventory_slots();
        screen.inventory_x = x as f32;
        screen.inventory_y = y as f32;
        screen.own_labels = true;
        screen.own_background = true;
        Some(screen)
    }

    /// `renderBg`.
    fn menu_screen_draw(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenDrawEvent<'_>) {
        let screen = lock(&SCREEN);
        let Some(screen) = screen.as_ref() else { return };
        let layout = screen.layout();
        let corner = (event.origin[0] as i32 + layout.window.0, event.origin[1] as i32 + layout.window.1);
        with_batch(host, &mut *event.draw, |host, batch| {
            let mut c = Ctx::new(host, batch, [-1.0; 2]);
            let lang = super::goggles::lang(host);
            let (x, y) = (corner.0 + layout.inventory.0, corner.1 + layout.inventory.1);
            if !c.gui(&PLAYER_INVENTORY, x, y) {
                c.fill(x, y, PLAYER_INVENTORY.w, PLAYER_INVENTORY.h, 0xFF_C6C6C6);
            }
            let (right, down) = rules::INVENTORY_TITLE;
            c.text(&lang.translate("container.inventory", &[]), x + right, y + down, rules::INVENTORY_TITLE_COLOUR, false);
            let (width, title_y) = match &screen.view {
                View::Table(view) => {
                    draw_table(&mut c, corner, view, screen);
                    (rules::TABLE_SIZE.0, table_at::TITLE_Y)
                }
                View::Cannon(view) => {
                    draw_cannon(&mut c, corner, view);
                    (rules::CANNON_TOP.0, cannon_at::TITLE_Y)
                }
            };
            let title = screen.title(&lang);
            let left = (width - 8 - c.text_width(&title) as i32) / 2;
            c.text(&title, corner.0 + left, corner.1 + title_y, 0x50_5050, false);
            let (x, y, size) = layout.picture;
            c.host.item(c.batch, layout.menu, [(corner.0 + x) as f32, (corner.1 + y) as f32], size as f32);
        });
    }

    fn menu_screen_click(&self, _: &dyn mod_api::ClientHost, event: &mut mod_api::MenuScreenClickEvent<'_>) -> Option<i32> {
        if event.right {
            return None;
        }
        let mut screen = lock(&SCREEN);
        let screen = screen.as_mut()?;
        let id = screen.button_at(event.at)?;
        if let Some(file) = screen.press(id) {
            kit::send(EDIT, rules::encode_upload(screen.pos, &file));
        }
        Some(id)
    }
}

/// `screen_render_foreground`: the buttons, the lamps over them and the tooltips.
pub fn foreground(host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenRenderForegroundEvent<'_>) {
    if event.screen.menu.and_then(Layout::of).is_none() {
        return;
    }
    let (left, top) = (event.screen.rect[0], event.screen.rect[1]);
    let mouse = event.screen.mouse;
    with_batch(host, &mut *event.draw, |host, batch| {
        let screen = lock(&SCREEN);
        let Some(screen) = screen.as_ref() else { return };
        let mut c = Ctx::new(host, batch, mouse);
        let window = screen.layout().window;
        let (x, y) = (left as i32 + window.0, top as i32 + window.1);
        for button in screen.buttons() {
            c.icon_button(x + button.at.0, y + button.at.1, &button.icon, button.active, button.green, "");
        }
        if let View::Cannon(view) = &screen.view {
            for (lamp, at) in rules::lamps(&view.state).iter().zip([cannon_at::PLAY, cannon_at::PAUSE, cannon_at::STOP]) {
                c.gui(lamp, x + at.0, y + at.1 - cannon_at::LAMP_UP);
            }
        }
        let lang = super::goggles::lang(host);
        let tips = screen.tips(&lang, [mouse[0] - left, mouse[1] - top], host.has_shift_down(), &|text| host.text_width(text));
        if !tips.is_empty() {
            let lines: Vec<Text> = tips.iter().map(|line| super::item_description::text(line).0).collect();
            host.gui_tooltip(c.batch, &lines, mouse);
        }
    });
}
