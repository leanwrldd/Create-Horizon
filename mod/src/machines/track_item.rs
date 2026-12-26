//! The Train Track item (`TrackBlockItem`, `TrackPlacement`): the click that picks a curve's start and the click that
//! puts the curve down. With a track in hand, clicking a piece of track stores where the curve starts on the stack
//! (`TRACK_CONNECTING_FROM`, here the component `create:track_connecting_from`); clicking a second piece, or a block to
//! put one on, asks the merged rules (`rules::trains::placement::try_connect`) whether the curve is allowed and what it
//! sets down (`rules::trains::track_block::plan_tracks`), then places the straight runs, the two curve ends with their
//! `Connections`, takes the tracks it costs and queues the graph update (`track.rs`). A refusal is the key
//! `PlacementInfo.message` carries, shown in the action bar. Sneaking, or a click in the air while sneaking, clears the
//! selection.
//!
//! Known differences from Create, for the README:
//! - The selection is written to the held stack at the next inventory tick (a click handler can't change a stack);
//!   until then it is remembered by player. The selection shows as the enchantment glint (`isFoil`).
//! - The block in the off hand is laid under the track (`rules::trains::track_paver`), after the track rather than before it. It is
//!   paid for from the inventory and then the off hand, whose share is taken a tick later (a player's hook can't write the slot).
//!   A block item whose block has another name (none of vanilla's that paves) wouldn't be known.
//! - The max length is Create's default config, 32.
//!
//! What the client shows before the second click is `track_preview.rs`, which asks the same [`attempt`].

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use create_kinetics::rules::trains::placement::{ConnectingFrom, PlacementInput, try_connect};
use create_kinetics::rules::trains::track_block::{self as rules, COMPONENT, MATERIAL, TRACK, WorldAsk};
use create_kinetics::rules::trains::track_shape::TrackShape;
use create_kinetics::rules::trains::vec::Vec3;
use create_kinetics::Pos;
use create_kinetics::rules::trains::placement::PlacementInfo;
use create_kinetics::rules::trains::track_block::Plan;
use create_kinetics::rules::trains::track_paver::{self as paver, GIRDER, Kind, Pavement, Straight};
use create_kinetics::rules::trains::track_preview::{self as preview, Need, Stock};
use create_kinetics::rules::contraption::State;
use create_kinetics::rules::roller::is_slab_default;
use crate::compat::{
    ComponentTypesEvent, EquipmentSlot, Flow, Hooks, Host, InventoryTickEvent, ItemStack, LevelTickPostEvent,
    NativeInventoryKind, NativeServerPlayer, NetFromClientEvent, Tag, Text, UseItemEvent, UseItemOnEvent,
};

use super::track as world;
use crate::util;

struct TrackItem;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(TrackItem)
}

/// `AllConfigs.server().trains.maxTrackPlacementLength`.
const MAX_LENGTH: i32 = 32;
/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;
/// The inventory number of the off hand.
const OFF_HAND_SLOT: usize = 40;
/// Blocks owed from the off hand: who, what, how many, and the tries left.
static OWED: LazyLock<Mutex<Vec<(u128, String, usize, u8)>>> = LazyLock::new(Mutex::default);
/// The glint that shows a selection (`TrackBlockItem.isFoil`).
const GLINT: &str = "minecraft:enchantment_glint_override";

/// What each player's selection should be on the held stack: `Some(None)` clears it. Written by the next inventory tick
/// and read first by every click (the stack lags a tick behind).
static PENDING: LazyLock<Mutex<HashMap<u128, Option<ConnectingFrom>>>> = LazyLock::new(Mutex::default);
static PENDING_COUNT: AtomicUsize = AtomicUsize::new(0);
/// Whose next click wants the longest turn, and when they said so (`TRACK_EXTENDED_CURVE`): `None` until a tick or a click dates it.
static EXTEND: LazyLock<Mutex<HashMap<u128, Option<i64>>>> = LazyLock::new(Mutex::default);
/// What each player holding a selection was last told they have, and when.
static TOLD: LazyLock<Mutex<HashMap<u128, (Stock, i64)>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn set_pending(uuid: u128, value: Option<ConnectingFrom>) {
    let mut pending = lock(&PENDING);
    pending.insert(uuid, value);
    PENDING_COUNT.store(pending.len(), Ordering::Relaxed);
}

/// A placement spent the selection: the next inventory tick takes it off the stack.
pub(super) fn forget(uuid: u128) {
    set_pending(uuid, None);
}

// --- the component (`ConnectingFrom.CODEC`: pos, axis, normal, end) -------------------------------------------------

fn tag_of(from: &ConnectingFrom) -> Tag {
    let mut c = crate::compat::Compound::new();
    c.insert("pos".into(), Tag::IntArray(from.pos.to_vec()));
    c.insert("axis".into(), world::vec_tag(from.axis));
    c.insert("normal".into(), world::vec_tag(from.normal));
    c.insert("end".into(), world::vec_tag(from.end));
    Tag::Compound(c)
}

pub(super) fn from_tag(tag: &Tag) -> Option<ConnectingFrom> {
    let pos = match tag.get("pos") {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => return None,
    };
    Some(ConnectingFrom {
        pos,
        axis: world::vec_of(tag.get("axis")?)?,
        normal: world::vec_of(tag.get("normal")?)?,
        end: world::vec_of(tag.get("end")?)?,
    })
}

/// The selection a player has on the track in hand (`stack.get(TRACK_CONNECTING_FROM)`).
fn selection(uuid: u128, stack: &ItemStack) -> Option<ConnectingFrom> {
    if let Some(pending) = lock(&PENDING).get(&uuid) {
        return *pending;
    }
    stack.data()?.other(COMPONENT).and_then(from_tag)
}

// --- messages -------------------------------------------------------------------------------------------------------

fn say(host: &mut dyn Host, uuid: u128, key: &str) {
    let line = Text::translate_with_fallback(&rules::message_key(key), rules::message_text(key), vec![]);
    host.action_bar(uuid, line);
}

fn deny(host: &mut dyn Host, player: &NativeServerPlayer) {
    util::create_sound(host, "deny", player.position, 1.0, 1.0);
}

// --- clicks ---------------------------------------------------------------------------------------------------------

/// `TrackBlockItem.clearSelection`.
fn clear(host: &mut dyn Host, player: &NativeServerPlayer) {
    set_pending(player.uuid, None);
    say(host, player.uuid, "track.selection_cleared");
    host.play_sound("minecraft:entity.item_frame.remove_item", player.position, BLOCKS, 0.75, 1.0);
}

/// The first click: a track piece picked as the curve's start (`TrackBlockItem.useOn` without a selection). `None`
/// leaves the click to the game (an ordinary placement).
fn start(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos) -> Option<Flow> {
    let shape = world::shape_at(&*host, pos)?;
    if !util::first_click(&*host, player.uuid, pos) {
        return Some(Flow::Cancel);
    }
    if shape.is_junction() {
        say(host, player.uuid, "track.junction_start");
        return Some(Flow::Cancel);
    }
    // `TrackBlockItem.useOn`: a tilted block can't start a curve either.
    if world::is_tilted(&*host, pos) {
        say(host, player.uuid, "track.turn_start");
        return Some(Flow::Cancel);
    }
    let look = world::look_of(player.yaw, player.pitch);
    set_pending(player.uuid, Some(rules::select(pos, shape, look)));
    host.play_sound("minecraft:entity.item_frame.add_item", util::centre(pos), BLOCKS, 0.75, 1.0);
    Some(Flow::Cancel)
}

/// The items of one kind in the main inventory.
fn count_item(host: &dyn Host, uuid: u128, item: &str) -> usize {
    host.player_stacks(uuid)
        .unwrap_or_default()
        .iter()
        .flatten()
        .filter(|stack| &*stack.item == item)
        .map(|stack| stack.count as usize)
        .sum()
}

fn count_tracks(host: &dyn Host, uuid: u128) -> i32 {
    host.player_stacks(uuid)
        .unwrap_or_default()
        .iter()
        .flatten()
        .filter(|stack| &*stack.item == TRACK)
        .map(|stack| stack.count as i32)
        .sum()
}

/// The end a click aims at: the track piece, or the block a new one would go in with the shape it would get
/// (`TrackBlockItem.useOn`, `TrackPlacement.clientTick`). `None` where none fits.
pub(super) fn aimed_end(host: &dyn Host, clicked: Pos, face: [i32; 3], look: Vec3, yaw: f32) -> Option<(Pos, TrackShape)> {
    if let Some(shape) = world::shape_at(host, clicked) {
        return Some((clicked, shape));
    }
    let pos = if world::can_replace(host, clicked) { clicked } else { util::add(clicked, face) };
    world::can_replace(host, pos).then(|| (pos, world::placement_shape(host, pos, look, yaw)))
}

/// `TrackPlacement.tryConnect` up to what the player has: the connection, and what it would set down and take.
pub(super) struct Attempt {
    pub info: PlacementInfo,
    plan: Option<Plan>,
    pavement: Option<Pavement>,
}

impl Attempt {
    pub(super) fn need(&self) -> Need {
        Need {
            tracks: self.plan.as_ref().map_or(0, |p| p.required_tracks),
            pavement: self.pavement.as_ref().map_or(0, |p| p.required as i32),
        }
    }
}

pub(super) struct Ask<'a> {
    pub from: ConnectingFrom,
    pub end: (Pos, TrackShape),
    pub look: Vec3,
    /// The block in the off hand that goes under the track ([`paving`]).
    pub pave: Option<&'a str>,
    pub maximise: bool,
    /// For the preview: a refusal keeps its curve.
    pub client: bool,
}

/// The block item in the off hand, where it is one to pave with (`shouldPave`, `paveTracks`).
pub(super) fn paving(host: &dyn Host, off_hand: Option<&ItemStack>) -> Option<String> {
    let item = &*off_hand?.item;
    host.default_state(item)?;
    let entity = item.strip_prefix("create:").is_some_and(|name| crate::parts_gen::BLOCK_ENTITIES.contains(&name));
    paver::paves(item, entity).then(|| item.to_owned())
}

fn kind_of(host: &dyn Host, item: &str) -> Kind {
    let slab = host.default_state(item).is_some_and(|state| is_slab_default(host.block_state_property(state, "type")));
    Kind::of(item, slab, host.block_name_in_tag(item, "minecraft:walls").unwrap_or(false))
}

pub(super) fn attempt(host: &dyn Host, ask: &Ask) -> Attempt {
    let (from, (pos2, shape2)) = (ask.from, ask.end);
    let (axis2, normal2, end2) = rules::target_end(pos2, shape2, ask.look);
    let shape1 = world::shape_at(host, from.pos);
    let info = try_connect(&PlacementInput {
        from,
        original_has_be: shape1.is_some(),
        pos2,
        axis2,
        normal2,
        end2,
        target_tilted: world::is_tilted(host, pos2),
        curve_start1: &|axis: Vec3| rules::curve_start(from.pos, axis),
        curve_start2: &|axis: Vec3| rules::curve_start(pos2, axis),
        max_length: MAX_LENGTH,
        maximise_turn: ask.maximise,
        girder: ask.pave == Some(GIRDER),
        material: MATERIAL.to_owned(),
        client: ask.client,
    });
    let Some(shape1) = shape1.filter(|_| info.valid) else { return Attempt { info, plan: None, pavement: None } };
    let already_connected = info.curve.as_ref().is_some_and(|bc| {
        let (t1, t2) = (info.target_pos1, info.target_pos2);
        world::shape_at(host, t1).is_some()
            && world::shape_at(host, t2).is_some()
            && host.block_property(t1, "turn").as_deref() == Some("true")
            && host.block_property(t2, "turn").as_deref() == Some("true")
            && world::connections_at(host, t1).iter().any(|c| c.key() == t2 && bc.key() == t2)
    });
    let can_replace = |p: Pos| world::can_replace(host, p);
    let track_at = |p: Pos| world::shape_at(host, p);
    let plan = rules::plan_tracks(&info, shape1, shape2, &WorldAsk { can_replace: &can_replace, track_at: &track_at, already_connected });
    // `paveTracks`.
    let pavement = ask.pave.map(|item| {
        let curve_extra = i32::from(info.curve.is_some());
        let below = |p: Pos| [p[0], p[1] - 1, p[2]];
        let runs = [
            Straight { start: below(info.pos1), direction: info.axis1, extent: info.end1_extent + curve_extra },
            Straight { start: below(info.pos2), direction: info.axis2, extent: info.end2_extent + curve_extra },
        ];
        let free = |p: Pos| host.block(p) != item && world::can_replace(host, p);
        paver::pave(&runs, kind_of(host, item), info.curve.as_ref(), free)
    });
    Attempt { info, plan: Some(plan), pavement }
}

/// Whether the player's client said this click wants the longest turn.
fn take_extend(host: &dyn Host, uuid: u128) -> bool {
    let now = util::game_time(host);
    lock(&EXTEND).remove(&uuid).is_some_and(|at| at.is_none_or(|at| now - at <= preview::EXTEND_KEEPS))
}

/// Tells the client of a player who holds a selection what there is to build with, when it changes.
fn tell_stock(host: &mut dyn Host, player: &NativeServerPlayer) {
    let now = util::game_time(&*host);
    if now % 4 != 0 {
        return;
    }
    let creative = player.game_mode == util::CREATIVE;
    let off_hand = host.player_equipment(player.uuid, EquipmentSlot::OffHand);
    // Of the block it would pave with.
    let pavement = off_hand.map_or(0, |s| s.count as i32 + count_item(&*host, player.uuid, &s.item) as i32);
    let stock = if creative {
        Stock { creative, tracks: 0, pavement: 0 }
    } else {
        Stock { creative, tracks: count_tracks(&*host, player.uuid), pavement }
    };
    if lock(&TOLD).get(&player.uuid).is_some_and(|(told, at)| *told == stock && (0..40).contains(&(now - at))) {
        return;
    }
    if host.net_send_to_player(player.uuid, preview::CHANNEL_STOCK, &stock.encode()).is_ok() {
        lock(&TOLD).insert(player.uuid, (stock, now));
    }
}

/// The second click (`TrackBlockItem.useOn` with a selection): the curve, or the message why not.
fn connect(host: &mut dyn Host, player: &NativeServerPlayer, from: ConnectingFrom, clicked: Pos, face: [i32; 3]) -> Flow {
    if !util::first_click(&*host, player.uuid, clicked) {
        return Flow::Cancel;
    }
    let look: Vec3 = world::look_of(player.yaw, player.pitch);
    let maximise = take_extend(&*host, player.uuid);
    let Some(end) = aimed_end(&*host, clicked, face, look, player.yaw) else { return Flow::Cancel };
    let pave = paving(&*host, host.player_equipment(player.uuid, EquipmentSlot::OffHand).as_ref());
    let pave = pave.as_deref();
    let Attempt { info, plan, pavement } = attempt(&*host, &Ask { from, end, look, pave, maximise, client: false });
    let pos2 = end.0;
    let Some(plan) = plan else {
        if let Some(error) = info.error {
            say(host, player.uuid, error.key());
        }
        deny(host, player);
        return Flow::Cancel;
    };
    let creative = player.game_mode == util::CREATIVE;
    let mut off_hand_share = 0;
    if !creative {
        if count_tracks(&*host, player.uuid) < plan.required_tracks {
            say(host, player.uuid, "track.not_enough_tracks");
            deny(host, player);
            return Flow::Cancel;
        }
        if let Some((pavement, item)) = pavement.as_ref().zip(pave) {
            let in_inventory = count_item(&*host, player.uuid, item);
            let in_off_hand = host
                .player_equipment(player.uuid, EquipmentSlot::OffHand)
                .filter(|s| &*s.item == item)
                .map_or(0, |s| s.count as usize);
            let Some(share) = paver::off_hand_share(pavement.required, in_inventory, in_off_hand) else {
                say(host, player.uuid, "track.not_enough_pavement");
                deny(host, player);
                return Flow::Cancel;
            };
            off_hand_share = share;
            let from_inventory = pavement.required - share;
            if from_inventory > 0 {
                host.take_items(item, from_inventory as u32);
            }
        }
        if plan.required_tracks > 0 {
            host.take_items(TRACK, plan.required_tracks as u32);
        }
    }
    if let Some(item) = pave.filter(|_| off_hand_share > 0) {
        lock(&OWED).push((player.uuid, item.to_owned(), off_hand_share, 3));
    }

    // `placeTracks`: the blocks, then the curve in both ends' block entities.
    let dimension = host.dimension().to_owned();
    if let Some(track) = host.default_state(TRACK) {
        for block in &plan.blocks {
            let existing = world::shape_at(&*host, block.pos);
            if existing.is_none() {
                host.set_block(&dimension, block.pos, track, util::UPDATE_ALL);
            }
            if existing != Some(block.shape) && (existing.is_some() || block.shape != TrackShape::Zo) {
                host.set_block_property(block.pos, "shape", block.shape.serialized_name());
            }
        }
    }
    if let Some(bc) = &info.curve {
        world::add_connection(host, info.target_pos1, bc);
        world::add_connection(host, info.target_pos2, &bc.secondary());
        // `TrackPlacement.placeTracks`: both ends try to smooth.
        world::apply_tilt(host, info.target_pos1);
        world::apply_tilt(host, info.target_pos2);
    }
    // `TrackPaver`; a curve's girders are drawn from its `Girder` flag.
    if let Some((pavement, item)) = pavement.as_ref().zip(pave) {
        let floats = host.default_state(item).is_some_and(|state| host.block_state_property(state, "waterlogged").is_some());
        for spot in &pavement.spots {
            if !world::can_replace(&*host, spot.pos) {
                continue;
            }
            let mut state = State::new(item);
            for (key, value) in spot.put.properties() {
                state = state.with(key, value);
            }
            // `ProperWaterloggedBlock.withWater`.
            if floats && host.block(spot.pos) == "minecraft:water" && host.block_property(spot.pos, "level").as_deref() == Some("0") {
                state = state.with("waterlogged", "true");
            }
            super::schematic_world::place_state(host, spot.pos, &state);
        }
    }
    for block in &plan.blocks {
        world::queue_added(&dimension, block.pos);
    }
    set_pending(player.uuid, None);
    host.play_sound("minecraft:block.metal.place", util::centre(pos2), BLOCKS, 1.0, 1.2);
    Flow::Cancel
}

impl Hooks for TrackItem {
    /// The blocks the off hand owes a placement, written where the slot can be edited.
    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if lock(&OWED).is_empty() {
            return;
        }
        let owed = std::mem::take(&mut *lock(&OWED));
        for (uuid, item, count, tries) in owed {
            let Some(stack) = host.player_equipment(uuid, EquipmentSlot::OffHand).filter(|s| *s.item == *item) else {
                continue;
            };
            let left = (stack.count as usize).saturating_sub(count);
            let new = (left > 0).then(|| stack.clone().with_count(left as u32));
            let done = host.set_inventory_slot_typed(uuid, NativeInventoryKind::Player, OFF_HAND_SLOT, Some(&stack), new).is_ok();
            if !done && tries > 0 {
                lock(&OWED).push((uuid, item, count, tries - 1));
            }
        }
    }

    fn component_types(&self, event: &mut ComponentTypesEvent<'_>) {
        if !event.types.iter().any(|t| t == COMPONENT) {
            event.types.push(COMPONENT.to_owned());
        }
    }

    /// `TrackBlockItem.useOn`.
    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        if &*event.stack.item != TRACK {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else { return Flow::Continue };
        if player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        match selection(player.uuid, event.stack) {
            None => start(host, &player, event.pos).unwrap_or(Flow::Continue),
            Some(_) if player.sneaking => {
                if util::first_click(&*host, player.uuid, event.pos) {
                    clear(host, &player);
                }
                Flow::Cancel
            }
            Some(from) => connect(host, &player, from, event.pos, event.face),
        }
    }

    /// `TrackBlockItem.use`: sneaking with a selection clears it, in the air too.
    fn use_item(&self, host: &mut dyn Host, event: &mut UseItemEvent<'_>) -> Flow {
        if &*event.stack.item != TRACK {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else { return Flow::Continue };
        if player.sneaking && selection(player.uuid, event.stack).is_some() {
            clear(host, &player);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// `PlaceExtendedCurvePacket`: the click right behind it wants the longest turn.
    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel == preview::CHANNEL_EXTEND {
            lock(&EXTEND).insert(event.player, None);
        }
    }

    /// Writes the selection to the held stack: the component and the glint, or neither.
    fn inventory_tick(&self, host: &mut dyn Host, event: &mut InventoryTickEvent) {
        if !event.selected {
            return;
        }
        let Some(player) = host.acting_player() else { return };
        if let Some(at) = lock(&EXTEND).get_mut(&player.uuid) {
            at.get_or_insert(util::game_time(&*host));
        }
        if host.carried_stack(event.slot).is_some_and(|s| &*s.item == TRACK && s.data().is_some_and(|d| d.other(COMPONENT).is_some())) {
            tell_stock(host, &player);
        }
        if PENDING_COUNT.load(Ordering::Relaxed) == 0 {
            return;
        }
        let Some(value) = lock(&PENDING).get(&player.uuid).copied() else { return };
        let Some(mut stack) = host.carried_stack(event.slot).map(|s| s.clone()) else { return };
        if &*stack.item != TRACK {
            return;
        }
        match value {
            Some(from) => {
                let _ = host.set_component(&mut stack, COMPONENT, tag_of(&from));
                let _ = host.set_component(&mut stack, GLINT, Tag::Byte(1));
            }
            None => {
                let _ = host.remove_component(&mut stack, COMPONENT);
                let _ = host.remove_component(&mut stack, GLINT);
            }
        }
        if let Some(slot) = host.carried_stack(event.slot) {
            *slot = stack;
        }
        let mut pending = lock(&PENDING);
        pending.remove(&player.uuid);
        PENDING_COUNT.store(pending.len(), Ordering::Relaxed);
    }
}
