//! Super Glue (`SuperGlueItem`, `SuperGlueEntity`, `SuperGlueSelectionHandler`,
//! `SuperGlueSelectionHelper`, `SuperGlueSelectionPacket`, `SuperGlueRemovalPacket`): right-click a
//! block with the glue to pick one corner and another to glue the box between them (when the
//! blocks in it hold together), sneak-click to forget the first, left-click a glued block to take
//! the glue you look at off. A structure that gathers a block in a glued box takes the blocks the
//! box holds to it. The rules (the boxes, the click sequence, what a structure carries) are
//! `create_kinetics::rules::super_glue`; this reads the world, asks them and writes what they say.
//!
//! # How the glue is stored
//!
//! Horizon has no entity type a mod can give a bounding box, so a glue is not an entity. Each
//! level keeps its glue as one **level attachment** (`create:glue`, `Holder::Level`, saved with the
//! level, a list of boxes as `IntArray` of six): it survives a save and a reload and is per
//! dimension. The server reads it when a hand picks or takes glue, and a structure reads it as it
//! gathers (`refresh`, then `glued`, from a copy held in memory for the one search); a structure
//! carries the glue it takes in its own data (`Moving.glue`, Create's `Superglue`) and puts it back
//! where it lands. The glue itself isn't sent to clients: the player holding the glue is sent the outlines of what is near
//! (`outliner.rs`).
//!
//! Known differences from Create, for the README:
//! - A glue is a box of whole blocks saved in a level attachment, not an entity. Nothing else
//!   (pistons, other mods) can push or kill it; a vanilla piston moving a glued block leaves the
//!   glue where it was (Create's entity is discarded when it is moved).
//! - A glue to take off must be looked at with a block under the crosshair (a left click on a
//!   block, as Horizon hands it to a mod).
//! - A glue made by two clicks wears the glue in the main hand only (Create searches the whole inventory). The glue a
//!   placed block gets from the off hand is made at the end of the tick, once the block is there.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use create_kinetics::rules::chassis;
use create_kinetics::rules::contraption::{State, Transform};
use create_kinetics::rules::super_glue::{
    self as rules, Click, GlueBox, GlueSet, ITEM, OnPlace, closer_than, has_charge, search_group, use_charge,
};
use create_kinetics::rules::outliner::{Outline, Texture, slot_of};
use create_kinetics::{Dir, Pos};
use crate::compat::TextExt;
use crate::compat::{
    AttachmentCodec, AttachmentType, Compound, Flow, Hooks, Holder, Host, LeftClickBlockEvent,
    Adapter, EquipmentSlot, LevelTickPostEvent, NativeInventoryKind, NativeServerPlayer, ParticleOptions, ParticleType,
    PlayerTickEvent, RightClickBlockEvent, Tag, Text,
};

use super::contraption::HostWorld;
use super::fx::{self, Shown};
use super::outliner::{self, hint, show};
use crate::util;

struct Glue;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Glue)
}

/// The level's glue (`create:glue`), saved with the level.
static GLUE: AttachmentType<Compound> = AttachmentType {
    namespace: "create",
    name: "glue",
    default: Compound::new,
    codec: Some(AttachmentCodec {
        encode: |data| Ok(data.clone()),
        decode: |data| Ok(data.clone()),
    }),
    copy_on_death: false,
    sync: false,
};

/// The saved list of boxes in the attachment: `IntArray` of `min` and `max`.
const BOXES: &str = "Boxes";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

// --- the stored glue ---------------------------------------------------------------------------------

fn boxes_to_nbt(set: &GlueSet) -> Compound {
    let list = set
        .boxes
        .iter()
        .map(|b| Tag::IntArray(b.min.iter().chain(b.max.iter()).copied().collect()))
        .collect();
    let mut nbt = Compound::new();
    nbt.insert(BOXES.into(), Tag::List(list));
    nbt
}

fn boxes_from_nbt(nbt: &Compound) -> GlueSet {
    let Some(Tag::List(list)) = util::get(nbt, BOXES) else {
        return GlueSet::default();
    };
    GlueSet::new(
        list.iter()
            .filter_map(|tag| match tag {
                Tag::IntArray(v) if v.len() == 6 => Some(GlueBox {
                    min: [v[0], v[1], v[2]],
                    max: [v[3], v[4], v[5]],
                }),
                _ => None,
            })
            .collect(),
    )
}

/// The copy of each dimension's glue a structure's search reads (`refresh`).
static SNAPSHOT: LazyLock<Mutex<HashMap<String, Arc<GlueSet>>>> = LazyLock::new(Mutex::default);

/// The level's glue, read from its attachment.
pub fn load(host: &mut dyn Host) -> GlueSet {
    if host.window() {
        return GlueSet::default();
    }
    match GLUE.get_existing(host.new_server(), Holder::Level) {
        Ok(Some(nbt)) => boxes_from_nbt(&nbt),
        _ => GlueSet::default(),
    }
}

fn store(host: &mut dyn Host, set: &GlueSet) {
    if host.window() {
        return;
    }
    let _ = GLUE.set(host.new_server(), Holder::Level, boxes_to_nbt(set));
    lock(&SNAPSHOT).insert(host.dimension().to_owned(), Arc::new(set.clone()));
}

/// Reads the level's glue for the search that follows (`Contraption.searchMovedStructure` asks
/// `SuperGlueEntity.isGlued`): call before a `HostWorld` is made for an assembly.
pub fn refresh(host: &mut dyn Host) {
    let set = load(host);
    lock(&SNAPSHOT).insert(host.dimension().to_owned(), Arc::new(set));
}

/// `SuperGlueEntity.isGlued` from the copy `refresh` made; nothing for a dimension never read.
pub(crate) fn glued(host: &dyn Host, pos: Pos, face: Dir) -> bool {
    lock(&SNAPSHOT)
        .get(host.dimension())
        .is_some_and(|set| set.glued(pos, face))
}

/// What a structure takes with it (`Contraption.removeBlocksFromWorld`): the glue that holds its
/// blocks `found` to a neighbour leaves the level, shrunk to the blocks of the structure
/// (`structure`, all of them) and given relative to `origin`. Returns those boxes.
pub fn capture(host: &mut dyn Host, found: &[Pos], structure: &[Pos], origin: Pos) -> Vec<GlueBox> {
    let mut set = load(host);
    let found: HashSet<Pos> = found.iter().copied().collect();
    let taken = rules::captured(&set, &found);
    if taken.is_empty() {
        return Vec::new();
    }
    let boxes: Vec<GlueBox> = taken.iter().map(|i| set.boxes[*i]).collect();
    for glue in &boxes {
        set.remove(glue);
    }
    store(host, &set);
    boxes
        .iter()
        .filter_map(|b| rules::minimised(b, structure))
        .map(|b| b.relative_to(origin))
        .collect()
}

/// One more glue in the level (a schematic's); false when it was there already.
pub fn put(host: &mut dyn Host, glue: GlueBox) -> bool {
    let mut set = load(host);
    let new = set.add(glue);
    if new {
        store(host, &set);
    }
    new
}

/// Puts a structure's glue back where it lands (`Contraption.addBlocksToWorld`): `glue` is
/// relative to the anchor, `transform` takes the structure's positions to the world.
pub fn restore(host: &mut dyn Host, glue: &[GlueBox], transform: &Transform) {
    if glue.is_empty() {
        return;
    }
    let mut set = load(host);
    for b in glue {
        set.add(b.transformed(transform));
    }
    store(host, &set);
}

// --- who has picked what -----------------------------------------------------------------------------

/// The first corner each player has picked (`firstPos`), with the dimension.
static FIRST: LazyLock<Mutex<HashMap<u128, (String, Pos)>>> = LazyLock::new(Mutex::default);
/// Players owed a charge, with the slot of their glue: charged at the level's tick, where the
/// inventory can be edited (a player's own hook can't).
static CHARGES: LazyLock<Mutex<Vec<(u128, usize)>>> = LazyLock::new(Mutex::default);

/// `SuperGlueSelectionHandler`'s colours.
const PASSIVE: u32 = 0x4D_9162;
const HIGHLIGHT: u32 = 0x68_C586;
const FAIL: u32 = 0xC5_B548;
/// The blocks just glued.
const GLUED: u32 = 0xB5_F2C6;
/// `clusterCooldown`: how long they are shown.
const GLUED_TICKS: i64 = 40;
/// The glues shown round a player: the nearest.
const MOST_SHOWN: usize = 128;
/// How far a player reaches.
const REACH: &str = "minecraft:block_interaction_range";
/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;

/// What a player with a first corner looks at: the two corners, and the blocks that hold together between them.
#[derive(Clone)]
struct Hover {
    first: Pos,
    at: Pos,
    group: Option<HashSet<Pos>>,
}

static HOVERS: LazyLock<Mutex<HashMap<u128, Hover>>> = LazyLock::new(Mutex::default);

/// `CreateLang.translate("super_glue." + key)`.
fn say(host: &mut dyn Host, uuid: u128, key: &str, colour: u32) {
    host.action_bar(uuid, Text::translate_with_fallback(&format!("create.super_glue.{key}"), english(key), vec![]).with_color(colour));
}

fn english(key: &str) -> &'static str {
    match key {
        "first_pos" => "First corner picked",
        "abort" => "Corner forgotten",
        "too_far" => "That is too far for one glue",
        "cannot_reach" => "These blocks don't hold together",
        "not_enough" => "There isn't enough glue left",
        "click_to_confirm" => "Click again to glue",
        "click_to_discard" => "Click to forget the corner",
        _ => "Gluing...",
    }
}

fn holds_glue(host: &dyn Host, uuid: u128) -> Option<u32> {
    host.held_stack(uuid)
        .filter(|stack| &*stack.item == ITEM)
        .map(|stack| stack.damage)
}

fn eye_and_look(player: &NativeServerPlayer) -> ([f64; 3], [f64; 3]) {
    let height = if player.sneaking { 1.27 } else { 1.62 };
    let (yaw, pitch) = (f64::from(player.yaw).to_radians(), f64::from(player.pitch).to_radians());
    (
        [player.position[0], player.position[1] + height, player.position[2]],
        [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()],
    )
}

/// A chassis side that takes the slime: the click is the chassis' (`SuperGlueItem
/// .glueItemAlwaysPlacesWhenUsed`).
fn chassis_takes_it(host: &dyn Host, pos: Pos, face: Dir) -> bool {
    let Some(level) = host.level(host.dimension()) else { return false };
    let Some(text) = crate::compat::state_text(host, level, pos) else { return false };
    let state = State::parse(&text);
    chassis::is_chassis(&state.name)
        && chassis::glueable_side(state.is(chassis::RADIAL), chassis::axis_of(&state), face).is_some()
}

// --- the glue in the off hand --------------------------------------------------------------------------

/// A glue a placed block gets once it is there.
struct Owed {
    dimension: String,
    player: u128,
    creative: bool,
    placed: Pos,
    met: Pos,
    side: Dir,
    glue: GlueBox,
}

static OWED: LazyLock<Mutex<Vec<Owed>>> = LazyLock::new(Mutex::default);
/// A placement helper is setting a block (`IPlacementHelper.ID`): the glue keeps out of it.
static HELPED: AtomicBool = AtomicBool::new(false);

/// Runs `place`, which sets a block for a placement helper.
pub(super) fn helped<T>(place: impl FnOnce() -> T) -> T {
    HELPED.store(true, Ordering::Relaxed);
    let done = place();
    HELPED.store(false, Ordering::Relaxed);
    done
}

/// `SuperGlueHandler.glueListensForBlockPlacement`, before the block is written.
pub(crate) fn placed(host: &mut dyn mod_api::ServerHost, event: &mod_api::EntityPlaceEvent) -> mod_api::Flow {
    let Some(placer) = event.placer else { return mod_api::Flow::Continue };
    let at = [event.pos.x, event.pos.y, event.pos.z];
    let living = host.living(placer);
    let player = living.and_then(|living| living.player(&*host)).map(|player| player.uuid());
    let reach = living.and_then(|living| living.attribute_value(&*host, REACH));
    let host = &mut Adapter::Server(host);
    let set = load(host);
    if !set.boxes.is_empty() {
        let sides = HostWorld::new(&*host).map(|world| rules::held_sides(&world, &set, at)).unwrap_or_default();
        for side in sides {
            fx::show(host, Shown::Glue(side), at);
        }
    }
    let (Some(player), Some(reach)) = (player, reach) else { return mod_api::Flow::Continue };
    if HELPED.load(Ordering::Relaxed) || host.player_equipment(player, EquipmentSlot::OffHand).is_none_or(|stack| &*stack.item != ITEM) {
        return mod_api::Flow::Continue;
    }
    if host.held_stack(player).is_some_and(|stack| &*stack.item == util::WRENCH) {
        return mod_api::Flow::Continue;
    }
    let Some(seen) = host.server_players().into_iter().find(|one| one.uuid == player) else { return mod_api::Flow::Continue };
    let Some((met, side)) = looked_past(&*host, &seen, at, reach) else { return mod_api::Flow::Continue };
    refresh(host);
    let outcome = HostWorld::new(&*host).map_or(OnPlace::Nothing, |world| rules::on_place(&world, &set, at, met, side));
    match outcome {
        OnPlace::Nothing => mod_api::Flow::Continue,
        OnPlace::Deny => mod_api::Flow::Cancel,
        OnPlace::Glue(glue) => {
            let dimension = host.dimension().to_owned();
            let creative = seen.game_mode == util::CREATIVE;
            lock(&OWED).push(Owed { dimension, player, creative, placed: at, met, side, glue });
            mod_api::Flow::Continue
        }
    }
}

/// The block the player looks at and its side, as if nothing stood at `placed` (a plant the new block replaces).
fn looked_past(host: &dyn Host, player: &NativeServerPlayer, placed: Pos, reach: f64) -> Option<(Pos, Dir)> {
    let (eye, look) = eye_and_look(player);
    // Past the plant a look starts just inside the next block, where the game can't tell the side (and moves the
    // start on by a thousandth of the reach).
    let (mut from, mut entered) = (eye, None);
    for _ in 0..2 {
        let left = reach - (0..3).map(|i| (from[i] - eye[i]).powi(2)).sum::<f64>().sqrt();
        if left <= 0.0 {
            return None;
        }
        let hit = host.pick_block(from, look, left, false)?;
        let at = [hit.block_x, hit.block_y, hit.block_z];
        if at != placed {
            let inside = [hit.x, hit.y, hit.z].iter().zip(from).all(|(a, b)| (a - b).abs() < 1e-2);
            return Some((at, entered.filter(|_| inside).or_else(|| Dir::from_normal(hit.face?))?));
        }
        let (next, side) = rules::beyond(placed, eye, look)?;
        (from, entered) = (next, Some(side));
    }
    None
}

/// The glue the blocks placed in this level are owed.
fn settle(host: &mut dyn Host) {
    let mine: Vec<Owed> = {
        let mut owed = lock(&OWED);
        if owed.is_empty() {
            return;
        }
        owed.extract_if(.., |one| one.dimension == host.dimension()).collect()
    };
    for one in mine {
        // The placement came to nothing after all.
        if host.block(one.placed) == "minecraft:air" || !put(host, one.glue) {
            continue;
        }
        fx::show(host, Shown::Glue(one.side), one.met);
        if one.creative {
            continue;
        }
        let server = host.new_server();
        if let Some(living) = server.player(one.player).and_then(|player| server.living(player.entity())) {
            living.hurt_and_break(server, EquipmentSlot::OffHand, 1);
        }
    }
}

/// `SuperGlueEntity.spawnParticles`.
fn slime(host: &mut dyn Host, glue: &GlueBox) {
    for at in glue.outline_points(0.5) {
        host.send_particles(&ParticleOptions::simple(ParticleType::ItemSlime), None, at, [0.0; 3], 0.0, 1);
    }
}

/// The outlines of the glue round a player.
fn glue_near(host: &mut dyn Host, player: &NativeServerPlayer) -> Vec<Outline> {
    let set = load(host);
    let (eye, look) = eye_and_look(player);
    let picked = set.picked(eye, look, rules::removal_range(player.game_mode == util::CREATIVE));
    let mut near = set.near(player.position, [32.0, 16.0, 32.0]);
    let away = |g: &GlueBox| (0..3).map(|i| (f64::from(g.min[i] + g.max[i]) / 2.0 - player.position[i]).powi(2)).sum::<f64>();
    near.sort_by(|a, b| away(a).total_cmp(&away(b)));
    near.truncate(MOST_SHOWN);
    near.iter()
        .map(|glue| {
            let (low, high) = glue.corners();
            let id = slot_of(glue.min) ^ slot_of(glue.max).rotate_left(17);
            if Some(*glue) == picked {
                Outline::around(id, low, high, HIGHLIGHT, 1.0 / 16.0).textured(Some(Texture::Glue))
            } else {
                Outline::around(id, low, high, PASSIVE, 1.0 / 64.0)
            }
        })
        .collect()
}

/// The outlines from the first corner to the block looked at, and the line that says what a click would do.
fn gluing(host: &mut dyn Host, player: &NativeServerPlayer, first: Pos, damage: u32) -> Vec<Outline> {
    let uuid = player.uuid;
    let Some(at) = outliner::looked_at(&*host, player).map(|look| look.pos) else {
        lock(&HOVERS).remove(&uuid);
        return Vec::new();
    };
    if !closer_than(first, at, rules::MAX_DISTANCE - 1.0) {
        hint(host, uuid, "create.super_glue.too_far", english("too_far"), FAIL);
        return Vec::new();
    }
    let known = lock(&HOVERS).get(&uuid).filter(|hover| (hover.first, hover.at) == (first, at)).cloned();
    let hover = match known {
        Some(hover) => hover,
        None => {
            refresh(host);
            let set = load(host);
            let group = HostWorld::new(&*host).and_then(|world| search_group(&world, &set, first, at, true));
            let hover = Hover { first, at, group };
            lock(&HOVERS).insert(uuid, hover.clone());
            hover
        }
    };
    let Some(group) = hover.group else { return Vec::new() };
    let can_afford = player.game_mode == util::CREATIVE || has_charge(damage);
    let (key, good) = rules::hover_line(group.contains(&at), can_afford, player.sneaking);
    let colour = if good { HIGHLIGHT } else { FAIL };
    let line = match key {
        "cannot_reach" => "create.super_glue.cannot_reach",
        "not_enough" => "create.super_glue.not_enough",
        "click_to_discard" => "create.super_glue.click_to_discard",
        _ => "create.super_glue.click_to_confirm",
    };
    hint(host, uuid, line, english(key), colour);
    let (low, high) = GlueBox::span(first, at).corners();
    vec![
        Outline::around(0, low, high, colour, 1.0 / 16.0).textured(Some(Texture::Glue)),
        Outline::cluster(1, group, PASSIVE, 1.0 / 64.0),
    ]
}

impl Hooks for Glue {
    /// Two clicks make a glue (`SuperGlueSelectionHandler.onMouseInput`).
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let Some(damage) = holds_glue(&*host, player.uuid) else {
            return Flow::Continue;
        };
        if player.game_mode == util::SPECTATOR || player.game_mode == 2 {
            return Flow::Continue;
        }
        let pos = event.pos;
        if let Some(face) = Dir::from_normal(event.face)
            && chassis_takes_it(&*host, pos, face)
        {
            return Flow::Continue;
        }
        // Heard once for each hand, and again every four ticks while the button is held: the repeat of the click that
        // glued would pick its block as a new first corner. One press on a block is one click.
        if util::held_click(&*host, player.uuid, pos) {
            return Flow::Cancel;
        }
        util::click_taken(&*host, player.uuid, pos);
        let dimension = host.dimension().to_owned();
        let first = lock(&FIRST)
            .get(&player.uuid)
            .filter(|(dim, _)| *dim == dimension)
            .map(|(_, pos)| *pos);
        refresh(host);
        let set = load(host);
        let creative = player.game_mode == util::CREATIVE;
        let (outcome, group) = {
            let Some(world) = HostWorld::new(&*host) else {
                return Flow::Cancel;
            };
            let group = |a: Pos, b: Pos| search_group(&world, &set, a, b, false);
            let outcome = rules::click(first, pos, player.sneaking, &group, creative || has_charge(damage));
            let glued = first.filter(|_| matches!(outcome, Click::Glue(_)));
            (outcome, glued.and_then(|first| search_group(&world, &set, first, pos, true)))
        };
        match outcome {
            Click::Ignore => {}
            Click::FirstCorner(corner) => {
                lock(&FIRST).insert(player.uuid, (dimension, corner));
                say(host, player.uuid, "first_pos", 0xFF_FFFF);
                if let Some(side) = Dir::from_normal(event.face) {
                    fx::show_to(host, player.uuid, Shown::Glue(side), corner);
                }
                let at = util::centre(corner);
                util::create_sound(host, "slime_added", at, 0.5, 0.85);
                host.play_sound("minecraft:entity.item_frame.add_item", at, BLOCKS, 0.75, 1.0);
            }
            Click::Discard => {
                lock(&FIRST).remove(&player.uuid);
                say(host, player.uuid, "abort", 0xFF_FFFF);
            }
            Click::TooFar => say(host, player.uuid, "too_far", FAIL),
            Click::CannotReach => say(host, player.uuid, "cannot_reach", FAIL),
            Click::NotEnough => say(host, player.uuid, "not_enough", FAIL),
            Click::Glue(glue) => {
                let mut set = set;
                set.add(glue);
                store(host, &set);
                slime(host, &glue);
                lock(&FIRST).remove(&player.uuid);
                if !creative {
                    lock(&CHARGES).push((player.uuid, usize::from(player.selected_slot)));
                }
                let at = util::centre(pos);
                util::create_sound(host, "slime_added", at, 0.5, 0.95);
                host.play_sound("minecraft:entity.item_frame.add_item", at, BLOCKS, 0.75, 1.0);
                if let Some(group) = group {
                    let glued = Outline::cluster(0, group, GLUED, 1.0 / 24.0).textured(Some(Texture::Glue));
                    outliner::flash(host, player.uuid, "glued", vec![glued], GLUED_TICKS);
                }
                say(host, player.uuid, "success", 0xFF_FFFF);
                super::advancements::award_player(host, player.uuid, create_kinetics::rules::advancements::SUPER_GLUE);
            }
        }
        Flow::Cancel
    }

    /// A left click with the glue takes off the glue looked at (`SuperGlueRemovalPacket`), and
    /// never breaks the block (`SuperGlueItem.canAttackBlock`).
    fn left_click_block(&self, host: &mut dyn Host, event: &mut LeftClickBlockEvent) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if holds_glue(&*host, player.uuid).is_none() || player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        if !util::first_click(&*host, player.uuid, event.pos) {
            return Flow::Cancel;
        }
        let (eye, look) = eye_and_look(&player);
        let range = rules::removal_range(player.game_mode == util::CREATIVE);
        let mut set = load(host);
        if let Some(glue) = set.picked(eye, look, range) {
            set.remove(&glue);
            store(host, &set);
            let at = [0, 1, 2].map(|i| f64::from(glue.min[i] + glue.max[i]) / 2.0 + 0.5);
            util::create_sound(host, "slime_added", at, 0.5, 0.5);
            slime(host, &glue);
        }
        Flow::Cancel
    }

    /// `SuperGlueSelectionHandler.tick`: the glue near a player holding it, the one looked at brighter; with a first corner
    /// picked, the box to the block looked at and the blocks in it that hold together.
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let Some(player) = host.acting_player() else {
            return;
        };
        let uuid = player.uuid;
        let Some(damage) = holds_glue(&*host, uuid) else {
            lock(&FIRST).remove(&uuid);
            lock(&HOVERS).remove(&uuid);
            show(host, uuid, "glue", Vec::new());
            show(host, uuid, "gluing", Vec::new());
            return;
        };
        let first = lock(&FIRST).get(&uuid).filter(|(dimension, _)| dimension == host.dimension()).map(|(_, pos)| *pos);
        let Some(first) = first else {
            lock(&HOVERS).remove(&uuid);
            let near = glue_near(host, &player);
            show(host, uuid, "glue", near);
            show(host, uuid, "gluing", Vec::new());
            return;
        };
        show(host, uuid, "glue", Vec::new());
        let gluing = gluing(host, &player, first, damage);
        show(host, uuid, "gluing", gluing);
    }

    /// The charges owed (`hurtAndBreak`), where the inventory can be edited.
    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        settle(host);
        let owed: Vec<(u128, usize)> = std::mem::take(&mut *lock(&CHARGES));
        for (uuid, slot) in owed {
            let Some(stack) = host.held_stack(uuid).filter(|s| &*s.item == ITEM) else {
                continue;
            };
            let new = use_charge(stack.damage).map(|damage| {
                let mut worn = stack.clone();
                worn.damage = damage;
                worn
            });
            let done = host
                .set_inventory_slot_typed(uuid, NativeInventoryKind::Player, slot, Some(&stack), new)
                .is_ok();
            if !done {
                // The slot changed under us: try the next tick.
                lock(&CHARGES).push((uuid, slot));
            }
        }
    }
}
