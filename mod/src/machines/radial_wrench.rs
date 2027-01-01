//! The Wrench's radial menu (`RadialWrenchHandler`, `RadialWrenchMenu`): with a Wrench in hand, holding the key for it
//! (`keys.rs`, bound to nothing at first) over a block shows every way it can stand in a ring; letting the key go or a left
//! click turns it, a right click or Escape doesn't. The choices and the shapes are
//! `create_kinetics::rules::radial_wrench`.
//!
//! Known differences from Create, for the README: the block turns only for a player who holds a Wrench and is near it (Create's
//! server takes any message), and the blocks of the game that are drawn by their block entity (a chest) aren't seen in the ring.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use create_kinetics::Pos;
use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::radial_wrench::{self as rules, Menu, Triangle};
use create_kinetics::rules::toolbox_radial::backdrop;
use mod_api::ClientHost;

use super::keys;
use super::screen_kit::{self as kit, Ctx, ModScreen};
use crate::compat::{
    Adapter, BlockStateId, EquipmentSlot, Hooks, Host, ModBlockEntity, NativeSceneBlock, NativeSceneView, NetFromClientEvent,
    PlayerTickEvent,
};
use crate::util;

/// `UIRenderHelper.COLOR_TEXT`.
const TEXT: u32 = 0xEE_EEEE;
/// `PonderGuiTextures.ICON_SCROLL`.
const SCROLL: (&str, [f32; 4]) = ("create:gui/ponder/widgets", [16.0, 64.0, 16.0, 16.0]);
/// GUI pixels of a block in the ring.
const SCALE: f32 = 24.0;
/// How far the turned block may be: further than any reach.
const NEAR: f64 = 16.0;

struct RadialWrench;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(RadialWrench)
}

#[derive(Default)]
struct Client {
    down: bool,
    cooldown: u8,
}

static CLIENT: Mutex<Client> = Mutex::new(Client { down: false, cooldown: 0 });
/// The changes asked for, kept for the player's tick.
static INBOX: Mutex<BTreeMap<u128, String>> = Mutex::new(BTreeMap::new());

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `RadialWrenchHandler.clientTick` and `onKeyInput`.
pub(crate) fn client_tick(client: &mut dyn ClientHost) {
    if !util::in_world(client) {
        return;
    }
    let held = keys::held(&*client, keys::ROTATE_MENU);
    let pressed = {
        let mut now = lock(&CLIENT);
        if !held {
            now.cooldown = now.cooldown.saturating_sub(1);
        }
        let pressed = held && !now.down && now.cooldown == 0;
        now.down = held;
        pressed
    };
    if pressed
        && client.playing()
        && let Some(window) = window(&*client)
    {
        kit::open(&mut Adapter::ClientMut(client), Box::new(window));
    }
}

/// The state with a property changed; None when the block doesn't take it.
fn with(host: &dyn mod_api::Host, state: mod_api::BlockState, property: &str, value: &str) -> Option<mod_api::BlockState> {
    host.block_state_id(&rules::with(&host.block_state_string(state)?, property, value))
}

fn window(client: &dyn ClientHost) -> Option<Window> {
    let host = Adapter::Client(client);
    let spectates = client.local_player()?.is_spectator(client).unwrap_or(false);
    if spectates || host.equipment(EquipmentSlot::MainHand).is_none_or(|stack| &*stack.item != crate::WRENCH) {
        return None;
    }
    let (_, hit) = host.view_hit()?;
    let pos = [hit.block_x, hit.block_y, hit.block_z];
    let block = host.block(pos);
    let state = client.level(client.dimension())?.block_state(client, pos)?;
    let choices = rules::choices(&block, |key, value| with(client, state, key, value).is_some());
    let menu = Menu::new(choices, |key| host.block_property(pos, key))?;
    let camera = client.camera()?;
    Some(Window { pos, block, state, menu, turn: (camera.yaw, camera.pitch), since: Instant::now(), close: false })
}

struct Window {
    pos: Pos,
    block: String,
    state: mod_api::BlockState,
    menu: Menu,
    /// The camera's yaw and pitch: the blocks are seen as the one in the world is.
    turn: (f32, f32),
    since: Instant,
    close: bool,
}

impl Window {
    /// `submitChange`.
    fn submit(&mut self) {
        if let Some((property, value)) = self.menu.submit() {
            kit::send(rules::CHANNEL, rules::encode(self.pos, property, value));
        }
        self.close = true;
    }

    fn from_middle(size: [i32; 2], mouse: [f32; 2]) -> [f32; 2] {
        [mouse[0] - (size[0] / 2) as f32, mouse[1] - (size[1] / 2) as f32]
    }

    fn block(&self, c: &mut Ctx<'_>, state: BlockStateId, entity: Option<&ModBlockEntity>, [x, y]: [f32; 2]) {
        let view = NativeSceneView { center: [0.5; 3], yaw: self.turn.0 + 180.0, pitch: self.turn.1, scale: SCALE };
        let rect = [x - SCALE, y - SCALE, x + SCALE, y + SCALE];
        c.host.draw_scene(c.batch, rect, &[NativeSceneBlock { pos: [0; 3], state, entity }], view);
    }
}

fn shapes(c: &mut Ctx<'_>, [x, y]: [i32; 2], shapes: &[Triangle]) {
    let corner = |(at, argb): ([f32; 2], u32)| mod_api::GuiVertex { pos: [at[0] + x as f32, at[1] + y as f32], argb };
    let shapes: Vec<_> = shapes.iter().map(|corners| corners.map(corner)).collect();
    if let Some(draw) = c.batch.draw() {
        draw.triangles(&shapes);
    }
}

fn centred(c: &mut Ctx<'_>, text: &str, x: i32, y: i32) {
    let half = c.text_width(text) as i32 / 2;
    c.text(text, x - half, y, TEXT, true);
}

/// The name of the property the wheel goes to, with its icons.
fn other(c: &mut Ctx<'_>, icon: &tex::Gui, label: &str, x: i32, [icon_y, text_y]: [i32; 2]) {
    let (sprite, src) = SCROLL;
    c.host.sprite(c.batch, sprite, src, [(x - 14) as f32, icon_y as f32, 16.0, 16.0]);
    c.gui(icon, x - 1, icon_y);
    centred(c, label, x, text_y);
}

impl ModScreen for Window {
    fn render(&mut self, c: &mut Ctx<'_>) {
        let [w, h] = c.size;
        let (x, y) = (w / 2, h / 2);
        c.fill(0, 0, w, h, backdrop(self.since.elapsed().as_secs_f32() * 20.0));
        let theta = self.menu.point(Self::from_middle(c.size, c.mouse));
        shapes(c, [x, y], &self.menu.shapes(theta));
        let choice = self.menu.choice();
        let entity = c.host.mod_block_entity(self.pos);
        for (i, value) in choice.values.iter().enumerate() {
            let state = with(c.host.new_host(), self.state, choice.property, value);
            let [dx, dy] = self.menu.block_at(i);
            let at = [x as f32 + dx, y as f32 + dy];
            if let Some(state) = state {
                self.block(c, state.into(), entity.as_ref(), at);
            }
            if i == self.menu.value {
                centred(c, value, at[0] as i32, at[1] as i32 + 15);
            }
        }
        shapes(c, [x, y], &rules::streaks());
        let property = self.menu.property;
        if let Some(before) = property.checked_sub(1).map(|i| self.menu.choices[i]) {
            other(c, &tex::I_PRIORITY_HIGH, before.label, x, [y - 46, y - 30]);
        }
        if let Some(after) = self.menu.choices.get(property + 1).copied() {
            other(c, &tex::I_PRIORITY_LOW, after.label, x, [y + 30, y + 22]);
        }
        centred(c, "Currently", x, y - 13);
        centred(c, "Changing:", x, y - 3);
        centred(c, choice.label, x, y + 7);
    }

    fn click(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], button: i32, _: u32) {
        match button {
            0 => {
                self.menu.point(Self::from_middle(size, mouse));
                self.submit();
            }
            1 => self.close = true,
            _ => {}
        }
    }

    fn scroll(&mut self, _: &dyn Host, _: [i32; 2], _: [f32; 2], dy: f64, _: u32) {
        self.menu.scroll(dy);
    }

    /// `tick` and `keyReleased`.
    fn tick(&mut self, host: &dyn Host) {
        if host.block(self.pos) != self.block {
            self.close = true;
        } else if !self.close && !keys::held_on(host, keys::ROTATE_MENU) {
            self.submit();
        }
    }

    /// `removed`.
    fn closing(&mut self) {
        lock(&CLIENT).cooldown = rules::COOLDOWN;
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}

/// `RadialWrenchMenuSubmitPacket.handle`.
fn turn(host: &mut dyn Host, text: &str) -> Option<()> {
    let (pos, property, value) = rules::decode(text)?;
    let player = host.acting_player()?;
    let far = (0..3).map(|i| (player.position[i] - f64::from(pos[i])).powi(2)).sum::<f64>();
    if !matches!(player.game_mode, crate::SURVIVAL | crate::CREATIVE)
        || far > NEAR * NEAR
        || host.held_stack(player.uuid).is_none_or(|stack| &*stack.item != crate::WRENCH)
        || !rules::allowed(&host.block(pos), property, value)
    {
        return None;
    }
    let server = host.new_server();
    let level = server.level(server.dimension())?;
    let state = level.block_state(&*server, pos)?;
    let next = with(&*server, state, property, value)?;
    let next = level.update_from_neighbour_shapes_typed(server, pos, next).unwrap_or(next);
    let flags = mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS;
    level.set_block(server, pos, next, flags).ok()?;
    util::wrench_rotate_sound(host, pos);
    Some(())
}

impl Hooks for RadialWrench {
    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel == rules::CHANNEL
            && let Ok(text) = std::str::from_utf8(event.data)
        {
            lock(&INBOX).insert(event.player, text.to_owned());
        }
    }

    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        if host.window() || lock(&INBOX).is_empty() {
            return;
        }
        let Some(uuid) = host.acting_player().map(|player| player.uuid) else { return };
        let asked = lock(&INBOX).remove(&uuid);
        if let Some(text) = asked {
            turn(host, &text);
        }
    }
}
