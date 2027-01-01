//! The Schematic and Quill, the Empty Schematic and the Schematic on the server (`SchematicItem`,
//! `SchematicSyncPacket`, `SchematicPlacePacket`, `InstantSchematicPacket`, `SchematicExport`): what a written Schematic
//! carries, saving a selection as a structure file, and printing at once in Creative. What the player does with them is
//! worked out by their client (`schematic_client.rs`, with the windows in `schematic_item_screens.rs` and the hologram in
//! `schematic_view.rs`), which sends its decisions here. The rules are `create_kinetics::rules::schematic_*`; the table and
//! the cannon are `schematic_table.rs` and `schematic_cannon.rs`.
//!
//! Known differences from Create, for the README:
//! - A selection is read and saved by the server, not by the client: on a dedicated server the file is in the server's
//!   `schematics/`.
//! - `/schematic` does what the tools do by typing, which Create doesn't have (`/schematic help`).
//! - A Schematic stores its data in one component, `create:schematic` (`file`, `owner`, `deployed`,
//!   `anchor`, `rotation`, `mirror`, `bounds`: Create's separate `schematic_*` components), and it
//!   is never "uploaded" (see `schematic_files.rs`); `owner` is kept for the tooltip only.

use std::collections::BTreeMap;
use std::sync::Mutex;

use create_kinetics::rules::schematic_structure::Pos;
use create_kinetics::rules::schematic_tools::{self as tools, Ask, Settings};
use create_kinetics::rules::schematic_transform::{Mirror, Rotation, Transformation};
use create_kinetics::looking;
use crate::compat::{
    ComponentTypesEvent, Flow, Hooks, Host, InventoryTickEvent, ItemStack, NativeCommand, NetFromClientEvent,
    PerformCommandEvent, PlayerTickEvent, RegisterCommandsEvent, Tag, Text, TextExt, TooltipEvent,
};

use super::{schematic_files as files, schematic_world as world};
use crate::util;

pub const SCHEMATIC: &str = "create:schematic";
pub const EMPTY: &str = "create:empty_schematic";
pub const QUILL: &str = "create:schematic_and_quill";
pub const TABLE: &str = "create:schematic_table";
/// The data component a written Schematic carries.
pub const COMPONENT: &str = "create:schematic";
/// A Schematic that names no file.
pub const INVALID: &str = "[!] Invalid Item - Use the Schematic Table instead";
const RED: u32 = 0xFF_5555;

struct Schematics;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Schematics)
}

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

// ---- the data a Schematic carries ------------------------------------------------------------------

/// What `SCHEMATIC_FILE`, `_OWNER`, `_DEPLOYED`, `_ANCHOR`, `_ROTATION`, `_MIRROR` and `_BOUNDS`
/// hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Data {
    pub file: String,
    pub owner: String,
    pub deployed: bool,
    pub anchor: Pos,
    pub rotation: Rotation,
    pub mirror: Mirror,
    /// The template's size, before turning.
    pub bounds: Pos,
}

fn ints(tag: Option<&Tag>) -> Pos {
    match tag {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => [0; 3],
    }
}

fn text_of(tag: Option<&Tag>) -> String {
    match tag {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

impl Data {
    pub fn to_tag(&self) -> Tag {
        let mut tag = crate::compat::Compound::new();
        tag.insert("file".into(), Tag::String(self.file.as_str().into()));
        tag.insert("owner".into(), Tag::String(self.owner.as_str().into()));
        tag.insert("deployed".into(), Tag::Byte(i8::from(self.deployed)));
        tag.insert("anchor".into(), Tag::IntArray(self.anchor.to_vec()));
        tag.insert("rotation".into(), Tag::String(self.rotation.name().into()));
        tag.insert("mirror".into(), Tag::String(self.mirror.name().into()));
        tag.insert("bounds".into(), Tag::IntArray(self.bounds.to_vec()));
        Tag::Compound(tag)
    }

    pub fn from_tag(tag: &Tag) -> Option<Data> {
        let file = text_of(tag.get("file"));
        if file.is_empty() {
            return None;
        }
        Some(Data {
            file,
            owner: text_of(tag.get("owner")),
            deployed: matches!(tag.get("deployed"), Some(Tag::Byte(b)) if *b != 0),
            anchor: ints(tag.get("anchor")),
            rotation: Rotation::from_name(&text_of(tag.get("rotation"))).unwrap_or(Rotation::None),
            mirror: Mirror::from_name(&text_of(tag.get("mirror"))).unwrap_or(Mirror::None),
            bounds: ints(tag.get("bounds")),
        })
    }

    /// Its placement, as the client's tools have it.
    pub fn settings(&self) -> Settings {
        Settings { deployed: self.deployed, anchor: self.anchor, rotation: self.rotation, mirror: self.mirror }
    }

    fn set(&mut self, s: Settings) {
        (self.deployed, self.anchor, self.rotation, self.mirror) = (s.deployed, s.anchor, s.rotation, s.mirror);
    }

    /// The tools' transformation of this Schematic.
    pub fn transformation(&self) -> Transformation {
        Transformation::new(self.anchor, self.rotation, self.mirror, self.bounds)
    }

    /// Takes the transformation's anchor and settings back (`SchematicSyncPacket`).
    pub fn set_transformation(&mut self, t: &Transformation) {
        self.anchor = t.anchor();
        let (rotation, mirror) = t.settings();
        self.rotation = rotation;
        self.mirror = mirror;
    }
}

/// The data of a stack, if it is a written Schematic.
pub fn data_of(stack: &ItemStack) -> Option<Data> {
    if &*stack.item != SCHEMATIC {
        return None;
    }
    Data::from_tag(stack.data()?.other(COMPONENT)?)
}

/// `SchematicItem.create`: a Schematic for a file of the folder, not yet deployed. `None` when the
/// file can't be read.
pub fn new_schematic(host: &dyn Host, file: &str, owner: &str) -> Result<ItemStack, String> {
    let template = files::load(host, file)?;
    let data = Data {
        file: file.to_owned(),
        owner: owner.to_owned(),
        deployed: false,
        anchor: [0; 3],
        rotation: Rotation::None,
        mirror: Mirror::None,
        bounds: template.size,
    };
    let mut stack = ItemStack { item: SCHEMATIC.into(), count: 1, damage: 0, extra: None };
    host.set_component(&mut stack, COMPONENT, data.to_tag()).map_err(|e| format!("{e:?}"))?;
    Ok(stack)
}

/// What a stack in a hotbar slot becomes.
#[derive(Clone)]
enum Edit {
    /// The Schematic of this file is placed so.
    Place(String, Settings),
    /// The Schematic And Quill turns into this written Schematic.
    Write(Box<ItemStack>),
}

/// Edits waiting for the next inventory tick, by player and slot, and how long they have waited (Horizon can't change the
/// held stack from a message or a command).
static PENDING: Mutex<BTreeMap<(u128, i32), (Edit, u8)>> = Mutex::new(BTreeMap::new());
/// An edit whose stack is gone is given up after so many ticks.
const PATIENCE: u8 = 5;

fn queue(uuid: u128, slot: u8, edit: Edit) {
    lock(&PENDING).insert((uuid, i32::from(slot)), (edit, 0));
}

fn place(host: &dyn Host, uuid: u128, data: &Data) {
    if let Some(player) = host.acting_player() {
        queue(uuid, player.selected_slot, Edit::Place(data.file.clone(), data.settings()));
    }
}

/// The held Schematic's data, with an edit still waiting counted.
fn current(host: &dyn Host, uuid: u128) -> Option<Data> {
    let mut data = data_of(&host.held_stack(uuid)?)?;
    let slot = host.acting_player().map_or(0, |player| i32::from(player.selected_slot));
    if let Some((Edit::Place(file, settings), _)) = lock(&PENDING).get(&(uuid, slot))
        && *file == data.file
    {
        data.set(*settings);
    }
    Some(data)
}

/// What the clients asked for, kept for the player's tick: a message arrives with no player at hand.
static INBOX: Mutex<BTreeMap<u128, Vec<Ask>>> = Mutex::new(BTreeMap::new());

// ---- messages ---------------------------------------------------------------------------------------

fn bar(host: &mut dyn Host, uuid: u128, line: impl Into<String>) {
    host.action_bar(uuid, Text::literal(line.into()));
}

fn say(host: &mut dyn Host, uuid: u128, line: impl Into<String>) {
    host.tell(uuid, Text::literal(line.into()));
}

// ---- the Schematic and Quill's selection -----------------------------------------------------------

/// What a player has selected with the Schematic and Quill (`SchematicAndQuillHandler`).
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub dimension: String,
    pub first: Pos,
    pub second: Option<Pos>,
}

static SELECTIONS: Mutex<BTreeMap<u128, Selection>> = Mutex::new(BTreeMap::new());

fn selection_of(uuid: u128) -> Option<Selection> {
    lock(&SELECTIONS).get(&uuid).cloned()
}

/// Tells the player's client what is selected now: a command changed it, or it is saved.
fn tell_selection(host: &mut dyn Host, uuid: u128) {
    let ask = Ask::Select(selection_of(uuid).map(|s| (s.first, s.second)));
    let _ = host.net_send_to_player(uuid, tools::CHANNEL, ask.encode().as_bytes());
}

/// `SchematicAndQuillHandler.saveSchematic`: reads the box and writes the file. The file name.
fn save_selection(host: &mut dyn Host, uuid: u128, name: &str) -> Result<String, String> {
    let Some(Selection { dimension, first, second: Some(second) }) = selection_of(uuid) else {
        return Err("Select two corners with the Schematic And Quill first".to_owned());
    };
    let template = world::export(host, &dimension, first, second)?;
    let file = files::save(host, name, false, &template)?;
    lock(&SELECTIONS).remove(&uuid);
    tell_selection(host, uuid);
    Ok(file)
}

// ---- what the client says ---------------------------------------------------------------------------

fn answer(host: &mut dyn Host, uuid: u128, ask: Ask) {
    let Some(player) = host.acting_player() else { return };
    if player.game_mode == util::SPECTATOR {
        return;
    }
    let held = host.held_stack(uuid);
    match ask {
        Ask::Select(None) => {
            lock(&SELECTIONS).remove(&uuid);
        }
        Ask::Select(Some((first, second))) => {
            lock(&SELECTIONS).insert(uuid, Selection { dimension: player.dimension, first, second });
        }
        Ask::Sync(slot, settings) => {
            // The file is the stack's own: a Schematic is moved, never turned into another.
            queue(uuid, slot, Edit::Place(String::new(), settings));
        }
        Ask::Print(slot, settings) => {
            if let Some(mut data) = held.as_ref().and_then(data_of)
                && player.game_mode == util::CREATIVE
            {
                data.set(Settings { deployed: true, ..settings });
                queue(uuid, slot, Edit::Place(data.file.clone(), Settings { deployed: false, ..settings }));
                print(host, uuid, &data);
            }
        }
        Ask::Save { name, convert } => {
            if held.is_none_or(|stack| &*stack.item != QUILL) {
                return;
            }
            save(host, uuid, &player.name, player.selected_slot, &name, convert);
        }
    }
}

/// `saveSchematic` and, with `convert`, `handleInstantSchematic`.
fn save(host: &mut dyn Host, uuid: u128, owner: &str, slot: u8, name: &str, convert: bool) {
    let file = match save_selection(host, uuid, name) {
        Ok(file) => file,
        Err(error) => {
            failed(host, uuid, "schematicAndQuill.failed", "The schematic couldn't be saved", &error);
            return;
        }
    };
    let saved = Text::translate_with_fallback("create.schematicAndQuill.saved", "Saved as %s", vec![Text::literal(file.clone())]);
    host.action_bar(uuid, saved);
    if convert {
        match new_schematic(&*host, &file, owner) {
            Ok(stack) => queue(uuid, slot, Edit::Write(Box::new(stack))),
            Err(error) => failed(host, uuid, "schematicAndQuill.instant_failed", "The Schematic couldn't be written", &error),
        }
    }
}

/// Create's line over the hotbar, and the reason in the chat (Create has it in the log).
fn failed(host: &mut dyn Host, uuid: u128, key: &str, english: &str, error: &str) {
    host.action_bar(uuid, Text::translate_with_fallback(format!("create.{key}"), english, vec![]).with_color(RED));
    say(host, uuid, error);
}

// ---- the Schematic's tools, by command ----------------------------------------------------------------

fn rotate(host: &mut dyn Host, uuid: u128, clockwise: bool) {
    let Some(mut data) = current(&*host, uuid) else {
        return;
    };
    if !data.deployed {
        bar(host, uuid, "Position the Schematic first");
        return;
    }
    let mut t = data.transformation();
    t.rotate90(clockwise);
    data.set_transformation(&t);
    bar(host, uuid, format!("Rotation: {}", rotation_text(data.rotation)));
    place(&*host, uuid, &data);
}

fn rotation_text(rotation: Rotation) -> &'static str {
    match rotation {
        Rotation::None => "None",
        Rotation::Clockwise90 => "Clockwise 90",
        Rotation::Clockwise180 => "Clockwise 180",
        Rotation::Counterclockwise90 => "Clockwise 270",
    }
}

fn mirror_text(mirror: Mirror) -> &'static str {
    match mirror {
        Mirror::None => "None",
        Mirror::LeftRight => "Left-Right",
        Mirror::FrontBack => "Front-Back",
    }
}

// ---- commands ---------------------------------------------------------------------------------------

const USAGES: [&str; 15] = [
    "schematic list",
    "schematic save",
    "schematic save <name:text>",
    "schematic expand <amount:integer>",
    "schematic write <file:text>",
    "schematic give <file:text>",
    "schematic rotate",
    "schematic rotate <direction:word>",
    "schematic flip <axis:word>",
    "schematic move <x:integer> <y:integer> <z:integer>",
    "schematic undeploy",
    "schematic info",
    "schematic print",
    "schematic help",
    "schematic selection",
];

const HELP: [&str; 10] = [
    "Schematic And Quill: right-click two corners (Ctrl: in the air), Ctrl-scroll moves a side, right-click again to save, sneak to discard; /schematic save <name> and /schematic expand <n> do it by typing.",
    "Schematic Table: put an Empty Schematic in it, then /schematic write <file or number> (see /schematic list).",
    "/schematic give <file or number>   a written Schematic of a saved file, without the table (Horizon's /give can't carry one)",
    "Schematic: the tools are on screen (hold the tool belt's key and scroll), sneak-right-click to type a place in.",
    "/schematic rotate [cw|ccw]   turn it 90 degrees about its centre",
    "/schematic flip x|z          mirror it (x swaps east and west, z swaps north and south)",
    "/schematic move <x> <y> <z>  shift it by blocks",
    "/schematic undeploy | info   take it back off the world | its file, place and turn",
    "/schematic print             Creative only: place it at once",
    "/schematicannon status|checklist|play|pause|stop|replace|skip|protect   (see /schematicannon help)",
];

fn parse_flip(axis: &str) -> Option<bool> {
    // true: x (east-west, `flip(Axis.X)`); false: z.
    match axis.to_lowercase().as_str() {
        "x" | "lr" | "left_right" => Some(true),
        "z" | "fb" | "front_back" => Some(false),
        _ => None,
    }
}

fn command(host: &mut dyn Host, uuid: u128, words: &[&str], text: &str, held: Option<ItemStack>) {
    let sub = words.first().copied().unwrap_or("help");
    match sub {
        "help" => {
            for line in HELP {
                say(host, uuid, line);
            }
        }
        "list" => {
            let names = files::list(&*host);
            if names.is_empty() {
                let folder = files::folder(&*host).display().to_string();
                say(host, uuid, format!("No schematics saved in {folder}"));
            }
            for (i, name) in names.iter().enumerate() {
                say(host, uuid, format!("{}. {name}", i + 1));
            }
        }
        "selection" => match selection_of(uuid) {
            Some(Selection { first, second: Some(second), .. }) => {
                let size = world::size_of(first, second);
                say(host, uuid, format!("Selection {first:?} to {second:?}: {}x{}x{}", size[0], size[1], size[2]));
            }
            Some(Selection { first, .. }) => say(host, uuid, format!("First position {first:?}; the second isn't set")),
            None => say(host, uuid, "Nothing is selected"),
        },
        "save" => {
            let name = text.trim().strip_prefix("save").unwrap_or("").trim();
            match save_selection(host, uuid, name) {
                Ok(file) => say(host, uuid, format!("Saved as {file}")),
                Err(error) => say(host, uuid, format!("Failed to save the schematic: {error}")),
            }
        }
        "expand" => expand(host, uuid, words.get(1).and_then(|n| n.parse().ok())),
        "write" => {
            let name = text.trim().strip_prefix("write").unwrap_or("").trim();
            super::schematic_table::write(host, uuid, name);
        }
        "give" => {
            let name = text.trim().strip_prefix("give").unwrap_or("").trim();
            super::schematic_table::give(host, uuid, name);
        }
        "rotate" => {
            let clockwise = !matches!(words.get(1).map(|w| w.to_lowercase()).as_deref(), Some("ccw" | "counterclockwise" | "left"));
            if held_schematic(host, uuid, &held) {
                rotate(host, uuid, clockwise);
            }
        }
        "flip" => {
            let Some(x) = words.get(1).and_then(|a| parse_flip(a)) else {
                say(host, uuid, "Usage: /schematic flip x|z");
                return;
            };
            if !held_schematic(host, uuid, &held) {
                return;
            }
            if let Some(mut data) = current(&*host, uuid) {
                let mut t = data.transformation();
                if x { t.flip_x() } else { t.flip_z() }
                data.set_transformation(&t);
                bar(host, uuid, format!("Mirror: {}", mirror_text(data.mirror)));
                place(&*host, uuid, &data);
            }
        }
        "move" => {
            let n: Vec<i32> = words[1..].iter().filter_map(|w| w.parse().ok()).collect();
            let [x, y, z] = n[..] else {
                say(host, uuid, "Usage: /schematic move <x> <y> <z>");
                return;
            };
            if !held_schematic(host, uuid, &held) {
                return;
            }
            if let Some(mut data) = current(&*host, uuid) {
                let mut t = data.transformation();
                t.shift([x, y, z]);
                data.set_transformation(&t);
                bar(host, uuid, format!("Schematic moved to {}, {}, {}", data.anchor[0], data.anchor[1], data.anchor[2]));
                place(&*host, uuid, &data);
            }
        }
        "undeploy" => {
            if !held_schematic(host, uuid, &held) {
                return;
            }
            if let Some(mut data) = current(&*host, uuid) {
                data.deployed = false;
                place(&*host, uuid, &data);
                bar(host, uuid, "Schematic taken off the world");
            }
        }
        "info" => {
            let Some(held_data) = held.as_ref().and_then(data_of) else {
                say(host, uuid, "Hold a written Schematic");
                return;
            };
            let data = current(&*host, uuid).unwrap_or(held_data);
            say(host, uuid, format!("{} ({}x{}x{})", data.file, data.bounds[0], data.bounds[1], data.bounds[2]));
            if data.deployed {
                say(
                    host,
                    uuid,
                    format!(
                        "Positioned at {}, {}, {}; rotation {}, mirror {}",
                        data.anchor[0], data.anchor[1], data.anchor[2],
                        rotation_text(data.rotation),
                        mirror_text(data.mirror)
                    ),
                );
            } else {
                say(host, uuid, "Not positioned yet");
            }
        }
        "print" => print_held(host, uuid),
        other => say(host, uuid, format!("Unknown: schematic {other}. /schematic help lists what there is.")),
    }
}

/// Whether the player holds a written Schematic (else says so).
fn held_schematic(host: &mut dyn Host, uuid: u128, held: &Option<ItemStack>) -> bool {
    if held.as_ref().and_then(data_of).is_none() {
        say(host, uuid, "Hold a written Schematic");
        return false;
    }
    true
}

/// `/schematic expand`: the box grows the way the player looks.
fn expand(host: &mut dyn Host, uuid: u128, amount: Option<i32>) {
    let Some(amount) = amount else {
        say(host, uuid, "Usage: /schematic expand <blocks>");
        return;
    };
    let (Some(Selection { dimension, first, second: Some(second) }), Some(player)) =
        (selection_of(uuid), host.acting_player())
    else {
        say(host, uuid, "Select two corners first");
        return;
    };
    let (mut low, mut high) = world::corners(first, second);
    let look = looking(player.yaw, player.pitch);
    let axis = match look.axis() {
        create_kinetics::Axis::X => 0,
        create_kinetics::Axis::Y => 1,
        create_kinetics::Axis::Z => 2,
    };
    if look.sign() > 0 {
        high[axis] = (high[axis] + amount).max(low[axis]);
    } else {
        low[axis] = (low[axis] - amount).min(high[axis]);
    }
    let size = world::size_of(low, high);
    lock(&SELECTIONS).insert(uuid, Selection { dimension, first: low, second: Some(high) });
    tell_selection(host, uuid);
    bar(host, uuid, format!("Schematic Size: {}x{}x{}", size[0], size[1], size[2]));
}

/// `/schematic print`.
fn print_held(host: &mut dyn Host, uuid: u128) {
    let Some(player) = host.acting_player() else {
        return;
    };
    if player.game_mode != util::CREATIVE {
        say(host, uuid, "/schematic print is for Creative mode only");
        return;
    }
    let Some(data) = current(&*host, uuid).filter(|d| d.deployed) else {
        say(host, uuid, "Hold a positioned Schematic");
        return;
    };
    print(host, uuid, &data);
}

/// `SchematicPlacePacket`, the Print tool: Creative only, the whole schematic at once.
fn print(host: &mut dyn Host, uuid: u128, data: &Data) {
    let template = match files::load(&*host, &data.file) {
        Ok(t) => t,
        Err(error) => {
            say(host, uuid, format!("Schematic failed to Load: {error}"));
            return;
        }
    };
    let layout = create_kinetics::rules::schematic_printer::Layout::new(&template, data.rotation, data.mirror);
    let mut placed = 0;
    let positions: Vec<Pos> = layout.positions().collect();
    for rel in positions {
        let state = layout.state(rel);
        // `CSchematics.creativePrintIncludesAir` is false: air in the file leaves the world as it is.
        if create_kinetics::rules::schematic_printer::is_air(&state) || state.name == "minecraft:structure_void" {
            continue;
        }
        let target = util::add(data.anchor, rel);
        let data_tag = layout
            .nbt(rel)
            .and_then(|nbt| create_kinetics::rules::block_data::safe(&state, nbt));
        if world::place_schematic_block(host, target, &state, data_tag.as_ref()) {
            placed += 1;
        }
    }
    for entity in layout.entities.iter().filter(|entity| layout.bounds.contains(entity.block_pos)) {
        let (at, nbt) = create_kinetics::rules::schematic_entities::landing(entity, data.anchor);
        world::place_entity(host, at, &nbt);
    }
    say(host, uuid, format!("Placed {placed} blocks"));
}

impl Hooks for Schematics {
    fn component_types(&self, event: &mut ComponentTypesEvent<'_>) {
        if !event.types.iter().any(|t| t == COMPONENT) {
            event.types.push(COMPONENT.to_owned());
        }
    }

    /// `SchematicItem.appendHoverText`.
    fn tooltip(&self, _: &dyn Host, event: &mut TooltipEvent<'_>) {
        if &*event.stack.item != SCHEMATIC {
            return;
        }
        match data_of(event.stack) {
            Some(data) => event.lines.push((Text::literal(data.file), 0xFFFF_AA00)),
            None => event
                .lines
                .push((Text::literal(INVALID.to_owned()), 0xFFFF_5555)),
        }
    }

    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != tools::CHANNEL {
            return;
        }
        if let Some(ask) = std::str::from_utf8(event.data).ok().and_then(Ask::decode) {
            let mut inbox = lock(&INBOX);
            let asks = inbox.entry(event.player).or_default();
            if asks.len() < 32 {
                asks.push(ask);
            }
        }
    }

    fn register_commands(&self, _: &mut dyn Host, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.extend(USAGES.iter().map(|usage| NativeCommand::new(usage)));
    }

    fn perform_command(&self, host: &mut dyn Host, event: &mut PerformCommandEvent<'_>) -> Flow {
        let line = event.command.trim();
        let Some(rest) = line.strip_prefix("schematic") else {
            return Flow::Continue;
        };
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            return Flow::Continue;
        }
        let uuid = event.player.uuid;
        let rest = rest.trim();
        let words: Vec<&str> = rest.split_whitespace().collect();
        let held = host.held_stack(uuid);
        command(host, uuid, &words, rest, held);
        Flow::Cancel
    }

    /// Writes an edit to its stack.
    fn inventory_tick(&self, host: &mut dyn Host, event: &mut InventoryTickEvent) {
        if lock(&PENDING).is_empty() {
            return;
        }
        let Some(player) = host.acting_player() else { return };
        let at = (player.uuid, event.slot);
        let Some((edit, _)) = lock(&PENDING).get(&at).cloned() else { return };
        let Some(mut stack) = host.carried_stack(event.slot).map(|stack| stack.clone()) else { return };
        let done = match edit {
            Edit::Place(file, settings) => data_of(&stack).filter(|data| file.is_empty() || data.file == file).is_some_and(|mut data| {
                data.set(settings);
                host.set_component(&mut stack, COMPONENT, data.to_tag()).is_ok()
            }),
            Edit::Write(written) => {
                let is_quill = &*stack.item == QUILL;
                stack = *written;
                is_quill
            }
        };
        if done && let Some(slot) = host.carried_stack(event.slot) {
            *slot = stack;
        }
        lock(&PENDING).remove(&at);
    }

    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        if host.window() {
            return;
        }
        let Some(uuid) = host.acting_player().map(|player| player.uuid) else { return };
        lock(&PENDING).retain(|(who, _), (_, waited)| {
            *waited += u8::from(*who == uuid);
            *waited <= PATIENCE
        });
        let asks = lock(&INBOX).remove(&uuid).unwrap_or_default();
        for ask in asks {
            answer(host, uuid, ask);
        }
    }
}
