//! The Haunted Bell's pulse on its way out (`SoulPulseEffectHandler`, `SoulPulseEffect`, `SoulParticle`, `SoulBaseParticle`,
//! `SoulPulseEffectPacket`): the server tells every client near where a pulse starts and how far it goes; each client looks for
//! the spots by itself, in layers, and draws a soul and its mark at each. The rules are
//! `create_kinetics::rules::soul_pulse` and `rules::bell::stands`; the bells that send pulses are `bell.rs` and, on
//! structures, `actor_more.rs`.
//!
//! The souls are models of one quad each with Create's particle pictures, not particles: a mod's own particle always faces the
//! camera, and the mark lies on the ground.

use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::bell::{self, Seen};
use create_kinetics::rules::soul_pulse::{self as rules, Pulses, Soul};

use crate::compat::{Adapter, Hooks, Host, NetFromServerEvent, StandaloneModelsEvent, WorldPrimitivesEvent};
use crate::util;

const CHANNEL: &str = "create:soul_pulse";
/// `sendToClientsAround(level, pos, 50, ..)`.
const HEARD_FROM: f64 = 50.0;

struct Pulse;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Pulse)
}

#[derive(Default)]
struct Client {
    pulses: Pulses,
    souls: Vec<Soul>,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

fn client() -> MutexGuard<'static, Option<Client>> {
    CLIENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `HauntedBellPulser.sendPulse(level, pos, distance, false)`.
pub(super) fn send(host: &mut dyn Host, at: Pos, distance: i32) {
    let data: Vec<u8> = at.iter().chain([&distance]).flat_map(|n| n.to_le_bytes()).collect();
    let dimension = host.dimension();
    for player in host.server_players() {
        let away = (0..3).map(|i| (player.position[i] - f64::from(at[i])).powi(2)).sum::<f64>();
        if player.dimension == dimension && away < HEARD_FROM * HEARD_FROM {
            let _ = host.net_send_to_player(player.uuid, CHANNEL, &data);
        }
    }
}

impl Hooks for Pulse {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend((0..rules::SOUL_SPRITES).map(rules::soul_model));
        event.models.extend((0..rules::BASE_SPRITES).map(rules::base_model));
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != CHANNEL || event.data.len() != 16 {
            return;
        }
        let number = |i: usize| i32::from_le_bytes([event.data[i * 4], event.data[i * 4 + 1], event.data[i * 4 + 2], event.data[i * 4 + 3]]);
        client().get_or_insert_default().pulses.add([number(0), number(1), number(2)], number(3));
    }

    fn world_primitives(&self, host: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        let client = client();
        let Some(client) = client.as_ref().filter(|client| !client.souls.is_empty()) else { return };
        let yaw = host.new_client().and_then(|client| client.camera()).map_or(0.0, |camera| camera.yaw);
        for soul in &client.souls {
            let origin = soul.at.map(f64::from);
            if let Some(picture) = soul.soul {
                event.primitives.model(rules::soul_model(picture), origin, rules::soul_pose(yaw, soul.mirrored), 0xFFFF_FFFF);
            }
            if let Some(picture) = soul.base {
                event.primitives.model(rules::base_model(picture), origin, rules::base_pose(), 0xFFFF_FFFF);
            }
        }
    }
}

/// `SoulPulseEffectHandler.tick` and the particles' own.
pub(crate) fn client_tick(host: &dyn mod_api::ClientHost) {
    let mut guard = client();
    let Some(client) = guard.as_mut() else { return };
    let old = Adapter::Client(host);
    if !util::in_world(host) || (client.pulses.is_empty() && client.souls.is_empty()) {
        *guard = None;
        return;
    }
    if host.is_paused() {
        return;
    }
    let level = host.level(host.dimension());
    let look = |pos: Pos| {
        let state = level.and_then(|level| level.block_state(host, pos));
        Seen {
            block: old.block(pos),
            boxes: old.block_collision(pos),
            light: state.and_then(|state| mod_api::HostBlockStates::block_states(host).light_emission(state)).unwrap_or(0),
        }
    };
    let spots = client.pulses.tick(&mut |pos| bell::stands(|dy| look([pos[0], pos[1] + dy, pos[2]])));
    for spot in spots {
        client.souls.push(Soul::new(spot, std::array::from_fn(|_| util::random_unit())));
    }
    client.souls.retain_mut(|soul| soul.tick(old.light(soul.at).0 < 1));
}
