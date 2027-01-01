//! What draws Create's coloured outlines (Catnip's `Outliner`). The server decides what each player is shown: a module calls
//! [`show`] every tick with what its group should have now, and the outlines go out when they change. The client keeps and
//! draws them; the shapes, the fading and the message are `create_kinetics::rules::outliner`.
//!
//! In Create the whole thing runs on the client. Here the tools' choices are kept by the server (a click is only heard
//! there), so an outline is as late as the connection is slow.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::contraption::State;
use create_kinetics::rules::outliner::{self as rules, Outline, Outliner, Texture};
use create_kinetics::rules::redstone_link::view_vector;
use create_kinetics::{Dir, Pos};

use crate::compat::{
    Hooks, Host, NativeServerPlayer, NetFromServerEvent, ParticleOptions, PlayerTickEvent, StandaloneModelsEvent, Text,
    TextExt, WorldPrimitivesEvent, state_text,
};
use crate::{solid, util};

const CHANNEL: &str = "create:outline";
/// How often a player is told again what is shown: a client that just joined, or lost a message, has nothing.
const REPEAT: i64 = 20;

struct Outlines;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Outlines)
}

// --- the server -------------------------------------------------------------------------------------------

struct Shown {
    outlines: Vec<Outline>,
    /// When a [`flash`] ends.
    until: Option<i64>,
}

/// What each player is shown, by player and group; nothing for a group that shows nothing.
static SHOWN: Mutex<BTreeMap<(u128, &'static str), Shown>> = Mutex::new(BTreeMap::new());
/// The last [`hint`] of each player, and when.
static HINTS: Mutex<BTreeMap<u128, (&'static str, i64)>> = Mutex::new(BTreeMap::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn put(host: &mut dyn Host, uuid: u128, group: &'static str, outlines: Vec<Outline>, until: Option<i64>) {
    let same = lock(&SHOWN).get_mut(&(uuid, group)).map_or(outlines.is_empty(), |shown| {
        shown.until = until;
        shown.outlines == outlines
    });
    if same {
        return;
    }
    let _ = host.net_send_to_player(uuid, CHANNEL, &rules::encode(group, &outlines));
    if outlines.is_empty() {
        lock(&SHOWN).remove(&(uuid, group));
    } else {
        lock(&SHOWN).insert((uuid, group), Shown { outlines, until });
    }
}

/// What `group` shows the player from now on; an outline it leaves out fades.
pub(super) fn show(host: &mut dyn Host, uuid: u128, group: &'static str, outlines: Vec<Outline>) {
    put(host, uuid, group, outlines, None);
}

/// Shows `outlines` for so many ticks.
pub(super) fn flash(host: &mut dyn Host, uuid: u128, group: &'static str, outlines: Vec<Outline>, ticks: i64) {
    let until = util::game_time(&*host) + ticks;
    put(host, uuid, group, outlines, Some(until));
}

/// A line over the hotbar that Create sends every tick (`CreateLang.translate(key).color(..).sendStatus(player)`): sent when
/// it changes and twice a second.
pub(super) fn hint(host: &mut dyn Host, uuid: u128, key: &'static str, english: &str, colour: u32) {
    let now = util::game_time(&*host);
    let last = lock(&HINTS).insert(uuid, (key, now));
    if let Some((old, at)) = last
        && old == key
        && (0..10).contains(&(now - at))
    {
        lock(&HINTS).insert(uuid, (old, at));
        return;
    }
    host.action_bar(uuid, Text::translate_with_fallback(key, english, vec![]).with_color(colour));
}

// --- what a player looks at -------------------------------------------------------------------------------

pub(crate) struct Looked {
    pub pos: Pos,
    pub face: Dir,
    pub at: [f64; 3],
    pub block: String,
}

/// `Minecraft.hitResult`: the block under the crosshair.
pub(crate) fn looked_at(host: &dyn Host, player: &NativeServerPlayer) -> Option<Looked> {
    let [x, y, z] = player.position;
    let reach = if player.game_mode == util::CREATIVE { 5.0 } else { 4.5 };
    let hit = host.pick_block([x, y + f64::from(player.eye_height), z], view_vector(player.yaw, player.pitch), reach, false)?;
    Some(Looked {
        pos: [hit.block_x, hit.block_y, hit.block_z],
        face: Dir::from_normal(hit.face?)?,
        at: [hit.x, hit.y, hit.z],
        block: hit.block,
    })
}

/// `BlockState.getShape(level, pos).toAabbs()`, in the world.
pub(super) fn boxes_at(host: &dyn Host, pos: Pos) -> Vec<([f64; 3], [f64; 3])> {
    let Some(level) = host.level(host.dimension()) else { return Vec::new() };
    let Some(state) = state_text(host, level, pos).map(|text| State::parse(&text)) else { return Vec::new() };
    let base = pos.map(f64::from);
    let moved = |corner: [f64; 3]| [0, 1, 2].map(|i| corner[i] + base[i]);
    // What hangs off a cloth is no part of the shape the game knows.
    if super::table_cloth::is_cloth(&host.block(pos)) {
        let [x0, y0, z0, x1, y1, z1] = create_kinetics::rules::table_cloth::OUTLINE;
        return vec![(moved([x0, y0, z0]), moved([x1, y1, z1]))];
    }
    solid::shapes::outline_of(host.new_host(), level, pos, &state).iter().map(|b| (moved(b.min), moved(b.max))).collect()
}

/// `getShape(..).bounds()` over all of `blocks`; None where they have no shape.
pub(super) fn bounds_of(host: &dyn Host, blocks: &[Pos]) -> Option<([f64; 3], [f64; 3])> {
    blocks.iter().flat_map(|pos| boxes_at(host, *pos)).reduce(|(low, high), (l, h)| {
        ([0, 1, 2].map(|i| low[i].min(l[i])), [0, 1, 2].map(|i| high[i].max(h[i])))
    })
}

/// The outline round the whole cell at `pos`.
pub(super) fn block(pos: Pos, colour: u32, width: f32) -> Outline {
    Outline::around(rules::slot_of(pos), pos.map(f64::from), pos.map(|c| f64::from(c) + 1.0), colour, width)
}

/// The outline round the block at `pos`, if it has a shape.
pub(super) fn round_block(host: &dyn Host, pos: Pos, colour: u32) -> Option<Outline> {
    let (low, high) = bounds_of(host, &[pos])?;
    Some(Outline::around(rules::slot_of(pos), low, high, colour, 1.0 / 16.0))
}

/// One speck of the dust `colour`, for this player only.
pub(crate) fn dust(host: &mut dyn Host, uuid: u128, colour: u32, at: [f64; 3]) {
    let rgb = [16, 8, 0].map(|shift| ((colour >> shift) & 0xFF) as f32 / 255.0);
    host.send_particles_to(uuid, &ParticleOptions::dust(rgb, 1.0), None, at, [0.0; 3], 0.0, 1, false);
}

// --- the client -------------------------------------------------------------------------------------------

static CLIENT: Mutex<Option<Outliner>> = Mutex::new(None);

impl Hooks for Outlines {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend(Texture::ALL.map(|texture| texture.model().to_owned()));
    }

    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let Some(uuid) = host.acting_player().map(|player| player.uuid) else { return };
        let now = util::game_time(&*host);
        let over: Vec<&'static str> = lock(&SHOWN)
            .iter()
            .filter(|((who, _), shown)| *who == uuid && shown.until.is_some_and(|until| now >= until))
            .map(|((_, group), _)| *group)
            .collect();
        for group in over {
            show(host, uuid, group, Vec::new());
        }
        if (now + (uuid % REPEAT as u128) as i64) % REPEAT == 0 {
            let messages: Vec<Vec<u8>> = lock(&SHOWN)
                .iter()
                .filter(|((who, _), _)| *who == uuid)
                .map(|((_, group), shown)| rules::encode(group, &shown.outlines))
                .collect();
            for message in messages {
                let _ = host.net_send_to_player(uuid, CHANNEL, &message);
            }
        }
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != CHANNEL {
            return;
        }
        if let Some((group, outlines)) = rules::decode(event.data) {
            lock(&CLIENT).get_or_insert_default().set(&group, outlines);
        }
    }

    fn world_primitives(&self, _: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        let drawn = match lock(&CLIENT).as_ref() {
            Some(outliner) if !outliner.is_empty() => outliner.draw(event.camera, event.partial),
            _ => return,
        };
        for (corners, argb) in drawn.quads {
            event.primitives.quad(corners, argb);
        }
        for tile in drawn.tiles {
            event.primitives.model(tile.texture.model().to_owned(), tile.origin, tile.transform, tile.argb);
        }
    }
}

/// What `group` shows from now on, for a client that works it out itself.
pub(super) fn show_here(group: &str, outlines: Vec<Outline>) {
    lock(&CLIENT).get_or_insert_default().set(group, outlines);
}

/// `Outliner.tickOutlines`.
pub(crate) fn client_tick(host: &dyn mod_api::ClientHost) {
    let mut client = lock(&CLIENT);
    let Some(outliner) = client.as_mut() else { return };
    if outliner.is_empty() || !util::in_world(host) {
        *client = None;
    } else if !host.is_paused() {
        outliner.tick();
    }
}
