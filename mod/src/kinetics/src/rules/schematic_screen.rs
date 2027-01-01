//! `SchematicTableScreen` and `SchematicannonScreen` as rules: what the server tells the screens (a view of the table or the
//! cannon), what they say back, the windows' layout on `schematics.png` / `schematics_2.png`, the buttons, the tooltips, the
//! file picker (`SelectionScrollInput`) and the clicks on their slots.
//!
//! Differences from Create, for the README:
//! - There is no upload progress to show (the file is read at once): the bar fills when the written Schematic is in the output.
//! - The table's folder button can't open the folder (Horizon opens a mod's own folders only): its tooltip says where it is.

use super::goggles::{cut_text, Builder, Lang, Line, Seg, BLUE, DARK_GRAY, DARK_GREEN, DARK_PURPLE, GRAY, RED, WHITE};
use super::gui_textures::Gui;
use super::gui_textures_logistics as tex;
use super::item_description::hold;
use super::menu_input::{click_view, Click, Hands, Takes};
use super::toolbox::Stack;
use super::trains::station_screen::Rect;

const FS: char = '\u{1c}';
const GS: char = '\u{1d}';

// --- the table --------------------------------------------------------------------------------------------------------------

/// The menus' types (`AllMenuTypes.SCHEMATIC_TABLE`, `SCHEMATICANNON`).
pub const TABLE_MENU: &str = "create:schematic_table";
pub const CANNON_MENU: &str = "create:schematicannon";

/// `setWindowOffset`: both windows stand 11 left of the middle, and the table 8 below it. The game centres a menu's box, so
/// the box is twice that larger than the window, which stands at the box's left and lower edge.
const SHIFT: i32 = 11;
const DROP: i32 = 8;
/// The player inventory's picture under either window.
const INVENTORY_HEIGHT: i32 = 108;
/// From the picture to its title and to the first slot.
pub const INVENTORY_TITLE: (i32, i32) = (8, 6);
pub const INVENTORY_TITLE_COLOUR: u32 = 0x40_4040;
const INVENTORY_SLOTS: (i32, i32) = (8, 18);

/// Where a window's parts stand in the menu's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub menu: &'static str,
    /// The menu's box.
    pub size: (i32, i32),
    /// The window's corner in it, which the other positions count from.
    pub window: (i32, i32),
    pub inventory: (i32, i32),
    pub slots: &'static [(i32, i32)],
    /// The block itself beside the window, and its size.
    pub picture: (i32, i32, i32),
}

pub const TABLE: Layout = Layout {
    menu: TABLE_MENU,
    size: (TABLE_SIZE.0 + 2 * SHIFT, TABLE_SIZE.1 + 4 + INVENTORY_HEIGHT + 2 * DROP),
    window: (0, 2 * DROP),
    inventory: (30, TABLE_SIZE.1 + 4),
    slots: &[(21, 59), (166, 59)],
    picture: (TABLE_SIZE.0, TABLE_SIZE.1 - 40, 48),
};

pub const CANNON: Layout = Layout {
    menu: CANNON_MENU,
    size: (CANNON_TOP.0 + 2 * SHIFT, CANNON_TOP.1 + CANNON_BOTTOM.1 + 2 + INVENTORY_HEIGHT),
    window: (0, 0),
    inventory: (29, CANNON_TOP.1 + CANNON_BOTTOM.1 + 2),
    // The schematic, the empty one, the paper, the list, the gunpowder.
    slots: &[(15, 65), (171, 65), (134, 19), (174, 19), (15, 19)],
    picture: (CANNON_TOP.0, CANNON_TOP.1 + CANNON_BOTTOM.1 - 48, 80),
};

impl Layout {
    pub fn of(menu: &str) -> Option<&'static Layout> {
        [&TABLE, &CANNON].into_iter().find(|layout| layout.menu == menu)
    }

    /// A slot in the menu's box.
    pub fn slot(&self, slot: usize) -> (i32, i32) {
        let (x, y) = self.slots[slot];
        (self.window.0 + x, self.window.1 + y)
    }

    /// The player's first slot in the menu's box.
    pub fn inventory_slots(&self) -> (i32, i32) {
        (self.window.0 + self.inventory.0 + INVENTORY_SLOTS.0, self.window.1 + self.inventory.1 + INVENTORY_SLOTS.1)
    }

    /// A click on the menu's slots: what is thrown.
    pub fn click(&self, view: &mut Vec<Option<Stack>>, hands: &mut Hands, click: Click) -> Vec<Stack> {
        let takes = if self.menu == TABLE_MENU { Takes::SchematicTable } else { Takes::Schematicannon };
        click_view(view, self.slots.len(), takes, hands, click)
    }
}

pub const TABLE_SIZE: (i32, i32) = (214, 85);

/// Positions in the table's window, from its corner (`y + 2` already added).
pub mod table_at {
    use super::Rect;
    pub const SELECTION: Rect = Rect::new(45, 23, 139, 18);
    pub const LABEL: (i32, i32) = (51, 28);
    pub const CONFIRM: (i32, i32) = (44, 58);
    pub const FOLDER: (i32, i32) = (20, 23);
    pub const REFRESH: (i32, i32) = (206, 23);
    pub const PROGRESS: (i32, i32) = (70, 59);
    pub const TITLE_Y: i32 = 4;
    pub const NO_SCHEMATICS: (i32, i32) = (54, 26);
}

/// What the table tells its screen.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TableView {
    pub files: Vec<String>,
    /// `menu.canWrite()`: something to write on is in the first slot and the second is empty.
    pub can_write: bool,
    /// `menu.getSlot(1).hasItem()`: a written Schematic waits in the output.
    pub finished: bool,
}

/// What the cannon tells its screen (`SchematicannonBlockEntity`'s synced fields).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CannonView {
    /// `RunState` name: `STOPPED`, `PAUSED`, `RUNNING`.
    pub state: String,
    /// `statusMsg`.
    pub status: String,
    pub placed: i32,
    pub total: i32,
    pub fuel: i32,
    pub shots_per_gunpowder: i32,
    pub creative: bool,
    pub replace_mode: i32,
    pub skip_missing: bool,
    pub replace_block_entities: bool,
    pub missing_item: Option<String>,
    /// `bookPrintingProgress` in hundredths.
    pub paper: i32,
    /// What lies in the cannon's slots, for the tooltips.
    pub slots: Vec<Option<(String, u32)>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Table(TableView),
    Cannon(CannonView),
}

/// `ConfigureSchematicannonPacket.Option`: play, pause, stop, the four replace modes and the two switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Play,
    Pause,
    Stop,
    Replace(i32),
    SkipMissing(bool),
    ReplaceBlockEntities(bool),
}

pub fn encode_view(pos: [i32; 3], view: &View) -> String {
    let at = format!("{} {} {}", pos[0], pos[1], pos[2]);
    match view {
        View::Table(t) => format!("table{FS}{at}{FS}{}{FS}{}{FS}{}", u8::from(t.can_write), u8::from(t.finished), t.files.join(&GS.to_string())),
        View::Cannon(c) => format!(
            "cannon{FS}{at}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{}",
            c.state,
            c.status,
            c.placed,
            c.total,
            c.fuel,
            c.shots_per_gunpowder,
            u8::from(c.creative),
            c.replace_mode,
            u8::from(c.skip_missing),
            u8::from(c.replace_block_entities),
            c.missing_item.clone().unwrap_or_default(),
            c.paper,
            c.slots
                .iter()
                .map(|s| s.as_ref().map_or_else(String::new, |(item, count)| format!("{item} {count}")))
                .collect::<Vec<_>>()
                .join(&GS.to_string()),
        ),
    }
}

fn parse_pos(text: &str) -> Option<[i32; 3]> {
    let mut n = text.split(' ').map(|n| n.parse::<i32>().ok());
    Some([n.next()??, n.next()??, n.next()??])
}

pub fn decode_view(text: &str) -> Option<([i32; 3], View)> {
    let parts: Vec<&str> = text.split(FS).collect();
    let pos = parse_pos(parts.get(1)?)?;
    match *parts.first()? {
        "table" => {
            let files = parts.get(4).copied().unwrap_or("");
            Some((
                pos,
                View::Table(TableView {
                    can_write: *parts.get(2)? == "1",
                    finished: *parts.get(3)? == "1",
                    files: files.split(GS).filter(|f| !f.is_empty()).map(str::to_owned).collect(),
                }),
            ))
        }
        "cannon" if parts.len() >= 12 => {
            let num = |i: usize| parts[i].parse::<i32>().ok();
            Some((
                pos,
                View::Cannon(CannonView {
                    state: parts[2].to_owned(),
                    status: parts[3].to_owned(),
                    placed: num(4)?,
                    total: num(5)?,
                    fuel: num(6)?,
                    shots_per_gunpowder: num(7)?,
                    creative: parts[8] == "1",
                    replace_mode: num(9)?.clamp(0, 3),
                    skip_missing: parts[10] == "1",
                    replace_block_entities: parts[11] == "1",
                    missing_item: parts.get(12).filter(|m| !m.is_empty()).map(|m| (*m).to_owned()),
                    paper: parts.get(13).and_then(|n| n.parse().ok()).unwrap_or(0),
                    slots: parts
                        .get(14)
                        .filter(|s| !s.is_empty())
                        .map(|s| {
                            let slot = |text: &str| {
                                let (item, count) = text.split_once(' ')?;
                                Some((item.to_owned(), count.parse().ok()?))
                            };
                            s.split(GS).map(slot).collect()
                        })
                        .unwrap_or_default(),
                }),
            ))
        }
        _ => None,
    }
}

/// The table's upload button, with the file picked. The other buttons are the menu's own clicks.
pub fn encode_upload(pos: [i32; 3], file: &str) -> String {
    format!("{} {} {}{FS}{file}", pos[0], pos[1], pos[2])
}

pub fn decode_upload(text: &str) -> Option<([i32; 3], String)> {
    let (pos, file) = text.split_once(FS)?;
    let fits = !file.is_empty() && !file.chars().any(char::is_control);
    Some((parse_pos(pos)?, file.to_owned())).filter(|_| fits)
}

/// `SelectionScrollInput`: the file under the picker. A turn of the wheel or a click moves it, not past either end.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Picker {
    pub index: usize,
}

impl Picker {
    pub fn step(&mut self, by: i32, len: usize) {
        if len == 0 {
            self.index = 0;
            return;
        }
        self.index = (self.index as i32 + by).clamp(0, len as i32 - 1) as usize;
    }

    /// `SelectionScrollInput`'s wheel: with Shift five at a time, to a multiple of five.
    pub fn scroll(&mut self, by: i32, shift: bool, len: usize) {
        if !shift {
            return self.step(by, len);
        }
        let to = self.index as i32 + by * 5;
        self.index = (to - to % 5).clamp(0, (len as i32 - 1).max(0)) as usize;
    }

    /// `SelectionScrollInput.updateTooltip`: the files around the one picked.
    fn tips(&self, files: &[String]) -> Vec<Line> {
        let (state, len) = (self.index as i32, files.len() as i32);
        let mut first = (len - 16).min(state - 7).max(0);
        let mut last = (state + 8).max(16).min(len);
        first -= i32::from(first == 1);
        last += i32::from(last == len - 1);
        let more = || said("> ...".to_owned(), GRAY);
        let mut lines: Vec<Line> = (first > 0).then(more).into_iter().collect();
        lines.extend((first..last).map(|i| {
            let file = &files[i as usize];
            if i == state { said(format!("-> {file}"), WHITE) } else { said(format!("> {file}"), GRAY) }
        }));
        lines.extend((last < len).then(more));
        lines
    }

    /// After a refresh the file picked stays picked when it is still there.
    pub fn keep(&mut self, was: Option<&str>, files: &[String]) {
        self.index = was.and_then(|w| files.iter().position(|f| f == w)).unwrap_or(0).min(files.len().saturating_sub(1));
    }

    pub fn file<'a>(&self, files: &'a [String]) -> Option<&'a str> {
        files.get(self.index).map(String::as_str)
    }
}

// --- the cannon -------------------------------------------------------------------------------------------------------------

pub const CANNON_TOP: (i32, i32) = (213, 42);
pub const CANNON_BOTTOM: (i32, i32) = (213, 99);

/// Positions in the cannon's window, from its corner.
pub mod cannon_at {
    use super::Rect;
    /// The lamps over play, pause and stop are this much above them.
    pub const LAMP_UP: i32 = 6;
    /// `showSettingsButton`: the seven buttons beside it come and go with it.
    pub const SETTINGS: (i32, i32) = (8, 111);
    pub const HIGHLIGHT: (i32, i32) = (10, 60);
    pub const FUEL_BAR: Rect = Rect::new(FUEL.0, FUEL.1, 47, 16);
    pub const PAPER: Rect = Rect::new(112, 19, 16, 16);
    pub const ERROR_Y: i32 = 65;
    pub const PLAY: (i32, i32) = (75, 85);
    pub const PAUSE: (i32, i32) = (93, 85);
    pub const STOP: (i32, i32) = (111, 85);
    pub const CONFIRM: (i32, i32) = (180, 111);
    pub const REPLACE: (i32, i32) = (33, 111);
    /// The four replace buttons are 18 apart.
    pub const REPLACE_STEP: i32 = 18;
    pub const SKIP_MISSING: (i32, i32) = (111, 111);
    pub const SKIP_BLOCK_ENTITIES: (i32, i32) = (135, 111);
    pub const FUEL: (i32, i32) = (36, 19);
    pub const PROGRESS: (i32, i32) = (44, 64);
    pub const STATUS_CENTRE: (i32, i32) = (103, 53);
    pub const MISSING_ITEM: (i32, i32) = (128, 49);
    pub const TITLE_Y: i32 = 2;
    /// The arrow between the paper and the list. What it is, is said of the picture at [`PAPER`] (`listPrinter`).
    pub const PAPER_PROGRESS: (i32, i32) = (154, 20);
}

/// The buttons' look for a run state: (play, pause, stop) active.
pub fn run_buttons(state: &str) -> (bool, bool, bool) {
    match state {
        "PAUSED" => (true, false, true),
        "RUNNING" => (false, true, true),
        _ => (true, false, false),
    }
}

/// Pixels of a bar `full` wide at `share` (0 to 1) as `(int) (width * share)`.
pub fn bar_width(full: i32, share: f32) -> i32 {
    (full as f32 * share.clamp(0.0, 1.0)) as i32
}

/// The fuel bar's share: the shots left over a gunpowder's worth.
pub fn fuel_share(fuel: i32, shots_per_gunpowder: i32) -> f32 {
    if shots_per_gunpowder <= 0 { 0.0 } else { fuel.max(0) as f32 / shots_per_gunpowder as f32 }
}

pub fn progress_share(placed: i32, total: i32) -> f32 {
    if total <= 0 { 0.0 } else { (placed as f32 / total as f32).min(1.0) }
}

// --- the buttons ------------------------------------------------------------------------------------------------------------

/// The buttons as the client names them to the server. The server acts on the cannon's and on [`CONFIRM`](button::CONFIRM).
pub mod button {
    pub const PLAY: i32 = 0;
    pub const PAUSE: i32 = 1;
    pub const STOP: i32 = 2;
    /// The first of the four replace modes.
    pub const REPLACE: i32 = 3;
    pub const SKIP_MISSING: i32 = 7;
    pub const SKIP_BLOCK_ENTITIES: i32 = 8;
    pub const CONFIRM: i32 = 9;
    pub const SETTINGS: i32 = 10;
    pub const UPLOAD: i32 = 11;
    pub const FOLDER: i32 = 12;
    pub const REFRESH: i32 = 13;
}

/// `gui.schematicannon.option.<name>` of the replace modes, in their order.
const REPLACE_OPTIONS: [&str; 4] = ["dontReplaceSolid", "replaceWithSolid", "replaceWithAny", "replaceWithEmpty"];

/// The option a button sets, as its tooltip's key names it.
fn option_key(id: i32) -> Option<&'static str> {
    match id {
        button::SKIP_MISSING => Some("skipMissing"),
        button::SKIP_BLOCK_ENTITIES => Some("skipBlockEntities"),
        _ => REPLACE_OPTIONS.get(usize::try_from(id - button::REPLACE).ok()?).copied(),
    }
}

/// `ConfigureSchematicannonPacket`: what a press of the cannon's button `id` asks for.
pub fn action_of(id: i32, cannon: &CannonView) -> Option<Action> {
    let (play, pause, stop) = run_buttons(&cannon.state);
    Some(match id {
        button::PLAY if play => Action::Play,
        button::PAUSE if pause => Action::Pause,
        button::STOP if stop => Action::Stop,
        button::SKIP_MISSING => Action::SkipMissing(!cannon.skip_missing),
        button::SKIP_BLOCK_ENTITIES => Action::ReplaceBlockEntities(!cannon.replace_block_entities),
        _ => {
            let mode = id - button::REPLACE;
            if !(0..4).contains(&mode) || mode == cannon.replace_mode {
                return None;
            }
            Action::Replace(mode)
        }
    })
}

/// An `IconButton` of a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    pub id: i32,
    pub at: (i32, i32),
    pub icon: Gui,
    pub active: bool,
    pub green: bool,
}

/// `Indicator.State`, by its picture.
const fn lamp(column: i32) -> Gui {
    super::gui_textures::gui("widgets", column * 18, 18, 18, 6)
}
pub const LAMP_OFF: Gui = lamp(0);
pub const LAMP_GREEN: Gui = lamp(2);
pub const LAMP_YELLOW: Gui = lamp(3);
pub const LAMP_RED: Gui = lamp(4);

/// The lamps over play, pause and stop.
pub fn lamps(state: &str) -> [Gui; 3] {
    match state {
        "RUNNING" => [LAMP_GREEN, LAMP_OFF, LAMP_OFF],
        "PAUSED" => [LAMP_OFF, LAMP_YELLOW, LAMP_OFF],
        _ => [LAMP_OFF, LAMP_OFF, LAMP_RED],
    }
}

/// An open screen on the client.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub pos: [i32; 3],
    pub view: View,
    pub picker: Picker,
    /// `showSettingsIndicator`: the cannon's placement settings are shown.
    pub settings: bool,
    /// Where the schematics lie, for the folder button's tooltip.
    pub folder: String,
}

fn header(text: String) -> Line {
    vec![Seg { text, color: HEADER, strike: false }]
}

fn said(text: String, color: u32) -> Line {
    vec![Seg { text, color, strike: false }]
}

/// `AbstractSimiWidget.HEADER_RGB`.
const HEADER: u32 = 0x53_91E1;

impl Screen {
    pub fn new(pos: [i32; 3], view: View, folder: String) -> Self {
        Self { pos, view, picker: Picker::default(), settings: false, folder }
    }

    pub fn layout(&self) -> &'static Layout {
        match self.view {
            View::Table(_) => &TABLE,
            View::Cannon(_) => &CANNON,
        }
    }

    /// A newer view of the same block: the file picked stays picked.
    pub fn update(&mut self, view: View) {
        if let (View::Table(old), View::Table(new)) = (&self.view, &view) {
            let was = self.picker.file(&old.files).map(str::to_owned);
            self.picker.keep(was.as_deref(), &new.files);
        }
        self.view = view;
    }

    pub fn buttons(&self) -> Vec<Button> {
        let make = |id, at, icon, active, green| Button { id, at, icon, active, green };
        match &self.view {
            View::Table(table) => vec![
                make(button::UPLOAD, table_at::CONFIRM, tex::I_CONFIRM, !table.finished, false),
                make(button::FOLDER, table_at::FOLDER, tex::I_OPEN_FOLDER, false, false),
                make(button::REFRESH, table_at::REFRESH, tex::I_REFRESH, true, false),
            ],
            View::Cannon(cannon) => {
                let (play, pause, stop) = run_buttons(&cannon.state);
                let mut buttons = vec![
                    make(button::PLAY, cannon_at::PLAY, tex::I_PLAY, play, false),
                    make(button::PAUSE, cannon_at::PAUSE, tex::I_PAUSE, pause, false),
                    make(button::STOP, cannon_at::STOP, tex::I_STOP, stop, false),
                    make(button::CONFIRM, cannon_at::CONFIRM, tex::I_CONFIRM, true, false),
                    make(button::SETTINGS, cannon_at::SETTINGS, tex::I_PLACEMENT_SETTINGS, true, false),
                ];
                if self.settings {
                    let icons = [tex::I_DONT_REPLACE, tex::I_REPLACE_SOLID, tex::I_REPLACE_ANY, tex::I_REPLACE_EMPTY];
                    for (mode, icon) in (0..).zip(icons) {
                        let at = (cannon_at::REPLACE.0 + mode * cannon_at::REPLACE_STEP, cannon_at::REPLACE.1);
                        buttons.push(make(button::REPLACE + mode, at, icon, true, cannon.replace_mode == mode));
                    }
                    let (skip, keep) = (cannon.skip_missing, !cannon.replace_block_entities);
                    buttons.push(make(button::SKIP_MISSING, cannon_at::SKIP_MISSING, tex::I_SKIP_MISSING, true, skip));
                    let at = cannon_at::SKIP_BLOCK_ENTITIES;
                    buttons.push(make(button::SKIP_BLOCK_ENTITIES, at, tex::I_SKIP_BLOCK_ENTITIES, true, keep));
                }
                buttons
            }
        }
    }

    /// The button under a point of the menu's box.
    fn button_under(&self, at: [f32; 2]) -> Option<Button> {
        let (left, top) = self.layout().window;
        self.buttons().into_iter().find(|button| Rect::new(button.at.0, button.at.1, 18, 18).contains(left, top, at))
    }

    /// The button a click at a point of the menu's box presses.
    pub fn button_at(&self, at: [f32; 2]) -> Option<i32> {
        self.button_under(at).filter(|button| button.active).map(|button| button.id)
    }

    /// What a press does here: the file to upload, for the server.
    pub fn press(&mut self, id: i32) -> Option<String> {
        match (id, &self.view) {
            (button::SETTINGS, _) => self.settings = !self.settings,
            (button::UPLOAD, View::Table(table)) if table.can_write => return self.picker.file(&table.files).map(str::to_owned),
            _ => {}
        }
        None
    }

    /// Whether the point of the menu's box is over the list of files.
    pub fn over_files(&self, at: [f32; 2]) -> bool {
        let (left, top) = TABLE.window;
        matches!(&self.view, View::Table(table) if !table.finished && !table.files.is_empty())
            && table_at::SELECTION.contains(left, top, at)
    }

    /// `ScrollInput.mouseScrolled`, over the list of files.
    pub fn scroll(&mut self, at: [f32; 2], by: f64, shift: bool) -> bool {
        if !self.over_files(at) || by == 0.0 {
            return false;
        }
        if let View::Table(table) = &self.view {
            self.picker.scroll(if by > 0.0 { -1 } else { 1 }, shift, table.files.len());
        }
        true
    }

    /// The title over the window.
    pub fn title(&self, lang: &Lang) -> String {
        let key = match &self.view {
            View::Table(table) if table.finished => "gui.schematicTable.finished",
            View::Table(_) => "gui.schematicTable.title",
            View::Cannon(_) => "gui.schematicannon.title",
        };
        lang.tr(key, &[])
    }

    /// The tooltip at a point of the menu's box.
    pub fn tips(&self, lang: &Lang, at: [f32; 2], shift: bool, width: &dyn Fn(&str) -> f32) -> Vec<Line> {
        if let Some(button) = self.button_under(at) {
            return self.button_tips(lang, button, shift, width);
        }
        match &self.view {
            View::Table(table) => {
                if !self.over_files(at) {
                    return Vec::new();
                }
                let mut lines = vec![header(lang.tr("gui.schematicTable.availableSchematics", &[]))];
                lines.extend(self.picker.tips(&table.files));
                lines.push(said(lang.tr("gui.scrollInput.scrollToSelect", &[]), DARK_GRAY));
                lines
            }
            View::Cannon(cannon) => cannon_tips(cannon, lang, at, width),
        }
    }

    fn button_tips(&self, lang: &Lang, button: Button, shift: bool, width: &dyn Fn(&str) -> f32) -> Vec<Line> {
        let plain = |key: &str| vec![said(lang.tr(key, &[]), WHITE)];
        match button.id {
            button::SETTINGS => plain("gui.schematicannon.showOptions"),
            button::REFRESH => plain("gui.schematicTable.refresh"),
            button::FOLDER => {
                let mut lines = plain("gui.schematicTable.open_folder");
                lines.push(said(self.folder.clone(), GRAY));
                lines
            }
            id => {
                let Some(option) = option_key(id) else { return Vec::new() };
                let key = format!("gui.schematicannon.option.{option}");
                let mut lines = plain(&key);
                lines.push(hold(lang, "tooltip.holdForDescription", "tooltip.keyShift", shift));
                if shift {
                    let (state, colour) = if button.green { ("optionEnabled", DARK_GREEN) } else { ("optionDisabled", RED) };
                    lines.push(said(lang.tr(&format!("gui.schematicannon.{state}"), &[]), colour));
                    lines.extend(cut_text(&lang.tr(&format!("{key}.description"), &[]), GRAY, GRAY, 0, width));
                }
                lines
            }
        }
    }
}

/// `SchematicannonScreen.renderForeground`.
fn cannon_tips(cannon: &CannonView, lang: &Lang, at: [f32; 2], width: &dyn Fn(&str) -> f32) -> Vec<Line> {
    let (left, top) = CANNON.window;
    if cannon_at::FUEL_BAR.contains(left, top, at) {
        return fuel_tips(cannon, lang);
    }
    let over = |(x, y): (i32, i32)| Rect::new(x, y, 16, 16).contains(left, top, at);
    for (slot, key) in [(0, "schematic"), (2, "listPrinter"), (4, "gunpowder")] {
        if over(CANNON.slots[slot]) && cannon.slots.get(slot).is_none_or(Option::is_none) {
            return cut_text(&lang.tr(&format!("gui.schematicannon.slot.{key}"), &[]), GRAY, BLUE, 0, width);
        }
    }
    if let Some(item) = cannon.missing_item.as_ref().filter(|_| over(cannon_at::MISSING_ITEM)) {
        return vec![said(lang.item_name(item), WHITE)];
    }
    if cannon_at::PAPER.contains(left, top, at) {
        return vec![said(lang.tr("gui.schematicannon.listPrinter", &[]), WHITE)];
    }
    Vec::new()
}

/// `getFuelLevelTooltip`.
fn fuel_tips(cannon: &CannonView, lang: &Lang) -> Vec<Line> {
    let level = |percent: i32| said(lang.tr("gui.schematicannon.gunpowderLevel", &[percent.to_string()]), WHITE);
    if cannon.creative {
        return vec![level(100), said(format!("({})", lang.block_name("create:creative_crate")), DARK_PURPLE)];
    }
    let shots = |key: &str, count: i32| {
        Builder::new().tr_styled(lang, &format!("gui.schematicannon.{key}"), &[(count.to_string(), Some(BLUE))]).style(GRAY).line()
    };
    let mut lines = vec![level((fuel_share(cannon.fuel, cannon.shots_per_gunpowder) * 100.0) as i32), shots("shotsRemaining", cannon.fuel)];
    let waiting = cannon.slots.get(4).and_then(Option::as_ref).map_or(0, |(_, count)| *count as i32);
    if waiting > 0 {
        lines.push(shots("shotsRemainingWithBackup", cannon.fuel + waiting * cannon.shots_per_gunpowder));
    }
    lines
}

/// The line of the cannon's status.
pub fn status_line(status: &str, lang: &Lang) -> String {
    if status.is_empty() { String::new() } else { lang.tr(&format!("schematicannon.status.{status}"), &[]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_view_round_trips() {
        let view = View::Table(TableView { files: vec!["castle.nbt".into(), "a house.nbt".into()], can_write: true, finished: false });
        let (pos, back) = decode_view(&encode_view([1, -2, 3], &view)).unwrap();
        assert_eq!(pos, [1, -2, 3]);
        assert_eq!(back, view);
        let empty = View::Table(TableView::default());
        assert_eq!(decode_view(&encode_view([0, 0, 0], &empty)).unwrap().1, empty);
    }

    #[test]
    fn a_cannon_view_round_trips() {
        let view = View::Cannon(CannonView {
            state: "RUNNING".into(),
            status: "running".into(),
            placed: 12,
            total: 90,
            fuel: 150,
            shots_per_gunpowder: 400,
            creative: false,
            replace_mode: 2,
            skip_missing: true,
            replace_block_entities: false,
            missing_item: Some("minecraft:stone".into()),
            paper: 45,
            slots: vec![Some(("create:schematic".into(), 1)), None, Some(("minecraft:book".into(), 12)), None, None],
        });
        assert_eq!(decode_view(&encode_view([5, 6, 7], &view)).unwrap().1, view);
        let none = View::Cannon(CannonView { state: "STOPPED".into(), ..CannonView::default() });
        assert_eq!(decode_view(&encode_view([0, 0, 0], &none)).unwrap().1, none);
        assert!(decode_view("cannon").is_none());
        assert!(decode_view("nothing\u{1c}1 2 3").is_none());
    }

    #[test]
    fn an_upload_round_trips_and_bad_ones_are_refused() {
        assert_eq!(decode_upload(&encode_upload([1, -2, 3], "my castle.nbt")), Some(([1, -2, 3], "my castle.nbt".to_owned())));
        assert_eq!(decode_upload("1 2\u{1c}castle.nbt"), None);
        assert_eq!(decode_upload("1 2 3\u{1c}"), None);
        assert_eq!(decode_upload("1 2 3\u{1c}a\nb.nbt"), None);
    }

    #[test]
    fn the_picker_stays_between_the_ends() {
        let files: Vec<String> = ["a.nbt", "b.nbt", "c.nbt"].map(str::to_owned).to_vec();
        let mut p = Picker::default();
        p.step(-1, 3);
        assert_eq!(p.index, 0);
        p.step(1, 3);
        p.step(1, 3);
        p.step(1, 3);
        assert_eq!(p.file(&files), Some("c.nbt"));
        p.keep(Some("b.nbt"), &files);
        assert_eq!(p.index, 1);
        p.keep(Some("gone.nbt"), &files);
        assert_eq!(p.index, 0);
        p.step(1, 0);
        assert_eq!(p.file(&[]), None);
    }

    #[test]
    fn the_buttons_follow_the_run_state() {
        assert_eq!(run_buttons("STOPPED"), (true, false, false));
        assert_eq!(run_buttons("RUNNING"), (false, true, true));
        assert_eq!(run_buttons("PAUSED"), (true, false, true));
    }

    #[test]
    fn bars_are_cut_to_whole_pixels() {
        assert_eq!(bar_width(114, 0.5), 57);
        assert_eq!(bar_width(114, 2.0), 114);
        assert_eq!(bar_width(47, fuel_share(100, 400)), 11);
        assert_eq!(fuel_share(5, 0), 0.0);
        assert_eq!(progress_share(3, 0), 0.0);
        assert_eq!(progress_share(5, 4), 1.0);
    }

    /// `leftPos`, `topPos` of Create's windows, from the game's centred box.
    #[test]
    fn windows_stand_where_creates_do() {
        let corner = |layout: &Layout| {
            let (w, h) = layout.size;
            ((640 - w) / 2 + layout.window.0, (400 - h) / 2 + layout.window.1)
        };
        assert_eq!(corner(&TABLE), ((640 - 214) / 2 - 11, (400 - 197) / 2 + 8));
        assert_eq!(corner(&CANNON), ((640 - 213) / 2 - 11, (400 - 251) / 2));
        // `addSlots` puts the player's first slot at (38, 107) and (37, 161).
        assert_eq!(TABLE.inventory_slots(), (38, 107 + 16));
        assert_eq!(CANNON.inventory_slots(), (37, 161));
        assert_eq!(TABLE.slot(1), (166, 59 + 16));
        assert_eq!(Layout::of("create:schematicannon"), Some(&CANNON));
        assert_eq!(Layout::of("create:toolbox"), None);
    }

    fn lang() -> Lang<'static> {
        Lang::with_lookup(|key| match key {
            "create.gui.schematicannon.gunpowderLevel" => Some("Gunpowder at %1$s%%".to_owned()),
            "create.gui.schematicannon.shotsRemaining" => Some("Shots left: %1$s".to_owned()),
            "create.gui.schematicannon.shotsRemainingWithBackup" => Some("With backup: %1$s".to_owned()),
            _ => None,
        })
    }

    fn told(screen: &Screen, x: i32, y: i32, shift: bool) -> Vec<String> {
        let (left, top) = screen.layout().window;
        let at = [(left + x) as f32, (top + y) as f32];
        let width = |text: &str| text.len() as f32 * 6.0;
        screen.tips(&lang(), at, shift, &width).iter().map(|line| super::super::goggles::plain(line)).collect()
    }

    fn cannon() -> CannonView {
        CannonView {
            state: "STOPPED".into(),
            fuel: 100,
            shots_per_gunpowder: 400,
            replace_mode: 2,
            replace_block_entities: false,
            slots: vec![None, None, None, None, Some(("minecraft:gunpowder".into(), 3))],
            ..CannonView::default()
        }
    }

    #[test]
    fn the_cannons_settings_come_and_go_with_their_button() {
        let mut screen = Screen::new([0; 3], View::Cannon(cannon()), String::new());
        let at = |(x, y): (i32, i32)| [x as f32 + 9.0, y as f32 + 9.0];
        assert_eq!(screen.button_at(at(cannon_at::REPLACE)), None);
        assert_eq!(screen.button_at(at(cannon_at::SETTINGS)), Some(button::SETTINGS));
        screen.press(button::SETTINGS);
        assert_eq!(screen.button_at(at(cannon_at::REPLACE)), Some(button::REPLACE));
        assert_eq!(screen.button_at(at(cannon_at::SKIP_BLOCK_ENTITIES)), Some(button::SKIP_BLOCK_ENTITIES));
        let green: Vec<i32> = screen.buttons().iter().filter(|b| b.green).map(|b| b.id).collect();
        assert_eq!(green, [button::REPLACE + 2, button::SKIP_BLOCK_ENTITIES]);
        // A stopped cannon can only be started.
        assert_eq!(screen.button_at(at(cannon_at::PLAY)), Some(button::PLAY));
        assert_eq!(screen.button_at(at(cannon_at::STOP)), None);
    }

    #[test]
    fn a_press_asks_for_what_the_button_says() {
        let cannon = cannon();
        assert_eq!(action_of(button::PLAY, &cannon), Some(Action::Play));
        assert_eq!(action_of(button::PAUSE, &cannon), None);
        assert_eq!(action_of(button::REPLACE, &cannon), Some(Action::Replace(0)));
        assert_eq!(action_of(button::REPLACE + 2, &cannon), None);
        assert_eq!(action_of(button::SKIP_MISSING, &cannon), Some(Action::SkipMissing(true)));
        assert_eq!(action_of(button::SKIP_BLOCK_ENTITIES, &cannon), Some(Action::ReplaceBlockEntities(true)));
        assert_eq!(action_of(button::CONFIRM, &cannon), None);
        assert_eq!(action_of(button::REFRESH, &cannon), None);
        assert_eq!(action_of(-5, &cannon), None);
    }

    #[test]
    fn the_cannons_tooltips() {
        let mut screen = Screen::new([0; 3], View::Cannon(cannon()), String::new());
        assert_eq!(told(&screen, 40, 25, false), ["Gunpowder at 25%", "Shots left: 100", "With backup: 1300"]);
        assert_eq!(told(&screen, 16, 66, false).len(), 1, "the empty schematic slot");
        assert!(told(&screen, 16, 20, false).is_empty(), "the gunpowder slot is filled");
        assert!(told(&screen, 34, 112, false).is_empty(), "the settings are hidden");
        screen.settings = true;
        assert_eq!(told(&screen, 34, 112, false).len(), 2);
        assert!(told(&screen, 34, 112, true).len() >= 4);
        let View::Cannon(view) = &mut screen.view else { unreachable!() };
        view.creative = true;
        assert_eq!(told(&screen, 40, 25, false), ["Gunpowder at 100%", "(Creative Crate)"]);
    }

    #[test]
    fn a_table_uploads_the_file_picked() {
        let files: Vec<String> = (0..30).map(|i| format!("{i:02}.nbt")).collect();
        let view = TableView { files, can_write: true, finished: false };
        let mut screen = Screen::new([0; 3], View::Table(view.clone()), "C:/schematics".into());
        let over = [(TABLE.window.0 + 60) as f32, (TABLE.window.1 + 30) as f32];
        assert!(screen.scroll(over, -1.0, false));
        assert_eq!(screen.press(button::UPLOAD).as_deref(), Some("01.nbt"));
        assert!(screen.scroll(over, -1.0, true));
        assert_eq!(screen.picker.index, 5);
        assert!(!screen.scroll([0.0, 0.0], -1.0, false));
        assert_eq!(told(&screen, 21, 24, false)[1], "C:/schematics");
        // Title, sixteen files, the rest, and how to choose.
        let tips = told(&screen, 60, 30, false);
        assert_eq!((tips.len(), tips[6].as_str(), tips[17].as_str()), (19, "-> 05.nbt", "> ..."));
        // With a written Schematic waiting nothing can be picked or sent.
        screen.update(View::Table(TableView { finished: true, can_write: false, ..view }));
        assert_eq!(screen.picker.index, 5);
        assert_eq!(screen.press(button::UPLOAD), None);
        assert_eq!(screen.button_at([(table_at::CONFIRM.0 + 2) as f32, (16 + table_at::CONFIRM.1 + 2) as f32]), None);
        assert!(!screen.over_files(over));
    }

    #[test]
    fn the_slots_take_what_creates_take() {
        use super::super::menu_input::{PICKUP, PLAYER_SLOTS, QUICK_MOVE};
        use super::super::toolbox::Item;
        let stack = |id: &str| {
            Stack::new(Item { id: id.into(), components: String::new(), max_stack: 64, damageable: false, fits: true }, 1)
        };
        let put = |layout: &Layout, slot: i32, id: &str| {
            let (mut view, mut hands) = (Vec::new(), Hands { player: vec![None; PLAYER_SLOTS], cursor: Some(stack(id)), ..Hands::default() });
            layout.click(&mut view, &mut hands, Click { slot, button: 0, mode: PICKUP, creative: false });
            hands.cursor.is_none()
        };
        assert!(put(&TABLE, 0, "create:empty_schematic") && put(&TABLE, 0, "create:schematic") && !put(&TABLE, 0, "minecraft:book"));
        assert!(!put(&TABLE, 1, "create:schematic"));
        assert!(put(&CANNON, 0, "create:schematic") && !put(&CANNON, 0, "create:empty_schematic"));
        assert!(put(&CANNON, 2, "minecraft:book") && put(&CANNON, 2, "create:clipboard") && !put(&CANNON, 3, "minecraft:book"));
        assert!(put(&CANNON, 4, "minecraft:gunpowder") && !put(&CANNON, 4, "minecraft:stone") && !put(&CANNON, 1, "create:schematic"));
        // A shift-click finds the slot for it.
        let (mut view, mut hands) = (Vec::new(), Hands { player: vec![None; PLAYER_SLOTS], ..Hands::default() });
        hands.player[0] = Some(stack("minecraft:gunpowder"));
        CANNON.click(&mut view, &mut hands, Click { slot: 5, button: 0, mode: QUICK_MOVE, creative: false });
        assert!(view[4].is_some() && hands.player[0].is_none());
    }
}
