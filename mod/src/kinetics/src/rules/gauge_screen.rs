//! The Factory Gauge's two screens (`FactoryPanelScreen`, `FactoryPanelSetItemScreen`, `FactoryPanelConfigurationPacket`): where
//! their parts are, what a click, the wheel and a crafting recipe do, and the messages between the server and the screen. An item is
//! its id in text. No game types: the glue is `machines/gauge_screen.rs`; the gauge is `factory_gauge.rs`.
//!
//! Known differences from Create, for the README:
//! - The address box suggests no destinations, as in `requester_screen`.
//! - The set-item screen shows a picture of the inventory and picks a copy from it, as in `item_screen`.

use super::factory_gauge::{PanelPosition, Slot};
use super::gui_textures::{Gui, gui, icon};
use super::item_screen::{ADDRESS_LENGTH, INVENTORY_SLOTS, LIST_SEP, PART_SEP, SEP};
use super::requester_screen::decode_inventory;
use super::trains::station_screen::{Rect, TextField};

/// The server opens the screen, keeps it up to date and gets what it says.
pub const OPEN_CHANNEL: &str = "create:gauge_open";
pub const VIEW_CHANNEL: &str = "create:gauge_view";
pub const EDIT_CHANNEL: &str = "create:gauge_edit";
/// The set-item screen: opened, its inventory again, and the item chosen.
pub const SET_OPEN_CHANNEL: &str = "create:gauge_item_open";
pub const SET_INVENTORY_CHANNEL: &str = "create:gauge_item_inventory";
pub const SET_CHANNEL: &str = "create:gauge_item";
/// The second click of a connection or a move (`FactoryPanelConnectionPacket`).
pub const CONNECT_CHANNEL: &str = "create:gauge_connect";

pub const RECIPE: Gui = gui("factory_gauge", 32, 0, 192, 96);
pub const RESTOCK: Gui = gui("factory_gauge", 32, 112, 192, 40);
pub const BOTTOM: Gui = gui("factory_gauge", 32, 176, 200, 64);
pub const SET_ITEM: Gui = gui("requester", 16, 160, 184, 88);
/// `FROGPORT_SLOT`, under the Redstone Link.
pub const LINK_SLOT: Gui = gui("frogport_and_mailbox", 26, 55, 18, 18);

pub const ICON_ADD: Gui = icon(0, 0);
pub const ICON_MOVE: Gui = icon(4, 12);
pub const ICON_CRAFT: Gui = icon(2, 0);

pub const TITLE_COLOUR: u32 = 0x3D_3C48;
pub const TITLE_X: i32 = 97;
pub const ADDRESS_COLOUR: u32 = 0x55_5555;
pub const ITEM: &str = "create:factory_gauge";

/// The number of a crafting grid's cells.
pub const CELLS: usize = 9;

fn square(x: i32, y: i32) -> Rect {
    Rect::new(x, y, 18, 18)
}

/// Where everything is, from the window's corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub restocker: bool,
}

impl Layout {
    pub fn background(self) -> Gui {
        if self.restocker { RESTOCK } else { RECIPE }
    }

    pub fn height(self) -> i32 {
        self.background().h + BOTTOM.h
    }

    pub fn corner(self, screen: [i32; 2]) -> (i32, i32) {
        ((screen[0] - BOTTOM.w) / 2, (screen[1] - self.height()) / 2)
    }

    pub fn title_y(self) -> i32 {
        if self.restocker { -12 } else { 4 }
    }

    pub fn address(self) -> Rect {
        Rect::new(36, self.height() - 51, 108, 10)
    }

    pub fn confirm(self) -> Rect {
        square(BOTTOM.w - 33, self.height() - 25)
    }

    pub fn delete(self) -> Rect {
        square(BOTTOM.w - 55, self.height() - 25)
    }

    pub fn expiry(self) -> Rect {
        Rect::new(97, self.height() - 24, 28, 16)
    }

    /// The box with the number of promised items.
    pub fn promises(self) -> Rect {
        Rect::new(68, self.height() - 24, 16, 16)
    }

    /// The Redstone Link, while one is connected.
    pub fn links(self) -> Rect {
        Rect::new(9, self.height() - 24, 16, 16)
    }

    pub fn connect(self) -> Rect {
        square(31, 47)
    }

    pub fn relocate(self) -> Rect {
        square(31, 67)
    }

    pub fn craft(self) -> Rect {
        square(31, 27)
    }

    /// An input's item (a cell of the grid while crafting).
    pub fn input(self, slot: usize) -> Rect {
        let (column, row) = (slot as i32 % 3, slot as i32 / 3);
        let (x, y) = if self.restocker { (88, 12) } else { (68 + column * 20, 28) };
        Rect::new(x, y + row * 20, 16, 16)
    }

    pub fn output(self) -> Rect {
        Rect::new(160, 48, 16, 16)
    }

    /// The gauge beside the window: its corner and size, then its item's.
    pub fn preview(self) -> [(i32, i32, i32); 2] {
        let down = if self.restocker { 0 } else { 60 };
        [(195, 55 + down, 64), (214, 68 + down, 26)]
    }
}

// --- what the server tells ------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub from: PanelPosition,
    /// The item that panel watches; empty for a panel that has none.
    pub item: String,
    pub amount: i32,
}

/// A crafting recipe the inputs make the output with: how many it makes, and which input is in each cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipe {
    pub makes: i32,
    pub grid: [Option<usize>; CELLS],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub restocker: bool,
    pub item: String,
    pub address: String,
    pub output: i32,
    /// `promiseClearingInterval`: minutes, 0 for half of one, -1 for never.
    pub expiry: i32,
    pub promised: u32,
    pub links: bool,
    /// Whether the gauge asks for the recipe's arrangement now.
    pub crafting: bool,
    pub inputs: Vec<Input>,
    pub recipe: Option<Recipe>,
}

pub fn panel_text(at: &PanelPosition) -> String {
    let slot = Slot::ALL.iter().position(|slot| *slot == at.slot).unwrap_or(0);
    format!("{},{},{},{slot}", at.pos[0], at.pos[1], at.pos[2])
}

pub fn panel_of(text: &str) -> Option<PanelPosition> {
    let n: Vec<i32> = text.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [x, y, z, slot] = n[..] else { return None };
    Some(PanelPosition { pos: [x, y, z], slot: *Slot::ALL.get(usize::try_from(slot).ok()?)? })
}

fn grid_text(grid: &[Option<usize>; CELLS]) -> String {
    grid.map(|cell| cell.map_or("-".to_owned(), |at| at.to_string())).join(",")
}

fn grid_of(text: &str) -> Option<[Option<usize>; CELLS]> {
    let cells: Vec<Option<usize>> = text.split(',').map(|cell| cell.parse().ok().filter(|at| *at < CELLS)).collect();
    cells.try_into().ok()
}

fn flag(on: bool) -> String {
    u8::from(on).to_string()
}

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(ADDRESS_LENGTH).collect()
}

impl View {
    pub fn encode(&self) -> String {
        let inputs: Vec<String> =
            self.inputs.iter().map(|i| [panel_text(&i.from), i.amount.to_string(), i.item.clone()].join(&PART_SEP.to_string())).collect();
        let recipe = self.recipe.as_ref().map_or(String::new(), |r| format!("{}{PART_SEP}{}", r.makes, grid_text(&r.grid)));
        [
            flag(self.restocker),
            self.item.clone(),
            self.address.clone(),
            self.output.to_string(),
            self.expiry.to_string(),
            self.promised.to_string(),
            flag(self.links),
            flag(self.crafting),
            inputs.join(&LIST_SEP.to_string()),
            recipe,
        ]
        .join(&SEP.to_string())
    }

    pub fn decode(text: &str) -> Option<View> {
        let parts: Vec<&str> = text.split(SEP).collect();
        let [restocker, item, address, output, expiry, promised, links, crafting, inputs, recipe] = parts[..] else { return None };
        let inputs = inputs
            .split(LIST_SEP)
            .filter(|input| !input.is_empty())
            .map(|input| {
                let p: Vec<&str> = input.split(PART_SEP).collect();
                let [from, amount, item] = p[..] else { return None };
                Some(Input { from: panel_of(from)?, amount: amount.parse().ok()?, item: item.to_owned() })
            })
            .collect::<Option<_>>()?;
        let recipe = recipe.split_once(PART_SEP).and_then(|(makes, grid)| Some(Recipe { makes: makes.parse().ok()?, grid: grid_of(grid)? }));
        Some(View {
            restocker: restocker == "1",
            item: item.to_owned(),
            address: clean(address),
            output: output.parse().ok()?,
            expiry: expiry.parse().ok()?,
            promised: promised.parse().ok()?,
            links: links == "1",
            crafting: crafting == "1",
            inputs,
            recipe,
        })
    }
}

// --- the crafting recipe ------------------------------------------------------------------------------------------------

/// `searchForCraftingRecipe`'s test and `convertRecipeToPackageOrderContext`: which input goes in each of the nine cells. `cells`
/// are the recipe's ingredients, each with whether every input's item fits it (none for an empty cell); `size` is a shaped recipe's
/// width and height. None when an ingredient has no input or an item isn't used.
pub fn arrange(size: Option<(usize, usize)>, cells: &[Option<Vec<bool>>], items: &[String]) -> Option<[Option<usize>; CELLS]> {
    let first = |fits: &Vec<bool>| fits.iter().zip(items).position(|(fits, item)| *fits && !item.is_empty());
    let mut used: Vec<&String> = Vec::new();
    for fits in cells.iter().flatten() {
        let item = &items[first(fits)?];
        if !used.contains(&item) {
            used.push(item);
        }
    }
    if used.is_empty() || items.iter().any(|item| !item.is_empty() && !used.contains(&item)) {
        return None;
    }
    let (width, height) = size.unwrap_or((cells.len().min(3), (cells.len() / 3 + 1).min(3)));
    let mut grid: Vec<Option<usize>> = Vec::new();
    if height == 1 {
        grid.extend([None; 3]);
    }
    if width == 1 {
        grid.push(None);
    }
    for (i, cell) in cells.iter().enumerate() {
        grid.push(cell.as_ref().and_then(first));
        if width < 3 && (i + 1) % width.max(1) == 0 {
            for _ in width..3 {
                if grid.len() < CELLS {
                    grid.push(None);
                }
            }
        }
    }
    grid.resize(CELLS, None);
    grid.try_into().ok()
}

// --- what the screen says ------------------------------------------------------------------------------------------------

/// `FactoryPanelConfigurationPacket`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub address: String,
    pub output: i32,
    pub expiry: i32,
    pub amounts: Vec<(PanelPosition, i32)>,
    /// The panel whose item is in each cell of the crafting grid; empty when it doesn't craft.
    pub grid: Vec<Option<PanelPosition>>,
    pub remove: Option<PanelPosition>,
    pub clear_promises: bool,
    pub reset: bool,
    pub redstone_reset: bool,
}

impl Edit {
    pub fn encode(&self) -> String {
        let list = |items: Vec<String>| items.join(&LIST_SEP.to_string());
        [
            self.address.clone(),
            self.output.to_string(),
            self.expiry.to_string(),
            list(self.amounts.iter().map(|(at, n)| format!("{}{PART_SEP}{n}", panel_text(at))).collect()),
            list(self.grid.iter().map(|at| at.as_ref().map_or("-".to_owned(), panel_text)).collect()),
            self.remove.as_ref().map(panel_text).unwrap_or_default(),
            flag(self.clear_promises),
            flag(self.reset),
            flag(self.redstone_reset),
        ]
        .join(&SEP.to_string())
    }

    /// The numbers are held to what the screen can set.
    pub fn decode(text: &str) -> Option<Edit> {
        let parts: Vec<&str> = text.split(SEP).collect();
        let [address, output, expiry, amounts, grid, remove, clear, reset, redstone] = parts[..] else { return None };
        let items = |text: &'_ str| -> Vec<String> { text.split(LIST_SEP).filter(|s| !s.is_empty()).map(str::to_owned).collect() };
        let amounts = items(amounts)
            .iter()
            .map(|item| {
                let (at, n) = item.split_once(PART_SEP)?;
                Some((panel_of(at)?, n.parse::<i32>().ok()?.clamp(0, MOST)))
            })
            .collect::<Option<_>>()?;
        let grid: Vec<Option<PanelPosition>> = items(grid).iter().map(|at| panel_of(at)).collect();
        Some(Edit {
            address: clean(address),
            output: output.parse::<i32>().ok()?.clamp(1, MOST),
            expiry: expiry.parse::<i32>().ok()?.clamp(-1, LONGEST),
            amounts,
            grid: if grid.len() == CELLS { grid } else { Vec::new() },
            remove: panel_of(remove),
            clear_promises: clear == "1",
            reset: reset == "1",
            redstone_reset: redstone == "1",
        })
    }
}

const MOST: i32 = 64;
/// `withRange(-1, 31)`, whose end is left out.
const LONGEST: i32 = 30;

// --- the open screen --------------------------------------------------------------------------------------------------------

/// What a click asks of the glue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Click {
    Nothing,
    /// A press that only changed the screen.
    Pressed,
    /// Say this to the server; the screen stays.
    Send(Box<Edit>),
    Close,
    /// Close, and look for the panel to connect.
    Connect,
    /// Close, and look for a place to move to.
    Relocate,
}

/// What the pointer is on, for the tooltip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Input(usize),
    /// The nine empty cells of a gauge without inputs.
    NoInputs,
    Output,
    Address,
    Promises,
    Links,
    Expiry,
    Confirm,
    Delete,
    Connect,
    Relocate,
    Craft,
}

pub struct Screen {
    pub view: View,
    pub layout: Layout,
    pub address: TextField,
    pub output: i32,
    pub expiry: i32,
    pub amounts: Vec<i32>,
    pub crafting: bool,
    pub reset: bool,
}

impl Screen {
    pub fn new(view: View) -> Screen {
        let mut address = TextField::new(ADDRESS_LENGTH);
        address.set(&view.address);
        Screen {
            layout: Layout { restocker: view.restocker },
            address,
            output: view.output,
            expiry: view.expiry,
            amounts: view.inputs.iter().map(|input| input.amount).collect(),
            crafting: view.crafting && view.recipe.is_some(),
            reset: false,
            view,
        }
    }

    /// `tick`: the numbers the player set stay unless an input came or went.
    pub fn update(&mut self, view: View) {
        if view.inputs.len() != self.view.inputs.len() {
            self.amounts = view.inputs.iter().map(|input| input.amount).collect();
            self.output = view.output;
            self.crafting &= view.recipe.is_some();
            self.view = view;
        } else {
            self.view.promised = view.promised;
            self.view.links = view.links;
        }
    }

    /// The input whose item is in cell `slot`, or that is the `slot`th.
    pub fn shown(&self, slot: usize) -> Option<usize> {
        if self.crafting {
            self.view.recipe.as_ref().and_then(|recipe| *recipe.grid.get(slot)?)
        } else {
            (slot < self.view.inputs.len()).then_some(slot)
        }
    }

    pub fn edit(&self) -> Edit {
        let inputs = &self.view.inputs;
        let recipe = self.view.recipe.as_ref().filter(|_| self.crafting);
        let amounts = inputs
            .iter()
            .enumerate()
            .map(|(i, input)| {
                let crafted = |recipe: &Recipe| recipe.grid.iter().flatten().filter(|at| inputs[**at].item == input.item).count() as i32;
                (input.from, recipe.map_or(self.amounts[i], crafted))
            })
            .collect();
        Edit {
            address: self.address.value().to_owned(),
            output: self.output,
            expiry: self.expiry,
            amounts,
            grid: recipe.map(|recipe| recipe.grid.iter().map(|cell| cell.map(|at| inputs[at].from)).collect()).unwrap_or_default(),
            remove: None,
            clear_promises: false,
            reset: self.reset,
            redstone_reset: false,
        }
    }

    pub fn spot(&self, left: i32, top: i32, mouse: [f32; 2]) -> Option<Spot> {
        let on = |rect: Rect| rect.contains(left, top, mouse);
        // `renderInputItem`: two pixels wider all round.
        let round = |rect: Rect| Rect::new(rect.x - 2, rect.y - 2, 20, 20);
        let l = self.layout;
        let buttons = [
            (l.confirm(), Spot::Confirm),
            (l.delete(), Spot::Delete),
            (l.expiry(), Spot::Expiry),
            (l.promises(), Spot::Promises),
            (l.address(), Spot::Address),
        ];
        if let Some((_, spot)) = buttons.into_iter().find(|(rect, _)| on(*rect)) {
            return Some(spot);
        }
        if self.view.links && on(l.links()) {
            return Some(Spot::Links);
        }
        if l.restocker {
            return on(round(l.input(0))).then_some(Spot::Input(0));
        }
        let buttons = [(l.connect(), Spot::Connect), (l.relocate(), Spot::Relocate), (l.craft(), Spot::Craft)];
        if let Some((_, spot)) = buttons.into_iter().find(|(rect, spot)| on(*rect) && (*spot != Spot::Craft || self.view.recipe.is_some())) {
            return Some(spot);
        }
        if on(Rect::new(l.output().x - 1, l.output().y - 1, 18, 18)) {
            return Some(Spot::Output);
        }
        let first = l.input(0);
        if !self.crafting && self.view.inputs.is_empty() && on(Rect::new(first.x, first.y, 60, 60)) {
            return Some(Spot::NoInputs);
        }
        let slots = if self.crafting { CELLS } else { self.view.inputs.len() };
        (0..slots).find(|slot| on(round(l.input(*slot)))).map(Spot::Input)
    }

    pub fn click(&mut self, left: i32, top: i32, mouse: [f32; 2], button: i32) -> Click {
        let spot = self.spot(left, top, mouse);
        // `AddressEditBox.mouseClicked`: the right button empties it, a click elsewhere lets go.
        if spot == Some(Spot::Address) {
            if button == 1 {
                self.address.set("");
            }
            self.address.focus(true);
            return Click::Nothing;
        }
        self.address.focus(false);
        if button != 0 {
            return Click::Nothing;
        }
        let send = |edit: Edit| Click::Send(Box::new(edit));
        match spot {
            Some(Spot::Input(slot)) if !self.crafting && !self.layout.restocker => match self.view.inputs.get(slot) {
                Some(input) => send(Edit { remove: Some(input.from), ..self.edit() }),
                None => Click::Nothing,
            },
            Some(Spot::Promises) => send(Edit { clear_promises: true, ..self.edit() }),
            Some(Spot::Links) => send(Edit { redstone_reset: true, ..self.edit() }),
            Some(Spot::Craft) => {
                self.crafting = !self.crafting;
                if let Some(recipe) = self.view.recipe.as_ref().filter(|_| self.crafting) {
                    self.output = recipe.makes;
                }
                Click::Pressed
            }
            Some(Spot::Confirm) => Click::Close,
            Some(Spot::Delete) => {
                self.reset = true;
                Click::Close
            }
            Some(Spot::Connect) => Click::Connect,
            Some(Spot::Relocate) => Click::Relocate,
            _ => Click::Nothing,
        }
    }

    /// The wheel: an amount by 1, or 10 with Shift; the time by 1, or 5. Some with the time's new state and range, for its sound.
    pub fn scroll(&mut self, left: i32, top: i32, mouse: [f32; 2], up: bool, shift: bool) -> Option<(i32, i32, i32)> {
        let sign = if up { 1 } else { -1 };
        let step = |amount: &mut i32| *amount = (*amount + sign * if shift { 10 } else { 1 }).clamp(1, MOST);
        match self.spot(left, top, mouse)? {
            Spot::Expiry => {
                let mut next = self.expiry + sign * if shift { 5 } else { 1 };
                if shift {
                    next -= next % 5;
                }
                let next = next.clamp(-1, LONGEST);
                let changed = next != self.expiry;
                self.expiry = next;
                return changed.then_some((next, -1, LONGEST));
            }
            Spot::Input(slot) if !self.crafting && !self.layout.restocker => {
                if self.view.inputs.get(slot).is_some_and(|input| !input.item.is_empty()) {
                    step(&mut self.amounts[slot]);
                }
            }
            Spot::Output if !self.crafting => step(&mut self.output),
            _ => {}
        }
        None
    }

    /// The time promises last, as its box shows it.
    pub fn expiry_text(&self) -> String {
        match self.expiry {
            -1 => " /".to_owned(),
            0 => "30s".to_owned(),
            minutes => format!("{minutes}m"),
        }
    }
}

// --- the set-item screen ----------------------------------------------------------------------------------------------------

pub const SET_WINDOW: (i32, i32) = (SET_ITEM.w, SET_ITEM.h + 108);
pub const SET_BACKGROUND_AT: (i32, i32) = (-5, 0);
pub const SET_INVENTORY_AT: (i32, i32) = (5, 94);
pub const SET_TITLE: (i32, i32) = (SET_ITEM.w / 2 - 5, 4);
/// The gauge beside it, three times its size.
pub const SET_BLOCK_AT: (i32, i32, i32) = (180, 48, 48);

pub fn set_confirm() -> Rect {
    square(SET_ITEM.w - 40, SET_ITEM.h - 25)
}

pub fn set_ghost() -> Rect {
    Rect::new(74, 28, 16, 16)
}

pub fn set_corner(screen: [i32; 2]) -> (i32, i32) {
    ((screen[0] - SET_WINDOW.0) / 2, (screen[1] - SET_WINDOW.1) / 2)
}

/// `addPlayerSlots(13, 112)`: the hotbar's nine, then the rows.
pub fn set_slot(slot: usize) -> Rect {
    let (column, row) = (slot as i32 % 9, slot as i32 / 9);
    Rect::new(13 + column * 18, if row == 0 { 112 + 58 } else { 112 + (row - 1) * 18 }, 16, 16)
}

/// `FactoryPanelSetItemMenu`: one ghost slot, filled with a copy of a stack of the inventory.
pub struct SetItem {
    pub inventory: Vec<Option<(String, u32)>>,
    /// The inventory slots whose items are in the ghost slot and on the cursor.
    pub ghost: Option<usize>,
    pub carried: Option<usize>,
}

impl SetItem {
    pub fn new(inventory: &str) -> SetItem {
        SetItem { inventory: decode_inventory(inventory), ghost: None, carried: None }
    }

    pub fn item(&self, slot: usize) -> Option<&str> {
        self.inventory.get(slot)?.as_ref().map(|(id, _)| id.as_str())
    }

    pub fn slot_at(left: i32, top: i32, mouse: [f32; 2]) -> Option<usize> {
        (0..INVENTORY_SLOTS).find(|slot| set_slot(*slot).contains(left, top, mouse))
    }

    /// True for the confirm button.
    pub fn click(&mut self, left: i32, top: i32, mouse: [f32; 2], shift: bool) -> bool {
        if set_confirm().contains(left, top, mouse) {
            return true;
        }
        if set_ghost().contains(left, top, mouse) {
            self.ghost = self.carried;
        } else if let Some(slot) = Self::slot_at(left, top, mouse) {
            let filled = Some(slot).filter(|slot| self.item(*slot).is_some());
            if !shift {
                self.carried = if self.carried.is_some() { None } else { filled };
            } else if filled.is_some() {
                self.ghost = filled;
            }
        }
        false
    }

    /// `saveData`: the slot and its item.
    pub fn answer(&self) -> String {
        self.ghost.and_then(|slot| Some(format!("{slot}{SEP}{}", self.item(slot)?))).unwrap_or_default()
    }
}

/// The server's half: the inventory slot and the item it must hold; None for an empty ghost slot.
pub fn read_answer(text: &str) -> Option<(usize, &str)> {
    let (slot, id) = text.split_once(SEP)?;
    Some((slot.parse().ok().filter(|slot| *slot < INVENTORY_SLOTS)?, id))
}

// --- connecting ------------------------------------------------------------------------------------------------------------------

/// `FactoryPanelConnectionPacket`: the gauge the screen was of, and what was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connect {
    Input { of: PanelPosition, from: PanelPosition },
    Link { of: PanelPosition, link: crate::Pos },
    Move { of: PanelPosition, to: PanelPosition },
}

impl Connect {
    pub fn encode(&self) -> String {
        let (word, a, b) = match self {
            Connect::Input { of, from } => ("input", of, *from),
            Connect::Link { of, link } => ("link", of, PanelPosition { pos: *link, slot: Slot::ALL[0] }),
            Connect::Move { of, to } => ("move", of, *to),
        };
        format!("{word} {} {}", panel_text(a), panel_text(&b))
    }

    pub fn decode(text: &str) -> Option<Connect> {
        let words: Vec<&str> = text.split(' ').collect();
        let [word, of, other] = words[..] else { return None };
        let (of, other) = (panel_of(of)?, panel_of(other)?);
        match word {
            "input" => Some(Connect::Input { of, from: other }),
            "link" => Some(Connect::Link { of, link: other.pos }),
            "move" => Some(Connect::Move { of, to: other }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, slot: usize) -> PanelPosition {
        PanelPosition { pos: [x, 64, -3], slot: Slot::ALL[slot] }
    }

    fn input(x: i32, item: &str, amount: i32) -> Input {
        Input { from: at(x, 0), item: item.to_owned(), amount }
    }

    fn view() -> View {
        View {
            item: "minecraft:piston".to_owned(),
            address: "Works; north".to_owned(),
            output: 1,
            expiry: -1,
            promised: 5,
            inputs: vec![input(1, "minecraft:oak_planks", 3), input(2, "minecraft:cobblestone", 4), input(3, "", 1)],
            ..View::default()
        }
    }

    fn middle(rect: Rect) -> [f32; 2] {
        [(rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32]
    }

    #[test]
    fn views_and_edits_read_back() {
        let mut view = view();
        assert_eq!(View::decode(&view.encode()), Some(view.clone()));
        view.recipe = Some(Recipe { makes: 4, grid: [Some(0), None, Some(1), None, None, None, Some(8), None, None] });
        assert_eq!(View::decode(&view.encode()), Some(view.clone()));
        view.inputs.clear();
        view.item.clear();
        assert_eq!(View::decode(&view.encode()), Some(view));

        let edit = Edit {
            address: "Works".to_owned(),
            output: 4,
            expiry: 30,
            amounts: vec![(at(1, 2), 3), (at(-7, 3), 64)],
            grid: vec![Some(at(1, 2)), None, None, None, None, None, None, None, None],
            remove: Some(at(1, 1)),
            clear_promises: true,
            reset: false,
            redstone_reset: true,
        };
        assert_eq!(Edit::decode(&edit.encode()), Some(edit.clone()));
        let bare = Edit { grid: Vec::new(), amounts: Vec::new(), remove: None, ..edit };
        assert_eq!(Edit::decode(&bare.encode()), Some(bare.clone()));
        // Numbers no screen sends are held in.
        let wild = Edit { output: 900, expiry: 99, ..bare };
        let held = Edit::decode(&wild.encode()).unwrap();
        assert_eq!((held.output, held.expiry), (64, 30));
        for connect in [Connect::Input { of: at(1, 1), from: at(2, 2) }, Connect::Link { of: at(1, 1), link: [4, 5, 6] }, Connect::Move { of: at(1, 1), to: at(9, 3) }] {
            assert_eq!(Connect::decode(&connect.encode()), Some(connect));
        }
    }

    #[test]
    fn a_recipe_is_laid_out_as_a_crafter_wants_it() {
        let items = ["planks".to_owned(), "stick".to_owned()];
        let planks = Some(vec![true, false]);
        let stick = Some(vec![false, true]);
        // A sword, one wide and three high, stands in the middle column.
        let cells = [planks.clone(), planks.clone(), stick.clone()];
        let grid = arrange(Some((1, 3)), &cells, &items).unwrap();
        assert_eq!(grid, [None, Some(0), None, None, Some(0), None, None, Some(1), None]);
        // Three in a row are in the middle row.
        let one = ["wheat".to_owned()];
        let wheat = Some(vec![true]);
        let grid = arrange(Some((3, 1)), &[wheat.clone(), wheat.clone(), wheat], &one).unwrap();
        assert_eq!(grid, [None, None, None, Some(0), Some(0), Some(0), None, None, None]);
        // Two by two leaves the right column free.
        let grid = arrange(Some((2, 2)), &[planks.clone(), planks.clone(), None, stick.clone()], &items).unwrap();
        assert_eq!(grid, [Some(0), Some(0), None, None, Some(1), None, None, None, None]);
        // An ingredient without an input, and an input without a use.
        assert_eq!(arrange(None, &[Some(vec![false, false])], &items), None);
        assert_eq!(arrange(None, std::slice::from_ref(&planks), &items), None);
        assert!(arrange(None, &[planks, stick], &items).is_some());
    }

    #[test]
    fn clicks_and_the_wheel_do_what_creates_screen_does() {
        let mut screen = Screen::new(view());
        let l = screen.layout;
        assert_eq!((l.height(), l.corner([640, 360])), (160, (220, 100)));
        screen.scroll(0, 0, middle(l.input(1)), true, true);
        screen.scroll(0, 0, middle(l.input(2)), true, true);
        screen.scroll(0, 0, middle(l.output()), false, false);
        assert_eq!((screen.amounts.clone(), screen.output), (vec![3, 14, 1], 1));
        assert_eq!(screen.scroll(0, 0, middle(l.expiry()), true, false), Some((0, -1, 30)));
        assert_eq!(screen.expiry_text(), "30s");
        let Click::Send(edit) = screen.click(0, 0, middle(l.input(0)), 0) else { panic!() };
        assert_eq!((edit.remove, edit.amounts[1].1), (Some(at(1, 0)), 14));
        // The view without that input starts over; a new count of promises alone doesn't.
        let mut now = view();
        now.promised = 9;
        screen.update(now.clone());
        assert_eq!((screen.view.promised, screen.amounts[1]), (9, 14));
        now.inputs.remove(0);
        screen.update(now);
        assert_eq!(screen.amounts, [4, 1]);
        assert_eq!(screen.click(0, 0, middle(l.connect()), 0), Click::Connect);
        assert_eq!(screen.click(0, 0, middle(l.links()), 0), Click::Nothing);
        assert_eq!(screen.click(0, 0, middle(l.delete()), 0), Click::Close);
        assert!(screen.edit().reset);
    }

    #[test]
    fn crafting_sets_the_amounts_from_the_grid() {
        let mut view = view();
        view.inputs.pop();
        view.recipe = Some(Recipe { makes: 2, grid: [Some(0), Some(0), Some(0), Some(1), None, Some(1), None, None, None] });
        let mut screen = Screen::new(view);
        assert!(!screen.crafting && screen.edit().grid.is_empty());
        assert_eq!(screen.click(0, 0, middle(screen.layout.craft()), 0), Click::Pressed);
        let edit = screen.edit();
        assert_eq!((edit.output, edit.amounts[0].1, edit.amounts[1].1), (2, 3, 2));
        assert_eq!((edit.grid[3], edit.grid[4]), (Some(at(2, 0)), None));
        // Its cells aren't inputs to take away or change.
        assert_eq!(screen.click(0, 0, middle(screen.layout.input(0)), 0), Click::Nothing);
        screen.scroll(0, 0, middle(screen.layout.input(0)), true, false);
        assert_eq!(screen.amounts, [3, 4]);
    }

    #[test]
    fn a_restocker_has_one_item_and_no_connections() {
        let screen = Screen::new(View { restocker: true, item: "minecraft:coal".to_owned(), expiry: -1, output: 1, ..View::default() });
        let l = screen.layout;
        assert_eq!((l.height(), l.title_y(), l.input(0).x), (104, -12, 88));
        assert_eq!(screen.spot(0, 0, middle(l.input(0))), Some(Spot::Input(0)));
        assert_eq!(screen.spot(0, 0, [40.0, 50.0]), None);
    }

    #[test]
    fn an_item_is_picked_from_the_inventory() {
        let mut set = SetItem::new("minecraft:coal*3;minecraft:iron_ingot*64".replace(';', &LIST_SEP.to_string()).as_str());
        assert_eq!(set.answer(), "");
        set.click(0, 0, middle(set_slot(1)), false);
        assert_eq!(set.carried, Some(1));
        set.click(0, 0, middle(set_ghost()), false);
        assert_eq!(read_answer(&set.answer()), Some((1, "minecraft:iron_ingot")));
        set.click(0, 0, middle(set_slot(5)), true);
        assert_eq!(set.ghost, Some(1));
        set.click(0, 0, middle(set_slot(0)), true);
        assert_eq!(read_answer(&set.answer()), Some((0, "minecraft:coal")));
        assert!(set.click(0, 0, middle(set_confirm()), false));
        assert_eq!((set_slot(0).y, set_slot(9).y, set_slot(35).x), (170, 112, 157));
    }
}
