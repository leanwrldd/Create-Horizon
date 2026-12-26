//! The Crafting Blueprint (`BlueprintItem`, `BlueprintEntity`, `BlueprintRenderer`): a plate on a wall, floor or ceiling
//! of one, four or nine cells, each with a crafting recipe set on Create's screen (`machines/blueprint_screen.rs`) and
//! made from what the player carries by a click on it. The rules are `create_kinetics::rules::blueprint`; its header lists
//! the known differences from Create.
//!
//! - A click on a cell with a result makes it once, a sneaking one until something runs out or 64 items are made; on one
//!   without, or with the Wrench in hand, it opens the screen.
//! - A left click empties a cell with a result; on an empty one it takes the whole plate down.
//! - Only the main inventory and the hotbar are looked through for ingredients (Create: the armour and the off hand too).

use std::sync::{Mutex, PoisonError};

use create_kinetics::rules::blueprint::{self as rules, Carried};
use create_kinetics::rules::blueprint_screen::{GRID, RESULT, SECONDARY, SLOTS as SLOT_COUNT};
use create_kinetics::rules::contraption_facts::REPLACEABLE;
use create_kinetics::rules::crafter_grid::Grid;
use create_kinetics::rules::crafter_recipes::crafting_remainder;
use create_kinetics::rules::item_strip::{self as rules_strip, Shown, Strip};
use create_kinetics::rules::placard as plate;
use create_kinetics::{Dir, Pos, looking};

use crate::compat::recipe_lookup::{self, Input};
use crate::compat::{
    BlockEntityEvent, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockStateId, Compound, DestroyBlockEvent, DisplayContext, Flow,
    Hooks, Host, ItemStack, LeftClickBlockEvent, LevelHost, LevelTickPostEvent, NativeInventoryKind, PlaceBlockEvent,
    RightClickBlockEvent, StandaloneModelsEvent, StateForPlacementEvent, Tag,
};
use crate::util;

use super::{blueprint_screen, filter};

pub const ID: &str = "create:crafting_blueprint";

const SLOTS: &str = "Slots";
const INFERRED: &str = "InferredIcon";
const SIZE: &str = "Size";
const COLUMN: &str = "Column";
const ROW: &str = "Row";
/// `RecipeType.CRAFTING`.
const CRAFTING: &str = "minecraft:crafting";
/// `SoundSource.PLAYERS`.
const PLAYERS: usize = 7;
const SUPPORT_EVERY: i64 = 20;

struct Blueprint;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Blueprint)
}

/// Clicks that make a recipe, done with the level's next tick (a player's slots can't be written from their own click):
/// who, the cell, its dimension, and whether they sneaked.
static CLICKS: Mutex<Vec<(u128, Pos, &'static str, bool)>> = Mutex::new(Vec::new());

// --- a cell ---------------------------------------------------------------------------------------

/// `BlueprintSection`: the ghost items of a cell, and whether its result was worked out from its grid.
#[derive(Clone, Default)]
pub(super) struct Section {
    pub slots: [Option<ItemStack>; SLOT_COUNT],
    pub inferred: bool,
}

impl Section {
    fn of(nbt: &Compound) -> Section {
        let mut section = Section { inferred: util::int(nbt, INFERRED) != 0, ..Section::default() };
        if let Some(Tag::List(entries)) = nbt.get(&SLOTS.into()) {
            for entry in entries {
                if let Some(Tag::Int(slot)) = entry.get("Slot")
                    && let Some(place) = section.slots.get_mut(*slot as usize)
                {
                    *place = entry.get("Item").and_then(util::stack_of);
                }
            }
        }
        section
    }

    fn grid(&self) -> [Option<ItemStack>; GRID] {
        std::array::from_fn(|slot| self.slots[slot].clone())
    }

    fn put(&self, nbt: &mut Compound) {
        let entries = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, stack)| {
                let mut entry = Compound::new();
                entry.insert("Slot".into(), Tag::Int(slot as i32));
                entry.insert("Item".into(), util::stack_tag(stack.as_ref()?));
                Some(Tag::Compound(entry))
            })
            .collect();
        nbt.insert(SLOTS.into(), Tag::List(entries));
        nbt.insert(INFERRED.into(), Tag::Int(i32::from(self.inferred)));
    }

    pub fn read(host: &dyn Host, pos: Pos) -> Option<Section> {
        (host.block(pos) == ID).then(|| host.mod_block_entity(pos)).flatten().map(|entity| Section::of(&entity.nbt))
    }

    pub fn write(&self, host: &mut dyn Host, pos: Pos) {
        if host.block(pos) == ID {
            host.change_mod_block_entity(pos, &mut |entity| self.put(&mut entity.nbt));
            host.block_entity_sync(pos);
        }
    }
}

/// Where a cell is in its plate: the plate's size, and the cell's column and row.
fn place_in(nbt: &Compound) -> (i32, i32, i32) {
    let size = util::int(nbt, SIZE).clamp(1, rules::LARGEST);
    (size, util::int(nbt, COLUMN).clamp(0, size - 1), util::int(nbt, ROW).clamp(0, size - 1))
}

fn standing(host: &dyn Host, pos: Pos) -> Option<(plate::Attach, Dir)> {
    if host.block(pos) != ID {
        return None;
    }
    let face = host.block_property(pos, "face").as_deref().and_then(plate::Attach::from_name)?;
    Some((face, util::facing(host, pos, "facing")?))
}

/// The other cells of the plate a cell belongs to.
fn siblings(host: &dyn Host, pos: Pos, nbt: &Compound) -> Vec<Pos> {
    let Some((face, facing)) = standing(host, pos) else { return Vec::new() };
    let (size, col, row) = place_in(nbt);
    let anchor = rules::anchor_of(pos, col, row, face, facing, size);
    rules::cells(anchor, face, facing, size).into_iter().map(|(_, _, at)| at).filter(|at| *at != pos).collect()
}

fn supported(host: &dyn Host, pos: Pos, face: plate::Attach, facing: Dir) -> bool {
    let support = util::add(pos, plate::connected_direction(face, facing).opposite().normal());
    !loaded(host, support) || !host.block_collision(support).is_empty()
}

fn loaded(host: &dyn Host, pos: Pos) -> bool {
    host.chunk_is_loaded(host.dimension(), [pos[0] >> 4, pos[2] >> 4])
}

/// Takes the cells at `at` away without a drop.
fn clear(host: &mut dyn Host, at: &[Pos]) {
    let Some(air) = host.default_state("minecraft:air") else { return };
    let dimension = host.dimension();
    for pos in at {
        if host.block(*pos) == ID {
            host.set_block(dimension, *pos, air, util::UPDATE_ALL);
        }
    }
}

// --- crafting -------------------------------------------------------------------------------------

/// `getRecipeFor(RecipeType.CRAFTING, ..)`: what a grid of nine makes.
pub(super) fn makes(host: &dyn Host, grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    let mut cells = Grid::default();
    for (slot, stack) in grid.iter().enumerate().take(GRID) {
        cells.cells.insert(((slot % 3) as i32, 2 - (slot / 3) as i32), stack.clone());
    }
    let (width, height, slots) = cells.input();
    if width == 0 || height == 0 {
        return None;
    }
    let input = Input::Crafting { width, height, slots: &slots };
    recipe_lookup::recipe_for(host, CRAFTING, &input).map(|found| found.output)
}

/// What a player carries, one of each stack and how many there are, with the slots it is in.
fn carried_in(stacks: &[Option<ItemStack>]) -> (Vec<usize>, Vec<Carried<ItemStack>>) {
    let filled = stacks.iter().enumerate().filter_map(|(slot, stack)| Some((slot, stack.as_ref()?)));
    filled.map(|(slot, stack)| (slot, Carried { stack: one_of(stack), count: stack.count })).unzip()
}

fn one_of(stack: &ItemStack) -> ItemStack {
    ItemStack { count: 1, ..stack.clone() }
}

/// `BlueprintOverlayRenderer.rebuild`: what a click on the cell at `pos` takes and makes, or what it lacks.
pub(super) fn strip(host: &dyn Host, uuid: u128, pos: Pos, repeat: bool) -> Option<Strip> {
    let section = Section::read(host, pos)?;
    let requests = section.grid();
    if requests.iter().all(Option::is_none) {
        return None;
    }
    let (_, carried) = carried_in(&host.player_stacks(uuid)?);
    let mut made: Option<ItemStack> = None;
    let preview = rules::preview(
        &requests,
        &carried,
        repeat,
        &mut |request, stack| filter::matches(host, request, stack),
        &mut |grid| {
            made = makes(host, grid);
            made.as_ref().map(|made| made.count)
        },
        &|stack| host.max_stack_size(&stack.item).unwrap_or(64).max(1),
    );
    let shown = |stack: &ItemStack, count: u32| Shown { item: stack.item.to_string(), count };
    // `getItemsMatchingFilter`: a filter shows its items one after the other.
    let step = (util::game_time(host) / rules_strip::EVERY) as usize;
    let missing = preview.missing.iter().map(|(request, count)| {
        let listed = filter::listed(request);
        let one = listed.get(step.checked_rem(listed.len()).unwrap_or(0)).unwrap_or(request);
        (shown(one, *count), false)
    });
    let craftable = preview.crafted > 0;
    let results = match (craftable, preview.invalid) {
        (true, _) => made.iter().map(|made| shown(made, preview.crafted)).collect(),
        (false, true) => Vec::new(),
        (false, false) => {
            vec![section.slots[RESULT].as_ref().map(|stack| shown(stack, stack.count)).unwrap_or_default()]
        }
    };
    let have = preview.have.iter().map(|(stack, count)| (shown(stack, *count), true));
    Some(Strip { ingredients: have.chain(missing).collect(), results, craftable, ..Strip::default() })
}

/// `BlueprintEntity.interactAt`: makes a cell's recipe from what the player carries.
fn craft(host: &mut dyn Host, uuid: u128, pos: Pos, repeat: bool) {
    let Some(section) = Section::read(&*host, pos) else { return };
    if section.slots[RESULT].is_none() {
        return;
    }
    let Some(player) = host.server_players().into_iter().find(|player| player.uuid == uuid) else { return };
    let Some(stacks) = host.player_stacks(uuid) else { return };
    let requests = section.grid();
    let (slots, carried) = carried_in(&stacks);
    let mut outputs: Vec<ItemStack> = Vec::new();
    let session = {
        let world = &*host;
        rules::craft(
            &requests,
            &carried,
            repeat,
            &mut |request, stack| filter::matches(world, request, stack),
            &mut |grid| makes(world, grid).map(|made| made.count),
        )
    };
    if session.grids.is_empty() {
        return;
    }
    for grid in &session.grids {
        outputs.extend(makes(&*host, grid));
        let left = grid.iter().flatten().filter_map(|stack| crafting_remainder(&stack.item));
        outputs.extend(left.map(|item| ItemStack { item: item.into(), count: 1, damage: 0, extra: None }));
    }
    let mut written: Vec<(usize, Option<ItemStack>)> = Vec::new();
    for (index, taken) in &session.taken {
        let slot = slots[*index];
        let old = stacks[slot].clone();
        let new = old.clone().and_then(|stack| {
            let count = stack.count.saturating_sub(*taken);
            (count > 0).then_some(ItemStack { count, ..stack })
        });
        if host.set_inventory_slot_typed(uuid, NativeInventoryKind::Player, slot, old.as_ref(), new.clone()).is_err() {
            // The inventory changed under us: everything goes back and nothing is made.
            for (slot, new) in written {
                let _ = host.set_inventory_slot_typed(uuid, NativeInventoryKind::Player, slot, new.as_ref(), stacks[slot].clone());
            }
            return;
        }
        written.push((slot, new));
    }
    for output in outputs {
        if let Some(rest) = host.give_stack(uuid, output) {
            util::spawn_item(host, player.position, &rest, [0.0; 3], 0);
        }
    }
    // `SoundEvents.ITEM_PICKUP`, `.2f, 1f + random`.
    host.play_sound("minecraft:entity.item.pickup", player.position, PLAYERS, 0.2, 1.0 + util::random_unit());
}

impl Hooks for Blueprint {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend(rules::MODELS.map(str::to_owned));
    }

    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        (event.block == ID).then(|| (ID.to_owned(), Compound::new()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == ID {
            event.ticks = true;
        }
    }

    /// `HangingEntity.tick`: the plate falls off, and drops, when what a cell hangs on goes; a cell that lost another one
    /// some other way goes too.
    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id != ID {
            return;
        }
        let pos = event.pos;
        if util::game_time(host) % SUPPORT_EVERY != (i64::from(pos[0] ^ pos[2]) & 7) {
            return;
        }
        let Some((face, facing)) = standing(&*host, pos) else { return };
        let others = siblings(&*host, pos, &event.entity.nbt);
        if others.iter().any(|at| loaded(&*host, *at) && standing(&*host, *at) != Some((face, facing))) {
            clear(host, &others);
            clear(host, &[pos]);
        } else if !supported(&*host, pos, face, facing) {
            clear(host, &others);
            host.destroy_block(pos, None, false);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        if event.entity.id != ID {
            return None;
        }
        let mut tag = Compound::new();
        Section::of(&event.entity.nbt).put(&mut tag);
        let (size, column, row) = place_in(&event.entity.nbt);
        for (key, value) in [(SIZE, size), (COLUMN, column), (ROW, row)] {
            tag.insert(key.into(), Tag::Int(value));
        }
        Some(tag)
    }

    fn block_entity_render_bounding_box(&self, _: &dyn Host, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        if event.block == ID && place_in(&event.entity.nbt).0 > 1 {
            for i in 0..3 {
                event.bounds[i] = event.bounds[i].min(-1.0);
                event.bounds[i + 3] = event.bounds[i + 3].max(2.0);
            }
        }
    }

    /// `BlueprintRenderer`: the plate, drawn by the cell it was put at, and each cell's two items lying on it.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if event.block != ID {
            return;
        }
        let face = host
            .block_state_property(event.state, "face")
            .and_then(plate::Attach::from_name)
            .unwrap_or(plate::Attach::Wall);
        let facing = host.block_state_property(event.state, "facing").and_then(Dir::from_name).unwrap_or(Dir::North);
        let section = Section::of(&event.entity.nbt);
        let (size, col, row) = place_in(&event.entity.nbt);
        let (y, x) = rules::turns(face, facing);
        let draw = &mut *event.draw;
        draw.push();
        draw.translate([0.5; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], y, [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], x, [0.0; 3]);
        draw.translate([0.0, 0.0, -rules::BACK]);
        if (col, row) == rules::anchor(size) {
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
            draw.translate([-0.5, -1.0 / 32.0, -0.5]);
            if size == 2 {
                draw.translate([0.5, 0.0, -0.5]);
            }
            host.draw_model(draw, rules::model(size), 0xFF_FFFF);
            draw.pop();
        }
        draw.translate([0.0, 0.0, rules::ITEM_LIFT]);
        draw.scale(rules::ITEM_SCALE);
        if let Some(stack) = &section.slots[RESULT] {
            host.draw_item(draw, stack, DisplayContext::Gui, None, 0);
        }
        if let Some(stack) = &section.slots[SECONDARY] {
            draw.translate(rules::SECOND_OFFSET);
            draw.scale([rules::SECOND_SCALE, rules::SECOND_SCALE, 1.0]);
            host.draw_item(draw, stack, DisplayContext::Gui, None, 0);
        }
        draw.pop();
        draw.keep();
    }

    /// `BlueprintItem.useOn`: on the face clicked, facing out of it.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        if &*context.item != ID {
            return None;
        }
        let (face, facing) = plate::placement(util::dir(context.face), looking(context.yaw, 0.0));
        let state = level.state_with_property(event.state, "face", face.name())?;
        level.state_with_property(state, "facing", facing.name()).map(Some)
    }

    /// `BlueprintEntity`'s constructor: the plate takes the largest size its place has room for.
    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        if &*event.stack.item != ID {
            return;
        }
        let pos = event.pos;
        let Some((face, facing)) = standing(&*host, pos) else { return };
        let size = {
            let world = &*host;
            rules::size_at(pos, face, facing, |at| {
                let block = world.block(at);
                let wet = matches!(&*block, "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column");
                loaded(world, at) && REPLACEABLE.contains(&&*block) && !wet && supported(world, at, face, facing)
            })
        };
        let dimension = host.dimension();
        let cells = rules::cells(pos, face, facing, size);
        for (_, _, at) in &cells {
            if *at != pos {
                host.set_block(dimension, *at, event.state, util::UPDATE_ALL);
            }
        }
        for (col, row, at) in cells {
            host.change_mod_block_entity(at, &mut |entity| {
                for (key, value) in [(SIZE, size), (COLUMN, col), (ROW, row)] {
                    entity.nbt.insert(key.into(), Tag::Int(value));
                }
            });
            host.block_entity_sync(at);
        }
    }

    /// `BlueprintEntity.skipAttackInteraction`: a left click on a cell with a result empties it.
    fn left_click_block(&self, host: &mut dyn Host, event: &mut LeftClickBlockEvent) -> Flow {
        let pos = event.pos;
        let Some(section) = Section::read(&*host, pos) else { return Flow::Continue };
        let Some(player) = host.acting_player() else { return Flow::Continue };
        // The button still held after it emptied the cell takes nothing down.
        if util::held_attack(&*host, player.uuid, pos) {
            return Flow::Cancel;
        }
        if section.slots[RESULT].is_none() || player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        util::attack_taken(&*host, player.uuid, pos);
        Section::default().write(host, pos);
        blueprint_screen::refresh(host, pos);
        Flow::Cancel
    }

    /// The plate comes down as one, with one drop.
    fn destroy_block(&self, host: &mut dyn Host, event: &mut DestroyBlockEvent) -> Flow {
        if host.block(event.pos) == ID
            && let Some(entity) = host.mod_block_entity(event.pos)
        {
            let others = siblings(&*host, event.pos, &entity.nbt);
            clear(host, &others);
        }
        Flow::Continue
    }

    /// `BlueprintEntity.interactAt`.
    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        let Some(section) = Section::read(&*host, pos) else { return Flow::Continue };
        let Some(player) = host.acting_player() else { return Flow::Continue };
        if player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        if !util::first_click(&*host, player.uuid, pos) {
            return Flow::Cancel;
        }
        let wrench = host.held_stack(player.uuid).is_some_and(|stack| &*stack.item == util::WRENCH);
        if !wrench && section.slots[RESULT].is_some() {
            let dimension = host.dimension();
            CLICKS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((player.uuid, pos, dimension, player.sneaking));
        } else {
            blueprint_screen::open(host, player.uuid, pos);
        }
        Flow::Cancel
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        let dimension = host.dimension();
        let due: Vec<_> = {
            let mut clicks = CLICKS.lock().unwrap_or_else(PoisonError::into_inner);
            clicks.extract_if(.., |(_, _, at, _)| *at == dimension).collect()
        };
        for (uuid, pos, _, repeat) in due {
            craft(host, uuid, pos, repeat);
        }
    }
}
