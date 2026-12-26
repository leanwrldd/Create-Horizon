//! The Creative Worldshaper (`WorldshaperItem`, `ZapperItem`, `ZapperInteractionHandler`, `WorldshaperRenderHandler`): a creative
//! tool that fills, places, replaces, clears, overlays or flattens a shape of blocks where you look. The shapes, tools and
//! patterns are `create_kinetics::rules::worldshaper`; its screen is `worldshaper_screen.rs`.
//!
//! - right-click: shape the blocks where you look (up to 128 blocks away), from either hand;
//! - left-click a block: use that block, as it stands there;
//! - sneak + right-click: the screen.
//!
//! The client works out for itself what the brush covers and outlines it.
//!
//! The settings are saved in the item as components under Create's names, a block state as text and the brush's numbers as a
//! list. They're changed on the next tick (a player's own hook can't change the stack).
//!
//! Known difference from Create, for the README: with one in each hand the main one shoots; Create's take turns.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::contraption::State;
use create_kinetics::rules::outliner::{Hull, Outline, Texture};
use create_kinetics::rules::worldshaper::{self as rules, Brush, Edit, Ground, Pattern, Placement, Pos, Settings, Terrain, Tool};
use create_kinetics::rules::{block_data, held_item, schematic_printer, symmetry_wand};
use create_kinetics::Dir;
use mod_api::HostBlockStates;

use crate::compat::adapter::Adapter;
use crate::compat::{
    self, ComponentTypesEvent, Compound, EquipmentSlot, Flow, Hooks, Host, ItemStack, LeftClickBlockEvent, LevelRef, LevelTickPostEvent,
    NativeInventoryKind, NativeServerPlayer, Tag, Text, TextExt, UseItemEvent, UseItemOnEvent,
};

use super::{held_tools, outliner, schematic_files, schematic_world};
use crate::util;

pub const ID: &str = "create:handheld_worldshaper";

const PATTERN: &str = "create:placement_pattern";
const BRUSH: &str = "create:shaper_brush";
const PARAMS: &str = "create:shaper_brush_params";
const TOOL: &str = "create:shaper_tool";
const PLACEMENT: &str = "create:shaper_placement_options";
const BLOCK: &str = "create:shaper_block_used";
const DATA: &str = "create:shaper_block_data";
/// What versions before the screen kept the size in: one that has it still loads, and asks for its shape again.
const OLD_SIZE: &str = "create:shaper_size";
/// `WorldshaperItem.getZappingRange`.
const RANGE: f64 = 128.0;
const OFF_HAND: usize = 40;

struct Worldshaper;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Worldshaper)
}

fn lock<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn string(stack: &ItemStack, id: &str) -> Option<String> {
    match stack.data()?.other(id)? {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// The state it works with (`SHAPER_BLOCK_USED`).
fn state_used(stack: &ItemStack) -> Option<State> {
    string(stack, BLOCK).map(|text| State::parse(&text))
}

/// The block it works with, for its icon and its tooltip.
pub(super) fn block_used(stack: &ItemStack) -> Option<String> {
    state_used(stack).map(|state| state.name)
}

/// What its screen set; None before the first time.
fn settings_of(stack: &ItemStack) -> Option<Settings> {
    let params = match stack.data()?.other(PARAMS)? {
        Tag::List(list) => list.iter().filter_map(|tag| if let Tag::Int(n) = tag { Some(*n) } else { None }).collect::<Vec<_>>(),
        Tag::IntArray(list) => list.to_vec(),
        _ => return None,
    };
    Some(Settings {
        pattern: string(stack, PATTERN).and_then(|name| Pattern::from_name(&name)).unwrap_or(Settings::NEW.pattern),
        brush: string(stack, BRUSH).and_then(|name| Brush::from_name(&name)).unwrap_or(Settings::NEW.brush),
        params: params.try_into().ok()?,
        tool: string(stack, TOOL).and_then(|name| Tool::from_name(&name)).unwrap_or(Settings::NEW.tool),
        placement: string(stack, PLACEMENT).and_then(|name| Placement::from_name(&name)).unwrap_or(Settings::NEW.placement),
    })
}

/// A change to the Worldshaper in a player's hand, waiting for the next tick.
enum Change {
    Block(State, Option<Compound>),
    Settings(Settings),
}

static CHANGES: Mutex<Vec<(u128, bool, Change)>> = Mutex::new(Vec::new());

/// `ConfigureWorldshaperPacket.handle`: what the screen chose for the Worldshaper in that hand.
pub(super) fn configure(uuid: u128, off: bool, settings: Settings) {
    let mut changes = lock(&CHANGES);
    if changes.len() < 64 {
        changes.push((uuid, off, Change::Settings(settings)));
    }
}

fn in_hand(host: &dyn Host, uuid: u128, off: bool) -> Option<ItemStack> {
    let stack = if off { host.player_equipment(uuid, EquipmentSlot::OffHand) } else { host.held_stack(uuid) };
    stack.filter(|stack| &*stack.item == ID)
}

fn apply(host: &mut dyn Host, uuid: u128, off: bool, change: Change) {
    let Some(held) = in_hand(&*host, uuid, off) else { return };
    let mut edited = held.clone();
    let written: Vec<(&str, Tag)> = match change {
        Change::Block(state, data) => {
            vec![(BLOCK, Tag::String(state.text().as_str().into())), (DATA, Tag::Compound(data.unwrap_or_default()))]
        }
        Change::Settings(set) => vec![
            (PATTERN, Tag::String(set.pattern.name().into())),
            (BRUSH, Tag::String(set.brush.name().into())),
            (PARAMS, Tag::List(set.params.iter().map(|n| Tag::Int(*n)).collect())),
            (TOOL, Tag::String(set.tool.name().into())),
            (PLACEMENT, Tag::String(set.placement.name().into())),
        ],
    };
    for (id, tag) in written {
        let _ = host.set_component(&mut edited, id, tag);
    }
    let selected = host.new_host().player(uuid).and_then(|player| player.selected_slot(host.new_host()));
    let Some(slot) = (if off { Some(OFF_HAND) } else { selected }) else { return };
    let _ = host.set_inventory_slot_typed(uuid, NativeInventoryKind::Player, slot, Some(&held), Some(edited));
}

// --- the world, as a brush asks of it ----------------------------------------------------------------------

struct World<'a> {
    host: &'a dyn mod_api::Host,
    level: LevelRef,
    air: mod_api::BlockState,
}

impl<'a> World<'a> {
    fn new(host: &'a dyn Host) -> Option<Self> {
        let level = host.level(host.dimension())?;
        let host = host.new_host();
        Some(Self { host, level, air: host.block_state_id("minecraft:air")? })
    }

    fn state(&self, pos: Pos) -> mod_api::BlockState {
        self.level.block_state(self.host, pos).unwrap_or(self.air)
    }

    fn text(&self, state: mod_api::BlockState) -> State {
        State::parse(&self.host.block_state_string(state).unwrap_or_default())
    }

    /// The positions a click at `target` covers (`Brush.addToGlobalPositions`).
    fn covered(&self, set: &Settings, target: Pos, face: Dir) -> Vec<Pos> {
        if set.brush.follows() {
            return rules::dynamic_positions(self, set.brush == Brush::Surface, set.params, target, face, set.tool);
        }
        let at = util::add(target, rules::offset(set.brush, set.params, face, set.placement));
        rules::shape(set.brush, set.params).into_iter().map(|p| util::add(at, p)).collect()
    }
}

impl Terrain for World<'_> {
    fn replaceable(&self, pos: Pos) -> bool {
        Ground::replaceable(self, &self.state(pos))
    }

    fn unbreakable(&self, pos: Pos) -> bool {
        self.host.block_states().destroy_speed(self.state(pos)) == Some(-1.0)
    }

    fn same_block(&self, a: Pos, b: Pos) -> bool {
        self.state(a).block() == self.state(b).block()
    }

    fn solid_side(&self, pos: Pos, side: Dir) -> bool {
        let face = match side {
            Dir::Down => mod_api::BlockFace::Down,
            Dir::Up => mod_api::BlockFace::Up,
            Dir::North => mod_api::BlockFace::North,
            Dir::South => mod_api::BlockFace::South,
            Dir::West => mod_api::BlockFace::West,
            Dir::East => mod_api::BlockFace::East,
        };
        self.level.block_face_sturdy(self.host, pos, face, mod_api::SupportType::Full).unwrap_or(false)
    }
}

impl Ground<mod_api::BlockState> for World<'_> {
    fn get(&self, pos: Pos) -> mod_api::BlockState {
        self.state(pos)
    }

    fn replaceable(&self, state: &mod_api::BlockState) -> bool {
        self.host.block_states().replaceable(*state).unwrap_or(false)
    }

    fn liquid(&self, state: &mod_api::BlockState) -> bool {
        LIQUIDS.contains(&self.text(*state).name.as_str())
    }

    fn drained(&self, state: &mod_api::BlockState) -> mod_api::BlockState {
        let text = self.text(*state);
        if LIQUIDS.contains(&text.name.as_str()) {
            return *state;
        }
        let wet = text.get("waterlogged") == Some("true") || ALWAYS_WET.contains(&text.name.as_str());
        if wet { self.host.block_state_id("minecraft:water").unwrap_or(self.air) } else { self.air }
    }
}

const LIQUIDS: [&str; 4] = ["minecraft:water", "minecraft:lava", "create:honey", "create:chocolate"];
/// Blocks that are full of water without saying so in their state.
const ALWAYS_WET: [&str; 5] =
    ["minecraft:seagrass", "minecraft:tall_seagrass", "minecraft:kelp", "minecraft:kelp_plant", "minecraft:bubble_column"];

// --- using it ----------------------------------------------------------------------------------------------

/// `validateUsage`: what stops it from being used, a key of Create's language file and what it says without the file.
fn missing(set: Option<&Settings>, block: bool) -> Option<(&'static str, &'static str)> {
    match set {
        None => Some(("create.terrainzapper.shiftRightClickToSet", "Sneak and right-click to choose a shape")),
        Some(set) if set.tool.requires_block() && !block => {
            Some(("create.terrainzapper.leftClickToSet", "Left-click a block to choose what to build with"))
        }
        Some(_) => None,
    }
}

/// `ZapperItem.use` and `WorldshaperItem.activate`.
fn activate(host: &mut dyn Host, player: &NativeServerPlayer, stack: &ItemStack, off: bool) {
    let set = settings_of(stack);
    let used = state_used(stack);
    if let Some((key, english)) = missing(set.as_ref(), used.is_some()) {
        util::create_sound(host, "deny", player.position, 1.0, 1.0);
        host.action_bar(player.uuid, Text::translate_with_fallback(key, english, vec![]).with_color(0xFF_5555));
        return;
    }
    let Some(set) = set else { return };
    let [x, y, z] = player.position;
    let eye = [x, y + f64::from(player.eye_height), z];
    let look = create_kinetics::rules::redstone_link::view_vector(player.yaw, player.pitch);
    let Some(hit) = host.pick_block(eye, look, RANGE, false) else { return };
    let (target, Some(face)) = ([hit.block_x, hit.block_y, hit.block_z], hit.face.and_then(Dir::from_normal)) else { return };
    // `ZapperRenderHandler.playSound`, where the beam ends: `WORLDSHAPER_PLACE.play(.., 0.1f, mainHand ? 0.1f : 0.9f)`.
    util::create_sound_at(host, "worldshaper_place", target, 0.1, if off { 0.9 } else { 0.1 });
    // `ZapperBeamPacket`.
    let barrel = held_item::barrel(player.yaw, player.pitch, off, held_item::SHAPER_BARREL);
    held_tools::shot(host, player.uuid, held_item::Tool::Worldshaper, off, [0, 1, 2].map(|i| eye[i] + barrel[i]), Some([hit.x, hit.y, hit.z]));

    let used = used.map(|state| schematic_printer::zero_age(&state));
    let edits: Vec<(Pos, mod_api::BlockState)> = {
        let Some(world) = World::new(&*host) else { return };
        let mut bits = (0u64, 0);
        let mut toss = || {
            if bits.1 == 0 {
                bits = (util::random(), 64);
            }
            bits.1 -= 1;
            let heads = bits.0 & 1 == 1;
            bits.0 >>= 1;
            heads
        };
        let mut positions = world.covered(&set, target, face);
        positions.retain(|pos| set.pattern.keeps(*pos, &mut toss));
        if set.tool == Tool::Flatten {
            rules::flatten(&world, &positions, face)
        } else {
            let paint = used.as_ref().and_then(|state| world.host.block_state_id(&state.text()));
            rules::run(&world, set.brush.redirect(set.tool), &positions, &|pos| Some(world.state(pos)) == paint)
                .into_iter()
                .filter_map(|edit| match edit {
                    Edit::Air(pos) => Some((pos, world.air)),
                    Edit::Set(pos) => Some((pos, paint?)),
                })
                .collect()
        }
    };
    // `setBlockEntityData`, for the blocks whose data may be copied.
    let data = used.as_ref().filter(|_| set.tool.requires_block()).and_then(|state| {
        let Tag::Compound(data) = stack.data()?.other(DATA)? else { return None };
        let nbt = schematic_files::nbt_of(&Tag::Compound(data.clone())).filter(|_| !data.is_empty())?;
        block_data::safe(state, &nbt).map(|nbt| schematic_files::tag_of(&nbt))
    });
    let dimension = host.dimension();
    let name = used.as_ref().map_or("", |state| state.name.as_str());
    for (pos, state) in edits {
        if host.set_block(dimension, pos, state.into(), util::UPDATE_ALL)
            && let Some(data) = &data
        {
            schematic_world::give_data(host, pos, name, data);
        }
    }
}

/// A right click with the Worldshaper in either hand.
fn click(host: &mut dyn Host, stack: &ItemStack) -> Flow {
    let Some(player) = host.acting_player() else { return Flow::Continue };
    if player.game_mode == util::SPECTATOR {
        return Flow::Continue;
    }
    let off = if host.held_stack(player.uuid).as_ref() == Some(stack) {
        false
    } else if host.player_equipment(player.uuid, EquipmentSlot::OffHand).as_ref() == Some(stack) {
        true
    } else {
        return Flow::Continue;
    };
    if player.sneaking {
        let name = stack.data().and_then(|data| data.custom_name_plain());
        let set = settings_of(stack).unwrap_or(Settings::NEW);
        super::worldshaper_screen::open(host, player.uuid, off, &set, block_used(stack), name);
    } else {
        activate(host, &player, stack, off);
    }
    Flow::Cancel
}

/// `trySelect`: the block at `pos`, for the Worldshaper in the main hand.
fn choose(host: &mut dyn Host, player: &NativeServerPlayer, stack: &ItemStack, pos: Pos) {
    let dimension = host.dimension();
    let Some(state) = World::new(&*host).map(|world| world.text(world.state(pos))) else { return };
    let mut data = match host.block_entity_tag(dimension, pos) {
        Some(Tag::Compound(data)) => Some(data),
        _ => None,
    };
    let base = host.new_host();
    let item = symmetry_wand::item_for(&state.name)
        .and_then(|item| mod_api::Identifier::parse(item).ok())
        .is_some_and(|item| base.item_key(&item).is_some());
    let safe = host.block_name_in_tag(&state.name, "create:safe_nbt").unwrap_or(false);
    let Some(state) = rules::chosen(&state, item, data.is_some(), safe) else { return };
    for key in ["x", "y", "z", "id"] {
        if let Some(data) = &mut data {
            util::remove(data, key);
        }
    }
    let had = match stack.data().and_then(|data| data.other(DATA)) {
        Some(Tag::Compound(had)) if !had.is_empty() => Some(had.clone()),
        _ => None,
    };
    if state_used(stack).as_ref() == Some(&state) && had == data {
        return;
    }
    lock(&CHANGES).push((player.uuid, false, Change::Block(state, data)));
    util::create_sound(host, "confirm", player.position, 1.0, 1.0);
}

impl Hooks for Worldshaper {
    fn component_types(&self, event: &mut ComponentTypesEvent<'_>) {
        for id in [PATTERN, BRUSH, PARAMS, TOOL, PLACEMENT, BLOCK, DATA, OLD_SIZE] {
            if !event.types.iter().any(|t| t == id) {
                event.types.push(id.to_owned());
            }
        }
    }

    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        if &*event.stack.item != ID {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        // A held button repeats the click every few ticks: each is a shaping, the off hand's turn is not.
        if !util::first_click(host, player.uuid, event.pos) {
            return Flow::Cancel;
        }
        click(host, event.stack)
    }

    fn use_item(&self, host: &mut dyn Host, event: &mut UseItemEvent<'_>) -> Flow {
        if &*event.stack.item != ID {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if util::click_repeated_anywhere(host, player.uuid) {
            return Flow::Cancel;
        }
        util::click_taken(host, player.uuid, [0, 0, 0]);
        click(host, event.stack)
    }

    /// `ZapperInteractionHandler`: left-clicking a block with the Worldshaper chooses it. It never breaks one (`canAttackBlock`).
    fn left_click_block(&self, host: &mut dyn Host, event: &mut LeftClickBlockEvent) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let Some(stack) = in_hand(&*host, player.uuid, false) else {
            return Flow::Continue;
        };
        if !player.sneaking && !util::held_attack(&*host, player.uuid, event.pos) {
            choose(host, &player, &stack, event.pos);
        }
        util::attack_taken(&*host, player.uuid, event.pos);
        Flow::Cancel
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        let changes = std::mem::take(&mut *lock(&CHANGES));
        for (uuid, off, change) in changes {
            apply(host, uuid, off, change);
        }
    }
}

// --- the outline ---------------------------------------------------------------------------------------------

const GROUP: &str = "worldshaper";
/// Ticks after which a brush that follows the ground looks at it again.
const AGAIN: u32 = 10;

/// What the window's player is shown, kept while nothing changes.
struct View {
    set: Settings,
    target: Pos,
    face: Dir,
    age: u32,
    hull: Arc<Hull>,
}

static VIEW: Mutex<Option<View>> = Mutex::new(None);

/// `WorldshaperRenderHandler.tick`.
pub(crate) fn client_tick(host: &dyn mod_api::ClientHost) {
    let outline = outline(host);
    if outline.is_some() || lock(&VIEW).take().is_some() {
        outliner::show_here(GROUP, outline.into_iter().collect());
    }
}

fn outline(client: &dyn mod_api::ClientHost) -> Option<Outline> {
    let host = Adapter::Client(client);
    let stack = [EquipmentSlot::MainHand, EquipmentSlot::OffHand]
        .into_iter()
        .find_map(|slot| host.equipment(slot).filter(|stack| &*stack.item == ID))?;
    let set = settings_of(&stack)?;
    let camera = client.camera()?;
    let look = create_kinetics::rules::redstone_link::view_vector(camera.yaw, camera.pitch);
    let hit = host.pick_block(compat::player_eye(client)?, look, RANGE, false)?;
    let (target, face) = ([hit.block_x, hit.block_y, hit.block_z], Dir::from_normal(hit.face?)?);

    let mut view = lock(&VIEW);
    let follows = set.brush.follows();
    let kept = view.as_ref().is_some_and(|view| {
        // A shape is the same wherever it stands; what follows the ground is another at another spot.
        let shape = (view.set.brush, view.set.params) == (set.brush, set.params);
        if follows { view.set == set && (view.target, view.face) == (target, face) && view.age < AGAIN } else { shape }
    });
    if !kept {
        let blocks =
            if follows { World::new(&host)?.covered(&set, target, face) } else { rules::shape(set.brush, set.params) };
        *view = Some(View { set, target, face, age: 0, hull: Arc::new(Hull::of(&blocks)) });
    }
    let view = view.as_mut()?;
    view.age += 1;
    let at = if follows { [0; 3] } else { util::add(target, rules::offset(set.brush, set.params, face, set.placement)) };
    Some(Outline::hull(0, view.hull.clone(), at, 0xBF_BFBF, 1.0 / 32.0).textured(Some(Texture::Checkered)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_one_asks_for_a_shape_and_then_for_a_block() {
        assert!(missing(None, true).is_some_and(|(key, _)| key.ends_with("shiftRightClickToSet")));
        assert!(missing(Some(&Settings::NEW), false).is_some_and(|(key, _)| key.ends_with("leftClickToSet")));
        assert!(missing(Some(&Settings::NEW), true).is_none());
        assert!(missing(Some(&Settings { tool: Tool::Flatten, ..Settings::NEW }), false).is_none());
    }
}
