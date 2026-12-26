//! The Cardboard Armour (`create:cardboard_helmet` and the rest; `CardboardArmorHandler`, `CardboardArmorHandlerClient`,
//! `CardboardArmorStealthOverlay`): sneaking in the full set makes a player a cardboard box, small enough for a one block
//! gap, that mobs neither notice nor keep hunting and that a belt carries like any other box. The rules are
//! `create_kinetics::rules::cardboard_armor`; this is the glue.
//!
//! A client knows only its own player's pose, so the server tells everyone who is a box ([`CHANNEL`]).
//!
//! Known differences from Create, for the README:
//! - A mob that forgets its target keeps its anger (`NeutralMob.stopBeingAngry`) and who hurt it last: Horizon has no call
//!   for either, so such a mob can turn on the player again once they stand up.
//! - In a one block gap the wearer crawls (still a box, but slower and lower) instead of crouching.
//! - Armour trims have vanilla's look on it, not Create's own cardboard ones.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::cardboard_armor::{self as rules, Shade};

use crate::compat::{
    Adapter, ClientTickPostEvent, EquipmentSlot, Hooks, Host, LevelTickPostEvent, NetFromServerEvent, StandaloneModelsEvent,
};
use crate::util;

/// Who is a box now: their entity ids, as little-endian words.
const CHANNEL: &str = "create:cardboard_boxes";

/// `EquipmentSlot`s in [`rules::PIECES`]' order.
const SLOTS: [EquipmentSlot; 4] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];

struct Cardboard;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Cardboard)
}

/// The server's boxes by dimension, and when the list was last sent.
static BOXES: Mutex<BTreeMap<String, Vec<u32>>> = Mutex::new(BTreeMap::new());
static SENT: AtomicI64 = AtomicI64::new(0);

/// What a client knows.
struct Client {
    boxes: Vec<u32>,
    /// `BOXES_PLAYERS_ARE_HIDING_AS`.
    looks: BTreeMap<u32, usize>,
    shade: Shade,
}

static CLIENT: Mutex<Client> = Mutex::new(Client { boxes: Vec::new(), looks: BTreeMap::new(), shade: Shade::new() });

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn full_set(host: &dyn mod_api::Host, entity: mod_api::EntityRef) -> [Option<String>; 4] {
    let living = host.living(entity);
    SLOTS.map(|slot| living.and_then(|living| living.equipment(host, slot)).map(|stack| stack.item().id(host).to_string()))
}

/// Whether a player ducks. Create's box is lower than a block, so its wearer keeps crouching in a one block gap; Horizon asks
/// whether a pose fits with vanilla's sizes, so there they crawl instead, which counts while they hold sneak on dry land.
fn ducks(host: &dyn mod_api::Host, entity: mod_api::EntityRef) -> bool {
    match entity.pose(host) {
        Some("crouching") => true,
        Some("swimming") => entity.is_shift_key_down(host) == Some(true) && entity.is_in_water(host) == Some(false),
        _ => false,
    }
}

/// `testForStealth` of a player.
pub(crate) fn hidden(host: &dyn mod_api::Host, player: mod_api::PlayerRef) -> bool {
    let entity = player.entity();
    let flying = || player.abilities(host).is_some_and(|abilities| abilities.flying);
    let crouching = ducks(host, entity);
    crouching && rules::disguised(crouching, flying(), || full_set(host, entity))
}

/// `playerHitboxChangesWhenHidingAsBox`.
pub(crate) fn entity_size(host: &dyn mod_api::Host, event: &mut mod_api::EntitySizeEvent<'_>) {
    let player = || event.entity.kind(host).is_some_and(|kind| kind.id(host) == "minecraft:player");
    if event.pose != mod_api::Pose::Crouching || !player() {
        return;
    }
    if rules::disguised(true, false, || full_set(host, event.entity)) {
        *event.size = rules::size(event.size[0]);
    }
}

/// `SmithingMenuMixin`: a piece of it taken from a smithing table has a trim.
pub(crate) fn player_item_smithed(host: &mut dyn mod_api::ServerHost, event: &mod_api::PlayerItemSmithedEvent<'_>) {
    let taken = event.result.item().id(&*host).to_string();
    if rules::PIECES.contains(&taken.as_str()) {
        super::advancements::give(host, event.player, create_kinetics::rules::advancements::CARDBOARD_ARMOR_TRIM);
    }
}

/// `playersStealthWhenWearingCardboard`.
pub(crate) fn living_visibility(host: &dyn mod_api::Host, event: &mut mod_api::LivingVisibilityEvent) {
    let entity = event.entity.entity();
    if ducks(host, entity) && rules::disguised(true, false, || full_set(host, entity)) {
        event.visibility = 0.0;
    }
}

/// `playerRendersAsBoxWhenSneaking`.
pub(crate) fn render_player_pre(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderPlayerPreEvent<'_>) -> mod_api::Flow {
    let player = event.player;
    let look = {
        let mut client = client();
        let own = event.who.local && host.local_player().is_some_and(|me| hidden(host, me));
        if !own && (event.who.local || !client.boxes.contains(&player.id)) {
            return mod_api::Flow::Continue;
        }
        *client.looks.entry(player.id).or_insert_with(|| rules::pick(util::random_unit()))
    };
    let Some(model) = crate::compat::adapter::model(rules::BOXES[look]) else {
        return mod_api::Flow::Continue;
    };
    let draw = &mut *event.draw;
    let hop = if player.on_ground { rules::hop(draw.animation_time(), player.walk_speed) } else { 0.0 };
    draw.push();
    draw.translate([0.0, hop, 0.0]);
    // The frame is turned with the body; `PackageRenderer.renderBox` turns the box with the look.
    draw.rotate_about([0.0, 1.0, 0.0], -player.head_yaw, [0.0; 3]);
    draw.rotate_about([0.0, 1.0, 0.0], 90.0, [0.0; 3]);
    draw.translate([-0.5, 0.0, -0.5]);
    let drawn = draw.model(model, u32::MAX);
    draw.pop();
    if drawn.is_ok() { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
}

impl Hooks for Cardboard {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        for model in rules::BOXES {
            if !event.models.iter().any(|known| known == model) {
                event.models.push(model.into());
            }
        }
    }

    /// Who is a box, and `mobsMayLoseTargetWhenItIsWearingCardboard`.
    fn level_tick_post(&self, host: &mut dyn Host, event: &mut LevelTickPostEvent<'_>) {
        let now = util::game_time(&*host);
        let players = host.server_players();
        let server = host.new_server();
        let boxes: Vec<mod_api::EntityRef> = players
            .iter()
            .filter(|player| player.dimension == event.dimension && player.sneaking)
            .filter_map(|player| server.player(player.uuid))
            .filter(|player| hidden(server, *player))
            .map(|player| player.entity())
            .collect();
        let wearers: Vec<u128> = boxes.iter().filter_map(|entity| entity.uuid(server)).collect();
        let ids: Vec<u32> = boxes.iter().map(|entity| entity.id()).collect();
        if now % rules::FORGET_EVERY == 0 {
            for prey in &boxes {
                let Some(level) = prey.level(server) else { continue };
                let Some(at) = prey.position(server) else { continue };
                let (min, max) = (at.map(|v| v - rules::FORGET_WITHIN), at.map(|v| v + rules::FORGET_WITHIN));
                for entity in level.entities_in(server, min, max).unwrap_or_default() {
                    let Some(mob) = server.mob(entity) else { continue };
                    if mob.target(server).is_some_and(|target| target.entity() == *prey) {
                        mob.set_target(server, None);
                    }
                }
            }
        }
        for uuid in wearers {
            super::advancements::award_player(host, uuid, create_kinetics::rules::advancements::CARDBOARD_ARMOR);
        }
        let all: Vec<u32> = {
            let mut known = BOXES.lock().unwrap_or_else(PoisonError::into_inner);
            let before = known.get(event.dimension);
            let changed = before.map_or(&[][..], Vec::as_slice) != ids;
            // Whoever joins later hears of the boxes within two seconds.
            let again = !ids.is_empty() && (now - SENT.load(Ordering::Relaxed)).abs() >= 40;
            if !changed && !again {
                return;
            }
            known.insert(event.dimension.to_owned(), ids);
            known.values().flatten().copied().collect()
        };
        SENT.store(now, Ordering::Relaxed);
        let data: Vec<u8> = all.iter().flat_map(|id| id.to_le_bytes()).collect();
        for player in players {
            let _ = host.net_send_to_player(player.uuid, CHANNEL, &data);
        }
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel == CHANNEL {
            client().boxes = event.data.as_chunks::<4>().0.iter().map(|id| u32::from_le_bytes(*id)).collect();
        }
    }

    fn client_tick_post(&self, host: &mut dyn Host, _: &mut ClientTickPostEvent) {
        let Some(window) = host.new_client() else { return };
        let me = window.local_player();
        let inside = me.is_some_and(|me| hidden(window, me));
        let mut client = client();
        if me.is_none() {
            client.boxes.clear();
            client.looks.clear();
        }
        client.shade.tick(inside);
    }
}

/// `CardboardArmorStealthOverlay`: the view out of the box, over the whole window and under the rest of the HUD.
pub(crate) fn gui_layer_pre(window: &dyn mod_api::ClientHost, event: &mut mod_api::GuiLayerPreEvent<'_>) {
    if event.layer != "minecraft:hotbar" || window.camera_type() != mod_api::CameraType::FirstPerson {
        return;
    }
    let host: &dyn Host = &Adapter::Client(window);
    let Some(state) = host.client_state() else { return };
    let Some(tint) = client().shade.tint(state.world_partial_tick as f32) else { return };
    let size = state.gui_size;
    event.draw.sprite(rules::VIEW, [0.0, 0.0, 256.0, 256.0], [0.0, 0.0, size[0] as f32, size[1] as f32], Some(tint));
}
