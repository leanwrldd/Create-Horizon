//! Driving a train with the movement keys: `ControlsHandler` (the client half, content/contraptions/actors/trainControls/
//! ControlsHandler.java) and `ControlsServerHandler`'s receiving end. The decisions are
//! `create_kinetics::rules::trains::train_controls`; what the server does with the keys is `trains.rs` (`drive_players`).
//!
//! A player starts with a click on a carriage's Train Controls (`ControlsInteractionBehaviour`; `structure_click.rs` finds the
//! block) or `/train drive` near one. The server then says so (`create:train_controls`, [`STARTED`] and which controls), and
//! while it holds the client reads the six
//! keys ([`rules::KEYS`]: forward, back, left, right, jump, sneak), takes the movement keys away from the player
//! (`kb.setDown(false)`: a player at the controls doesn't walk) and sends what changed, and a keepalive every
//! [`rules::PACKET_RATE`] ticks. Sneaking stops it (the server answers [`STOPPED`]).
//!
//! It also shows the driver's display (`TrainHUD`: speed, throttle, prompt, direction; the scroll wheel sets the throttle) and
//! moves the levers of the controls held (`ControlsMovementBehaviour`), which `train_draw.rs` draws; both are
//! `rules::trains::train_hud`.
//!
//! Differences from Create: the keys are the default bindings (Horizon gives a mod no way to read a rebound
//! key, as for the Linked Controller) and no Escape handling (the sneak key and distance end it).

use std::collections::HashMap;
use std::sync::Mutex;

use create_kinetics::Pos;
use create_kinetics::rules::trains::train_controls as rules;
use create_kinetics::rules::trains::train_hud::{self as hud, Hud, Levers, Line, News, Seat};
use create_kinetics::Dir;
use crate::compat::{
    Adapter, BlockEntityDraw, ClientTickPostEvent, Hooks, Host, HudBatch, KeyEvent, MovementInputEvent, NativeScreenKind, NetFromClientEvent,
    NetFromServerEvent, StandaloneModelsEvent,
};

use super::trains::{CONTROLS_CHANNEL, INBOX, THROTTLES};

/// The first byte of what the server tells a driver: no longer driving; driving (a [`Seat`]); the train's [`News`]; a prompt
/// ([`Line`]).
pub const STOPPED: u8 = 0;
pub const STARTED: u8 = 1;
pub const NEWS: u8 = 2;
pub const PROMPT: u8 = 3;
/// The first byte of the throttle a driver sets; the keys' packets start with 0 or 1.
const THROTTLE: u8 = 2;

struct Controls;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Controls)
}

struct Client {
    controlling: bool,
    /// Which controls, once the server has said it.
    seat: Option<Seat>,
    /// The carriage's yaw as it was last drawn.
    yaw: f32,
    hud: Hud,
    /// What each key is now, and what the server was last told.
    down: [bool; 6],
    sent: [bool; 6],
    cooldown: i32,
}

impl Client {
    const fn new() -> Self {
        Self { controlling: false, seat: None, yaw: 0.0, hud: Hud::new(), down: [false; 6], sent: [false; 6], cooldown: 0 }
    }
}

static CLIENT: Mutex<Client> = Mutex::new(Client::new());

/// The levers a player of this client has moved, by carriage and block.
static LEVERS: Mutex<Option<HashMap<(Pos, Pos), Levers>>> = Mutex::new(None);
/// More controls than anyone holds in one sitting: past it the resting ones are forgotten.
const MOST_LEVERS: usize = 64;

fn lock() -> std::sync::MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether the player drives a train now (`ControlsHandler.getContraption() != null`), for the honk key.
pub(super) fn controlling() -> bool {
    lock().controlling
}

/// `TrainHUD.onScroll`: the wheel sets the throttle while the player drives. True when it did.
pub(crate) fn scroll(delta: f64) -> bool {
    let mut client = lock();
    if !client.controlling || delta == 0.0 {
        return false;
    }
    client.hud.scroll(delta);
    true
}

/// A carriage is drawn at `yaw`: the arrow of its driver is worked out from it.
pub(super) fn drawn(carriage: Pos, yaw: f32) {
    let mut client = lock();
    if client.seat.is_some_and(|s| s.carriage == carriage) {
        client.yaw = yaw;
    }
}

fn tick_levers(client: &Client) {
    let mut levers = LEVERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let levers = levers.get_or_insert_with(HashMap::new);
    let held = client.seat.filter(|_| client.controlling);
    for (key, l) in levers.iter_mut() {
        if held.is_none_or(|s| (s.carriage, s.controls) != *key) {
            l.released();
        }
    }
    if let Some(seat) = held {
        if levers.len() >= MOST_LEVERS {
            levers.retain(|key, _| *key == (seat.carriage, seat.controls));
        }
        levers.entry((seat.carriage, seat.controls)).or_default().held(client.hud.news.speed, seat.inverted, &client.down);
    }
}

/// `ControlsRenderer.render`: the cover and the two levers of a Controls block in a carriage, in the block's own frame.
pub(super) fn draw_levers(host: &dyn Host, draw: &mut BlockEntityDraw, carriage: Option<Pos>, local: Pos, facing: Dir) {
    let partial = draw.partial;
    let at = {
        let levers = LEVERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        carriage.and_then(|c| levers.as_ref()?.get(&(c, local)).copied()).unwrap_or_default().at(partial)
    };
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], hud::cover_turn(facing), [0.5; 3]);
    host.draw_model(draw, hud::COVER, 0xFF_FFFF);
    draw.pop();
    for first in [true, false] {
        draw.push();
        super::train_draw::apply(draw, &hud::lever_ops(facing, at, first), [0.0; 3]);
        host.draw_model(draw, hud::LEVER, 0xFF_FFFF);
        draw.pop();
    }
}

/// `TrainHUD.OVERLAY`, `registerAbove(EXPERIENCE_BAR)`: over the layer the experience bar is in, which would cover it from
/// the last HUD hook (`hud`: the game draws the bar after it).
pub(crate) fn gui_layer_post(host: &dyn mod_api::ClientHost, event: &mut mod_api::GuiLayerPostEvent<'_>) {
    if event.layer != "minecraft:contextual_info_bar" {
        return;
    }
    let client = lock();
    let Some(seat) = client.seat.filter(|_| client.controlling) else { return };
    // SAFETY: `batch` is dropped at the end of this function, inside the borrow of `event.draw`.
    let mut batch = unsafe { HudBatch::new(&mut *event.draw) };
    let host: &dyn Host = &Adapter::Client(host);
    let Some(state) = host.client_state() else { return };
    let (size, partial) = (state.gui_size, state.world_partial_tick as f32);
    super::gui_draw::blit_all(host, &mut batch, &client.hud.blits(size, partial));
    if let Some(line) = &client.hud.prompt
        && let Some([mut x, y]) = client.hud.text_at(size, line_width(host, line), partial)
    {
        for (colour, text) in &line.parts {
            host.text(&mut batch, text, [x, y], *colour, line.shadow);
            x += host.text_width(text);
        }
    }
    let angle = hud::arrow_angle(state.yaw, client.yaw, seat.inverted, &client.down);
    for (points, argb) in hud::arrow(size, angle) {
        host.quad(&mut batch, points, argb);
    }
}

fn line_width(host: &dyn Host, line: &Line) -> f32 {
    line.parts.iter().map(|(_, text)| host.text_width(text)).sum()
}

fn playing(host: &dyn Host) -> bool {
    host.client_state().is_some_and(|client| client.screen == NativeScreenKind::Playing)
}

/// `ControlsInputPacket`: the keys and whether they are pressed.
fn packet(keys: &[i32], pressed: bool) -> Vec<u8> {
    let mut out = vec![u8::from(pressed)];
    out.extend(keys.iter().map(|k| *k as u8));
    out
}

fn send(host: &mut dyn Host, keys: &[i32], pressed: bool) {
    if !keys.is_empty() || pressed {
        let _ = host.net_send_to_server(CONTROLS_CHANNEL, &packet(keys, pressed));
    }
}

impl Hooks for Controls {
    // ---- the client ----------------------------------------------------------------------------------------

    fn key(&self, host: &mut dyn Host, event: &mut KeyEvent<'_>) {
        if !host.window() {
            return;
        }
        if let Some(i) = rules::KEYS.iter().position(|k| *k == event.key) {
            lock().down[i] = event.pressed;
        }
    }

    /// `ControlsHandler.tick`.
    fn client_tick_post(&self, host: &mut dyn Host, _: &mut ClientTickPostEvent) {
        if !host.window() {
            return;
        }
        let live = playing(&*host);
        let (released, pressed_new, keepalive_keys, send_keepalive, throttle) = {
            let mut client = lock();
            tick_levers(&client);
            let throttle = {
                let host = &*host;
                client.hud.tick(&|line| line_width(host, line))
            };
            if !client.controlling {
                return;
            }
            if client.cooldown > 0 {
                client.cooldown -= 1;
            }
            // A screen open lets go of everything.
            let down: [bool; 6] = if live { client.down } else { [false; 6] };
            let released: Vec<i32> = (0..6).filter(|i| client.sent[*i as usize] && !down[*i as usize]).collect();
            let pressed_new: Vec<i32> = (0..6).filter(|i| !client.sent[*i as usize] && down[*i as usize]).collect();
            let keepalive: Vec<i32> = (0..6).filter(|i| down[*i as usize]).collect();
            let send_keepalive = client.cooldown == 0;
            if !pressed_new.is_empty() || send_keepalive {
                client.cooldown = rules::PACKET_RATE;
            }
            client.sent = down;
            (released, pressed_new, keepalive, send_keepalive, throttle)
        };
        if let Some(throttle) = throttle {
            let mut packet = vec![THROTTLE];
            packet.extend(throttle.to_le_bytes());
            let _ = host.net_send_to_server(CONTROLS_CHANNEL, &packet);
        }
        send(host, &released, false);
        send(host, &pressed_new, true);
        if send_keepalive {
            send(host, &keepalive_keys, true);
        }
    }

    /// `controls.forEach(kb -> kb.setDown(false))`: the movement keys belong to the train while controlling.
    fn movement_input(&self, host: &dyn Host, event: &mut MovementInputEvent) {
        if host.window() && lock().controlling {
            event.forward = 0.0;
            event.strafe = 0.0;
            event.jump = false;
            event.sneak = false;
        }
    }

    /// The server says the player now drives (`1`) or no longer does (`0`).
    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != CONTROLS_CHANNEL {
            return;
        }
        let mut client = lock();
        match event.data {
            [STARTED, seat @ ..] => {
                let Some(seat) = Seat::decode(seat) else { return };
                *client = Client { controlling: true, seat: Some(seat), down: client.down, ..Client::new() };
            }
            [STOPPED] => *client = Client { down: client.down, ..Client::new() },
            [NEWS, news @ ..] => {
                if let Some(news) = News::decode(news) {
                    client.hud.news = news;
                }
            }
            [PROMPT, line @ ..] => {
                if let Some(line) = Line::decode(line) {
                    client.hud.show(line);
                }
            }
            _ => {}
        }
        let _ = host;
    }

    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend([hud::COVER.to_owned(), hud::LEVER.to_owned()]);
    }

    // ---- the server -------------------------------------------------------------------------------------------

    /// `ControlsInputPacket` arrives: the keys wait for the player's train's tick.
    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != CONTROLS_CHANNEL {
            return;
        }
        let [pressed, keys @ ..] = event.data else { return };
        if *pressed == THROTTLE {
            if let Some(throttle) = hud::asked_throttle(keys) {
                THROTTLES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(event.player, throttle);
            }
            return;
        }
        let keys: Vec<i32> = keys.iter().map(|k| i32::from(*k)).filter(|k| (0..6).contains(k)).collect();
        let mut inbox = INBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let queue = inbox.entry(event.player).or_default();
        if queue.len() < 64 {
            queue.push((keys, *pressed != 0));
        }
    }
}
