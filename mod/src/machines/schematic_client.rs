//! The client's half of the schematic items (`SchematicHandler`, `ToolSelectionScreen`, `SchematicHotbarSlotOverlay`, the
//! tools in `client/tools`, `SchematicAndQuillHandler`): the placement of the Schematic in hand and the corners of the
//! Schematic And Quill live here, answer the click, the wheel and the keys at once, and are told to the server
//! (`schematic.rs`). What they do is `create_kinetics::rules::{schematic_tools, schematic_pose, schematic_quill}`, the
//! hologram `schematic_view.rs`, the two windows `schematic_item_screens.rs`.
//!
//! Known difference from Create, for the README: the corners of the Schematic And Quill are forgotten in another dimension.

use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::contraption_facts::REPLACEABLE;
use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::gui_textures_logistics::{HUD_BACKGROUND, SCHEMATIC_SLOT};
use create_kinetics::rules::outliner::{Drawn, Outline, Texture};
use create_kinetics::rules::redstone_link::view_vector;
use create_kinetics::rules::schematic_pose::Pose;
use create_kinetics::rules::schematic_quill::{self as quill, Quill};
use create_kinetics::rules::schematic_table::block_takes_click;
use create_kinetics::rules::schematic_tools::{self as rules, Ask, Click, Handler, Settings, Tool};
use create_kinetics::Pos;
use mod_api::{ClientHost, Flow, Hand, InteractionAttempt, InteractionKey};

use super::{keys, outliner, schematic as items, schematic_item_screens as screens, schematic_view as view, screen_kit};
use crate::compat::{
    self, Adapter, EquipmentSlot, Hooks, Host, HudBatch, HudEvent, NetFromServerEvent, Text, TextExt, WorldPrimitivesEvent,
};
use crate::util;

/// The outliner's group of the Schematic And Quill's box.
const GROUP: &str = "schematic_and_quill";
const DEPLOYER: &str = "create:deployer";
const RED: u32 = 0xFF_5555;

struct Tools;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Tools)
}

/// A window to open at the next tick: a click's own hook is no place for it.
enum Window {
    Edit,
    Prompt,
}

struct Client {
    /// The written Schematic in the main hand, and its hotbar slot.
    handler: Option<Handler>,
    slot: u8,
    /// The tool of the last one: another Schematic starts with it.
    tool: Option<Tool>,
    /// A Schematic that names no file is in the hand.
    invalid: bool,
    quill: Quill,
    holds_quill: bool,
    /// The corners as the server knows them.
    told: Option<(Pos, Option<Pos>)>,
    dimension: String,
    window: Option<Window>,
    /// The use key went down on something of ours: its repeats are too.
    taken: bool,
    outlined: bool,
}

impl Client {
    const NEW: Client = Client {
        handler: None,
        slot: 0,
        tool: None,
        invalid: false,
        quill: Quill::NEW,
        holds_quill: false,
        told: None,
        dimension: String::new(),
        window: None,
        taken: false,
        outlined: false,
    };

    /// The Schematic leaves the hand; a change the server hasn't heard of goes with it.
    fn put_away(&mut self) -> Option<Ask> {
        let handler = self.handler.take()?;
        self.tool = Some(handler.tool);
        handler.waits().then(|| Ask::Sync(self.slot, handler.settings()))
    }

    fn corners(&self) -> Option<(Pos, Option<Pos>)> {
        self.quill.first.map(|first| (first, self.quill.second))
    }
}

static CLIENT: Mutex<Client> = Mutex::new(Client::NEW);

fn lock() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn line(key: &str, english: &str, args: Vec<Text>) -> Text {
    Text::translate_with_fallback(format!("create.{key}"), english.to_owned(), args)
}

fn say((key, english): (&str, &str), client: &mut dyn ClientHost) {
    let _ = client.show_action_bar(line(key, english, vec![]));
}

fn send(client: &mut dyn ClientHost, ask: &Ask) {
    let _ = Adapter::ClientMut(client).net_send_to_server(rules::CHANNEL, ask.encode().as_bytes());
}

// --- what is looked at --------------------------------------------------------------------------------------------

/// The eye, and which way it looks.
fn sight(client: &dyn ClientHost) -> Option<([f64; 3], f32, f32)> {
    let camera = client.camera()?;
    Some((compat::player_eye(client)?, camera.yaw, camera.pitch))
}

fn replaceable(host: &dyn Host, pos: Pos) -> bool {
    REPLACEABLE.binary_search(&host.block(pos).as_str()).is_ok()
}

/// The block under the crosshair, 75 blocks far, and the face.
fn pointed(client: &dyn ClientHost, (eye, yaw, pitch): ([f64; 3], f32, f32)) -> Option<(Pos, Pos)> {
    let hit = Adapter::Client(client).pick_block(eye, view_vector(yaw, pitch), rules::BLOCK_RANGE, false)?;
    Some(([hit.block_x, hit.block_y, hit.block_z], hit.face?))
}

/// The block under the crosshair within reach.
fn clicked(client: &dyn ClientHost) -> String {
    let host = Adapter::Client(client);
    host.view_hit().map(|(_, hit)| host.block([hit.block_x, hit.block_y, hit.block_z])).unwrap_or_default()
}

fn sneaking(client: &dyn ClientHost) -> bool {
    client.camera_entity().and_then(|entity| entity.is_shift_key_down(client)).unwrap_or(false)
}

// --- the tick -----------------------------------------------------------------------------------------------------

pub(crate) fn client_tick(client: &mut dyn ClientHost) {
    if !util::in_world(client) {
        *lock() = Client::NEW;
        view::want(None);
        return;
    }
    if client.is_paused() {
        return;
    }
    let (asks, window) = update(&*client);
    for ask in &asks {
        send(client, ask);
    }
    if !view::client_tick(&*client) {
        let _ = client.show_action_bar(line("schematic.error", "The schematic's file can't be read", vec![]).with_color(RED));
    }
    match window {
        Some(Window::Edit) => screens::open_edit(client),
        Some(Window::Prompt) => screens::open_prompt(client),
        None => {}
    }
}

/// What the server has to hear, and the window to open.
fn update(client: &dyn ClientHost) -> (Vec<Ask>, Option<Window>) {
    let host = Adapter::Client(client);
    let player = client.local_player();
    let plays = player.is_some_and(|player| !player.is_spectator(client).unwrap_or(false));
    let creative = player.and_then(|player| player.is_creative(client)).unwrap_or(false);
    let slot = player.and_then(|player| player.selected_slot(client)).unwrap_or(0) as u8;
    let stack = host.equipment(EquipmentSlot::MainHand).filter(|_| plays);
    let data = stack.as_ref().and_then(items::data_of);
    let ctrl = client.playing() && keys::held(client, keys::CTRL);
    let focused = client.playing() && keys::held(client, keys::TOOLMENU);
    let sight = sight(client);
    let mut asks = Vec::new();

    let mut now = lock();
    let now = &mut *now;
    now.invalid = data.is_none() && stack.as_ref().is_some_and(|stack| &*stack.item == items::SCHEMATIC);
    if now.handler.as_ref().is_some_and(|handler| data.as_ref().is_none_or(|data| data.file != handler.file) || now.slot != slot) {
        asks.extend(now.put_away());
    }
    if let Some(data) = data {
        let settings = data.settings();
        let tool = now.tool;
        now.slot = slot;
        let handler = now.handler.get_or_insert_with(|| Handler::new(&data.file, data.bounds, settings, creative, tool));
        handler.heard(settings);
        handler.focus(focused);
        asks.extend(handler.tick(creative).map(|settings| Ask::Sync(slot, settings)));
        if let Some(sight @ (eye, yaw, pitch)) = sight {
            let target = match handler.tool {
                Tool::Deploy if ctrl => Some(rules::block_ahead(eye, yaw, pitch, handler.range)),
                Tool::Deploy => pointed(client, sight)
                    .map(|(pos, face)| if replaceable(&host, pos) { pos } else { util::add(pos, face) }),
                _ => None,
            };
            handler.look(eye, yaw, pitch, target);
        }
    }
    view::want(now.handler.as_ref().filter(|handler| handler.deployed).map(|handler| handler.file.as_str()));

    let dimension = host.dimension();
    if now.dimension != dimension {
        now.dimension = dimension.to_owned();
        now.quill.discard();
    }
    now.holds_quill = stack.is_some_and(|stack| &*stack.item == items::QUILL);
    if now.holds_quill
        && let Some(sight @ (eye, yaw, pitch)) = sight
    {
        let target = if ctrl {
            Some(rules::block_ahead(eye, yaw, pitch, now.quill.range))
        } else {
            // Beyond the block under its top or bottom, the block itself by its sides.
            pointed(client, sight)
                .map(|(pos, face)| if face[1] != 0 && !replaceable(&host, pos) { util::add(pos, face) } else { pos })
        };
        now.quill.look(eye, yaw, pitch, target);
    }
    let corners = now.corners();
    if now.told != corners {
        now.told = corners;
        asks.push(Ask::Select(corners));
    }
    let shown = now.quill.shown().filter(|_| now.holds_quill);
    if shown.is_some() || now.outlined {
        now.outlined = shown.is_some();
        let outline = shown.map(|((low, high), face)| boxed(low, high, rules::BLUE).highlighting(face).chasing());
        outliner::show_here(GROUP, outline.into_iter().collect());
    }
    (asks, now.window.take())
}

// --- the clicks and the wheel ---------------------------------------------------------------------------------------

/// `onMouseInput` of both, and the sneaking click of `SchematicItem`.
pub(crate) fn interaction_key(client: &mut dyn ClientHost, event: &mod_api::InteractionKeyMappingTriggeredEvent) -> Flow {
    if event.key != InteractionKey::Use || event.hand != Hand::Main {
        return Flow::Continue;
    }
    if event.attempt == InteractionAttempt::Press {
        let taken = press(client);
        lock().taken = taken;
    }
    if lock().taken { Flow::Cancel } else { Flow::Continue }
}

fn press(client: &mut dyn ClientHost) -> bool {
    if !client.playing() {
        return false;
    }
    let sneaking = sneaking(&*client);
    let block = clicked(&*client);
    let mut now = lock();
    if now.holds_quill {
        // The table and the cannon open their own windows.
        if block_takes_click(&block) && !sneaking {
            return false;
        }
        let click = now.quill.click(sneaking);
        if click == quill::Click::Prompt {
            now.window = Some(Window::Prompt);
        }
        drop(now);
        if let Some(words) = click.line() {
            say(words, client);
        }
        return true;
    }
    if now.invalid && sneaking {
        drop(now);
        let _ = client.show_action_bar(line("schematic.invalid", items::INVALID, vec![]).with_color(RED));
        return true;
    }
    if now.handler.is_none() {
        return false;
    }
    if sneaking {
        now.window = Some(Window::Edit);
        return true;
    }
    // These take the Schematic themselves.
    if block_takes_click(&block) || block == DEPLOYER {
        return false;
    }
    let slot = now.slot;
    let Some(click) = now.handler.as_mut().map(Handler::right_click) else { return false };
    drop(now);
    if let Click::Print(settings) = click {
        send(client, &Ask::Print(slot, settings));
    }
    click != Click::Pass
}

/// `mouseScrolled` of both.
pub(crate) fn mouse_scrolling(client: &mut dyn ClientHost, event: &mod_api::MouseScrollingEvent) -> Flow {
    let delta = event.scroll[1];
    if delta == 0.0 || !client.playing() {
        return Flow::Continue;
    }
    let ctrl = keys::held(&*client, keys::CTRL);
    let eye = sight(&*client).map(|(eye, ..)| eye);
    let mut now = lock();
    if let Some(handler) = &mut now.handler {
        return if handler.wheel(delta, ctrl) { Flow::Cancel } else { Flow::Continue };
    }
    let Some(eye) = eye.filter(|_| now.holds_quill && ctrl) else { return Flow::Continue };
    let size = now.quill.wheel(delta, eye);
    drop(now);
    if let Some(size) = size {
        let size = size.map(|n| Text::literal(n.to_string())).to_vec();
        let _ = client.show_action_bar(line("schematicAndQuill.dimensions", "Schematic size: %s x %s x %s", size));
    }
    Flow::Cancel
}

// --- for the windows ----------------------------------------------------------------------------------------------

/// The file and the placement of the Schematic in hand.
pub(super) fn held() -> Option<(String, Settings)> {
    lock().handler.as_ref().map(|handler| (handler.file.clone(), handler.settings()))
}

/// The window's numbers, if that Schematic is still in the hand.
pub(super) fn edited(file: &str, settings: Settings) {
    if let Some(handler) = lock().handler.as_mut().filter(|handler| handler.file == file) {
        handler.edited(settings);
    }
}

pub(super) fn discard() {
    lock().quill.discard();
}

// --- drawing --------------------------------------------------------------------------------------------------------

fn boxed(low: [f64; 3], high: [f64; 3], colour: u32) -> Outline {
    Outline::around(0, low, high, colour, rules::LINE).textured(Some(Texture::Checkered))
}

fn put(event: &mut WorldPrimitivesEvent<'_>, pose: &Pose, outlines: &[Outline]) {
    let drawn = Drawn::posed(event.camera, pose, outlines);
    for (corners, argb) in drawn.quads {
        event.primitives.quad(corners, argb);
    }
    for tile in drawn.tiles {
        event.primitives.model(tile.texture.model().to_owned(), tile.origin, tile.transform, tile.argb);
    }
}

fn argb(rgb: u32, alpha: f32) -> u32 {
    ((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24 | rgb
}

/// A piece of a sheet, `up` pixels higher.
fn piece(host: &dyn Host, batch: &mut HudBatch, gui: &tex::Gui, [x, y, w, h]: [i32; 4], up: f32, tint: u32) -> bool {
    let src = [gui.u as f32, gui.v as f32, w as f32, h as f32];
    host.sprite_tinted(batch, &tex::sprite_name(gui.sheet), src, [x as f32, y as f32 - up, w as f32, h as f32], tint)
}

fn panel(host: &dyn Host, batch: &mut HudBatch, at: [i32; 4], up: f32, tint: u32) {
    for part in rules::pattern(at) {
        if !piece(host, batch, &HUD_BACKGROUND, part, up, tint) {
            let [x, y, w, h] = at.map(|n| n as f32);
            host.fill(batch, [x, y - up, w, h], tint & 0xFF00_0000 | 0x30_3040);
            return;
        }
    }
}

/// Text that fades; the font draws nearly clear text solid.
fn words(batch: &mut HudBatch, text: &str, at: [f32; 2], argb: u32, shadow: bool) {
    if argb >> 24 > 3
        && let Some(draw) = batch.draw()
    {
        draw.text(text, at, argb, shadow);
    }
}

/// `ToolSelectionScreen.draw`.
fn draw_belt(client: &dyn ClientHost, batch: &mut HudBatch, handler: &Handler) {
    let host = &Adapter::Client(client);
    let lang = super::goggles::lang(host);
    let size = [batch.width as i32, batch.height as i32];
    let layout = handler.belt.layout(size);
    let up = layout.raised;
    let chosen = handler.belt.tools[handler.belt.selection];
    panel(host, batch, layout.panel, up, argb(0xFF_FFFF, layout.panel_alpha));
    if let Some((at, alpha)) = layout.tip {
        panel(host, batch, at, up, argb(rules::TIP_TINT, alpha));
        for (i, ([dx, dy], colour)) in rules::TIP_LINES.into_iter().enumerate() {
            let text = lang.tr(&format!("schematic.tool.{}.description.{i}", chosen.id()), &[]);
            words(batch, &text, [(at[0] + dx) as f32, (at[1] + dy) as f32 - up], argb(colour, alpha), false);
        }
    }
    if let Some(y) = layout.hint_y {
        let text = if handler.belt.focused {
            lang.tr("gui.toolmenu.cycle", &[])
        } else {
            lang.tr("gui.toolmenu.focusKey", &[keys::name(client, keys::TOOLMENU).to_uppercase()])
        };
        let x = (size[0] as f32 - host.text_width(&text)) / 2.0;
        words(batch, &text, [x.floor(), y as f32 - up], argb(rules::HINT_COLOUR, 1.0), true);
    }
    for (tool, [x, y], is_chosen, alpha) in layout.icons {
        let icon = tool.icon();
        piece(host, batch, &icon, [x, y + 1, 16, 16], up, argb(0, alpha));
        piece(host, batch, &icon, [x, y, 16, 16], up, argb(0xFF_FFFF, alpha));
        if is_chosen {
            let text = lang.tr(&format!("schematic.tool.{}", tool.id()), &[]);
            let x = layout.name[0] as f32 - (host.text_width(&text) / 2.0).floor();
            words(batch, &text, [x, layout.name[1] as f32 - up], argb(rules::HINT_COLOUR, 1.0), true);
        }
    }
}

impl Hooks for Tools {
    /// The server's word on the corners: a command grew the box, or it is saved.
    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != rules::CHANNEL {
            return;
        }
        if let Some(Ask::Select(corners)) = std::str::from_utf8(event.data).ok().and_then(Ask::decode) {
            let mut now = lock();
            now.told = corners;
            (now.quill.first, now.quill.second) = (corners.map(|c| c.0), corners.and_then(|c| c.1));
        }
    }

    fn hud(&self, host: &mut dyn Host, event: &mut HudEvent<'_>) {
        let Some(client) = host.new_client() else { return };
        let now = lock();
        let Some(handler) = &now.handler else { return };
        if client.hud_mode() != mod_api::HudMode::AllVisible {
            return;
        }
        let size = [event.batch.width as i32, event.batch.height as i32];
        let [x, y] = rules::hotbar_frame(size, i32::from(now.slot));
        super::gui_draw::blit(&*host, event.batch, &SCHEMATIC_SLOT.render(x, y));
        draw_belt(client, event.batch, handler);
    }

    /// `SchematicHandler.render`.
    fn world_primitives(&self, _: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        let now = lock();
        let Some(handler) = &now.handler else { return };
        let partial = f64::from(event.partial);
        let whole = boxed([0.0; 3], handler.size.map(f64::from), rules::BLUE);
        if let Some(pose) = handler.aimed(partial) {
            put(event, &pose.unmirrored(), std::slice::from_ref(&whole));
        }
        if !handler.deployed {
            return;
        }
        let pose = handler.pose(partial);
        view::draw(event, &handler.file, &pose);
        let mut outlines = vec![whole.highlighting(handler.lit_face())];
        outlines.extend(handler.mirror_plane().map(|(low, high)| boxed(low, high, rules::PALE)));
        outlines.extend(handler.turning_axis().map(|(low, high)| Outline::around(0, low, high, rules::PALE, rules::LINE)));
        put(event, &pose.unmirrored(), &outlines);
    }
}

/// The player's own block, for a Schematic that stands nowhere yet.
pub(super) fn feet(client: &dyn ClientHost) -> Pos {
    client.camera_entity().and_then(|entity| entity.position(client)).map_or([0; 3], |at| at.map(|n| n.floor() as i32))
}

/// Says something to the server at the next tick, from a window.
pub(super) fn ask(ask: &Ask) {
    screen_kit::send(rules::CHANNEL, ask.encode());
}
