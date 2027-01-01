//! The Factory Gauge's screens (`FactoryPanelScreen`, `FactoryPanelSetItemScreen`, `FactoryPanelConfigurationPacket`) on the kit
//! (`screen_kit.rs`): the settings of a panel that watches an item, and the choice of an item for one that doesn't. The server sends what
//! the panel has, again when it changed, and applies what the screen says. The layout, the clicks and the wire are
//! `create_kinetics::rules::gauge_screen`; the gauge is `factory_gauge.rs`; its "connect" and "move" buttons go on in `gauge_connect.rs`.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::address_box::{Anchor, Ask};
use create_kinetics::rules::factory_gauge::{Configuration, PanelPosition};
use create_kinetics::rules::gauge_screen::{
    self as rules, Click, Connect, Edit, Input, Recipe, Screen, SetItem, Spot, View, ADDRESS_COLOUR, BOTTOM, CELLS, CONNECT_CHANNEL,
    EDIT_CHANNEL, ICON_ADD, ICON_CRAFT, ICON_MOVE, ITEM, LINK_SLOT, OPEN_CHANNEL, RECIPE, SET_CHANNEL, SET_INVENTORY_CHANNEL,
    SET_ITEM, SET_OPEN_CHANNEL, TITLE_COLOUR, TITLE_X, VIEW_CHANNEL,
};
use create_kinetics::rules::gui_textures::{I_CONFIRM, I_TRASH, PLAYER_INVENTORY};
use create_kinetics::rules::item_screen::INVENTORY_SLOTS;
use create_kinetics::rules::requester_screen::{encode_inventory, visible_text};
use create_kinetics::rules::trains::station_screen::Rect;
use create_kinetics::rules::ui_sounds::{self, UiSound};
use create_kinetics::rules::{package as package_rules, vanilla_recipes};

use crate::compat::serde_json::Value;
use crate::compat::{Hooks, Host, ItemStack, NativeServerPlayer, NetFromClientEvent, NetFromServerEvent, PlayerTickEvent};
use crate::util;

use super::address_box::AddressBox;
use super::factory_gauge as gauge;
use super::package as items;
use super::screen_kit::{self as kit, Ctx, ModScreen};
use super::{crafter_recipes, gauge_connect, redstone_link, soundscape};

/// How often (in ticks) an open screen's view is looked at again.
const EVERY: i64 = 10;
/// Said once when a screen has closed.
const OVER: &str = "over";
/// `BlockEntityConfigurationPacket.maxRange`.
const RANGE: f64 = 20.0;
const CRAFTING: &str = "minecraft:crafting";

struct Screens;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Screens)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// --- the server's half ----------------------------------------------------------------------------------------------------

/// A player's open screen.
struct Session {
    dimension: &'static str,
    at: PanelPosition,
    /// The set-item screen.
    choosing: bool,
    /// The last text sent.
    sent: String,
}

static SESSIONS: Mutex<Option<HashMap<u128, Session>>> = Mutex::new(None);
/// What the clients said, until the player's own tick.
static INBOX: Mutex<Option<HashMap<u128, Vec<(String, String)>>>> = Mutex::new(None);

/// Opens the settings of the panel at `at` for `uuid`.
pub(super) fn open(host: &mut dyn Host, uuid: u128, at: PanelPosition) {
    let Some(text) = view_of(host, &at).map(|view| view.encode()) else { return };
    let message = format!("{}\n{text}", rules::panel_text(&at));
    start(host, uuid, at, OPEN_CHANNEL, &message, text);
}

/// Opens the choice of an item for the panel at `at`.
pub(super) fn open_item(host: &mut dyn Host, uuid: u128, at: PanelPosition) {
    let text = inventory_of(host, uuid);
    start(host, uuid, at, SET_OPEN_CHANNEL, &text, text.clone());
}

fn start(host: &mut dyn Host, uuid: u128, at: PanelPosition, channel: &str, message: &str, sent: String) {
    if host.net_send_to_player(uuid, channel, message.as_bytes()).is_err() {
        return;
    }
    let session = Session { dimension: host.dimension(), at, choosing: channel == SET_OPEN_CHANNEL, sent };
    lock(&SESSIONS).get_or_insert_default().insert(uuid, session);
    lock(&INBOX).get_or_insert_default().remove(&uuid);
}

fn inventory_of(host: &dyn Host, uuid: u128) -> String {
    let stacks = host.player_stacks(uuid).unwrap_or_default();
    let picture: Vec<Option<(String, u32)>> =
        (0..INVENTORY_SLOTS).map(|i| stacks.get(i).and_then(Option::as_ref).map(|s| (s.item.to_string(), s.count))).collect();
    encode_inventory(&picture)
}

/// What the screen shows of the panel at `at`.
fn view_of(host: &dyn Host, at: &PanelPosition) -> Option<View> {
    let (panel, restocker) = gauge::panel_at(host, at)?;
    let watched: Vec<Option<ItemStack>> =
        panel.targeted_by.iter().map(|c| gauge::panel_at(host, &c.from).and_then(|(source, _)| source.filter)).collect();
    let id = |stack: &Option<ItemStack>| stack.as_ref().map(|s| s.item.to_string()).unwrap_or_default();
    Some(View {
        restocker,
        item: id(&panel.filter),
        address: panel.recipe_address.clone(),
        output: panel.recipe_output as i32,
        expiry: panel.promise_clearing_interval,
        promised: panel.last_reported_promises,
        links: !panel.targeted_by_links.is_empty(),
        crafting: !panel.active_crafting_arrangement.is_empty(),
        recipe: panel.filter.as_ref().and_then(|output| recipe_for(host, output, &watched)),
        inputs: panel
            .targeted_by
            .iter()
            .zip(&watched)
            .map(|(c, item)| Input { from: c.from, item: id(item), amount: c.amount })
            .collect(),
    })
}

type Asked = (usize, usize, String, Vec<String>);
/// The last recipe looked for: the open screens ask for the same one again and again.
static FOUND: Mutex<Option<(Asked, Option<Recipe>)>> = Mutex::new(None);

/// `FactoryPanelScreen.searchForCraftingRecipe`: the first crafting recipe for `output` that the inputs, and all of them, make.
fn recipe_for(host: &dyn Host, output: &ItemStack, inputs: &[Option<ItemStack>]) -> Option<Recipe> {
    if inputs.is_empty() {
        return None;
    }
    let table = host.recipes_of_type(CRAFTING);
    let names: Vec<String> = inputs.iter().map(|s| s.as_ref().map(|s| s.item.to_string()).unwrap_or_default()).collect();
    let asked = (table.as_ptr() as usize, table.len(), output.item.to_string(), names.clone());
    if let Some((_, found)) = lock(&FOUND).as_ref().filter(|(key, _)| *key == asked) {
        return found.clone();
    }
    let found = table
        .iter()
        .filter(|recipe| recipe.json.pointer("/result/id").and_then(Value::as_str) == Some(&*output.item))
        .filter(|recipe| vanilla_recipes::can_be_automated(&recipe.id))
        .find_map(|recipe| arranged(host, &recipe.json, inputs, &names));
    *lock(&FOUND) = Some((asked, found.clone()));
    found
}

fn arranged(host: &dyn Host, json: &Value, inputs: &[Option<ItemStack>], names: &[String]) -> Option<Recipe> {
    let fits = |ingredient: &Value| -> Option<Vec<bool>> {
        let ingredient = crafter_recipes::ingredient(host, ingredient)?;
        Some(inputs.iter().map(|input| input.as_ref().is_some_and(|stack| ingredient.test(stack))).collect())
    };
    let mut cells = Vec::new();
    let size = match json.get("type").and_then(Value::as_str)? {
        "minecraft:crafting_shaped" => {
            let pattern = crafter_recipes::pattern_of(json)?;
            let key = json.get("key")?;
            for cell in &pattern.cells {
                cells.push(match cell {
                    Some(c) => Some(fits(key.get(c.to_string())?)?),
                    None => None,
                });
            }
            Some((pattern.width, pattern.height))
        }
        "minecraft:crafting_shapeless" => {
            for ingredient in json.get("ingredients")?.as_array()? {
                cells.push(Some(fits(ingredient)?));
            }
            None
        }
        _ => return None,
    };
    let makes = json.pointer("/result/count").and_then(Value::as_i64).unwrap_or(1) as i32;
    Some(Recipe { makes, grid: rules::arrange(size, &cells, names)? })
}

/// `BlockEntityConfigurationPacket`: near enough to `pos`, and allowed to build.
fn in_reach(player: &NativeServerPlayer, at: &PanelPosition, range: f64) -> bool {
    let centre = util::centre(at.pos);
    player.game_mode < 2 && (0..3).map(|i| (player.position[i] - centre[i]).powi(2)).sum::<f64>() < range * range
}

/// `FactoryPanelConfigurationPacket.applySettings`.
fn apply(host: &mut dyn Host, at: PanelPosition, edit: &Edit) {
    let Some((panel, _)) = gauge::panel_at(host, &at) else { return };
    let item = |from: &Option<PanelPosition>| -> ItemStack {
        from.filter(|from| panel.targeted_by.iter().any(|c| c.from == *from))
            .and_then(|from| gauge::panel_at(host, &from))
            .and_then(|(source, _)| source.filter)
            .unwrap_or_else(items::nothing)
    };
    let packet = Configuration {
        address: edit.address.clone(),
        input_amounts: edit.amounts.clone(),
        crafting_arrangement: edit.grid.iter().map(item).collect(),
        output_amount: edit.output as u32,
        promise_clearing_interval: edit.expiry,
        remove_connection: edit.remove,
        clear_promises: edit.clear_promises,
        reset: edit.reset,
        redstone_reset: edit.redstone_reset,
    };
    let mut effect = None;
    gauge::update_panel(host, &at, |panel| effect = Some(panel.apply_configuration(at, &packet)));
    if let Some(effect) = effect {
        gauge::apply_effect(host, at, &effect);
    }
}

/// `FactoryPanelSetItemMenu.saveData`: a copy of the stack in the player's own slot.
fn choose(host: &mut dyn Host, uuid: u128, at: PanelPosition, answer: &str) {
    let Some((slot, id)) = rules::read_answer(answer) else { return };
    let stacks = host.player_stacks(uuid).unwrap_or_default();
    let Some(stack) = stacks.get(slot).and_then(Option::as_ref).filter(|s| &*s.item == id) else { return };
    if gauge::watch(host, uuid, &at, stack) {
        host.play_sound("minecraft:entity.item_frame.add_item", util::centre(at.pos), 2, 0.25, 0.1);
    }
}

impl Hooks for Screens {
    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if !host.window() {
            return;
        }
        let Ok(text) = std::str::from_utf8(event.data) else { return };
        if event.channel == OPEN_CHANNEL {
            let Some((at, view)) = text.split_once('\n').and_then(|(at, view)| Some((rules::panel_of(at)?, View::decode(view)?))) else {
                return;
            };
            let ask = Ask::Gauge(rules::panel_text(&at));
            kit::open(host, Box::new(Settings { at, screen: Screen::new(view), suggest: AddressBox::new(&ask), close: false }));
        } else if event.channel == SET_OPEN_CHANNEL {
            kit::open(host, Box::new(Choice { set: SetItem::new(text), close: false }));
        }
    }

    /// What a screen says is kept for the player's own tick (a message arrives with no player swapped in).
    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if ![EDIT_CHANNEL, SET_CHANNEL, CONNECT_CHANNEL].contains(&event.channel) || event.data.len() > 4_000 {
            return;
        }
        if let Ok(text) = std::str::from_utf8(event.data) {
            let mut inbox = lock(&INBOX);
            let said = inbox.get_or_insert_default().entry(event.player).or_default();
            if said.len() < 32 {
                said.push((event.channel.to_owned(), text.to_owned()));
            }
        }
    }

    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let Some(player) = host.acting_player() else { return };
        let uuid = player.uuid;
        let said = lock(&INBOX).as_mut().and_then(|inbox| inbox.remove(&uuid)).unwrap_or_default();
        let session = |uuid: u128| lock(&SESSIONS).as_ref().and_then(|all| Some((all.get(&uuid)?.dimension, all.get(&uuid)?.at, all.get(&uuid)?.choosing)));
        let forget = |uuid: u128| lock(&SESSIONS).as_mut().and_then(|all| all.remove(&uuid));
        let mut fresh = false;
        for (channel, text) in said {
            if channel == CONNECT_CHANNEL {
                if let Some(ask) = Connect::decode(&text) {
                    gauge_connect::apply(host, &player, ask);
                }
                continue;
            }
            let Some((dimension, at, choosing)) = session(uuid) else { continue };
            if text == OVER {
                forget(uuid);
            } else if dimension != host.dimension() || !in_reach(&player, &at, RANGE) {
                continue;
            } else if channel == SET_CHANNEL && choosing {
                choose(host, uuid, at, &text);
            } else if channel == EDIT_CHANNEL
                && !choosing
                && let Some(edit) = Edit::decode(&text)
            {
                apply(host, at, &edit);
                fresh = true;
            }
        }
        if !fresh && util::game_time(&*host) % EVERY != 0 {
            return;
        }
        let Some((dimension, at, choosing)) = session(uuid) else { return };
        let text = if dimension != host.dimension() {
            None
        } else if choosing {
            Some(inventory_of(host, uuid))
        } else {
            view_of(host, &at).map(|view| view.encode())
        };
        let Some(text) = text else {
            forget(uuid);
            return;
        };
        let changed = lock(&SESSIONS).as_mut().and_then(|all| all.get_mut(&uuid)).is_some_and(|session| {
            let changed = session.sent != text;
            session.sent.clone_from(&text);
            changed
        });
        if changed {
            let channel = if choosing { SET_INVENTORY_CHANNEL } else { VIEW_CHANNEL };
            let _ = host.net_send_to_player(uuid, channel, text.as_bytes());
        }
    }
}

// --- the client's screens -------------------------------------------------------------------------------------------------

const DIM: u32 = 0x60_101010;
const PANEL: u32 = 0xFF_D8CCB4;
const FRAME: u32 = 0xFF_8C7A5E;
const HIGHLIGHT: u32 = 0x80_FFFFFF;
const PICKED: u32 = 0x60_FFD060;
const SELECTION: u32 = 0xA0_4C7FFF;
const CURSOR: u32 = 0xFF_D0D0D0;
const WHITE: u32 = 0xFF_FFFF;

fn say(c: &Ctx<'_>, key: &str, args: &[String]) -> String {
    super::goggles::lang(c.host).tr(&format!("gui.factory_panel.{key}"), args)
}

fn lines(c: &Ctx<'_>, keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| say(c, key, &[])).collect()
}

fn name(c: &Ctx<'_>, id: &str) -> String {
    super::goggles::lang(c.host).item_name(id)
}

/// `renderItemDecorations` with a number.
fn number(c: &mut Ctx<'_>, text: &str, x: i32, y: i32) {
    let width = c.text_width(text) as i32;
    c.text(text, x + 17 - width, y + 9, WHITE, true);
}

fn big_item(c: &mut Ctx<'_>, id: &str, x: i32, y: i32, size: i32) {
    c.host.item(c.batch, id, [x as f32, y as f32], size as f32);
}

/// A window's sheet, or a flat one where it is missing.
fn window(c: &mut Ctx<'_>, sheet: &create_kinetics::rules::gui_textures::Gui, x: i32, y: i32) {
    if !c.gui(sheet, x, y) {
        c.fill(x - 2, y - 2, sheet.w + 4, sheet.h + 4, FRAME);
        c.fill(x, y, sheet.w, sheet.h, PANEL);
    }
}

/// `FactoryPanelScreen`.
struct Settings {
    at: PanelPosition,
    screen: Screen,
    suggest: AddressBox,
    close: bool,
}

impl Settings {
    fn tooltip(&self, c: &Ctx<'_>, spot: Spot) -> Vec<String> {
        let s = &self.screen;
        let restocker = s.layout.restocker;
        let kind = if restocker { "restocker" } else { "recipe" };
        match spot {
            Spot::Confirm => lines(c, &["save_and_close"]),
            Spot::Delete => lines(c, &["reset"]),
            Spot::Connect => lines(c, &["connect_input"]),
            Spot::Relocate => lines(c, &["relocate"]),
            Spot::Craft => lines(c, &["activate_crafting"]),
            Spot::Links => lines(c, &["has_link_connections", "left_click_disconnect"]),
            Spot::Expiry => {
                let title = say(c, if s.expiry == -1 { "promises_do_not_expire" } else { "promises_expire_title" }, &[]);
                let lang = super::goggles::lang(c.host);
                vec![title, lang.tr("gui.scrollInput.scrollToModify", &[]), lang.tr("gui.scrollInput.shiftScrollsFaster", &[])]
            }
            Spot::NoInputs => lines(c, &["unconfigured_input", "unconfigured_input_tip", "unconfigured_input_tip_1"]),
            Spot::Input(_) if s.crafting => lines(c, &["crafting_input", "crafting_input_tip", "crafting_input_tip_1"]),
            Spot::Input(_) if restocker => {
                let mut tip = vec![say(c, "sending_item", &[name(c, &s.view.item)])];
                tip.extend(lines(c, &["sending_item_tip", "sending_item_tip_1"]));
                tip
            }
            Spot::Input(slot) => match s.view.inputs.get(slot).filter(|input| !input.item.is_empty()) {
                None => lines(c, &["empty_panel", "left_click_disconnect"]),
                Some(input) => {
                    let mut tip = vec![say(c, "sending_item", &[format!("{} x{}", name(c, &input.item), s.amounts[slot])])];
                    tip.extend(lines(c, &["scroll_to_change_amount", "left_click_disconnect"]));
                    tip
                }
            },
            Spot::Output => {
                let mut tip = vec![say(c, "expected_output", &[format!("{} x{}", name(c, &s.view.item), s.output)])];
                tip.extend(lines(c, &["expected_output_tip", "expected_output_tip_1"]));
                if !s.crafting {
                    tip.push(say(c, "expected_output_tip_2", &[]));
                }
                tip
            }
            Spot::Promises if s.view.promised == 0 => {
                let tip = format!("{kind}_promises_tip");
                lines(c, &["no_open_promises", &tip, &format!("{tip}_1"), "promise_prevents_oversending"])
            }
            Spot::Promises => {
                vec![say(c, "promised_items", &[]), format!("{} x{}", name(c, &s.view.item), s.view.promised), say(c, "left_click_reset", &[])]
            }
            Spot::Address if s.address.value().trim().is_empty() => {
                let tip = format!("{kind}_address");
                let mut tip = lines(c, &[&tip, &format!("{tip}_tip"), &format!("{tip}_tip_1")]);
                tip.push(super::goggles::lang(c.host).tr("gui.schedule.lmb_edit", &[]));
                tip
            }
            Spot::Address => vec![say(c, &format!("{kind}_address_given"), &[]), format!("'{}'", s.address.value())],
        }
    }
}

impl ModScreen for Settings {
    fn render(&mut self, c: &mut Ctx<'_>) {
        c.fill(0, 0, c.size[0], c.size[1], DIM);
        let s = &self.screen;
        let l = s.layout;
        let (left, top) = l.corner(c.size);
        if l.restocker {
            c.gui(&RECIPE, left, top - 16);
        }
        window(c, &l.background(), left, top);
        window(c, &BOTTOM, left, top + l.background().h);

        // The inputs, or the grid they craft in, and what comes back.
        if l.restocker {
            let at = l.input(0);
            c.item(&s.view.item, left + at.x, top + at.y);
        } else {
            for slot in 0..if s.crafting { CELLS } else { s.view.inputs.len() } {
                let Some(input) = s.shown(slot) else { continue };
                let item = &s.view.inputs[input].item;
                let (x, y) = (left + l.input(slot).x, top + l.input(slot).y);
                if item.is_empty() {
                    continue;
                }
                c.item(item, x, y);
                if !s.crafting {
                    number(c, &s.amounts[input].to_string(), x, y);
                }
            }
            let (x, y) = (left + l.output().x, top + l.output().y);
            if !s.view.item.is_empty() {
                c.item(&s.view.item, x, y);
                number(c, &s.output.to_string(), x, y);
            }
        }

        let title = say(c, if l.restocker { "title_as_restocker" } else { "title_as_recipe" }, &[]);
        let width = c.text_width(&title) as i32;
        c.text(&title, left + TITLE_X - width / 2, top + l.title_y(), TITLE_COLOUR, false);
        let [(gx, gy, gs), (ix, iy, is)] = l.preview();
        big_item(c, ITEM, left + gx, top + gy, gs);
        if !s.view.item.is_empty() {
            big_item(c, &s.view.item, left + ix, top + iy, is);
        }

        let button = |c: &mut Ctx<'_>, at: Rect, icon, green, label| c.icon_button(left + at.x, top + at.y, icon, true, green, label);
        button(c, l.confirm(), &I_CONFIRM, false, "OK");
        button(c, l.delete(), &I_TRASH, false, "X");
        if !l.restocker {
            button(c, l.connect(), &ICON_ADD, false, "+");
            button(c, l.relocate(), &ICON_MOVE, false, ">");
            if s.view.recipe.is_some() {
                button(c, l.craft(), &ICON_CRAFT, s.crafting, "#");
            }
        }

        if s.view.links {
            let (x, y) = (left + l.links().x, top + l.links().y);
            c.gui(&LINK_SLOT, x - 1, y - 1);
            c.item(redstone_link::ID, x, y);
        }
        c.text(&s.expiry_text(), left + l.expiry().x + 3, top + l.expiry().y + 4, 0xEE_EEEE, true);
        let (x, y) = (left + l.promises().x, top + l.promises().y);
        c.item(package_rules::default_box(), x, y);
        number(c, &s.view.promised.to_string(), x, y);

        // The address (`AddressEditBox`).
        let at = l.address();
        let (ax, ay) = (left + at.x, top + at.y);
        let chars: Vec<char> = s.address.value().chars().collect();
        let (start, end) = visible_text(&chars, s.address.cursor(), at.w as f32, &|text| c.text_width(text));
        let shown: String = chars[start..end].iter().collect();
        if s.address.is_selected() {
            c.fill(ax, ay - 1, c.text_width(&shown) as i32 + 1, 10, SELECTION);
        }
        c.text(&shown, ax, ay, ADDRESS_COLOUR, false);
        if s.address.focused {
            let before: String = chars[start..s.address.cursor().max(start)].iter().collect();
            c.fill(ax + c.text_width(&before) as i32, ay - 1, 1, 10, CURSOR);
        }

        let anchor = Anchor::below(ax, ay, at.w, at.h);
        let covered = self.suggest.draw(c.host, c.batch, &s.address, anchor, c.mouse);
        self.suggest.draw_hint(c.host, c.batch, anchor, c.mouse);
        let s = &self.screen;
        if let Some(spot) = s.spot(left, top, c.mouse).filter(|spot| !covered && (*spot != Spot::Address || !s.address.focused)) {
            let tip = self.tooltip(c, spot);
            c.tooltip(tip);
        }
    }

    fn click(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], button: i32, _: u32) {
        if self.suggest.click(&mut self.screen.address, mouse) {
            return;
        }
        let (left, top) = self.screen.layout.corner(size);
        let click = self.screen.click(left, top, mouse, button);
        if click != Click::Nothing {
            soundscape::ui_sound(UiSound { event: "minecraft:ui.button.click", volume: 0.25, pitch: 1.0 });
        }
        match click {
            Click::Nothing | Click::Pressed => {}
            Click::Send(edit) => kit::send(EDIT_CHANNEL, edit.encode()),
            Click::Close => self.close = true,
            Click::Connect | Click::Relocate => {
                gauge_connect::start(self.at, click == Click::Relocate);
                self.close = true;
            }
        }
    }

    fn scroll(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], dy: f64, modifiers: u32) {
        if self.suggest.scroll(mouse, dy) {
            return;
        }
        let (left, top) = self.screen.layout.corner(size);
        if dy != 0.0
            && let Some((state, min, max)) = self.screen.scroll(left, top, mouse, dy > 0.0, modifiers & kit::SHIFT != 0)
        {
            soundscape::ui_sound(ui_sounds::scroll_input(state, min, max));
        }
    }

    fn char_typed(&mut self, _: &dyn Host, c: char) {
        if self.screen.address.focused {
            self.screen.address.insert(c);
        }
    }

    fn key(&mut self, _: &dyn Host, key: &str, _: u32) -> bool {
        let address = &mut self.screen.address;
        if self.suggest.key(address, key) {
            return true;
        }
        if !address.focused || key == "key.keyboard.escape" {
            return false;
        }
        if key.ends_with("enter") {
            address.focus(false);
        } else {
            address.key(key);
        }
        true
    }

    fn net(&mut self, channel: &str, text: &str) {
        if channel == VIEW_CHANNEL
            && let Some(view) = View::decode(text)
        {
            self.screen.update(view);
        }
    }

    fn tick(&mut self, _: &dyn Host) {
        self.suggest.tick(&self.screen.address);
    }

    /// `removed()`.
    fn closing(&mut self) {
        kit::send(EDIT_CHANNEL, self.screen.edit().encode());
        kit::send(EDIT_CHANNEL, OVER.to_owned());
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}

/// `FactoryPanelSetItemScreen`.
struct Choice {
    set: SetItem,
    close: bool,
}

impl ModScreen for Choice {
    fn render(&mut self, c: &mut Ctx<'_>) {
        c.fill(0, 0, c.size[0], c.size[1], DIM);
        let (left, top) = rules::set_corner(c.size);
        window(c, &SET_ITEM, left + rules::SET_BACKGROUND_AT.0, top + rules::SET_BACKGROUND_AT.1);
        let (ix, iy) = (left + rules::SET_INVENTORY_AT.0, top + rules::SET_INVENTORY_AT.1);
        window(c, &PLAYER_INVENTORY, ix, iy);
        let inventory = super::goggles::lang(c.host).translate("container.inventory", &[]);
        c.text(&inventory, ix + 8, iy + 6, 0x40_4040, false);
        let title = say(c, "place_item_to_monitor", &[]);
        let width = c.text_width(&title) as i32;
        c.text(&title, left + rules::SET_TITLE.0 - width / 2, top + rules::SET_TITLE.1, TITLE_COLOUR, false);
        let (gx, gy, gs) = rules::SET_BLOCK_AT;
        big_item(c, ITEM, left + gx, top + gy, gs);
        let confirm = rules::set_confirm();
        c.icon_button(left + confirm.x, top + confirm.y, &I_CONFIRM, true, false, "OK");

        let mut tip = None;
        let ghost = rules::set_ghost();
        let slots = (0..INVENTORY_SLOTS).map(|slot| (rules::set_slot(slot), Some(slot), true));
        for (at, slot, own) in slots.chain([(ghost, self.set.ghost, false)]) {
            let (x, y) = (left + at.x, top + at.y);
            if let Some((id, count)) = slot.and_then(|slot| self.set.inventory.get(slot)?.clone()) {
                c.item(&id, x, y);
                if own && count > 1 {
                    number(c, &count.to_string(), x, y);
                }
                if own && self.set.carried == slot {
                    c.fill(x, y, 16, 16, PICKED);
                }
                if c.inside(x, y, 16, 16) && self.set.carried.is_none() {
                    tip = Some(vec![name(c, &id)]);
                }
            }
            if c.inside(x, y, 16, 16) {
                c.fill(x, y, 16, 16, HIGHLIGHT);
            }
        }
        if let Some(id) = self.set.carried.and_then(|slot| self.set.item(slot)) {
            let (x, y) = (c.mouse[0] as i32 - 8, c.mouse[1] as i32 - 8);
            c.item(id, x, y);
        } else if let Some(tip) = tip {
            c.tooltip(tip);
        }
    }

    fn click(&mut self, host: &dyn Host, size: [i32; 2], mouse: [f32; 2], _: i32, modifiers: u32) {
        let (left, top) = rules::set_corner(size);
        let shift = modifiers & kit::SHIFT != 0 || host.has_shift_down();
        self.close |= self.set.click(left, top, mouse, shift);
    }

    fn net(&mut self, channel: &str, text: &str) {
        if channel == SET_INVENTORY_CHANNEL {
            self.set.inventory = SetItem::new(text).inventory;
        }
    }

    fn closing(&mut self) {
        kit::send(SET_CHANNEL, self.set.answer());
        kit::send(SET_CHANNEL, OVER.to_owned());
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}
