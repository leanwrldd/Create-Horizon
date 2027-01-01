//! What a Deployer does in the world at the end of its stroke: `DeployerHandler.activate`
//! (`activateInner`, `tryHarvestBlock`), by Horizon's fake player and break helpers. The stroke
//! itself is `deployer.rs`; the recipes are `deployer_apply.rs`; the numbers are
//! `create_kinetics::rules::deployer`.
//!
//! In `USE` mode (a right click): the entity in the cell two blocks in front is used
//! (`Player.interactOn` through `Host::use_as_player`), or the block there (a manual
//! `create:item_application` recipe first, then `useItemOn`: the block reacts, else the held item
//! is placed or used, else used in the air). In `PUNCH` mode (a left click): the entity is
//! attacked (`Player.attack`, the fake player's), or the block mined a stage at a time by the held tool's
//! speed. Food and drink used on a player feed them (`deployer_feed.rs`).
//!
//! Known differences from Create:
//! - One fake player acts for every Deployer, holding the hand's stack for a click (`use_as_player`), so there is no real
//!   inventory (just the held stack and an overflow of stacks that didn't fit) and no owner. No mob attacked by it
//!   retaliates (Horizon's; in Create only Creepers don't, `ignoreDeployerAttacks`), and who it kills was slain by
//!   "Deployer".
//! - A kill's drops go to the hand ([`living_drops`]) the tick after: Horizon drops them when the mob's own turn comes.
//! - A punch runs `BlockState.attack` for the blocks that have one (note block, dragon egg, redstone ore, Placard) and
//!   pastes a Clipboard's settings; other mods don't hear of it (`LeftClickBlock`).
//! - Food or drink taken by nobody (`finishUsingItem` for the fake player) is not ported. A bucket with a mob in it uses
//!   the real ray, so it may be emptied a few blocks beyond the cell. A boat isn't put down: Horizon counts the body of the
//!   player who places it as in its way, and this one's is in the cell. An ender pearl is not thrown (`item == ENDER_PEARL`
//!   returns after `useOn`).
//! - Create's Deployer clicks on the face the ray meets, and so does this one, but the ray is
//!   made from the block's collision boxes (`block_collision`), not its outline.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::deployer::{self as rules, BucketUse, Mode, Punch};
use create_kinetics::rules::drill;
use create_kinetics::rules::filter_items::bucket_fluid;
use create_kinetics::{Dir, Pos};
use crate::compat::events::stack_old;
use crate::compat::{FAKE_PLAYER, Flow, Hooks, Host, ItemStack, NativeFakeUse, NativeUseTarget, RandomSource};

use super::deployer_apply as apply;
use crate::util;

/// A module of shared code: no hooks of its own.
struct Shared;

impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// The held stack, then the overflow (`DeployerBlockEntity.overflowItems`, up to eleven stacks).
pub(super) type Items = Vec<Option<ItemStack>>;
pub(super) const SLOTS: usize = 1 + rules::OVERFLOW;
/// `SoundSource` ordinals.
const BLOCKS: usize = 4;
const NEUTRAL: usize = 6;

/// The entities Deployers hit last, with what each dropped when it died of it. A hand asks by the entity it hit.
static KILLS: LazyLock<Mutex<HashMap<u32, Vec<ItemStack>>>> = LazyLock::new(Mutex::default);

fn kills() -> MutexGuard<'static, HashMap<u32, Vec<ItemStack>>> {
    KILLS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// More entities than this waited for are looked through for those that are gone.
const KILLS_KEPT: usize = 256;

/// Keeps what `id` drops when a Deployer's hit kills it. One that got away and is gone is forgotten.
fn expect_drops(host: &dyn Host, id: u32) {
    let mut kills = kills();
    if kills.len() >= KILLS_KEPT {
        kills.retain(|&id, caught| !caught.is_empty() || host.entity(id).is_some());
    }
    kills.entry(id).or_default();
}

/// `blockBreakingProgress`: the block being mined and how far the punches have got.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Crack {
    pub pos: Pos,
    pub progress: f32,
}

fn empty_stack() -> ItemStack {
    ItemStack { item: "minecraft:air".into(), count: 0, damage: 0, extra: None }
}

fn add(a: Pos, b: Pos, times: i32) -> Pos {
    [a[0] + b[0] * times, a[1] + b[1] * times, a[2] + b[2] * times]
}

// --- the hand's inventory -------------------------------------------------------------------------

/// `Inventory.placeItemBackInInventory` for the fake player: onto a stack of the same item, else
/// into the first free slot (the hand first); what has no room is dropped at the Deployer.
pub(super) fn place_back(host: &mut dyn Host, pos: Pos, items: &mut Items, mut stack: ItemStack) {
    if items.len() < SLOTS {
        items.resize(SLOTS, None);
    }
    let max = host.max_stack_size(&stack.item).unwrap_or(64);
    for have in items.iter_mut().flatten() {
        if stack.count == 0 {
            return;
        }
        if !util::same_item(have, &stack) {
            continue;
        }
        let moved = max.saturating_sub(have.count).min(stack.count);
        have.count += moved;
        stack.count -= moved;
    }
    if stack.count == 0 {
        return;
    }
    if let Some(slot) = items.iter_mut().find(|slot| slot.is_none()) {
        *slot = Some(stack);
        return;
    }
    util::spawn_item(host, util::centre(pos), &stack, [0.0; 3], 10);
}

/// The level of an enchantment on a stack, 0 without it.
pub(super) fn enchanted(stack: &ItemStack, enchantment: &str) -> u32 {
    stack.enchantments().iter().find(|(id, _)| &**id == enchantment).map_or(0, |(_, level)| *level)
}

/// `heldItem.hurtAndBreak(amount, player, MAINHAND)`: the held item wears, less with Unbreaking, and breaks when it is
/// worn out. An item with no durability doesn't wear.
pub(super) fn wear_held(host: &mut dyn Host, pos: Pos, items: &mut Items, amount: u32) {
    if amount == 0 {
        return;
    }
    let Some(Some(stack)) = items.first_mut() else {
        return;
    };
    let max = rules::max_damage(&stack.item);
    if max == 0 {
        return;
    }
    let amount = rules::wear_left(amount, enchanted(stack, "minecraft:unbreaking"), |n| (util::random() % u64::from(n)) as u32);
    match rules::worn(stack.damage, max, amount) {
        Some(damage) => stack.damage = damage,
        None => {
            items[0] = None;
            let (sound, volume, pitch) = rules::BREAK_SOUND;
            host.play_sound(sound, util::centre(pos), BLOCKS, volume, pitch);
        }
    }
}

/// What a recipe takes of the held item, unless it is kept (`BeltDeployerCallbacks.activate`,
/// `ManualApplicationRecipe`): a tool wears by one, anything else loses one and may leave something behind.
/// Answers whether the stack is used up.
pub(super) fn use_up(host: &mut dyn Host, pos: Pos, items: &mut Items, keep_held: bool) -> bool {
    let Some(Some(stack)) = items.first_mut() else {
        return true;
    };
    if keep_held {
        return false;
    }
    if rules::max_damage(&stack.item) > 0 {
        wear_held(host, pos, items, 1);
        return items[0].is_none();
    }
    let left = host.crafting_remainder(stack);
    stack.count -= 1;
    if stack.count == 0 {
        items[0] = left;
        return true;
    }
    if let Some(left) = left {
        place_back(host, pos, items, left);
    }
    false
}

/// What came of a use of the held stack: the hand takes what it holds afterwards, and what else
/// ended up in the fake player's inventory goes back into the hand's inventory.
fn take_back(host: &mut dyn Host, pos: Pos, items: &mut Items, used: NativeFakeUse) {
    if items.len() < SLOTS {
        items.resize(SLOTS, None);
    }
    items[0] = used.held;
    for stack in used.other {
        place_back(host, pos, items, stack);
    }
}

// --- the stroke's work ----------------------------------------------------------------------------

/// `DeployerHandler.activate` for the Deployer at `pos` facing `facing`, whose hand is `items`.
#[allow(clippy::too_many_arguments)]
pub(super) fn activate(
    host: &mut dyn Host,
    pos: Pos,
    facing: Dir,
    mode: Mode,
    items: &mut Items,
    crack: &mut Option<Crack>,
    hit: &mut Option<u32>,
) {
    let normal = facing.normal();
    let clicked = add(pos, normal, 2);
    // `rayOrigin = vec.add(extensionVector.scale(3 / 2f + 1 / 64f))`, where the fake player stands
    // (`player.setPos`), with its eyes on its feet (`deployerHasEyesOnHisFeet`).
    let centre = util::centre(pos);
    let reach = 3.0 / 2.0 + 1.0 / 64.0;
    let origin = [0, 1, 2].map(|i| centre[i] + f64::from(normal[i]) * reach);
    let (yaw, pitch) = (rules::fake_yaw(facing), rules::fake_pitch(facing));

    // Check for entities.
    let dimension = host.dimension();
    let cell = cell_entities(host, clicked);
    if !cell.is_empty() {
        let at = host
            .level_random(dimension)
            .and_then(|random| random.next_int_bound(cell.len() as i32).ok())
            .unwrap_or(0) as usize;
        let (id, bounds) = cell[at];
        let success = match mode {
            Mode::Use => {
                use_on_entity(host, pos, items, id, bounds, origin, yaw, pitch) || feed_player(host, pos, clicked, items, id)
            }
            Mode::Punch => {
                collect_kill(host, pos, items, hit);
                expect_drops(host, id);
                *hit = Some(id);
                attack(host, pos, items, id, bounds, origin, yaw, pitch);
                true
            }
        };
        if success {
            return;
        }
    }

    match mode {
        Mode::Punch => punch_block(host, pos, facing, clicked, items, crack, origin, yaw, pitch),
        Mode::Use => use_block(host, pos, facing, clicked, items, origin, yaw, pitch),
    }
}

/// `level.getEntitiesOfClass(Entity.class, new AABB(clickedPos))`: the entities whose box meets
/// the cell, with their boxes. (`entities_in` looks at feet, so a wider net is cast.)
fn cell_entities(host: &mut dyn Host, cell: Pos) -> Vec<(u32, [[f64; 3]; 2])> {
    let dimension = host.dimension();
    let [x, y, z] = cell.map(f64::from);
    let mut found = Vec::new();
    for id in host.entities_in(dimension, [x - 1.0, y - 3.0, z - 1.0], [x + 2.0, y + 1.0, z + 2.0]) {
        let Some(entity) = host.entity(id) else {
            continue;
        };
        let Some(bounds) = host.entity_bounding_box(entity) else {
            continue;
        };
        // `AABB.intersects`: strictly.
        let meets = (0..3).all(|i| {
            let lo = f64::from(cell[i]);
            bounds[0][i] < lo + 1.0 && bounds[1][i] > lo
        });
        if meets {
            found.push((id, bounds));
        }
    }
    found
}

fn use_on_entity(
    host: &mut dyn Host,
    pos: Pos,
    items: &mut Items,
    id: u32,
    bounds: [[f64; 3]; 2],
    origin: [f64; 3],
    yaw: f32,
    pitch: f32,
) -> bool {
    let held = items.first().cloned().flatten();
    // `entity.captureDrops`: a sheep's wool goes into the hand's inventory.
    let dimension = host.dimension();
    let (lo, hi) = (bounds[0].map(|v| v - 2.0), bounds[1].map(|v| v + 2.0));
    let before = items_near(host, lo, hi);
    // `Player.interactOn` at the middle of the entity, measured from its feet.
    let location = [0.0, (bounds[1][1] - bounds[0][1]) / 2.0, 0.0];
    let target = NativeUseTarget::Entity { id: id as i32, location };
    let Some(used) = host.use_as_player(held.unwrap_or_else(empty_stack), origin, yaw, pitch, target, false)
    else {
        return false;
    };
    let consumed = used.consumed;
    take_back(host, pos, items, used);
    if consumed {
        capture_drops(host, pos, items, lo, hi, &before);
    }
    consumed
}

/// Food or drink for the player in front, with its crumbs (`player.spawnedItemEffects`).
fn feed_player(host: &mut dyn Host, pos: Pos, clicked: Pos, items: &mut Items, id: u32) -> bool {
    let Some(fed) = super::deployer_feed::feed(host, items, id) else {
        return false;
    };
    if let Some(left) = fed.left {
        place_back(host, pos, items, left);
    }
    util::crumbs(host, util::centre(clicked), &fed.eaten);
    true
}

/// `player.attack(entity)` with the held item, its enchantments and its wear; the drops of a kill are taken into the hand.
/// Always counts as a success, as in Create.
#[allow(clippy::too_many_arguments)]
fn attack(
    host: &mut dyn Host,
    pos: Pos,
    items: &mut Items,
    id: u32,
    bounds: [[f64; 3]; 2],
    origin: [f64; 3],
    yaw: f32,
    pitch: f32,
) {
    let kind = host.entity(id).and_then(|entity| host.entity_kind(entity));
    if !kind.is_some_and(|kind| rules::attackable(&kind)) {
        return;
    }
    let held = items.first().cloned().flatten();
    let (lo, hi) = (bounds[0].map(|v| v - 2.0), bounds[1].map(|v| v + 2.0));
    let before = items_near(host, lo, hi);
    let target = NativeUseTarget::Attack { id: id as i32 };
    let Some(used) = host.use_as_player(held.unwrap_or_else(empty_stack), origin, yaw, pitch, target, false) else {
        return;
    };
    take_back(host, pos, items, used);
    // `entity.captureDrops`: a broken boat or minecart. What a mob drops comes by `living_drops`.
    capture_drops(host, pos, items, lo, hi, &before);
}

/// `DeployerFakePlayer.deployerCollectsDropsFromKilledEntities`: what a Deployer's kill drops is kept for its hand.
pub fn living_drops(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LivingDropsEvent<'_>) {
    let host = &*host;
    let killer = u32::try_from(event.source.causing).ok().and_then(|id| host.entity(id)).and_then(|entity| entity.known_uuid(host));
    if killer != Some(FAKE_PLAYER) {
        return;
    }
    if let Some(caught) = kills().get_mut(&event.entity) {
        caught.extend(event.drops.drain(..).filter_map(|drop| stack_old(host, &drop.stack)));
    }
}

/// Puts what the entity the hand hit last has dropped into the hand's inventory. True when there was any.
pub(super) fn collect_kill(host: &mut dyn Host, pos: Pos, items: &mut Items, hit: &mut Option<u32>) -> bool {
    let Some(id) = *hit else { return false };
    let caught = {
        let mut kills = kills();
        match kills.get(&id) {
            // Still alive, or it left nothing.
            Some(caught) if caught.is_empty() => {
                if host.entity(id).is_some() {
                    return false;
                }
                kills.remove(&id);
                Vec::new()
            }
            _ => kills.remove(&id).unwrap_or_default(),
        }
    };
    *hit = None;
    let any = !caught.is_empty();
    for stack in caught {
        place_back(host, pos, items, stack);
    }
    any
}

/// `DeployerFakePlayer.deployerKillsDoNotSpawnXP`.
pub fn living_experience_drop(event: &mod_api::LivingExperienceDropEvent<'_>) -> Flow {
    if event.attacking_player == Some(FAKE_PLAYER) { Flow::Cancel } else { Flow::Continue }
}

/// The ids of the item entities in the box.
fn items_near(host: &dyn Host, lo: [f64; 3], hi: [f64; 3]) -> Vec<u32> {
    host.item_entities(host.dimension(), lo, hi).iter().map(|item| item.id).collect()
}

/// `Entity.captureDrops` and `DeployerHandler.safeOnUse`: the item entities that appeared in the
/// box since `before` (a mob's loot, a bush's berries, a composter's bone meal) are taken out of
/// the world and into the hand's inventory.
fn capture_drops(host: &mut dyn Host, pos: Pos, items: &mut Items, lo: [f64; 3], hi: [f64; 3], before: &[u32]) {
    let dimension = host.dimension();
    for item in host.item_entities(dimension, lo, hi) {
        if before.contains(&item.id) {
            continue;
        }
        let mut gone = item.stack.clone();
        gone.count = 0;
        host.set_item_entity(dimension, item.id, gone);
        place_back(host, pos, items, item.stack);
    }
}

fn use_block(
    host: &mut dyn Host,
    pos: Pos,
    facing: Dir,
    clicked: Pos,
    items: &mut Items,
    origin: [f64; 3],
    yaw: f32,
    pitch: f32,
) {
    let mut held = items.first().cloned().flatten();
    let block = host.block(clicked);
    // `RightClickBlock`: a recipe for the block and the held item applies first.
    if let Some(held) = &held
        && !drill::is_air(&block)
        && let Some(manual) = apply::manual_for(host, &block, held)
    {
        apply::apply_manual(host, clicked, &manual);
        use_up(host, pos, items, manual.keep_held);
        return;
    }
    // A Mechanical Crafter reacts to its own `useItemOn`: a cover, an item for the grid, or
    // the grid thrown out (`MechanicalCrafterBlock`).
    if block == super::crafter_world::ID
        && let Some(new_held) = super::crafter_world::deploy(host, clicked, facing.opposite(), held.as_ref())
    {
        if let Some(first) = items.first_mut() {
            *first = new_held;
        }
        return;
    }
    // A Blaze Burner with a blaze takes fuel from the hand (`BlazeBurnerBlock.useItemOn` with a fake player: no overflow,
    // the fuel's container comes back to the hand).
    if block == super::burner::ID
        && host.block_property(clicked, "blaze").as_deref().is_some_and(|heat| heat != "none")
        && let Some(stack) = &held
    {
        let (taken, creative, container) = super::burner::feed_from_arm(host, clicked, stack, false);
        if taken {
            if !creative {
                use_up(host, pos, items, false);
                if let Some(left) = container {
                    place_back(host, pos, items, ItemStack::new(left, 1));
                }
            }
            return;
        }
    }
    if held.as_ref().is_some_and(|stack| &*stack.item == "minecraft:ender_pearl") {
        return;
    }
    // The ray through the cell, from its near face: where it hits is where the click lands.
    let boxes = host.block_collision(clicked);
    let hit = rules::front_hit(facing, &boxes);
    let mut point = util::centre(clicked);
    let axis = facing.axis().index();
    point[axis] = f64::from(clicked[axis]) + hit.along;
    let (mut at, mut face) = (clicked, facing.opposite());
    if drill::is_air(&block) && held.as_ref().is_some_and(|stack| &*stack.item == "minecraft:flint_and_steel") {
        // `BaseFireBlock.canBePlacedAt`: something to stand on.
        let fits = !host.block_collision(add(clicked, Dir::Down.normal(), 1)).is_empty();
        (at, face) = rules::fire_at(clicked, facing, fits);
        let (centre, normal) = (util::centre(at), face.normal());
        point = [0, 1, 2].map(|i| centre[i] + f64::from(normal[i]) * 0.5);
    }
    let target = NativeUseTarget::Block { pos: at, face: util::direction(face), point };
    let [x, y, z] = clicked.map(f64::from);
    let (lo, hi) = ([x - 1.0, y - 1.0, z - 1.0], [x + 2.0, y + 2.0, z + 2.0]);
    let before = items_near(&*host, lo, hi);
    let eyes = rules::clear_eyes(facing, origin);
    if let Some(used) = host.use_as_player(held.unwrap_or_else(empty_stack), eyes, yaw, pitch, target, false) {
        let consumed = used.consumed;
        take_back(host, pos, items, used);
        if consumed {
            capture_drops(host, pos, items, lo, hi, &before);
            return;
        }
    }
    // The block did nothing with it: `item.use`.
    held = items.first().cloned().flatten();
    if let Some(held) = held {
        use_in_air(host, pos, clicked, items, held, origin, yaw, pitch);
    }
}

/// `item.use(itemUseWorld, player, hand)`: a boat, a bucket and the like, which look for their place themselves.
#[allow(clippy::too_many_arguments)]
fn use_in_air(
    host: &mut dyn Host,
    pos: Pos,
    clicked: Pos,
    items: &mut Items,
    held: ItemStack,
    origin: [f64; 3],
    yaw: f32,
    pitch: f32,
) {
    // Sand Paper's own ray looks for an item to polish: `deployer_apply.rs` does that over a belt or a depot.
    let is = |tag: &str| host.server_item_in_tag(&held, tag).unwrap_or(false);
    if is("create:deployable_drink") || is("create:sandpaper") {
        return;
    }
    match bucket_fluid(&held.item).map(|fluid| rules::bucket_use(&held.item, fluid)) {
        Some(BucketUse::Pour(fluid)) => {
            if super::open_pipe::empty_bucket(host, clicked, fluid) {
                use_up(host, pos, items, false);
                place_back(host, pos, items, ItemStack::new("minecraft:bucket", 1));
            }
            return;
        }
        Some(BucketUse::Fill) => {
            let source = host.block_property(clicked, "level").as_deref() == Some("0")
                || host.block_property(clicked, "waterlogged").as_deref() == Some("true")
                || host.block(clicked) == "minecraft:powder_snow";
            if !source {
                return;
            }
        }
        Some(BucketUse::Player) | None => {}
    }
    if let Some(used) = host.use_as_player(held, origin, yaw, pitch, NativeUseTarget::Item, false) {
        take_back(host, pos, items, used);
    }
}

/// `level.blockEvent(pos, block, 0, 0)`.
fn block_event(host: &mut dyn Host, pos: Pos, block: &str) {
    let host = host.new_server();
    let key = host.block_key(block);
    if let (Some(level), Some(key)) = (host.level(host.dimension()), key) {
        level.block_event(host, pos, key, 0, 0);
    }
}

/// `clickedState.attack(level, clickedPos, player)`.
fn strike(host: &mut dyn Host, pos: Pos, clicked: Pos, block: &str, items: &mut Items) {
    if block == super::placard::ID {
        if let Some(stack) = super::placard::take(host, clicked) {
            place_back(host, pos, items, stack);
        }
        return;
    }
    let dimension = host.dimension();
    match rules::struck(block) {
        Some(rules::Struck::Note) => {
            let above = drill::is_air(&host.block(add(clicked, Dir::Up.normal(), 1)));
            let instrument = host.block_property(clicked, "instrument").unwrap_or_default();
            if rules::note_sounds(&instrument, above) {
                block_event(host, clicked, block);
            }
        }
        Some(rules::Struck::Ore) => {
            if host.block_property(clicked, "lit").as_deref() == Some("false") {
                host.set_block_property(clicked, "lit", "true");
            }
        }
        Some(rules::Struck::Egg) => {
            let (Some(egg), Some(air)) = (host.default_state(block), host.default_state("minecraft:air")) else {
                return;
            };
            for _ in 0..rules::EGG_TRIES {
                let to = rules::egg_hop(clicked, |n| (util::random() % n.unsigned_abs() as u64) as i32);
                if host.chunk_is_loaded(dimension, [to[0] >> 4, to[2] >> 4])
                    && drill::is_air(&host.block(to))
                    && host.set_block(dimension, to, egg, util::UPDATE_ALL)
                {
                    host.set_block(dimension, clicked, air, util::UPDATE_ALL);
                    return;
                }
            }
        }
        None => {}
    }
}

/// The left click on a block: put out a fire in front, then mine with the held tool.
#[allow(clippy::too_many_arguments)]
fn punch_block(
    host: &mut dyn Host,
    pos: Pos,
    facing: Dir,
    clicked: Pos,
    items: &mut Items,
    crack: &mut Option<Crack>,
    origin: [f64; 3],
    yaw: f32,
    pitch: f32,
) {
    let dimension = host.dimension();
    let block = host.block(clicked);
    // `clickedState.getShape().isEmpty()`: air and fluids have no shape.
    if drill::is_air(&block) || drill::is_liquid(&block) {
        *crack = None;
        return;
    }
    let hit_sound = util::hit_sound(&*host, clicked);
    // `leftClickToPaste`.
    if let Some(clipboard) = items.first().cloned().flatten().filter(super::clipboard::is_clipboard_item)
        && super::clipboard_values::takes(&block)
    {
        let face = facing.opposite();
        let point = [0, 1, 2].map(|i| util::centre(clicked)[i] + f64::from(face.normal()[i]) * 0.5);
        let target = NativeUseTarget::Block { pos: clicked, face: util::direction(face), point };
        super::clipboard_values::PUNCHED.store(true, Ordering::Relaxed);
        let used = host.use_as_player(clipboard, rules::clear_eyes(facing, origin), yaw, pitch, target, false);
        super::clipboard_values::PUNCHED.store(false, Ordering::Relaxed);
        if let Some(used) = used {
            take_back(host, pos, items, used);
        }
        return;
    }
    // `BlockHelper.extinguishFire`: fire on the face the ray met.
    let beside = add(clicked, facing.opposite().normal(), 1);
    if host.block(beside) == "minecraft:fire" {
        if let Some(air) = host.default_state("minecraft:air") {
            host.set_block(dimension, beside, air, util::UPDATE_ALL);
        }
        host.play_sound("minecraft:block.fire.extinguish", util::centre(beside), BLOCKS, 0.5, 2.6);
        return;
    }
    strike(host, pos, clicked, &block, items);
    let Some(held) = items.first().cloned().flatten() else {
        return;
    };
    // `clickedState.getSoundType().getHitSound()`, of the state it was.
    if let Some(sound) = hit_sound {
        host.play_sound(&sound, util::centre(clicked), NEUTRAL, 0.25, 1.0);
    }
    let id = drill::breaker_id(pos);
    let hardness = drill::hardness(&block);
    let in_tag = |tag: &str| host.block_name_in_tag(&block, tag).unwrap_or(false);
    let speed = rules::mining_speed(Some(&*held.item), &block, in_tag);
    let speed = rules::dig_speed(speed, enchanted(&held, "minecraft:efficiency"));
    let harvests = rules::has_correct_tool(Some(&*held.item), &block, in_tag);
    let destroy = rules::destroy_progress(speed, hardness, harvests);
    let before = crack.map_or(0.0, |crack| crack.progress);
    match rules::punch(destroy, before) {
        Punch::Break => {
            // `tryHarvestBlock`: the block's drops, rolled for the tool, go into the hand's
            // inventory when the tool is right for them.
            let drops = host.destroy_block(clicked, Some(&held), true).unwrap_or_default();
            if harvests {
                for stack in drops {
                    place_back(host, pos, items, stack);
                }
            }
            wear_held(host, pos, items, rules::wear_per_block(&held.item, hardness));
            host.set_break_progress(id, clicked, -1);
            *crack = None;
        }
        Punch::Reset => *crack = None,
        Punch::Crack { progress, stage } => {
            if let Some(stage) = stage {
                host.set_break_progress(id, clicked, stage);
            }
            *crack = Some(Crack { pos: clicked, progress });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world that knows stack sizes and counts the sounds made.
    #[derive(Default)]
    struct World {
        sounds: Vec<String>,
    }

    impl Host for World {
        fn max_stack_size(&self, item: &str) -> Option<u32> {
            Some(if item.ends_with("_axe") { 1 } else { 64 })
        }
        fn play_sound(&mut self, sound: &str, _: [f64; 3], _: usize, _: f32, _: f32) -> bool {
            self.sounds.push(sound.to_owned());
            true
        }
        fn crafting_remainder(&self, left: &ItemStack) -> Option<ItemStack> {
            (&*left.item == "minecraft:honey_bottle").then(|| stack("minecraft:glass_bottle", 1))
        }
    }

    fn stack(item: &str, count: u32) -> ItemStack {
        ItemStack { item: item.into(), count, damage: 0, extra: None }
    }

    #[test]
    fn what_comes_back_joins_the_hand_or_goes_to_the_overflow() {
        let mut host = World::default();
        let mut items: Items = vec![None; SLOTS];
        // Into the empty hand first.
        place_back(&mut host, [0; 3], &mut items, stack("minecraft:cobblestone", 10));
        assert_eq!(items[0].as_ref().map(|s| s.count), Some(10));
        // Onto the same item in the hand.
        place_back(&mut host, [0; 3], &mut items, stack("minecraft:cobblestone", 60));
        assert_eq!(items[0].as_ref().map(|s| s.count), Some(64));
        assert_eq!(items[1].as_ref().map(|s| (&*s.item, s.count)), Some(("minecraft:cobblestone", 6)));
        // Another item takes the next free slot.
        place_back(&mut host, [0; 3], &mut items, stack("minecraft:dirt", 3));
        assert_eq!(items[2].as_ref().map(|s| &*s.item), Some("minecraft:dirt"));
        // And joins the dirt, not a new slot.
        place_back(&mut host, [0; 3], &mut items, stack("minecraft:dirt", 3));
        assert_eq!(items[2].as_ref().map(|s| s.count), Some(6));
        assert!(items[3].is_none());
    }

    #[test]
    fn a_tool_wears_and_breaks_a_plain_item_is_used_up() {
        let mut host = World::default();
        let mut items: Items = vec![None; SLOTS];
        items[0] = Some(stack("minecraft:iron_axe", 1));
        // `max_damage` of an iron axe is 250.
        wear_held(&mut host, [0; 3], &mut items, 1);
        assert_eq!(items[0].as_ref().map(|s| s.damage), Some(1));
        items[0].as_mut().unwrap().damage = 249;
        wear_held(&mut host, [0; 3], &mut items, 1);
        assert!(items[0].is_none());
        assert_eq!(host.sounds, ["minecraft:entity.item.break"]);

        // A stick has no durability: `use_up` takes one.
        items[0] = Some(stack("minecraft:stick", 2));
        use_up(&mut host, [0; 3], &mut items, false);
        assert_eq!(items[0].as_ref().map(|s| s.count), Some(1));
        use_up(&mut host, [0; 3], &mut items, true);
        assert_eq!(items[0].as_ref().map(|s| s.count), Some(1));
        use_up(&mut host, [0; 3], &mut items, false);
        assert!(items[0].is_none());
        // A tool kept by its recipe doesn't wear (`keep_held_item`).
        items[0] = Some(stack("minecraft:iron_axe", 1));
        use_up(&mut host, [0; 3], &mut items, true);
        assert_eq!(items[0].as_ref().map(|s| s.damage), Some(0));
        use_up(&mut host, [0; 3], &mut items, false);
        assert_eq!(items[0].as_ref().map(|s| s.damage), Some(1));
    }

    #[test]
    fn what_a_used_item_leaves_behind_stays_with_the_deployer() {
        let mut host = World::default();
        let mut items: Items = vec![None; SLOTS];
        items[0] = Some(stack("minecraft:honey_bottle", 2));
        // The bottle goes beside the honey, then into the emptied hand.
        assert!(!use_up(&mut host, [0; 3], &mut items, false));
        assert_eq!(items[0].as_ref().map(|s| (&*s.item, s.count)), Some(("minecraft:honey_bottle", 1)));
        assert_eq!(items[1].as_ref().map(|s| &*s.item), Some("minecraft:glass_bottle"));
        assert!(use_up(&mut host, [0; 3], &mut items, false));
        assert_eq!(items[0].as_ref().map(|s| &*s.item), Some("minecraft:glass_bottle"));
    }

    #[test]
    fn what_the_fake_player_uses_comes_back_into_the_hand() {
        let mut host = World::default();
        let mut items: Items = vec![None; SLOTS];
        items[0] = Some(stack("minecraft:bucket", 1));
        let mut used = NativeFakeUse::default();
        used.consumed = true;
        used.held = Some(stack("minecraft:water_bucket", 1));
        used.other = vec![stack("minecraft:glass_bottle", 1)];
        take_back(&mut host, [0; 3], &mut items, used);
        assert_eq!(items[0].as_ref().map(|s| &*s.item), Some("minecraft:water_bucket"));
        assert_eq!(items[1].as_ref().map(|s| &*s.item), Some("minecraft:glass_bottle"));
    }
}
