//! The Schematic in hand on the client (`SchematicHandler`, `ToolSelectionScreen`, the tools in `client/tools`): the tool belt,
//! what each tool does with a click and with the wheel, where they look, and the messages that tell the server. No game types.
//!
//! The client works the placement out and shows it at once; [`Handler::tick`] says when the server should hear of it. What the
//! item itself says (a command's change, a Schematic taken into the hand) comes in by [`Handler::heard`].
//!
//! Known differences from Create, for the README:
//! - The Position tool puts the structure beside the face clicked, whichever side that is. In Create a click on a west or a
//!   north side puts it into the block.
//! - The face that stands out is the one looked at; in Create it is the opposite one when the structure is mirrored.

use crate::rules::gui_textures::{self as tex, Gui};
use crate::rules::redstone_link::view_vector;
use crate::rules::schematic_pose::{Motion, Pose, turned};
use crate::rules::schematic_structure::Pos;
use crate::rules::schematic_transform::{Mirror, Rotation, Transformation};
use crate::{Axis, Dir};

/// Create's `0x6886c5` and `0xdddddd`.
pub const BLUE: u32 = 0x68_86C5;
pub const PALE: u32 = 0xDD_DDDD;
/// `lineWidth(1 / 16f)`.
pub const LINE: f32 = 1.0 / 16.0;
/// How far a block can be chosen (`rayTraceRange(.., 75)`) and the structure be looked at (`getTraceTarget(.., 70, ..)`).
pub const BLOCK_RANGE: f64 = 75.0;
pub const LOOK_RANGE: f64 = 70.0;
/// `SYNC_DELAY`.
const SYNC_DELAY: u8 = 10;
/// Ticks after a message in which the item in hand may still be the one from before it.
const HOLD: u8 = 20;

// --- the tools ----------------------------------------------------------------------------------------------

/// `ToolType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Deploy,
    Move,
    MoveY,
    Rotate,
    Flip,
    Print,
}

pub const I_TOOL_DEPLOY: Gui = tex::icon(0, 3);
pub const I_TOOL_MOVE_XZ: Gui = tex::icon(0, 4);
pub const I_TOOL_MOVE_Y: Gui = tex::icon(1, 4);
pub const I_TOOL_ROTATE: Gui = tex::icon(2, 4);
pub const I_TOOL_MIRROR: Gui = tex::icon(3, 4);

impl Tool {
    /// The language keys' part (`Lang.asId`).
    pub const fn id(self) -> &'static str {
        match self {
            Tool::Deploy => "deploy",
            Tool::Move => "move",
            Tool::MoveY => "move_y",
            Tool::Rotate => "rotate",
            Tool::Flip => "flip",
            Tool::Print => "print",
        }
    }

    pub const fn icon(self) -> Gui {
        match self {
            Tool::Deploy => I_TOOL_DEPLOY,
            Tool::Move => I_TOOL_MOVE_XZ,
            Tool::MoveY => I_TOOL_MOVE_Y,
            Tool::Rotate => I_TOOL_ROTATE,
            Tool::Flip => I_TOOL_MIRROR,
            Tool::Print => tex::I_CONFIRM,
        }
    }

    /// The belt of a placed Schematic (`getTools`), and of one that isn't.
    fn belt(deployed: bool, creative: bool) -> Vec<Tool> {
        if !deployed {
            return vec![Tool::Deploy];
        }
        let mut tools = vec![Tool::Move, Tool::MoveY, Tool::Deploy, Tool::Rotate, Tool::Flip];
        if creative {
            tools.push(Tool::Print);
        }
        tools
    }
}

/// `ToolSelectionScreen`: the tools over the hotbar.
#[derive(Clone, Debug, PartialEq)]
pub struct Belt {
    pub tools: Vec<Tool>,
    pub selection: usize,
    pub focused: bool,
    /// `yOffset`: it rises by ten pixels while the key is held.
    pub raised: f32,
}

/// Where the belt's parts go.
#[derive(Clone, Debug, PartialEq)]
pub struct BeltLayout {
    /// Everything is this much higher.
    pub raised: f32,
    pub panel: [i32; 4],
    pub panel_alpha: f32,
    /// The description's panel and its four lines' places and colours, with the alpha of them all.
    pub tip: Option<([i32; 4], f32)>,
    /// The line over the belt: its y, or none for a single tool.
    pub hint_y: Option<i32>,
    /// Each tool's icon, whether it is the chosen one, and its alpha.
    pub icons: Vec<(Tool, [i32; 2], bool, f32)>,
    /// The chosen tool's name: its middle and its top.
    pub name: [i32; 2],
}

/// The description's lines: from the tip's corner, and the colour.
pub const TIP_LINES: [([i32; 2], u32); 4] =
    [([5, 5], 0xEE_EEEE), ([5, 17], 0xCC_DDFF), ([5, 27], 0xCC_DDFF), ([5, 39], 0xCC_CCDD)];
/// `RenderSystem.setShaderColor(.7f, .7f, .8f, ..)`.
pub const TIP_TINT: u32 = 0xB3_B3CC;
pub const HINT_COLOUR: u32 = 0xCC_DDFF;

impl Belt {
    fn new(tools: Vec<Tool>) -> Belt {
        Belt { tools, selection: 0, focused: false, raised: 0.0 }
    }

    /// `cycle`: the wheel down is the next one.
    pub fn cycle(&mut self, delta: f64) {
        let by = if delta < 0.0 { 1 } else { self.tools.len() - 1 };
        self.selection = (self.selection + by) % self.tools.len();
    }

    /// `update`.
    fn tick(&mut self) {
        if self.focused {
            self.raised += (10.0 - self.raised) * 0.1;
        } else {
            self.raised *= 0.9;
        }
    }

    /// `draw`, for a window of `size` GUI pixels.
    pub fn layout(&self, size: [i32; 2]) -> BeltLayout {
        let (w, h) = ((self.tools.len() as i32 * 50 + 30).max(220), 30);
        let single = self.tools.len() == 1;
        let x = (size[0] - w) / 2 + 15;
        let y = size[1] - h - 75;
        let shown = self.raised / 10.0;
        let first = x + if single { 65 } else { 0 };
        let icons = self
            .tools
            .iter()
            .enumerate()
            .map(|(i, tool)| {
                let chosen = i == self.selection;
                let alpha = if chosen || self.focused { 1.0 } else { 0.2 };
                (*tool, [first + i as i32 * 50 + 16, y + 11 - if chosen { 10 } else { 0 }], chosen, alpha)
            })
            .collect();
        BeltLayout {
            raised: self.raised,
            panel: [x - 15, y, w, h],
            panel_alpha: if self.focused { 7.0 / 8.0 } else { 0.5 },
            tip: (shown > 0.25).then_some(([x - 15, y + 33, w, h + 22], shown)),
            hint_y: (!single).then_some(y - 10),
            icons,
            name: [first + self.selection as i32 * 50 + 24, y + 28 - 10],
        }
    }
}

/// A box filled with a sheet's 16 pixel pattern (`HUD_BACKGROUND`'s repeating blit): each piece's size from its corner.
pub fn pattern([x, y, w, h]: [i32; 4]) -> Vec<[i32; 4]> {
    (0..h)
        .step_by(16)
        .flat_map(|down| (0..w).step_by(16).map(move |along| [x + along, y + down, (w - along).min(16), (h - down).min(16)]))
        .collect()
}

/// `SchematicHotbarSlotOverlay`: the frame round the hotbar's `slot`.
pub fn hotbar_frame(size: [i32; 2], slot: i32) -> [i32; 2] {
    [size[0] / 2 - 88 + 20 * slot, size[1] - 19]
}

// --- looking ------------------------------------------------------------------------------------------------

/// `RaycastHelper.rayTraceUntil`: the first block from `start` to `end` that `wanted` takes, and the face it is come in by.
pub fn trace_until(start: [f64; 3], end: [f64; 3], wanted: impl Fn(Pos) -> bool) -> Option<(Pos, Dir)> {
    if start.iter().chain(&end).any(|n| !n.is_finite()) {
        return None;
    }
    let cell = |p: [f64; 3]| p.map(|n| n.floor() as i32);
    let (mut at, last) = (cell(start), cell(end));
    let way = [0, 1, 2].map(|i| end[i] - start[i]);
    if wanted(at) {
        // `Direction.getNearest`.
        let axis = (0..3).rev().max_by(|a, b| way[*a].abs().total_cmp(&way[*b].abs()))?;
        return Some((at, towards(axis, way[axis] > 0.0)));
    }
    for _ in 0..=200 {
        if at == last {
            return None;
        }
        // How far along the next border is, for each axis there is still a way to go on.
        let to_border = |i: usize| {
            if way[i] == 0.0 {
                return f64::MAX;
            }
            let border = f64::from(at[i] + i32::from(way[i] > 0.0));
            (border - start[i]) / way[i]
        };
        let axis = (0..3).min_by(|a, b| to_border(*a).total_cmp(&to_border(*b)))?;
        if to_border(axis) > 1.0 {
            return None;
        }
        let forward = way[axis] > 0.0;
        at[axis] += if forward { 1 } else { -1 };
        if wanted(at) {
            return Some((at, towards(axis, !forward)));
        }
    }
    None
}

fn towards(axis: usize, positive: bool) -> Dir {
    let mut normal = [0; 3];
    normal[axis] = if positive { 1 } else { -1 };
    Dir::from_normal(normal).unwrap_or(Dir::Up)
}

/// The point `range` ahead of `eye` (`getTraceTarget`).
pub fn ahead(eye: [f64; 3], yaw: f32, pitch: f32, range: f64) -> [f64; 3] {
    let look = view_vector(yaw, pitch);
    [0, 1, 2].map(|i| eye[i] + look[i] * range)
}

/// `BlockPos.containing` of it: the block chosen in the air.
pub fn block_ahead(eye: [f64; 3], yaw: f32, pitch: f32, range: i32) -> Pos {
    ahead(eye, yaw, pitch, f64::from(range)).map(|n| n.floor() as i32)
}

// --- the handler --------------------------------------------------------------------------------------------

/// What a Schematic stores of its placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub deployed: bool,
    pub anchor: Pos,
    pub rotation: Rotation,
    pub mirror: Mirror,
}

/// What a right click came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// The tool has no use for it: the block's or the item's own.
    Pass,
    Taken,
    /// `printInstantly`, here.
    Print(Settings),
}

/// Where the next click would put the structure (`selectedPos` and the box that follows it).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Aim {
    at: Pos,
    now: [f64; 3],
    before: [f64; 3],
}

/// `SchematicHandler` while a written Schematic is in the main hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Handler {
    pub file: String,
    /// `SCHEMATIC_BOUNDS`.
    pub size: Pos,
    pub deployed: bool,
    pub transformation: Transformation,
    motion: Motion,
    pub belt: Belt,
    pub tool: Tool,
    creative: bool,
    /// `selectionRange`: how far ahead Ctrl chooses in the air.
    pub range: i32,
    aim: Option<Aim>,
    /// `selectedFace`, in the structure's own space.
    face: Option<Dir>,
    sync: u8,
    hold: u8,
}

impl Handler {
    /// `init`; `tool` is the one of the Schematic held before.
    pub fn new(file: &str, size: Pos, settings: Settings, creative: bool, tool: Option<Tool>) -> Handler {
        let transformation = Transformation::new(settings.anchor, settings.rotation, settings.mirror, size);
        let mut handler = Handler {
            file: file.to_owned(),
            size,
            deployed: settings.deployed,
            motion: Motion::at(&transformation),
            transformation,
            belt: Belt::new(Tool::belt(settings.deployed, creative)),
            tool: Tool::Deploy,
            creative,
            range: 1,
            aim: None,
            face: None,
            sync: 0,
            hold: 0,
        };
        handler.pick(tool);
        handler
    }

    /// `setSelectedElement` and `equip`: the tool if the belt has it, else its first.
    fn pick(&mut self, tool: Option<Tool>) {
        self.belt.selection = tool.and_then(|tool| self.belt.tools.iter().position(|t| *t == tool)).unwrap_or(0);
        self.equip();
    }

    fn equip(&mut self) {
        self.tool = self.belt.tools[self.belt.selection];
        self.aim = None;
        self.face = None;
        // `bounds.getCenter().length() / 2`.
        let middle = self.size.iter().map(|n| (f64::from(*n) / 2.0).powi(2)).sum::<f64>().sqrt();
        self.range = ((middle / 2.0) as i32).clamp(1, 100);
    }

    fn rebuild_belt(&mut self, tool: Option<Tool>) {
        let (focused, raised) = (self.belt.focused, self.belt.raised);
        self.belt = Belt { focused, raised, ..Belt::new(Tool::belt(self.deployed, self.creative)) };
        self.pick(tool);
    }

    pub fn settings(&self) -> Settings {
        let (rotation, mirror) = self.transformation.settings();
        Settings { deployed: self.deployed, anchor: self.transformation.anchor(), rotation, mirror }
    }

    /// What the stack in hand says. It counts once the player's own changes have had the time to reach it.
    pub fn heard(&mut self, settings: Settings) {
        let own = self.settings();
        if settings == own {
            self.hold = 0;
        } else if self.sync == 0 && self.hold == 0 {
            self.place(settings);
        }
    }

    fn place(&mut self, settings: Settings) {
        let was = std::mem::replace(&mut self.deployed, settings.deployed);
        self.transformation = Transformation::new(settings.anchor, settings.rotation, settings.mirror, self.size);
        self.motion = Motion::at(&self.transformation);
        if was != self.deployed {
            self.rebuild_belt(Some(self.tool));
        }
    }

    /// `SchematicEditScreen.removed`: the placement typed in.
    pub fn edited(&mut self, settings: Settings) {
        let was = self.deployed;
        self.place(settings);
        if !was && self.deployed {
            // `deploy`: a new belt, at its first tool.
            self.rebuild_belt(None);
        }
        self.sync = SYNC_DELAY;
    }

    /// A tick: eases what moves and says when the server has to hear of the placement.
    pub fn tick(&mut self, creative: bool) -> Option<Settings> {
        if creative != self.creative {
            self.creative = creative;
            self.rebuild_belt(Some(self.tool));
        }
        self.motion.tick(&self.transformation);
        self.belt.tick();
        self.hold = self.hold.saturating_sub(1);
        self.sync = self.sync.saturating_sub(1);
        if self.sync != 1 {
            return None;
        }
        self.synced();
        Some(self.settings())
    }

    /// Something waits to be told.
    pub fn waits(&self) -> bool {
        self.sync > 0
    }

    fn synced(&mut self) {
        self.sync = 0;
        self.hold = HOLD;
    }

    /// `updateSelection`: the face of the structure looked at, and the block the next click would take.
    pub fn look(&mut self, eye: [f64; 3], yaw: f32, pitch: f32, target: Option<Pos>) {
        self.face = None;
        if self.deployed {
            let pose = self.pose(1.0);
            let (start, end) = (pose.to_local(eye), pose.to_local(ahead(eye, yaw, pitch, LOOK_RANGE)));
            let inside = |pos: Pos| (0..3).all(|i| (0..self.size[i]).contains(&pos[i]));
            self.face = trace_until(start, end, inside).map(|(_, face)| face);
        }
        self.aim = target.map(|at| {
            let goal = at.map(f64::from);
            let Some(old) = self.aim else { return Aim { at, now: goal, before: goal } };
            let left = [0, 1, 2].map(|i| goal[i] - old.now[i]);
            let near = left.iter().map(|n| n * n).sum::<f64>().sqrt() < 1.0 / 512.0;
            Aim { at, before: old.now, now: if near { goal } else { [0, 1, 2].map(|i| old.now[i] + left[i] / 2.0) } }
        });
    }

    /// The key of the belt went down or up.
    pub fn focus(&mut self, held: bool) {
        if held == self.belt.focused {
            return;
        }
        self.belt.focused = held;
        if !held {
            self.equip();
        }
    }

    /// `handleRightClick`.
    pub fn right_click(&mut self) -> Click {
        match self.tool {
            Tool::Deploy => {
                let Some(aim) = self.aim else { return Click::Pass };
                self.transformation.target = Transformation::deploy_target(aim.at, self.size);
                self.motion.start_at(&self.transformation);
                self.sync = SYNC_DELAY;
                if !std::mem::replace(&mut self.deployed, true) {
                    self.rebuild_belt(None);
                }
                Click::Taken
            }
            Tool::Flip => {
                self.mirror();
                Click::Taken
            }
            Tool::Print => {
                let settings = self.settings();
                self.deployed = false;
                self.synced();
                self.rebuild_belt(None);
                Click::Print(settings)
            }
            Tool::Move | Tool::MoveY | Tool::Rotate => Click::Pass,
        }
    }

    /// `mouseScrolled`: whether the wheel was the Schematic's. `free` is Ctrl.
    pub fn wheel(&mut self, delta: f64, free: bool) -> bool {
        if self.belt.focused {
            self.belt.cycle(delta);
            return true;
        }
        if !free {
            return false;
        }
        match self.tool {
            Tool::Deploy => {
                self.range = (f64::from(self.range) + delta).clamp(1.0, 100.0) as i32;
                return true;
            }
            Tool::Move => {
                if let Some(face) = self.face.filter(|face| face.axis() != Axis::Y) {
                    let by = self.world_way(face).map(|n| n * -delta.signum() as i32);
                    self.change(|t| t.shift(by));
                }
            }
            Tool::MoveY => self.change(|t| t.shift([0, delta.signum() as i32, 0])),
            Tool::Rotate => self.change(|t| t.rotate90(delta > 0.0)),
            Tool::Flip => self.mirror(),
            Tool::Print => return false,
        }
        true
    }

    fn change(&mut self, by: impl FnOnce(&mut Transformation)) {
        by(&mut self.transformation);
        self.sync = SYNC_DELAY;
    }

    /// Which way in the world a face of the structure looks.
    fn world_way(&self, face: Dir) -> Pos {
        let [x, y, z] = face.normal();
        let t = &self.transformation;
        let [x, z] = turned([f64::from(x * t.scale_fb), f64::from(z * t.scale_lr)], f64::from(t.rotation));
        [x as i32, y, z as i32]
    }

    /// `FlipTool.mirror`.
    fn mirror(&mut self) {
        match self.face.map(Dir::axis) {
            Some(Axis::X) => self.change(Transformation::flip_x),
            Some(Axis::Z) => self.change(Transformation::flip_z),
            _ => {}
        }
    }

    // --- what is drawn ---

    /// Where the placed structure is seen.
    pub fn pose(&self, partial: f64) -> Pose {
        self.motion.pose(&self.transformation, partial)
    }

    /// Where the box that follows the cursor is (`DeployTool.renderTool`), while that tool is out.
    pub fn aimed(&self, partial: f64) -> Option<Pose> {
        let aim = self.aim.filter(|_| self.tool == Tool::Deploy)?;
        let corner = Transformation::deploy_target([0; 3], self.size);
        let pose = self.pose(partial);
        Some(Pose {
            pos: [0, 1, 2].map(|i| aim.before[i] + (aim.now[i] - aim.before[i]) * partial + f64::from(corner[i])),
            scale: [1.0; 2],
            ..pose
        })
    }

    /// The face that stands out, on the box round the structure as it is drawn (`Pose::unmirrored`): the Move tool's.
    pub fn lit_face(&self) -> Option<Dir> {
        let face = self.face.filter(|_| self.tool == Tool::Move)?;
        let t = &self.transformation;
        let turned_over = match face.axis() {
            Axis::X => t.scale_fb < 0 && t.scale_lr > 0,
            Axis::Z => t.scale_lr < 0 && t.scale_fb > 0,
            Axis::Y => false,
        };
        Some(if turned_over { face.opposite() } else { face })
    }

    /// The Mirror tool's plane, a box with no depth in the structure's own space.
    pub fn mirror_plane(&self) -> Option<([f64; 3], [f64; 3])> {
        let face = self.face.filter(|face| self.tool == Tool::Flip && face.axis() != Axis::Y)?;
        let size = self.size.map(f64::from);
        // It runs the way the face looks: across the other axis.
        let across = if face.axis() == Axis::X { 2 } else { 0 };
        let (mut low, mut high) = ([-1.0; 3], size.map(|n| n + 1.0));
        (low[across], high[across]) = (size[across] / 2.0, size[across] / 2.0);
        Some((low, high))
    }

    /// The Rotate tool's axis, a box with no width in the structure's own space.
    pub fn turning_axis(&self) -> Option<([f64; 3], [f64; 3])> {
        if self.tool != Tool::Rotate || !self.deployed {
            return None;
        }
        let [x, z] = self.transformation.middle();
        let [ox, oz] = self.transformation.rotation_offset(true);
        let tall = f64::from(self.size[1]);
        let (middle, half) = (tall / 2.0, (tall + tall.max(20.0)) / 2.0);
        Some(([x + ox, middle - half, z + oz], [x + ox, middle + half, z + oz]))
    }
}

// --- the messages -------------------------------------------------------------------------------------------

/// The channel the client tells the server on.
pub const CHANNEL: &str = "create:schematic_tool";
/// The longest name the prompt takes.
pub const NAME_LENGTH: usize = 35;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// `SchematicSyncPacket`: the hotbar slot and its placement.
    Sync(u8, Settings),
    /// `SchematicPlacePacket`.
    Print(u8, Settings),
    /// The Schematic And Quill's corners.
    Select(Option<(Pos, Option<Pos>)>),
    /// `saveSchematic`: under that name, and into a Schematic at once.
    Save { name: String, convert: bool },
}

fn words(pos: Pos) -> String {
    format!("{} {} {}", pos[0], pos[1], pos[2])
}

impl Ask {
    pub fn encode(&self) -> String {
        let placed = |word: &str, slot: u8, s: &Settings| {
            format!("{word} {slot} {} {} {} {}", u8::from(s.deployed), words(s.anchor), s.rotation.name(), s.mirror.name())
        };
        match self {
            Ask::Sync(slot, settings) => placed("sync", *slot, settings),
            Ask::Print(slot, settings) => placed("print", *slot, settings),
            Ask::Select(None) => "select".to_owned(),
            Ask::Select(Some((first, None))) => format!("select {}", words(*first)),
            Ask::Select(Some((first, Some(second)))) => format!("select {} {}", words(*first), words(*second)),
            Ask::Save { name, convert } => format!("save {} {name}", u8::from(*convert)),
        }
    }

    pub fn decode(text: &str) -> Option<Ask> {
        let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
        if word == "save" {
            let (convert, name) = rest.split_once(' ')?;
            let name = name.chars().filter(|c| !c.is_control()).take(NAME_LENGTH).collect();
            return Some(Ask::Save { name, convert: convert == "1" });
        }
        let parts: Vec<&str> = rest.split_whitespace().collect();
        let pos = |at: usize| -> Option<Pos> {
            let n: Vec<i32> = parts.get(at..at + 3)?.iter().map(|n| n.parse().ok()).collect::<Option<_>>()?;
            n.try_into().ok()
        };
        if word == "select" {
            return match parts.len() {
                0 => Some(Ask::Select(None)),
                3 => Some(Ask::Select(Some((pos(0)?, None)))),
                6 => Some(Ask::Select(Some((pos(0)?, Some(pos(3)?))))),
                _ => None,
            };
        }
        if parts.len() != 7 {
            return None;
        }
        let slot = parts[0].parse().ok().filter(|slot| *slot < 9)?;
        let settings = Settings {
            deployed: parts[1] == "1",
            anchor: pos(2)?,
            rotation: Rotation::from_name(parts[5])?,
            mirror: Mirror::from_name(parts[6])?,
        };
        match word {
            "sync" => Some(Ask::Sync(slot, settings)),
            "print" => Some(Ask::Print(slot, settings)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRESH: Settings = Settings { deployed: false, anchor: [0; 3], rotation: Rotation::None, mirror: Mirror::None };

    fn placed(anchor: Pos) -> Settings {
        Settings { deployed: true, anchor, ..FRESH }
    }

    fn handler(settings: Settings) -> Handler {
        Handler::new("house.nbt", [4, 3, 6], settings, true, None)
    }

    /// Looks at the structure from the east (yaw 90 looks west).
    fn from_the_east(h: &mut Handler) {
        h.look([20.0, 65.5, 3.0], 90.0, 0.0, None);
    }

    fn use_tool(h: &mut Handler, tool: Tool) {
        h.pick(Some(tool));
        assert_eq!(h.tool, tool);
    }

    #[test]
    fn a_fresh_one_has_the_position_tool_alone_and_then_the_whole_belt() {
        let mut h = handler(FRESH);
        assert_eq!(h.belt.tools, [Tool::Deploy]);
        assert_eq!(h.right_click(), Click::Pass);
        h.look([0.5, 66.0, 0.5], 0.0, 0.0, Some([10, 64, 10]));
        assert_eq!(h.right_click(), Click::Taken);
        assert_eq!(h.settings(), placed([8, 64, 7]));
        assert_eq!(h.belt.tools.len(), 6);
        assert_eq!(h.tool, Tool::Move);
        // Without Creative there is no Print.
        h.tick(false);
        assert_eq!(h.belt.tools.len(), 5);
    }

    #[test]
    fn the_server_hears_once_ten_ticks_after_the_last_change() {
        let mut h = handler(placed([0, 64, 0]));
        use_tool(&mut h, Tool::MoveY);
        assert!((0..30).all(|_| h.tick(true).is_none()));
        assert!(h.wheel(1.0, true));
        assert!((0..5).all(|_| h.tick(true).is_none()));
        assert!(h.wheel(1.0, true));
        let said: Vec<_> = (0..30).filter_map(|_| h.tick(true)).collect();
        assert_eq!(said, [placed([0, 66, 0])]);
    }

    #[test]
    fn the_stack_counts_only_when_the_players_change_has_reached_it() {
        let old = placed([0, 64, 0]);
        let mut h = handler(old);
        use_tool(&mut h, Tool::MoveY);
        h.wheel(1.0, true);
        for _ in 0..12 {
            h.tick(true);
            h.heard(old);
        }
        assert_eq!(h.settings(), placed([0, 65, 0]));
        h.heard(placed([0, 65, 0]));
        // A command moves it: followed, and the tool stays.
        h.heard(placed([5, 70, 5]));
        assert_eq!(h.settings(), placed([5, 70, 5]));
        assert_eq!(h.tool, Tool::MoveY);
        // A change the server never took is dropped after a while.
        h.wheel(1.0, true);
        for _ in 0..40 {
            h.tick(true);
            h.heard(placed([5, 70, 5]));
        }
        assert_eq!(h.settings(), placed([5, 70, 5]));
    }

    #[test]
    fn the_wheel_pushes_it_away_from_the_face_looked_at() {
        for rotation in [Rotation::None, Rotation::Clockwise90, Rotation::Clockwise180, Rotation::Counterclockwise90] {
            for mirror in [Mirror::None, Mirror::LeftRight, Mirror::FrontBack] {
                // Turned or not, it stands round (2, 65, 3).
                let mut t = Transformation::new([0; 3], rotation, mirror, [4, 3, 6]);
                t.target = [0, 64, 0];
                let mut h = handler(Settings { deployed: true, anchor: t.anchor(), rotation, mirror });
                use_tool(&mut h, Tool::Move);
                from_the_east(&mut h);
                assert!(h.face.is_some());
                // The lit face is the one towards the player, on the box as it is drawn.
                let lit = h.lit_face().unwrap().normal();
                let linear = h.pose(1.0).unmirrored().linear();
                let way = [0, 1, 2].map(|row| (0..3).map(|k| linear[row][k] * f64::from(lit[k])).sum::<f64>().round() as i32);
                assert_eq!(way, [1, 0, 0], "{rotation:?} {mirror:?}");
                let before = h.transformation.target;
                assert!(h.wheel(1.0, true));
                assert_eq!(h.transformation.target, [before[0] - 1, before[1], before[2]], "{rotation:?} {mirror:?}");
                assert!(h.wheel(-3.0, true));
                assert_eq!(h.transformation.target, before);
            }
        }
    }

    #[test]
    fn mirroring_needs_a_side_and_keeps_the_box() {
        let mut h = handler(placed([0, 64, 0]));
        use_tool(&mut h, Tool::Flip);
        assert_eq!(h.right_click(), Click::Taken);
        assert_eq!(h.settings().mirror, Mirror::None);
        assert!(h.mirror_plane().is_none());
        from_the_east(&mut h);
        // Looking along x, the plane stands across z.
        assert_eq!(h.mirror_plane(), Some(([-1.0, -1.0, 3.0], [5.0, 4.0, 3.0])));
        assert!(h.wheel(-1.0, true));
        assert_eq!(h.settings().mirror, Mirror::LeftRight);
        assert_eq!(h.transformation.target, [0, 64, 0]);
        // From above there is none.
        h.look([2.0, 90.0, 3.0], 0.0, 90.0, None);
        assert_eq!(h.face, Some(Dir::Up));
        h.right_click();
        assert_eq!(h.settings().mirror, Mirror::LeftRight);
    }

    #[test]
    fn printing_leaves_it_in_the_hand_unplaced() {
        let mut h = handler(placed([0, 64, 0]));
        use_tool(&mut h, Tool::Print);
        assert!(!h.wheel(1.0, true));
        assert_eq!(h.right_click(), Click::Print(placed([0, 64, 0])));
        assert_eq!((h.deployed, h.tool), (false, Tool::Deploy));
        // The old stack doesn't bring it back at once.
        h.heard(placed([0, 64, 0]));
        assert!(!h.deployed);
    }

    #[test]
    fn the_wheel_turns_the_belt_while_the_key_is_held() {
        let mut h = handler(placed([0, 64, 0]));
        assert!(!h.wheel(1.0, false));
        h.focus(true);
        assert!(h.wheel(-1.0, false));
        assert_eq!((h.belt.selection, h.tool), (1, Tool::Move));
        h.wheel(1.0, true);
        h.wheel(1.0, false);
        assert_eq!(h.belt.selection, 5);
        h.focus(false);
        assert_eq!(h.tool, Tool::Print);
    }

    #[test]
    fn ctrl_chooses_in_the_air_further_and_nearer() {
        let mut h = handler(FRESH);
        assert_eq!(h.range, 1);
        h.wheel(4.0, true);
        assert_eq!(h.range, 5);
        h.wheel(-40.0, true);
        assert_eq!(h.range, 1);
        assert_eq!(block_ahead([0.5, 64.5, 0.5], 0.0, 0.0, 5), [0, 64, 5]);
    }

    #[test]
    fn typing_a_place_in_puts_it_there() {
        let mut h = handler(FRESH);
        let typed = Settings { deployed: true, anchor: [-5, 70, 9], rotation: Rotation::Clockwise90, mirror: Mirror::FrontBack };
        h.edited(typed);
        assert_eq!(h.settings(), typed);
        assert_eq!(h.tool, Tool::Move);
        assert!(h.waits());
    }

    #[test]
    fn a_ray_meets_the_first_block_by_its_face() {
        let solid = |pos: Pos| pos == [5, 0, 0] || pos == [0, -3, 0];
        assert_eq!(trace_until([0.5, 0.5, 0.5], [9.5, 0.6, 0.4], solid), Some(([5, 0, 0], Dir::West)));
        assert_eq!(trace_until([0.5, 0.5, 0.5], [0.5, -9.5, 0.5], solid), Some(([0, -3, 0], Dir::Up)));
        assert_eq!(trace_until([0.5, 0.5, 0.5], [0.5, 9.5, 0.5], solid), None);
        assert_eq!(trace_until([0.5, 0.5, 0.5], [4.5, 0.5, 0.5], solid), None);
        // From inside: the way looked.
        assert_eq!(trace_until([5.5, 0.5, 0.5], [5.5, 0.5, 9.0], solid), Some(([5, 0, 0], Dir::South)));
        assert_eq!(trace_until([f64::NAN; 3], [0.0; 3], |_| true), None);
    }

    #[test]
    fn the_belt_stands_over_the_hotbar() {
        let h = handler(placed([0, 64, 0]));
        let layout = h.belt.layout([427, 240]);
        assert_eq!(layout.panel, [48, 135, 330, 30]);
        assert_eq!(layout.hint_y, Some(125));
        assert_eq!(layout.tip, None);
        assert_eq!(layout.icons[0], (Tool::Move, [79, 136], true, 1.0));
        assert_eq!(layout.icons[1], (Tool::MoveY, [129, 146], false, 0.2));
        assert_eq!(layout.name, [87, 153]);
        // One tool alone: a belt of 220, its tool in the middle and no line over it.
        let alone = handler(FRESH).belt.layout([427, 240]);
        assert_eq!((alone.panel, alone.hint_y), ([103, 135, 220, 30], None));
        assert_eq!(alone.icons[0].1, [199, 136]);
        // Held for a while it rises and tells what the tool does.
        let mut h = h;
        h.focus(true);
        for _ in 0..60 {
            h.tick(true);
        }
        let layout = h.belt.layout([427, 240]);
        assert!(layout.raised > 9.9);
        assert_eq!(layout.tip.unwrap().0, [48, 168, 330, 52]);
        assert_eq!(hotbar_frame([427, 240], 2), [165, 221]);
    }

    #[test]
    fn a_pattern_fills_its_box_to_the_pixel() {
        let pieces = pattern([3, 5, 40, 30]);
        assert_eq!(pieces.len(), 6);
        assert_eq!(pieces.iter().map(|p| p[2] * p[3]).sum::<i32>(), 40 * 30);
        assert_eq!(pieces[5], [35, 21, 8, 14]);
    }

    #[test]
    fn the_messages_read_back() {
        let there = Settings { deployed: true, anchor: [-5, 70, 9], rotation: Rotation::Clockwise180, mirror: Mirror::FrontBack };
        for ask in [
            Ask::Sync(8, there),
            Ask::Print(0, there),
            Ask::Select(None),
            Ask::Select(Some(([1, -2, 3], None))),
            Ask::Select(Some(([1, -2, 3], Some([4, 5, -6])))),
            Ask::Save { name: "My  house 2".to_owned(), convert: true },
            Ask::Save { name: String::new(), convert: false },
        ] {
            assert_eq!(Ask::decode(&ask.encode()), Some(ask));
        }
        for bad in ["", "sync", "sync 9 1 0 0 0 none none", "sync 1 1 0 0 none none", "select 1 2", "print 1 1 0 x 0 none none"] {
            assert_eq!(Ask::decode(bad), None, "{bad}");
        }
    }
}
