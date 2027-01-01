//! The strip of items over the hotbar (`BlueprintOverlayRenderer`, `TableClothOverlayRenderer`): what the Crafting
//! Blueprint's cell or the shop looked at needs and gives, or the chains a conveyor takes. The client says which block it looks at; the server, which has
//! the recipes and the stock, says what to show. A shopkeeper looked at with a Shopping List in hand shows the whole list's price
//! and goods. The layout and the messages are `create_kinetics::rules::item_strip`.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::item_strip::{self as rules, Piece, Strip};

use crate::compat::{
    ClientTickPostEvent, EquipmentSlot, Hooks, Host, HudEvent, LevelTickPostEvent, NativeScreenKind, NetFromClientEvent,
    NetFromServerEvent,
};
use crate::util;

use super::screen_kit::Ctx;
use super::{blueprint, chain_conveyor, stock_screen, table_cloth, value_box_draw};

struct Strips;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Strips)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn has_strip(block: &str) -> bool {
    block == blueprint::ID || block == chain_conveyor::ID || table_cloth::is_cloth(block)
}

/// `TableClothOverlayRenderer.tick`: no strip over the price tag's own text, nor with a Clipboard in hand at a shop.
fn on_price_tag(host: &dyn Host) -> bool {
    let Some(looked) = value_box_draw::looked_at(host).filter(|looked| table_cloth::is_cloth(&looked.block)) else { return false };
    host.own_main_hand().as_deref() == Some("create:clipboard") || value_box_draw::shown(host, &looked).iter().any(|tag| tag.hovered)
}

/// On a client: whether the strip shown now says the player lacks something.
pub(super) fn lacks() -> bool {
    lock(&CLIENT).strip.as_ref().is_some_and(|strip| strip.ingredients.iter().any(|(_, have)| !have))
}

/// What a player looks at, and what they were shown last.
struct Look {
    pos: Pos,
    sneaking: bool,
    shown: Option<String>,
}

/// On the server, by player.
static LOOKS: Mutex<BTreeMap<u128, Look>> = Mutex::new(BTreeMap::new());

#[derive(Default)]
struct Client {
    /// The block the server was last told about.
    told: Option<Pos>,
    strip: Option<Strip>,
}

static CLIENT: Mutex<Client> = Mutex::new(Client { told: None, strip: None });

impl Hooks for Strips {
    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != rules::LOOK_CHANNEL {
            return;
        }
        let mut looks = lock(&LOOKS);
        match std::str::from_utf8(event.data).ok().and_then(rules::decode_look) {
            Some(pos) => {
                looks.insert(event.player, Look { pos, sneaking: false, shown: None });
            }
            None => {
                looks.remove(&event.player);
            }
        }
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() || lock(&LOOKS).is_empty() {
            return;
        }
        let dimension = host.dimension();
        let now = util::game_time(host);
        let players = host.server_players();
        lock(&LOOKS).retain(|uuid, _| players.iter().any(|player| player.uuid == *uuid));
        for player in players.iter().filter(|player| player.dimension == dimension) {
            let pos = match lock(&LOOKS).get_mut(&player.uuid) {
                Some(look) if look.shown.is_none() || look.sneaking != player.sneaking || now % rules::EVERY == 0 => {
                    look.sneaking = player.sneaking;
                    look.pos
                }
                _ => continue,
            };
            let keeper = rules::entity_of(pos);
            let near = keeper.is_some() || create_kinetics::rules::toolbox_screen::in_reach(player.position, pos);
            let strip = if !near || player.game_mode == util::SPECTATOR {
                None
            } else if let Some(keeper) = keeper {
                stock_screen::ticker_of_keeper(host, keeper)
                    .filter(|ticker| create_kinetics::rules::toolbox_screen::in_reach(player.position, *ticker))
                    .and_then(|ticker| table_cloth::total(host, player.uuid, ticker))
            } else if host.block(pos) == blueprint::ID {
                blueprint::strip(&*host, player.uuid, pos, player.sneaking)
            } else if host.block(pos) == chain_conveyor::ID {
                chain_conveyor::strip(host, player, pos)
            } else {
                table_cloth::strip(host, player.uuid, pos)
            };
            let text = rules::encode(pos, strip.as_ref());
            if let Some(look) = lock(&LOOKS).get_mut(&player.uuid) {
                if look.shown.as_ref() == Some(&text) {
                    continue;
                }
                look.shown = Some(text.clone());
            }
            let _ = host.net_send_to_player(player.uuid, rules::STRIP_CHANNEL, text.as_bytes());
        }
    }

    fn client_tick_post(&self, host: &mut dyn Host, _: &mut ClientTickPostEvent) {
        if !host.window() {
            return;
        }
        let block = table_cloth::crosshair(&*host).map(|hit| hit.pos).filter(|pos| has_strip(&host.block(*pos)) && !on_price_tag(&*host));
        let at = block.or_else(|| {
            let list = host.equipment(EquipmentSlot::MainHand).is_some_and(|stack| &*stack.item == table_cloth::SHOPPING_LIST);
            let target = if list { host.new_client()?.crosshair_target()? } else { return None };
            let mod_api::CrosshairTarget::Entity { entity, .. } = target else { return None };
            Some(rules::keeper(entity.id()))
        });
        {
            let mut client = lock(&CLIENT);
            if client.told == at {
                return;
            }
            client.told = at;
            // From one cell to the next the old strip stays until the new one is there.
            if at.is_none() {
                client.strip = None;
            }
        }
        let _ = host.net_send_to_server(rules::LOOK_CHANNEL, rules::encode_look(at).as_bytes());
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != rules::STRIP_CHANNEL {
            return;
        }
        if let Some((pos, strip)) = std::str::from_utf8(event.data).ok().and_then(rules::decode) {
            let mut client = lock(&CLIENT);
            if client.told == Some(pos) {
                client.strip = strip;
            }
        }
    }

    fn hud(&self, host: &mut dyn Host, event: &mut HudEvent<'_>) {
        let Some(strip) = lock(&CLIENT).strip.clone() else { return };
        if !host.client_state().is_some_and(|state| state.screen == NativeScreenKind::Playing && !state.gui_hidden) {
            return;
        }
        let size = [event.batch.width as i32, event.batch.height as i32];
        let mut c = Ctx::new(&*host, event.batch, [-1.0; 2]);
        for piece in rules::layout(&strip, size) {
            match piece {
                Piece::Fill([x, y, w, h], argb) => c.fill(x, y, w, h, argb),
                Piece::Gui(gui, x, y) => {
                    c.gui(&gui, x, y);
                }
                Piece::Item(id, x, y) => {
                    c.item(&id, x, y);
                }
                Piece::Text { text, x, y, rgb, to_right } => {
                    let x = if to_right { x - c.text_width(&text) as i32 } else { x };
                    c.text(&text, x, y, rgb, true);
                }
            }
        }
    }
}
