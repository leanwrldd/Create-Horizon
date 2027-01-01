//! Table Cloths and the Shopping List (`TableClothBlock`, `TableClothBlockEntity`, `TableClothFilteringBehaviour`, `TableClothRenderer`,
//! `ShoppingListItem`, `AllShapes.TABLE_CLOTH`): a cloth lays up to four items out for show, or, once it has been programmed at a Stock
//! Ticker, is a shop: each click adds one order to the buyer's Shopping List, which the shopkeeper at the ticker turns into a sale
//! (`stock_ticker.rs`). The rules are `rules::table_cloth` (the list, the shop click, the display, what hangs over the edge);
//! this is the blocks (the sixteen colours and the Andesite, Brass and Copper Table Covers), their saved form, the Shopping List item
//! and its hooks. The price tag is a value box (`value_box.rs`).
//!
//! How it works here:
//! - Right-click a cloth with an item (the main hand) to lay it out, up to four; with an empty hand to take the last one back.
//! - Click a shopkeeper with a cloth in hand and put an order together, then place that cloth: it becomes your shop, facing you, its
//!   goods the order, its address the order's. Click the price tag with the price item (the owner only; any item but a filter or a
//!   Shopping List), and hold the button on it for the amount per order.
//! - Right-click a shop with an empty hand (or a Shopping List) to add one order to a list. The shopkeeper at the ticker has to be there
//!   (a mob on a Seat beside the ticker, or a Blaze Burner), as in Create. Right-click the ticker with the list to pay and order.
//! - Sneak-click with a Shopping List in hand to throw it away.
//!
//! Known differences from Create:
//! - The block has no `entity` state (every cloth keeps a block entity).
//! - The part that hangs down in front of the block below is in cells the game never asks the cloth about (Create's `BigOutlines`
//!   patches the game's pick). [`aimed`] finds it: the outline, the value box, the goggles' strip and the use button go by it; mining
//!   doesn't, so a dig there is at the block behind, and so is placing another cloth.
//! - A list keys a cloth by its block position (Create's Y is "pixel perfect").

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::sync::atomic::{AtomicUsize, Ordering};

use create_kinetics::rules::package::Summary;
use create_kinetics::rules::redstone_requester::AutoRequestData;
use create_kinetics::rules::item_strip::{Shop, Shown, Strip};
use create_kinetics::rules::table_cloth::{self as rules, BlockUse, Cloth, ClothView, DisplayUse, ShopClick, ShopUse, ShoppingList};
use create_kinetics::{Dir, Pos};
use crate::compat::{
    BlockEntityEvent, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    Adapter, BlockEntityDraw, ComponentTypesEvent, Compound, CrosshairBlock, DisplayContext, Flow, Hooks, Host, ItemStack,
    LevelTickPostEvent, LootDropsEvent, NativeInventoryKind, PlaceBlockEvent, RightClickBlockEvent,
    StandaloneModelsEvent, Tag, Text, TextExt, UseItemEvent, UseItemOnEvent, WorldPrimitivesEvent,
};

use super::chute_inv;
use super::logistics as network;
use super::package as items;
use super::stock_ticker;
use super::value_box;
use super::value_box_screen;
use crate::{int, util};

pub const SHOPPING_LIST: &str = "create:shopping_list";
const LIST: &str = "create:shopping_list";
const LIST_ADDRESS: &str = "create:shopping_list_address";

/// `TableClothBlockEntity.write`. The price tag is saved as any other filter (`chute_inv::write_filter`).
const ITEMS: &str = "Items";
const FACING: &str = "Facing";
const REQUEST: &str = "RequestData";
const OWNER: &str = "OwnerUUID";
/// Where the price was saved up to 0.1.0-beta7.
const PRICE_ITEM: &str = "PriceItem";
const PRICE_COUNT: &str = "PriceCount";

const TAG_TOP: &str = "create:block/table_cloth/price_tag_top";
const TAG_SIDE: &str = "create:block/table_cloth/price_tag_side";

struct Cloths;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Cloths)
}

fn lock<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The shop a cloth was placed with, until its block entity ticks and takes it: its data, the owner and the way it faces.
static INITIAL: LazyLock<Mutex<BTreeMap<(String, Pos), (AutoRequestData<ItemStack>, u128, Dir)>>> = LazyLock::new(Mutex::default);
static INITIAL_COUNT: AtomicUsize = AtomicUsize::new(0);
/// The lists a click took out of a buyer's hotbar and the one it gave: an inventory can't be written in its player's own click, so
/// the level's tick does it.
static OWED: Mutex<Vec<Owed>> = Mutex::new(Vec::new());

struct Owed {
    player: u128,
    taken: Vec<(usize, ItemStack)>,
    given: Option<ItemStack>,
}

fn tell(host: &mut dyn Host, uuid: u128, key: &'static str, english: &str, colour: Option<u32>) {
    let line = Text::translate_with_fallback(key, english, vec![]);
    host.action_bar(uuid, match colour {
        Some(rgb) => line.with_color(rgb),
        None => line,
    });
}

pub use rules::is_cloth;

// --- the Shopping List item ------------------------------------------------------------------------------------

fn freq_tag(freq: u128) -> Tag {
    network::freq_tag(freq)
}

fn freq_from(tag: Option<&Tag>) -> u128 {
    match tag {
        Some(Tag::IntArray(ints)) if ints.len() == 4 => create_kinetics::rules::stock_link::freq_from_ints([ints[0], ints[1], ints[2], ints[3]]),
        _ => 0,
    }
}

/// `ShoppingListItem.getList`.
pub fn list_of(stack: &ItemStack) -> Option<ShoppingList> {
    if &*stack.item != SHOPPING_LIST {
        return None;
    }
    let tag = stack.data()?.other(LIST)?;
    let purchases = match tag.get("purchases") {
        Some(Tag::List(list)) => list
            .iter()
            .filter_map(|entry| {
                let Some(Tag::IntArray(at)) = entry.get("pos") else {
                    return None;
                };
                let count = match entry.get("count") {
                    Some(Tag::Int(count)) => *count,
                    _ => return None,
                };
                Some(rules::Purchase { cloth: [*at.first()?, *at.get(1)?, *at.get(2)?], count })
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(ShoppingList { purchases, shop_owner: freq_from(tag.get("shop_owner")), shop_network: freq_from(tag.get("shop_network")) })
}

/// `ShoppingListItem.getAddress`.
pub fn address_of(stack: &ItemStack) -> String {
    match stack.data().and_then(|data| data.other(LIST_ADDRESS)) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        _ => String::new(),
    }
}

/// `ShoppingListItem.saveList` on a new Shopping List.
pub fn list_item(host: &dyn Host, list: &ShoppingList, address: &str) -> ItemStack {
    let mut stack = ItemStack { item: SHOPPING_LIST.into(), count: 1, damage: 0, extra: None };
    let mut tag = Compound::new();
    let purchases = list
        .purchases
        .iter()
        .map(|purchase| {
            let mut entry = Compound::new();
            entry.insert("pos".into(), Tag::IntArray(purchase.cloth.to_vec()));
            entry.insert("count".into(), Tag::Int(purchase.count));
            Tag::Compound(entry)
        })
        .collect();
    tag.insert("purchases".into(), Tag::List(purchases));
    tag.insert("shop_owner".into(), freq_tag(list.shop_owner));
    tag.insert("shop_network".into(), freq_tag(list.shop_network));
    let _ = host.set_component(&mut stack, LIST, Tag::Compound(tag));
    let _ = host.set_component(&mut stack, LIST_ADDRESS, Tag::String(address.into()));
    stack
}

/// What a list's baking reads of the cloth at `pos` (`TableClothBlockEntity`): none when there is none.
pub fn cloth_view(host: &mut dyn Host, pos: Pos) -> Option<ClothView<ItemStack>> {
    if !is_cloth(&host.block(pos)) {
        return None;
    }
    host.mod_block_entity(pos).map(|entity| read(&entity.nbt).view())
}

/// The views of every cloth the lists name, for the rules' lookups.
fn views_of(host: &mut dyn Host, lists: &[&ShoppingList]) -> BTreeMap<Pos, ClothView<ItemStack>> {
    let mut map = BTreeMap::new();
    for list in lists {
        for purchase in &list.purchases {
            if let std::collections::btree_map::Entry::Vacant(slot) = map.entry(purchase.cloth)
                && let Some(view) = cloth_view(host, purchase.cloth)
            {
                slot.insert(view);
            }
        }
    }
    map
}

/// `ShoppingList.bakeEntries(level, null)`: the goods and the payment.
pub fn bake(host: &mut dyn Host, list: &ShoppingList) -> (Summary<ItemStack>, Summary<ItemStack>) {
    let views = views_of(host, &[list]);
    list.bake_entries(None, &|pos| views.get(&pos).cloned())
}

// --- the saved form -----------------------------------------------------------------------------------------------

fn facing_value(dir: Dir) -> i32 {
    match dir {
        Dir::South => 0,
        Dir::West => 1,
        Dir::North => 2,
        _ => 3,
    }
}

fn facing_of(value: i32) -> Dir {
    [Dir::South, Dir::West, Dir::North, Dir::East][value.rem_euclid(4) as usize]
}

use network::{request_of as data_of, request_tag as data_tag};

/// `TableClothBlockEntity.read`.
fn read(nbt: &Compound) -> Cloth<ItemStack> {
    let mut cloth = Cloth::default();
    cloth.manually_added_items = util::stacks_of(nbt, ITEMS).iter().map(items::key).collect();
    if util::has(nbt, FACING) {
        cloth.facing = facing_of(int(nbt, FACING));
    }
    if let Some(tag) = util::get(nbt, REQUEST) {
        cloth.request_data = data_of(tag);
    }
    cloth.owner = match util::get(nbt, OWNER) {
        Some(tag @ Tag::IntArray(_)) => Some(freq_from(Some(tag))),
        _ => None,
    };
    if util::has(nbt, value_box::FILTER) {
        let price = chute_inv::filter_of(nbt);
        cloth.price_item = price.item.map(|stack| items::key(&stack));
        cloth.price_count = price.amount.count.max(1);
    } else {
        cloth.price_item = util::get(nbt, PRICE_ITEM).and_then(util::stack_of).map(|stack| items::key(&stack));
        cloth.price_count = int(nbt, PRICE_COUNT).max(1);
    }
    cloth
}

/// `isShop`.
pub(super) fn is_shop(nbt: &Compound) -> bool {
    read(nbt).is_shop()
}

/// `owner`.
pub(super) fn owner(nbt: &Compound) -> Option<u128> {
    read(nbt).owner
}

/// `facing`.
pub(super) fn facing(nbt: &Compound) -> Dir {
    if util::has(nbt, FACING) { facing_of(int(nbt, FACING)) } else { Dir::South }
}

/// `sideOccluded` (`TableClothBlockEntity.lazyTick`): the front is covered, by a cloth beside this one or a block in front of the one
/// below, and the price tag lies on top.
pub(super) fn side_occluded(host: &dyn Host, pos: Pos, nbt: &Compound) -> bool {
    // A Ponder scene's blocks aren't in the world.
    if crate::ponder::is_stand_in(nbt) {
        return false;
    }
    let facing = facing(nbt);
    let front = util::add(pos, facing.normal());
    is_cloth(&host.block(front)) || crate::belt::face_full(host, util::add(front, Dir::Down.normal()), facing.opposite())
}

/// What lies on a cloth, which drops with it (`TableClothBlockEntity.destroy`).
pub(super) fn laid_out(nbt: &Compound) -> Vec<ItemStack> {
    read(nbt).manually_added_items
}

/// `AutoRequestData.writeToItem`: the item of a shop keeps its order.
pub(super) fn item_components(pos: Pos, nbt: &Compound) -> Option<(&'static str, Tag)> {
    let cloth = read(nbt);
    cloth.is_shop().then(|| {
        (create_kinetics::rules::logistics_item::REQUEST_COMPONENT, data_tag(&cloth.request_data.write_to_item(pos)))
    })
}

/// `TableClothBlockEntity.write`: whether anything differed.
fn store(nbt: &mut Compound, cloth: &Cloth<ItemStack>) -> bool {
    let mut wanted: Vec<(&str, Option<Tag>)> = vec![
        (ITEMS, Some(util::stacks_tag(&cloth.manually_added_items))),
        (FACING, Some(Tag::Int(facing_value(cloth.facing)))),
        (REQUEST, Some(data_tag(&cloth.request_data))),
        (OWNER, cloth.owner.map(freq_tag)),
        (value_box::FILTER, Some(cloth.price_item.as_ref().map_or_else(|| Tag::Compound(Compound::new()), util::stack_tag))),
        (value_box::FILTER_AMOUNT, Some(Tag::Int(cloth.price_count))),
        (value_box::UP_TO, Some(Tag::Byte(0))),
        (PRICE_ITEM, None),
        (PRICE_COUNT, None),
    ];
    let mut changed = false;
    for (key, value) in wanted.drain(..) {
        match value {
            Some(value) => {
                if util::differs(nbt, key, &value) {
                    util::put(nbt, key, value);
                    changed = true;
                }
            }
            None => {
                if util::has(nbt, key) {
                    util::remove(nbt, key);
                    changed = true;
                }
            }
        }
    }
    changed
}

fn save(host: &mut dyn Host, pos: Pos, cloth: &Cloth<ItemStack>) {
    host.change_mod_block_entity(pos, &mut |entity| {
        store(&mut entity.nbt, cloth);
    });
    host.block_entity_sync(pos);
}

// --- using a cloth -------------------------------------------------------------------------------------------------------

/// `TableClothBlockEntity.useShop`.
fn use_shop(host: &mut dyn Host, uuid: u128, pos: Pos, cloth: &Cloth<ItemStack>, held: Option<ItemStack>) {
    let stacks = host.player_stacks(uuid).unwrap_or_default();
    let hotbar: Vec<(usize, ItemStack, ShoppingList)> = stacks
        .iter()
        .take(rules::HOTBAR)
        .enumerate()
        .filter_map(|(slot, stack)| {
            let stack = stack.as_ref()?;
            list_of(stack).map(|list| (slot, stack.clone(), list))
        })
        .collect();
    let hotbar_lists: Vec<(usize, ShoppingList)> = hotbar.iter().map(|(slot, _, list)| (*slot, list.clone())).collect();
    let held_list = held.as_ref().map(list_of);
    let ticker = cloth.request_data.ticker_pos(pos);
    let ticker_freq = if host.block(ticker) == network::STOCK_TICKER {
        host.mod_block_entity(ticker).and_then(|entity| network::freq_of(&entity.nbt))
    } else {
        None
    };
    let keeper_network = ticker_freq.filter(|_| stock_ticker::keeper_present(host, ticker));
    let summary = ticker_freq.map(|freq| network::summary(host, freq, false));
    let mut all: Vec<&ShoppingList> = hotbar_lists.iter().map(|(_, list)| list).collect();
    if let Some(Some(list)) = &held_list {
        all.push(list);
    }
    let views = views_of(host, &all);
    let (cleared, outcome) = rules::use_shop(&ShopClick {
        cloth_pos: pos,
        cloth,
        held: held_list.as_ref().map(Option::as_ref),
        hotbar_lists: &hotbar_lists,
        keeper_network,
        summary: summary.as_ref(),
        cloth_at: &|at| views.get(&at).cloned(),
    });
    // The lists in the hotbar are taken out of the inventory whatever came of the click.
    let taken = cleared
        .into_iter()
        .filter_map(|slot| hotbar.iter().find(|(s, _, _)| *s == slot).map(|(_, stack, _)| (slot, stack.clone())))
        .collect();
    let centre = util::centre(pos);
    let given = match outcome {
        ShopUse::Refused { why, give_back } => {
            let (key, english, colour) = why.line();
            tell(host, uuid, key, english, colour);
            util::create_sound(host, "deny", centre, 0.5, 1.0);
            give_back.map(|list| {
                let address = hotbar.iter().find(|(_, _, l)| *l == list).map(|(_, stack, _)| address_of(stack)).unwrap_or_default();
                list_item(&*host, &list, &address)
            })
        }
        ShopUse::Listed { list, address, limited_stock, started_new_list } => {
            if limited_stock {
                tell(host, uuid, "create.stock_keeper.limited_stock", "Stock limit reached", Some(RED));
            } else {
                util::create_sound(host, "confirm_2", centre, 0.5, 1.0);
                if started_new_list {
                    let (key, english) = ("create.stock_keeper.use_list_to_add_purchases", "Use this list to add more to your purchase");
                    tell(host, uuid, key, english, Some(0xEE_EEEE));
                    host.play_sound("minecraft:item.book.page_turn", centre, 2, 1.0, 1.5);
                }
            }
            Some(list_item(&*host, &list, &address))
        }
    };
    lock(&OWED).push(Owed { player: uuid, taken, given });
}

const RED: u32 = 0xFF_5555;

/// What a click on a shop owes its buyer: the old lists go, and the new one comes to an empty main hand, else into the inventory.
fn settle(host: &mut dyn Host, owed: Owed) {
    let uuid = owed.player;
    for (slot, stack) in &owed.taken {
        let _ = host.set_inventory_slot_typed(uuid, NativeInventoryKind::Player, *slot, Some(stack), None);
    }
    let Some(list) = owed.given else { return };
    let player = host.server_players().into_iter().find(|player| player.uuid == uuid);
    let hand = player.as_ref().map(|player| usize::from(player.selected_slot)).filter(|_| host.held_stack(uuid).is_none());
    if let Some(slot) = hand
        && host.set_inventory_slot_typed(uuid, NativeInventoryKind::Player, slot, None, Some(list.clone())).is_ok()
    {
        return;
    }
    if let Some(rest) = host.give_stack(uuid, list)
        && let Some(player) = player
    {
        util::spawn_item(host, player.position, &rest, [0.0; 3], 0);
    }
}

/// `BlueprintOverlayRenderer.displayClothShop`: the price and the goods of the shop at `pos`.
pub(super) fn strip(host: &mut dyn Host, uuid: u128, pos: Pos) -> Option<Strip> {
    if !is_cloth(&host.block(pos)) {
        return None;
    }
    let cloth = read(&host.mod_block_entity(pos)?.nbt);
    let held = host.held_stack(uuid);
    if !cloth.is_shop() || held.as_ref().is_some_and(|stack| &*stack.item == "create:clipboard") {
        return None;
    }
    let list = held.as_ref().and_then(list_of);
    let view = cloth.view();
    let ticker = cloth.request_data.ticker_pos(pos);
    let freq = (host.block(ticker) == network::STOCK_TICKER)
        .then(|| host.mod_block_entity(ticker))
        .flatten()
        .and_then(|entity| network::freq_of(&entity.nbt));
    let summary = freq.map(|freq| network::summary(host, freq, false));
    let others = list.as_ref().map(|list| {
        let views = views_of(host, &[list]);
        list.bake_entries(Some(pos), &|at| views.get(&at).cloned()).0
    });
    let stock = rules::stock_level_for_trade(&view.goods, summary.as_ref(), others.as_ref());
    let purchases = list.map_or(0, |list| list.purchases_from(pos));
    let shown = |stack: &ItemStack, count: i32| Shown { item: stack.item.to_string(), count: count.max(0) as u32 };
    let price = view.payment_item.as_ref().map(|item| shown(item, view.payment_amount)).unwrap_or_default();
    let open = view.payment_item.is_some() && stock > i64::from(purchases);
    Some(Strip {
        ingredients: vec![(price, open)],
        results: view.goods.iter().map(|(item, count)| shown(item, *count as i32)).collect(),
        shop: Some(Shop { stock, purchases }),
        ..Strip::default()
    })
}

/// `BlueprintOverlayRenderer.displayShoppingList`: the price and the goods of the list in hand, for the shopkeeper at `ticker`.
pub(super) fn total(host: &mut dyn Host, uuid: u128, ticker: Pos) -> Option<Strip> {
    let list = host.held_stack(uuid).as_ref().and_then(list_of)?;
    let freq = network::freq_of(&host.mod_block_entity(ticker)?.nbt)?;
    if freq != list.shop_network {
        return None;
    }
    let (goods, price) = bake(host, &list);
    let carried = host.player_stacks(uuid).unwrap_or_default();
    let shown = |(stack, count): &(ItemStack, u32)| Shown { item: stack.item.to_string(), count: *count };
    let has = |(stack, count): &(ItemStack, u32)| {
        let same = |other: &&ItemStack| items::key(other) == *stack;
        carried.iter().flatten().filter(same).map(|other| other.count).sum::<u32>() >= *count
    };
    Some(Strip {
        ingredients: price.stacks_by_count().iter().map(|entry| (shown(entry), has(entry))).collect(),
        results: goods.stacks_by_count().iter().map(shown).collect(),
        shop: Some(Shop { stock: 1, purchases: 0 }),
        ..Strip::default()
    })
}

fn give(host: &mut dyn Host, uuid: u128, stack: ItemStack) {
    if let Some(rest) = host.give_stack(uuid, stack) {
        let at = host.acting_player().map_or([0.0; 3], |p| p.position);
        util::spawn_item(host, at, &rest, [0.0; 3], 0);
    }
}

/// `TableClothBlockEntity.use` for a cloth that isn't a shop.
fn use_display(host: &mut dyn Host, uuid: u128, pos: Pos, cloth: &mut Cloth<ItemStack>, held: Option<&ItemStack>, facing: Dir) {
    let key = held.map(items::key);
    match cloth.use_display(key.as_ref(), facing, false) {
        DisplayUse::Nothing => {}
        DisplayUse::Took { item, .. } => {
            give(host, uuid, item);
            host.play_sound("minecraft:entity.item_frame.remove_item", util::centre(pos), 2, 0.5, 1.0);
            save(host, pos, cloth);
        }
        DisplayUse::Put => {
            if let Some(stack) = held {
                host.take_items(&stack.item, 1);
            }
            host.play_sound("minecraft:entity.item_frame.add_item", util::centre(pos), 2, 0.5, 1.0);
            save(host, pos, cloth);
        }
    }
}

/// `TableClothBlock.useItemOn` for the main hand: `held` is what the player holds.
fn click(host: &mut dyn Host, pos: Pos, face: [i32; 3], held: Option<ItemStack>) -> Flow {
    let Some(player) = host.acting_player() else {
        return Flow::Continue;
    };
    let may_build = matches!(player.game_mode, util::SURVIVAL | util::CREATIVE);
    let Some(entity) = host.mod_block_entity(pos) else {
        return Flow::Continue;
    };
    let mut cloth = read(&entity.nbt);
    let has_entity = cloth.is_shop() || !cloth.manually_added_items.is_empty();
    let held_is_cloth = held.as_ref().map(|stack| is_cloth(&stack.item));
    match rules::block_use(face == [0, -1, 0], may_build, held_is_cloth.unwrap_or(false), player.sneaking, held.is_none(), has_entity) {
        BlockUse::PassToDefault | BlockUse::PlaceNext => Flow::Continue,
        BlockUse::Use { .. } => {
            if !util::first_click(&*host, player.uuid, pos) {
                return Flow::Cancel;
            }
            if cloth.is_shop() {
                use_shop(host, player.uuid, pos, &cloth, held);
            } else {
                let facing = create_kinetics::rules::deployer::horizontal_direction(player.yaw);
                use_display(host, player.uuid, pos, &mut cloth, held.as_ref(), facing);
            }
            Flow::Cancel
        }
    }
}

/// The use button on what hangs over the edge (`value_box.rs` checked where the player stands and that no box was hit).
pub(super) fn use_overhang(host: &mut dyn Host, pos: Pos, face: [i32; 3]) {
    let Some(player) = host.acting_player() else { return };
    let held = host.held_stack(player.uuid);
    if held.as_ref().is_some_and(|stack| &*stack.item == util::WRENCH) {
        util::wrench(host, pos, |_| {});
    } else {
        click(host, pos, face, held);
    }
}

// --- what the crosshair is on ------------------------------------------------------------------------------------------

/// What [`aimed`] last found, and for which look.
static AIMED: Mutex<Option<(Look, Option<CrosshairBlock>)>> = Mutex::new(None);

/// Where the player looks from, which way, how far to what the game found there, and the game time.
type Look = ([f64; 3], [f32; 2], Option<f64>, i64);

/// The cloth whose hanging part the player looks at, where the game's own pick doesn't find it (`BigOutlines.pick`).
fn aimed(host: &dyn Host) -> Option<CrosshairBlock> {
    let client = host.client_state()?;
    let eye = client.eye_position?;
    let game = host.new_client()?;
    let away = |point: [f64; 3]| (0..3).map(|i| (point[i] - eye[i]).powi(2)).sum::<f64>().sqrt();
    let before = match game.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { hit, .. }) => Some(away(hit.point)),
        Some(mod_api::CrosshairTarget::Entity { point, .. }) => Some(away(point)),
        _ => None,
    };
    let look: Look = (eye, [client.yaw, client.pitch], before, util::game_time(host));
    if let Some((last, found)) = &*lock(&AIMED)
        && *last == look
    {
        return found.clone();
    }
    let way = create_kinetics::rules::value_box::view_vector(f64::from(client.yaw), f64::from(client.pitch));
    let reach = || {
        let living = game.living(game.camera_entity()?)?;
        living.attribute_value(game, "minecraft:block_interaction_range").filter(|reach| reach.is_finite() && *reach > 0.0)
    };
    let reach = before.or_else(reach).unwrap_or(4.5);
    let found = rules::overhang(eye, way, reach, before, &|pos| is_cloth(&host.block(pos))).map(|(pos, at, side)| CrosshairBlock {
        pos,
        point: [0, 1, 2].map(|i| at[i] + f64::from(pos[i])),
        face: side.normal(),
    });
    *lock(&AIMED) = Some((look, found.clone()));
    found
}

/// `Minecraft.hitResult` of a block, with the cloths' hanging parts.
pub(super) fn crosshair(host: &dyn Host) -> Option<CrosshairBlock> {
    aimed(host).or_else(|| host.crosshair_block())
}

/// Whether the game's outline, on the block behind, gives way to the cloth's.
pub(crate) fn hides_block_outline(host: &dyn mod_api::ClientHost) -> bool {
    aimed(&Adapter::Client(host)).is_some()
}

/// The use button on a hanging part is the cloth's: the game would use the block behind.
pub(crate) fn interaction_key(client: &mut dyn mod_api::ClientHost, event: &mut mod_api::InteractionKeyMappingTriggeredEvent) -> mod_api::Flow {
    if event.key != mod_api::InteractionKey::Use {
        return mod_api::Flow::Continue;
    }
    let (at, boxed) = {
        let host = Adapter::Client(&*client);
        let Some(at) = aimed(&host) else { return mod_api::Flow::Continue };
        // A sneaking player's item and another cloth are placed, as on any block.
        if host.own_main_hand().is_some_and(|held| host.sneaking() || is_cloth(&held)) {
            return mod_api::Flow::Continue;
        }
        let boxed = value_box_screen::click(&host);
        (at, boxed)
    };
    if event.hand == mod_api::Hand::Main && !boxed {
        use create_kinetics::rules::value_box_input::{CHANNEL, Message};
        let side = Dir::ALL.iter().position(|dir| dir.normal() == at.face).unwrap_or(1) as u8;
        let _ = Adapter::ClientMut(client).net_send_to_server(CHANNEL, &Message::Overhang { pos: at.pos, side }.encode());
    }
    event.swing_hand = event.hand == mod_api::Hand::Main;
    mod_api::Flow::Cancel
}

/// `ShoppingListItem.appendHoverText` and `TableClothBlockItem.appendHoverText`, as far as `stack` is one of them.
pub(super) fn tooltip(host: &dyn Host, stack: &ItemStack) -> Vec<rules::Line> {
    let lang = super::goggles::lang(host);
    let named = |summary: &Summary<ItemStack>| -> Vec<(String, u32)> {
        summary.stacks_by_count().iter().map(|(item, count)| (lang.item_name(&item.item), *count)).collect()
    };
    if &*stack.item == SHOPPING_LIST {
        let baked = list_of(stack).map(|list| {
            let cloth_at = |pos| host.mod_block_entity(pos).filter(|entity| is_cloth(&entity.id)).map(|entity| read(&entity.nbt).view());
            let (goods, price) = list.bake_entries(None, &cloth_at);
            (named(&goods), named(&price))
        });
        return rules::tooltip(baked.as_ref().map(|(goods, price)| (&**goods, &**price)));
    }
    let Some(order) = network::stack_request(stack).filter(|_| is_cloth(&stack.item) || &*stack.item == network::REDSTONE_REQUESTER) else {
        return Vec::new();
    };
    let goods: Vec<(String, u32)> =
        order.encoded_request.stacks.iter().map(|(item, count)| (lang.item_name(&item.item), *count)).collect();
    rules::order_tooltip(is_cloth(&stack.item), &goods)
}

// --- the hooks ---------------------------------------------------------------------------------------------------------

impl Hooks for Cloths {
    /// `AllDataComponents.SHOPPING_LIST` and `SHOPPING_LIST_ADDRESS`.
    fn component_types(&self, event: &mut ComponentTypesEvent<'_>) {
        for id in [LIST, LIST_ADDRESS] {
            if !event.types.iter().any(|t| t == id) {
                event.types.push(id.to_owned());
            }
        }
    }

    fn block_entity(&self, _: &mut dyn Host, event: &mut BlockEntityEvent<'_>) -> Option<(String, Compound)> {
        is_cloth(event.block).then(|| (event.block.to_owned(), Compound::new()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if is_cloth(event.block) {
            event.ticks = true;
        }
    }

    /// `TableClothBlock.setPlacedBy`: a cloth placed after `/stock program` is that shop, owned by the placer, facing them.
    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        if !is_cloth(&event.stack.item) {
            return;
        }
        let Some(player) = host.acting_player() else {
            return;
        };
        // `AutoRequestData.readFromItem`: the shop the item carries.
        let Some(carried) = network::stack_request(event.stack) else {
            return;
        };
        let dimension = host.dimension().to_owned();
        let (data, message) = carried.read_from_item(&dimension, event.pos);
        let facing = create_kinetics::rules::deployer::horizontal_direction(player.yaw);
        {
            let mut initial = lock(&INITIAL);
            initial.insert((dimension, event.pos), (data, player.uuid, facing));
            INITIAL_COUNT.store(initial.len(), Ordering::Relaxed);
        }
        super::advancements::award_player(host, player.uuid, create_kinetics::rules::advancements::TABLE_CLOTH_SHOP);
        host.tell(
            player.uuid,
            Text::literal(
                match message {
                    create_kinetics::rules::redstone_requester::Message::KeeperConnected => "Item shop configured",
                    create_kinetics::rules::redstone_requester::Message::KeeperTooFarAway => {
                        "Item shop configured, but its Stock Ticker is too far away (128 blocks, same dimension)"
                    }
                }
                .to_owned(),
            ),
        );
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        if !is_cloth(&event.entity.id) {
            return;
        }
        // The price of a cloth saved before it was a value box.
        if util::has(&event.entity.nbt, PRICE_COUNT) {
            let cloth = read(&event.entity.nbt);
            store(&mut event.entity.nbt, &cloth);
            host.block_entity_sync(event.pos);
        }
        if INITIAL_COUNT.load(Ordering::Relaxed) == 0 {
            return;
        }
        let dimension = host.dimension().to_owned();
        let taken = {
            let mut initial = lock(&INITIAL);
            let taken = initial.remove(&(dimension, event.pos));
            INITIAL_COUNT.store(initial.len(), Ordering::Relaxed);
            taken
        };
        let Some((data, owner, facing)) = taken else {
            return;
        };
        let mut cloth = read(&event.entity.nbt);
        cloth.request_data = data;
        cloth.owner = Some(owner);
        cloth.facing = facing.opposite();
        store(&mut event.entity.nbt, &cloth);
        host.block_entity_sync(event.pos);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        is_cloth(&event.entity.id).then(|| event.entity.nbt.clone())
    }

    fn block_entity_render_bounding_box(&self, _: &dyn Host, event: &mut crate::compat::BlockEntityRenderBoundingBoxEvent<'_>) {
        if is_cloth(event.block) {
            *event.bounds = [-1.0, -1.0, -1.0, 2.0, 2.0, 2.0];
        }
    }

    /// `TableClothRenderer`: the goods of a shop (the first four), else the items laid out, round the middle of the cloth.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        if !is_cloth(event.block) {
            return;
        }
        let cloth = read(&event.entity.nbt);
        let shown: Vec<ItemStack> = if cloth.is_shop() {
            cloth.request_data.encoded_request.stacks.iter().take(rules::MANUAL_ITEMS).map(|(key, _)| key.clone()).collect()
        } else {
            cloth.manually_added_items.clone()
        };
        let yaw = 180.0 - facing_yaw(cloth.facing);
        let draw = &mut *event.draw;
        if cloth.is_shop() {
            let model = if side_occluded(host, event.pos, &event.entity.nbt) { TAG_TOP } else { TAG_SIDE };
            draw.push();
            draw.rotate_about(UP, yaw, CENTRE);
            host.draw_model(draw, model, 0xFF_FFFF);
            draw.pop();
        }
        // Flat items stand up and turn to the camera, or in a Ponder scene to the front.
        let centre = util::centre(event.pos);
        let camera = host.new_client().and_then(|client| client.camera()).filter(|_| !crate::ponder::is_stand_in(&event.entity.nbt));
        let to_camera = camera.map(|camera| {
            (centre[0] - camera.position[0]).atan2(centre[2] - camera.position[2]).to_degrees() as f32 + 180.0
        });
        let count = shown.len();
        for (i, stack) in shown.iter().enumerate() {
            draw.push();
            draw.rotate_about(UP, yaw, CENTRE);
            draw.translate([0.5, 3.0 / 16.0, 0.5]);
            if count > 1 {
                let turn = i as f32 * (360.0 / count as f32) + 45.0;
                draw.rotate_about(UP, turn, [0.0; 3]);
                draw.translate([0.0, if i % 2 == 0 { -0.005 } else { 0.0 }, 5.0 / 16.0]);
                draw.rotate_about(UP, -turn, [0.0; 3]);
            }
            draw_good(host, draw, stack, to_camera.map(|to_camera| to_camera - yaw));
            draw.pop();
        }
        draw.still();
    }

    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        let pos = event.pos;
        if !is_cloth(&host.block(pos)) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.game_mode == util::SPECTATOR || host.held_stack(player.uuid).is_some() {
            return Flow::Continue;
        }
        click(host, pos, event.face, None)
    }

    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let pos = event.pos;
        if !is_cloth(&host.block(pos)) {
            return Flow::Continue;
        }
        if &*event.stack.item == util::WRENCH {
            return util::wrench(host, pos, |_| {});
        }
        click(host, pos, event.face, Some(event.stack.clone()))
    }

    /// `ShoppingListItem.use`: sneaking throws the list away.
    fn use_item(&self, host: &mut dyn Host, event: &mut UseItemEvent<'_>) -> Flow {
        if &*event.stack.item != SHOPPING_LIST {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if !rules::discards_list(true, player.sneaking) {
            return Flow::Continue;
        }
        if util::click_repeated_anywhere(&*host, player.uuid) {
            return Flow::Cancel;
        }
        let at = [player.position[0] as i32, player.position[1] as i32, player.position[2] as i32];
        util::click_taken(&*host, player.uuid, at);
        items::shrink_held(player.uuid, SHOPPING_LIST);
        tell(host, player.uuid, "create.table_cloth.shopping_list_discarded", "Shopping list discarded", None);
        host.play_sound("minecraft:item.book.page_turn", player.position, 7, 1.0, 1.0);
        Flow::Cancel
    }

    /// `TableClothBlock.getDrops`: a shop's cloth keeps the order.
    fn loot_drops(&self, host: &mut dyn Host, event: &mut LootDropsEvent<'_>) {
        let Some((pos, _)) = event.context.block else {
            return;
        };
        for drop in event.drops.iter_mut().filter(|drop| is_cloth(&drop.item)) {
            if network::stack_request(drop).is_none()
                && let Some(nbt) = super::removed::data_of(&*host, pos, &drop.item)
                && let Some((id, value)) = item_components(pos, &nbt)
            {
                let _ = host.set_component(drop, id, value);
            }
        }
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        let owed = std::mem::take(&mut *lock(&OWED));
        for owed in owed {
            settle(host, owed);
        }
    }

    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend([TAG_TOP.to_owned(), TAG_SIDE.to_owned()]);
    }

    /// The outline of a cloth looked at by its hanging part, as the game draws any other block's.
    fn world_primitives(&self, host: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        if !host.window() || host.client_state().is_none_or(|client| client.gui_hidden) {
            return;
        }
        if let Some(at) = aimed(host) {
            let corner = |from: usize| [0, 1, 2].map(|i| f64::from(at.pos[i]) + rules::OUTLINE[from + i]);
            event.primitives.box_outline(corner(0), corner(3), 0x66_000000, 2.0);
        }
    }
}

const UP: [f32; 3] = [0.0, 1.0, 0.0];
const CENTRE: [f32; 3] = [0.5; 3];

/// `DepotRenderer.renderItem` with `alwaysUpright`: a block a little over the cloth, any other item on its edge, turned by `turn`.
fn draw_good(host: &dyn Host, draw: &mut BlockEntityDraw, stack: &ItemStack, turn: Option<f32>) {
    // Stands in for `BakedModel.isGui3d`: an item that is also a block.
    if host.default_state(&stack.item).is_some() {
        draw.translate([0.0, 1.0 / 16.0, 0.0]);
        draw.scale([0.755; 3]);
    } else {
        draw.rotate_about(UP, turn.unwrap_or(180.0), [0.0; 3]);
        draw.translate([0.0, 3.0 / 32.0, -1.0 / 16.0]);
        draw.scale([0.5; 3]);
    }
    host.draw_item(draw, stack, DisplayContext::Fixed, None, 0);
}

/// `Direction.toYRot`.
fn facing_yaw(dir: Dir) -> f32 {
    match dir {
        Dir::South => 0.0,
        Dir::West => 90.0,
        Dir::North => 180.0,
        _ => 270.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_nineteen_cloths_are_cloths() {
        assert!(is_cloth("create:red_table_cloth"));
        assert!(is_cloth("create:andesite_table_cloth"));
        assert!(!is_cloth("create:shopping_list"));
        assert!(!is_cloth("minecraft:red_table_cloth"));
    }

    #[test]
    fn a_facing_is_saved_as_the_two_d_data_value() {
        for dir in [Dir::South, Dir::West, Dir::North, Dir::East] {
            assert_eq!(facing_of(facing_value(dir)), dir);
        }
        assert_eq!(facing_value(Dir::North), 2);
        assert_eq!(facing_of(-1), Dir::East);
    }

    #[test]
    fn a_cloth_survives_being_saved_and_read() {
        let mut cloth: Cloth<ItemStack> = Cloth::default();
        let key = |id: &str| ItemStack { item: id.into(), count: 1, damage: 0, extra: None };
        cloth.manually_added_items = vec![key("minecraft:apple"), key("minecraft:bread")];
        cloth.facing = Dir::West;
        cloth.owner = Some(0x1234_5678_u128 << 40);
        cloth.price_item = Some(key("minecraft:gold_nugget"));
        cloth.price_count = 5;
        cloth.request_data.encoded_request.stacks = vec![(key("create:cogwheel"), 3)];
        cloth.request_data.encoded_target_address = "Shipping".into();
        cloth.request_data.target_offset = [1, 0, -4];
        cloth.request_data.target_dim = "minecraft:overworld".into();
        cloth.request_data.is_valid = true;
        let mut nbt = Compound::new();
        assert!(store(&mut nbt, &cloth));
        assert!(!store(&mut nbt, &cloth));
        assert_eq!(read(&nbt), cloth);
        // A price saved before it was a value box is read, and then saved as one.
        for key in [value_box::FILTER, value_box::FILTER_AMOUNT, value_box::UP_TO] {
            util::remove(&mut nbt, key);
        }
        util::put(&mut nbt, PRICE_ITEM, util::stack_tag(&key("minecraft:gold_nugget")));
        util::put(&mut nbt, PRICE_COUNT, Tag::Int(5));
        assert_eq!(read(&nbt), cloth);
        store(&mut nbt, &cloth);
        assert!(!util::has(&nbt, PRICE_ITEM) && !util::has(&nbt, PRICE_COUNT));
        assert_eq!(read(&nbt), cloth);
        // The item of the broken shop names its ticker by where it stands.
        let (_, order) = item_components([10, 64, -3], &nbt).expect("a shop");
        assert_eq!(data_of(&order).target_offset, [11, 64, -7]);
        assert_eq!(laid_out(&nbt).len(), 2);
        // An owner that is not set is not saved.
        cloth.owner = None;
        store(&mut nbt, &cloth);
        assert!(!util::has(&nbt, OWNER));
        assert_eq!(read(&nbt).owner, None);
    }
}
