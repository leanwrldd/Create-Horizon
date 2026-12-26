//! The preview of a curve while a picked Train Track is in hand (`TrackPlacement.clientTick`, `TrackPlacementOverlay`,
//! `BlueprintOverlayRenderer.displayTrackRequirements`): the rails outlined from red to green, the green and red ground
//! around the aimed place, "Can Connect" or why not over the hotbar, the sprint key's tip for the longest turn, and the
//! slots with the tracks it takes. The numbers are `create_kinetics::rules::trains::track_preview`; whether it connects is
//! `track_item::attempt`, which the click asks too.
//!
//! Known differences from Create, for the README:
//! - The ground's faces are plain, without `thin_checkerboard.png` (world quads take no texture), and only their tops are drawn.
//! - The mod API can't set the client's action bar: the line is drawn in its place, and the game's own is held back while it shows.
//! - Only the main hand's track shows a preview (only the main hand's click connects).

use std::sync::{Mutex, MutexGuard};

use create_kinetics::Pos;
use create_kinetics::rules::trains::placement::{ConnectingFrom, PlacementInfo};
use create_kinetics::rules::trains::track_block::{self, COMPONENT, TRACK};
use create_kinetics::rules::trains::track_preview::{self as rules, Bar, Hints, Said, Slot, Stock, Tip};
use create_kinetics::rules::trains::train_hud::Chaser;
use create_kinetics::rules::trains::vec::Vec3;

use super::track_item::{self, Ask};
use super::{gui_draw, track as world};
use crate::compat::{Adapter, EquipmentSlot, Hooks, Host, HudBatch, ItemStack, NetFromServerEvent, WorldPrimitivesEvent};

struct Preview;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Preview)
}

/// What decides the ground's colours.
#[derive(Clone, Debug, PartialEq)]
struct Aim {
    from: ConnectingFrom,
    pos: Pos,
    look: i32,
    maximise: bool,
    stock: Option<Stock>,
}

struct Client {
    stock: Option<Stock>,
    /// The item in hand, for its name's line.
    item: String,
    animation: Chaser,
    info: Option<PlacementInfo>,
    slots: Vec<Slot>,
    hints: Option<(Aim, Hints)>,
    said: Said,
    /// `said` is a refused click's line ([`refuse`]): it outlives the preview.
    refused: bool,
    tip: Tip,
}

impl Client {
    const fn new() -> Self {
        Self {
            stock: None,
            item: String::new(),
            animation: Chaser::at(0.0),
            info: None,
            slots: Vec::new(),
            hints: None,
            said: Said::new(),
            refused: false,
            tip: Tip::new(),
        }
    }

    /// Nothing is aimed at. The ground is forgotten too once the selection is.
    fn rest(&mut self, selected: bool) {
        self.info = None;
        self.slots.clear();
        self.tip.tick(None);
        self.said.tick(None);
        if !selected {
            self.hints = None;
            self.stock = None;
            self.refused &= self.said.at(0.0).is_some();
            if !self.refused {
                self.said = Said::new();
            }
        }
    }
}

static CLIENT: Mutex<Client> = Mutex::new(Client::new());

fn lock() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn picked(stack: Option<&ItemStack>) -> Option<ConnectingFrom> {
    let stack = stack.filter(|s| &*s.item == TRACK)?;
    stack.data()?.other(COMPONENT).and_then(track_item::from_tag)
}

fn sprint_down(host: &dyn mod_api::ClientHost) -> bool {
    host.mapping("key.sprint").ok().flatten().is_some_and(|key| key.down)
}

/// A click the client refuses by itself: its line, in red.
pub(crate) fn refuse(key: &'static str) {
    let mut client = lock();
    client.said.tick(Some((key, rules::RED)));
    client.refused = true;
}

/// `TrackPlacement.clientTick`.
pub(crate) fn client_tick(client_host: &dyn mod_api::ClientHost) {
    let adapter = Adapter::Client(client_host);
    let host: &dyn Host = &adapter;
    let stack = host.equipment(EquipmentSlot::MainHand);
    let item = stack.as_ref().map_or("", |s| &*s.item);
    let stock = {
        let mut client = lock();
        if client.item != item {
            client.item = item.to_owned();
            client.tip.name_shows();
        }
        client.stock
    };
    let Some(from) = picked(stack.as_ref()) else {
        lock().rest(false);
        return;
    };
    let aimed = host.crosshair_block().zip(host.client_state()).and_then(|(hit, state)| {
        let look = world::look_of(state.yaw, state.pitch);
        let end = track_item::aimed_end(host, hit.pos, hit.face, look, state.yaw)?;
        Some((end, look, hit.face == [0, 1, 0]))
    });
    let Some((end, look, from_above)) = aimed else {
        lock().rest(true);
        return;
    };
    let maximise = sprint_down(client_host);
    let pave = track_item::paving(host, host.equipment(EquipmentSlot::OffHand).as_ref());
    let connect = |end| {
        let mut tried = track_item::attempt(host, &Ask { from, end, look, pave: pave.as_deref(), maximise, client: true });
        let need = tried.need();
        let slots = rules::settle(&mut tried.info, need, stock);
        (tried.info, slots)
    };
    let (info, slots) = connect(end);
    let aim = Aim { from, pos: end.0, look: rules::look_bucket(look), maximise, stock };
    let stale = from_above && lock().hints.as_ref().is_none_or(|(at, _)| *at != aim);
    let hints = stale.then(|| Hints::of(rules::hint_places(end.0).map(|pos| (pos, connect((pos, end.1)).0.valid))));

    let mut client = lock();
    if !from_above {
        client.hints = None;
    } else if let Some(hints) = hints {
        client.hints = Some((aim, hints));
    }
    rules::chase(&mut client.animation, info.valid);
    client.said.tick(rules::message(&info));
    client.tip.tick(Some((&info, maximise)));
    client.slots = slots;
    client.info = Some(info);
}

/// `TrackBlockItem.sendExtenderPacket`: a click with the sprint key down tells the server first.
pub(crate) fn right_click_block(host: &mut mod_api::HostSide<'_>, event: &mod_api::RightClickBlockEvent<'_>) {
    let mod_api::HostSide::Client(host) = host else { return };
    if event.click.hand != mod_api::Hand::Main || !sprint_down(&**host) {
        return;
    }
    let mut adapter = Adapter::ClientMut(&mut **host);
    if picked(adapter.equipment(EquipmentSlot::MainHand).as_ref()).is_some() {
        let _ = Host::net_send_to_server(&mut adapter, rules::CHANNEL_EXTEND, &[]);
    }
}

/// The game's own action bar waits while the preview's line is in its place.
pub(crate) fn hides_layer(layer: &str) -> bool {
    layer == "minecraft:overlay_message" && lock().said.at(0.0).is_some()
}

/// The tip's text around its key, in the client's language.
fn tip_parts(host: &dyn mod_api::ClientHost) -> Option<[String; 3]> {
    const KEY: char = '\u{1}';
    let line = translated(host, "track.hold_for_smooth_curve", vec![mod_api::Text::literal(KEY.to_string())]);
    let key = host.mapping("key.sprint").ok()??;
    let (before, after) = line.split_once(KEY)?;
    Some([before.to_owned(), host.text_string(&key.label).ok()?, after.to_owned()])
}

fn translated(host: &dyn mod_api::ClientHost, key: &str, with: Vec<mod_api::Text>) -> String {
    let text = mod_api::Text::translate_with_fallback(track_block::message_key(key), track_block::message_text(key), with);
    host.text_string(&text).unwrap_or_default()
}

/// The line, the tip and the slots, over the experience bar's layer (the last one that always draws).
pub(crate) fn gui_layer_post(client_host: &dyn mod_api::ClientHost, event: &mut mod_api::GuiLayerPostEvent<'_>) {
    if event.layer != "minecraft:contextual_info_bar" {
        return;
    }
    let (said, tip, slots) = {
        let client = lock();
        (client.said, client.tip, client.slots.clone())
    };
    let host: &dyn Host = &Adapter::Client(client_host);
    let Some(state) = host.client_state() else { return };
    let size = state.gui_size;
    let left_of = |width: f32| ((size[0] - width) / 2.0).floor();
    // SAFETY: `batch` is dropped at the end of this function, inside the borrow of `event.draw`.
    let mut batch = unsafe { HudBatch::new(&mut *event.draw) };
    // `Gui.renderOverlayMessage`.
    if let Some((key, rgb, alpha)) = said.at(state.world_partial_tick as f32) {
        let line = translated(client_host, key, vec![]);
        let x = left_of(host.text_width(&line));
        if let Some(draw) = batch.draw() {
            draw.text(&line, [x, size[1] - 72.0], alpha << 24 | rgb, true);
        }
    }
    let pave = host.equipment(EquipmentSlot::OffHand).map(|s| s.item.to_string()).unwrap_or_default();
    // `TrackPlacementOverlay.render`.
    if let Some([argb, key_argb]) = tip.colours()
        && let Some(parts) = tip_parts(client_host)
    {
        let mut x = left_of(parts.iter().map(|p| host.text_width(p)).sum());
        for (part, argb) in parts.iter().zip([argb, key_argb, argb]) {
            if let Some(draw) = batch.draw() {
                draw.text(part, [x, size[1] - 61.0], argb, false);
            }
            x += host.text_width(part);
        }
    }
    // `BlueprintOverlayRenderer.renderOverlay`.
    for (slot, frame) in slots.iter().zip(rules::slot_frames(&slots, size)) {
        gui_draw::blit(host, &mut batch, &frame);
        let [x, y, ..] = frame.dst;
        host.item(&mut batch, if slot.pavement { &pave } else { TRACK }, [x + 3.0, y + 3.0], 16.0);
        if slot.count > 1 || !slot.enough {
            let count = slot.count.to_string();
            let at = [x + 3.0 + 17.0 - host.text_width(&count), y + 3.0 + 9.0];
            host.text(&mut batch, &count, at, if slot.enough { 0xFF_FFFF } else { rules::GOLD }, true);
        }
    }
}

fn quad(corners: [Vec3; 4], argb: u32) -> mod_api::WorldQuad {
    mod_api::WorldQuad::new(corners, argb, mod_api::WorldDepth::Tested)
}

impl Hooks for Preview {
    fn world_primitives(&self, _: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        let client = lock();
        let Some(info) = &client.info else { return };
        if let Some((_, hints)) = &client.hints {
            event.primitives.quads.extend(hints.faces().into_iter().map(|(face, argb)| quad(face, argb)));
        }
        let animation = client.animation.get(event.partial);
        let argb = 0xFF00_0000 | rules::colour(animation);
        let faces = rules::bars(info, animation);
        event.primitives.quads.extend(faces.iter().flat_map(Bar::faces).map(|face| quad(face, argb)));
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == rules::CHANNEL_STOCK
            && let Some(stock) = Stock::decode(event.data)
        {
            lock().stock = Some(stock);
        }
    }
}
