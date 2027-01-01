//! A Clipboard on a block with settings (`ClipboardValueSettingsHandler`): a right click copies them, a left click pastes
//! them; on a placed Clipboard either adds its entries to the one in the hand. The names the settings go by are
//! `create_kinetics::rules::clipboard_values`; the settings are those of `value_box.rs`, a diode's inversion and a
//! Redstone Link's frequencies.
//!
//! A click is only noted down: the player's own hook can't change their inventory, so [`Hooks::level_tick_post`] does what it
//! asked for. A left click never reaches the server as one (the client would start to break the block); the client sends a
//! message of its own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::clipboard as pages;
use create_kinetics::rules::clipboard_values::{self as rules, Paste};
use create_kinetics::rules::contraption_controls::block_item_key;
use create_kinetics::rules::outliner::Outline;
use create_kinetics::rules::value_box::Slot;
use create_kinetics::rules::value_box_blocks::{self as table, BoxDef};
use create_kinetics::rules::value_box_board as board;
use create_kinetics::{Dir, Pos};

use super::{clipboard, diodes, filter, outliner, redstone_link, value_box};
use crate::compat::adapter::Adapter;
use crate::compat::{
    Compound, EquipmentSlot, Hooks, Host, ItemStack, LevelTickPostEvent, NativeInventoryKind, NativeServerPlayer,
    NetFromClientEvent, Tag, Text, TextExt,
};
use crate::util;

const GREEN: u32 = 0x55_FF55;
const RED: u32 = 0xFF_5555;
const WHITE: u32 = 0xFF_FFFF;
/// `GameType.ADVENTURE`.
const ADVENTURE: i32 = 2;
/// The outline of the block looked at.
const GROUP: &str = "clipboard";

struct Values;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Values)
}

/// What a player's click with a Clipboard asked for.
struct Ask {
    player: u128,
    pos: Pos,
    side: Dir,
    paste: bool,
}

static ASKED: Mutex<Vec<Ask>> = Mutex::new(Vec::new());

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Set while a punching Deployer clicks with a Clipboard: `leftClickToPaste`, for which Horizon has no fake player's action.
pub(super) static PUNCHED: AtomicBool = AtomicBool::new(false);

/// Whether a click with a Clipboard on `block` is the clipboard's.
pub(super) fn takes(block: &str) -> bool {
    block == clipboard::ID || rules::takes_clicks(block)
}

// --- the server's half ---------------------------------------------------------------------------------------

/// `rightClickToCopy`; the caller has seen the Clipboard in the main hand. Whether it takes the click.
pub(super) fn right_click(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos, face: Pos) -> bool {
    if player.sneaking || player.game_mode == util::SPECTATOR || !takes(&host.block(pos)) {
        return false;
    }
    if player.fake {
        // A Deployer's hand is there for this click only.
        if let Some(side) = Dir::from_normal(face) {
            answer(host, player, &Ask { player: player.uuid, pos, side, paste: PUNCHED.load(Ordering::Relaxed) });
        }
        return true;
    }
    if let Some(side) = Dir::from_normal(face)
        && util::first_click(&*host, player.uuid, pos)
    {
        lock(&ASKED).push(Ask { player: player.uuid, pos, side, paste: false });
    }
    true
}

fn read(tag: &Compound, key: &str) -> Option<Compound> {
    match util::get(tag, key) {
        Some(Tag::Compound(inner)) => Some(inner.clone()),
        _ => None,
    }
}

fn number(tag: &Compound, key: &str) -> Option<i32> {
    util::has(tag, key).then(|| crate::int(tag, key))
}

fn item_tag(stack: Option<ItemStack>) -> Tag {
    stack.map_or_else(|| Tag::Compound(Compound::new()), |stack| util::stack_tag(&stack))
}

/// `writeToClipboard` of everything the block has.
fn copy(host: &dyn Host, pos: Pos, block: &str, side: Dir) -> Compound {
    let mut out = Compound::new();
    let Some(entity) = host.mod_block_entity(pos) else { return out };
    for def in table::boxes(block) {
        let Some(key) = rules::key(block, def) else { continue };
        let mut tag = Compound::new();
        if let Some(behaviour) = def.behaviour().filter(|_| value_box::has_board(host, pos, block, def, side)) {
            let settings = board::settings_of(behaviour, &value_box::values_of(host, &entity.nbt, def, side));
            tag.insert(rules::VALUE.into(), Tag::Int(settings.value));
            tag.insert(rules::ROW.into(), Tag::Int(settings.row));
        }
        if def.is_filter() {
            tag.insert(rules::FILTER.into(), item_tag(value_box::filter_item(&entity.nbt, def, side)));
        }
        out.insert(key.into(), Tag::Compound(tag));
    }
    if rules::is_diode(block) {
        let inverted = host.block_property(pos, "inverted").as_deref() == Some("true");
        out.insert(rules::DIODE.into(), Tag::Compound(Compound::from([(rules::INVERTED.into(), Tag::Byte(i8::from(inverted)))])));
    }
    if rules::is_link(block) {
        let [first, last] = redstone_link::frequencies(&entity.nbt);
        let tag = Compound::from([(rules::FIRST.into(), item_tag(first)), (rules::LAST.into(), item_tag(last))]);
        out.insert(rules::LINK.into(), Tag::Compound(tag));
    }
    out
}

/// `readFromClipboard` of everything the block has: whether any of it was for it.
fn paste(host: &mut dyn Host, player: &NativeServerPlayer, pos: Pos, block: &str, side: Dir, copied: &Compound) -> bool {
    let mut any = false;
    for def in table::boxes(block) {
        let Some(tag) = rules::key(block, def).and_then(|key| read(copied, key)) else { continue };
        if !value_box::may_interact(def, host.mod_block_entity(pos).as_ref().map(|entity| &entity.nbt), Some(player.uuid)) {
            continue;
        }
        if let (Some(value), Some(row)) = (number(&tag, rules::VALUE), number(&tag, rules::ROW))
            && value_box::has_board(&*host, pos, block, def, side)
        {
            value_box::apply_settings(host, player.uuid, pos, block, def, side, board::Settings { row, value });
            any = true;
        }
        if def.is_filter() && util::has(&tag, rules::FILTER) && player.game_mode != ADVENTURE {
            let item = util::get(&tag, rules::FILTER).and_then(util::stack_of);
            any |= paste_filter(host, player, pos, block, def, side, item);
        }
    }
    if rules::is_diode(block)
        && let Some(tag) = read(copied, rules::DIODE).filter(|tag| util::has(tag, rules::INVERTED))
    {
        diodes::set_inverted(host, pos, util::boolean(&tag, rules::INVERTED));
        any = true;
    }
    if rules::is_link(block)
        && let Some(tag) = read(copied, rules::LINK).filter(|tag| util::has(tag, rules::FIRST) && util::has(tag, rules::LAST))
    {
        for (first, key) in [(true, rules::FIRST), (false, rules::LAST)] {
            redstone_link::set_frequency(host, pos, first, util::get(&tag, key).and_then(util::stack_of));
        }
        any = true;
    }
    any
}

/// `FilteringBehaviour.readFromClipboard`: a survival player pays for a List, Attribute or Package Filter with one of theirs
/// (one with nothing on it first) and gets back the one that was in the slot.
fn paste_filter(
    host: &mut dyn Host,
    player: &NativeServerPlayer,
    pos: Pos,
    block: &str,
    def: &BoxDef,
    side: Dir,
    item: Option<ItemStack>,
) -> bool {
    let Some(entity) = host.mod_block_entity(pos) else { return false };
    // A tunnel's side without an opening has no filter.
    if def.slot == Slot::BrassTunnelFilter && !value_box::with_props(&*host, pos, block, |p, _| def.slot.exists(p, side)) {
        return false;
    }
    if !value_box::accepts(&*host, def, item.as_ref()) {
        return false;
    }
    let pays = player.game_mode != util::CREATIVE;
    let is_filter = |stack: &ItemStack| filter::is_filter_item(&stack.item);
    let mut back = value_box::filter_item(&entity.nbt, def, side).filter(|old| pays && is_filter(old));
    if let Some(wanted) = item.as_ref().filter(|item| pays && is_filter(item)) {
        if back.as_ref().is_some_and(|old| old.item == wanted.item) {
            back = None;
        } else if !take_one(host, player.uuid, &wanted.item) {
            let name = Text::translate_with_fallback(format!("item.{}", wanted.item.replace(':', ".")), &*wanted.item, vec![]);
            let text = Text::translate_with_fallback(
                "create.logistics.filter.requires_item_in_inventory",
                "You need one of these with you: %s",
                vec![name.with_color(WHITE)],
            );
            host.action_bar(player.uuid, text.with_color(RED));
            util::create_sound(host, "deny", player.position, 1.0, 1.0);
            return false;
        }
    }
    if let Some(old) = back
        && let Some(rest) = host.give_stack(player.uuid, ItemStack { count: 1, ..old })
    {
        util::spawn_item(host, player.position, &rest, [0.0; 3], 0);
    }
    value_box::write_filter(host, pos, def, side, item.as_ref());
    true
}

/// Takes one `item` out of the player's inventory, one without data before one with.
fn take_one(host: &mut dyn Host, uuid: u128, item: &str) -> bool {
    let stacks = host.player_stacks(uuid).unwrap_or_default();
    let found = [true, false].iter().find_map(|plain| {
        stacks.iter().enumerate().find_map(|(slot, stack)| {
            let stack = stack.as_ref().filter(|stack| &*stack.item == item && stack.data().is_none() == *plain)?;
            Some((slot, stack.clone()))
        })
    });
    let Some((slot, stack)) = found else { return false };
    let rest = (stack.count > 1).then(|| ItemStack { count: stack.count - 1, ..stack.clone() });
    host.set_inventory_slot_typed(uuid, NativeInventoryKind::Player, slot, Some(&stack), rest).is_ok()
}

/// `interact`, on the server.
fn answer(host: &mut dyn Host, player: &NativeServerPlayer, ask: &Ask) {
    let Some(held) = host.held_stack(player.uuid).filter(clipboard::is_clipboard_item) else { return };
    let eye = [player.position[0], player.position[1] + f64::from(player.eye_height), player.position[2]];
    let centre = util::centre(ask.pos);
    if (0..3).map(|i| (eye[i] - centre[i]).powi(2)).sum::<f64>().sqrt() > value_box::REACH + 1.5 {
        return;
    }
    let block = host.block(ask.pos);
    if block == clipboard::ID {
        let mut content = clipboard::content_of_stack(&held);
        let placed = clipboard::content_of_block(&*host, ask.pos).unwrap_or_default();
        if rules::take_entries(&mut content, &placed) {
            keep(host, player, &held, clipboard::tag_with(&content, clipboard::copied(&held)));
        }
        say(host, player.uuid, "copied_from_clipboard", "Entries added from the other clipboard", vec![]);
        return;
    }
    let done = if ask.paste {
        match clipboard::copied(&held) {
            Some(copied) => paste(host, player, ask.pos, &block, ask.side, &copied),
            None => return,
        }
    } else {
        let copied = copy(&*host, ask.pos, &block, ask.side);
        let any = !copied.is_empty();
        if any {
            keep(host, player, &held, clipboard::tag_with(&clipboard::content_of_stack(&held), Some(copied)));
        }
        any
    };
    if done {
        let name = Text::translate_with_fallback(&block_item_key(&block), &block, vec![]).with_color(WHITE);
        let (key, english) = if ask.paste { ("pasted_to", "Settings put on %s") } else { ("copied_from", "Settings taken from %s") };
        say(host, player.uuid, key, english, vec![name]);
    }
}

fn say(host: &mut dyn Host, uuid: u128, key: &str, english: &str, args: Vec<Text>) {
    let text = Text::translate_with_fallback(format!("create.clipboard.{key}"), english, args);
    host.action_bar(uuid, text.with_color(GREEN));
}

/// Writes the content onto the clipboard in the player's hand.
fn keep(host: &mut dyn Host, player: &NativeServerPlayer, held: &ItemStack, content: Compound) {
    let mut written = held.clone();
    if host.set_component(&mut written, pages::COMPONENT, Tag::Compound(content)).is_ok() {
        let slot = usize::from(player.selected_slot);
        let _ = host.set_inventory_slot_typed(player.uuid, NativeInventoryKind::Player, slot, Some(held), Some(written));
    }
}

impl Hooks for Values {
    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != rules::CHANNEL {
            return;
        }
        let Some((paste, side)) =
            Paste::decode(event.data).and_then(|paste| Some((paste, *Dir::ALL.get(usize::from(paste.side))?)))
        else {
            return;
        };
        let mut asked = lock(&ASKED);
        if asked.iter().filter(|ask| ask.player == event.player).count() < 8 {
            asked.push(Ask { player: event.player, pos: paste.pos, side, paste: true });
        }
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() || lock(&ASKED).is_empty() {
            return;
        }
        let dimension = host.dimension();
        let players = host.server_players();
        // Those of players elsewhere wait for their own level, those of players who left go.
        let mut here = Vec::new();
        lock(&ASKED).retain_mut(|ask| match players.iter().find(|player| player.uuid == ask.player) {
            Some(player) if player.dimension == dimension => {
                here.push((player.clone(), Ask { ..*ask }));
                false
            }
            other => other.is_some(),
        });
        for (player, ask) in here {
            if !player.sneaking && player.game_mode != util::SPECTATOR {
                answer(host, &player, &ask);
            }
        }
    }
}

// --- the client's half -----------------------------------------------------------------------------------------

/// The block looked at with a Clipboard in the main hand, and the side.
struct Aim {
    pos: Pos,
    side: Dir,
    block: String,
    held: ItemStack,
}

fn aim(host: &dyn Host) -> Option<Aim> {
    if !host.playing() {
        return None;
    }
    let held = host.equipment(EquipmentSlot::MainHand).filter(clipboard::is_clipboard_item)?;
    let target = super::table_cloth::crosshair(host)?;
    let block = host.block(target.pos);
    let side = Dir::from_normal(target.face)?;
    takes(&block).then_some(Aim { pos: target.pos, side, block, held })
}

/// `readFromClipboard(.., simulate)`: whether something on the clipboard is for the block.
fn can_paste(host: &dyn Host, aim: &Aim) -> bool {
    let Some(copied) = clipboard::copied(&aim.held) else { return false };
    let has = |tag: &Compound, keys: &[&str]| keys.iter().all(|key| util::has(tag, key));
    table::boxes(&aim.block).iter().any(|def| {
        rules::key(&aim.block, def).and_then(|key| read(&copied, key)).is_some_and(|tag| {
            def.is_filter() && has(&tag, &[rules::FILTER])
                || has(&tag, &[rules::VALUE, rules::ROW]) && value_box::has_board(host, aim.pos, &aim.block, def, aim.side)
        })
    }) || rules::is_diode(&aim.block) && read(&copied, rules::DIODE).is_some_and(|tag| has(&tag, &[rules::INVERTED]))
        || rules::is_link(&aim.block) && read(&copied, rules::LINK).is_some_and(|tag| has(&tag, &[rules::FIRST, rules::LAST]))
}

/// The client's half of the right click: whether the clipboard takes it, so nothing is placed or opened.
pub(super) fn right_click_client(host: &dyn Host) -> bool {
    !host.sneaking() && aim(host).is_some()
}

/// `leftClickToPaste`: the click goes to the server as a message, and the block isn't dug.
pub(crate) fn interaction_key(
    client: &mut dyn mod_api::ClientHost,
    event: &mod_api::InteractionKeyMappingTriggeredEvent,
) -> mod_api::Flow {
    if event.key != mod_api::InteractionKey::Attack {
        return mod_api::Flow::Continue;
    }
    let found = {
        let host = Adapter::Client(&*client);
        aim(&host).filter(|aim| !host.sneaking() && (aim.block == clipboard::ID || clipboard::copied(&aim.held).is_some()))
    };
    let Some(aim) = found else { return mod_api::Flow::Continue };
    if event.attempt == mod_api::InteractionAttempt::Press {
        let side = Dir::ALL.iter().position(|dir| *dir == aim.side).unwrap_or(0) as u8;
        let _ = Adapter::ClientMut(client).net_send_to_server(rules::CHANNEL, &Paste { pos: aim.pos, side }.encode());
    }
    mod_api::Flow::Cancel
}

/// `clientTick`: the lines at the bottom of the screen; none leaves them to the value boxes.
pub(super) fn tip(host: &dyn Host) -> Option<Vec<String>> {
    let aim = aim(host)?;
    let lang = super::goggles::lang(host);
    let with_key = |key: &str, mapping: &str, name: &str| {
        let button = host.key_label(mapping).unwrap_or_else(|| name.to_owned());
        lang.tr(key, &[lang.translate(&button, &[])])
    };
    let used = |key: &str| with_key(key, "key.use", "key.mouse.right");
    let mut lines = vec![lang.tr("clipboard.actions", &[])];
    if aim.block == clipboard::ID {
        lines.push(used("clipboard.copy_other_clipboard"));
        return Some(lines);
    }
    if rules::can_copy(&aim.block) {
        lines.push(used("clipboard.to_copy"));
    }
    if can_paste(host, &aim) {
        lines.push(with_key("clipboard.to_paste", "key.attack", "key.mouse.left"));
    }
    (lines.len() > 1).then_some(lines)
}

/// `drawCustomBlockSelection`: the block a click would copy from is outlined in white.
pub(crate) fn client_tick(client: &dyn mod_api::ClientHost) {
    static SHOWN: Mutex<bool> = Mutex::new(false);
    let host = Adapter::Client(client);
    let marked = aim(&host).filter(|aim| aim.block == clipboard::ID || rules::can_copy(&aim.block));
    let boxes = marked.map(|aim| outliner::boxes_at(&host, aim.pos)).unwrap_or_default();
    let mut shown = lock(&SHOWN);
    if *shown || !boxes.is_empty() {
        let outline = |(id, (low, high)): (usize, ([f64; 3], [f64; 3]))| Outline::around(id as u64, low, high, WHITE, 1.0 / 64.0);
        *shown = !boxes.is_empty();
        outliner::show_here(GROUP, boxes.into_iter().enumerate().map(outline).collect());
    }
}
