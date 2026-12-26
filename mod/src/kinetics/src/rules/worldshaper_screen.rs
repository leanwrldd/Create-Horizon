//! The Creative Worldshaper's screen (`ZapperScreen`, `WorldshaperScreen`): where its parts are and what a click, the wheel
//! and a change of brush do to the choice. No game types: the glue is `machines/worldshaper_screen.rs`.

use super::gui_textures::{Gui, gui, icon};
use super::trains::station_screen::Rect;
use super::worldshaper::{Brush, Pattern, Placement, Settings, Tool};

pub const WINDOW: Gui = gui("curiosities", 0, 0, 234, 103);
/// `TERRAINZAPPER_INACTIVE_PARAM`: over a number the brush doesn't use.
pub const UNUSED: Gui = gui("curiosities", 238, 0, 18, 18);
/// `Indicator`, off and on.
pub const LIGHTS: [Gui; 2] = [gui("widgets", 0, 18, 18, 6), gui("widgets", 18, 18, 18, 6)];

pub const TITLE_COLOUR: u32 = 0x54_214F;
/// `fontColor`: over the tools and the placements.
pub const SECTION_COLOUR: u32 = 0x76_7676;

pub const BRUSH: Rect = Rect { x: 56, y: 20, w: 77, h: 18 };
pub const BRUSH_LABEL: (i32, i32) = (61, 25);
pub const CONFIRM: Rect = square(WINDOW.w - 33, WINDOW.h - 24);
pub const TOOL_LABEL: (i32, i32) = (7, 69);
pub const PLACEMENT_LABEL: (i32, i32) = (136, 69);
/// `renderBlock`: a block of 20 pixels turned as an item in a slot is, so its icon at twice the size.
pub const BLOCK_AT: (i32, i32) = (16, 23);
pub const BLOCK_SIZE: i32 = 32;
/// `renderZapper`: the tool itself at four times its size.
pub const ZAPPER_AT: (i32, i32) = (WINDOW.w, WINDOW.h - 48);
pub const ZAPPER_SIZE: i32 = 64;

const fn square(x: i32, y: i32) -> Rect {
    Rect { x, y, w: 18, h: 18 }
}

/// One of the brush's numbers.
pub fn number(index: usize) -> Rect {
    square(56 + 20 * index as i32, 40)
}

/// Where a number's text is centred.
pub fn number_label(index: usize) -> (i32, i32) {
    (65 + 20 * index as i32, 45)
}

pub fn pattern(index: usize) -> Rect {
    square(WINDOW.w - 76 + index as i32 % 3 * 18, 21 + index as i32 / 3 * 18)
}

pub fn tool(index: usize) -> Rect {
    square(7 + index as i32 * 18, 79)
}

pub fn placement(index: usize) -> Rect {
    square(136 + index as i32 * 18, 79)
}

/// The two switches of the brushes that follow the ground: diagonals, then other blocks.
pub fn follow(index: usize) -> Rect {
    square(7 + 4 * 18 + index as i32 * 18, 79)
}

pub const FOLLOW_ICONS: [Gui; 2] = [icon(2, 7), icon(3, 7)];
pub const FOLLOW_KEYS: [&str; 2] = ["gui.terrainzapper.searchDiagonal", "gui.terrainzapper.searchFuzzy"];

pub fn pattern_icon(pattern: Pattern) -> Gui {
    match pattern {
        Pattern::Solid => icon(0, 6),
        Pattern::Checkered => icon(1, 6),
        Pattern::InverseCheckered => icon(2, 6),
        Pattern::Chance25 => icon(3, 6),
        Pattern::Chance50 => icon(0, 7),
        Pattern::Chance75 => icon(1, 7),
    }
}

pub fn tool_icon(tool: Tool) -> Gui {
    let at = Tool::ALL.iter().position(|other| *other == tool).unwrap_or(0);
    icon(7 + at as i32, 2)
}

pub fn placement_icon(placement: Placement) -> Gui {
    let at = Placement::ALL.iter().position(|other| *other == placement).unwrap_or(0);
    icon(4 + at as i32, 2)
}

/// `setWindowOffset(-10, 0)`: the window's corner.
pub fn corner(size: [i32; 2]) -> (i32, i32) {
    ((size[0] - WINDOW.w) / 2 - 10, (size[1] - WINDOW.h) / 2)
}

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Brush,
    Number(usize),
    Pattern(Pattern),
    Tool(Tool),
    Placement(Placement),
    Follow(usize),
    Confirm,
}

/// The screen's state: the numbers and the two switches are kept apart, as Create's screen keeps them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub pattern: Pattern,
    pub brush: Brush,
    pub numbers: [i32; 3],
    /// Diagonals, and other blocks.
    pub follow: [bool; 2],
    pub tool: Tool,
    pub placement: Placement,
}

impl Choice {
    pub fn new(set: &Settings) -> Self {
        let follow = [set.params[1] == 0, set.params[2] == 0];
        let mut choice =
            Self { pattern: set.pattern, brush: set.brush, numbers: set.params, follow, tool: set.tool, placement: set.placement };
        choice.brush_changed();
        choice
    }

    /// `initBrushParams`: the numbers move into the new brush's ranges, and a tool it doesn't have becomes its first.
    fn brush_changed(&mut self) {
        for (index, number) in self.numbers.iter_mut().enumerate() {
            let (min, max) = self.brush.range(index);
            *number = (*number).clamp(min, max);
        }
        if !self.brush.tools().contains(&self.tool) {
            self.tool = self.brush.tools()[0];
        }
    }

    /// `getConfigurationPacket`.
    pub fn settings(&self) -> Settings {
        let mut params = self.numbers;
        if self.brush.follows() {
            params[1..].copy_from_slice(&self.follow.map(|on| i32::from(!on)));
        }
        Settings { pattern: self.pattern, brush: self.brush, params, tool: self.tool, placement: self.placement }
    }

    /// The part of the window (its corner at `left`, `top`) under the pointer.
    pub fn spot(&self, left: i32, top: i32, mouse: [f32; 2]) -> Option<Spot> {
        let on = |rect: Rect| rect.contains(left, top, mouse);
        let find = |count: usize, place: fn(usize) -> Rect| (0..count).find(|index| on(place(*index)));
        if on(CONFIRM) {
            Some(Spot::Confirm)
        } else if on(BRUSH) {
            Some(Spot::Brush)
        } else if let Some(at) = find(self.brush.amount(), number) {
            Some(Spot::Number(at))
        } else if let Some(at) = find(Pattern::ALL.len(), pattern) {
            Some(Spot::Pattern(Pattern::ALL[at]))
        } else if let Some(at) = find(self.brush.tools().len(), tool) {
            Some(Spot::Tool(self.brush.tools()[at]))
        } else if let Some(at) = find(if self.brush.follows() { 2 } else { 0 }, follow) {
            Some(Spot::Follow(at))
        } else {
            let options = if self.brush.has_placement_options() { Placement::ALL.len() } else { 0 };
            find(options, placement).map(|at| Spot::Placement(Placement::ALL[at]))
        }
    }

    pub fn click(&mut self, spot: Spot) {
        match spot {
            Spot::Pattern(pattern) => self.pattern = pattern,
            Spot::Tool(tool) => self.tool = tool,
            Spot::Placement(placement) => self.placement = placement,
            Spot::Follow(at) => self.follow[at] ^= true,
            Spot::Brush | Spot::Number(_) | Spot::Confirm => {}
        }
    }

    /// `ScrollInput.mouseScrolled`: the new state with its range when it changed. A list goes up as the wheel does, a number
    /// grows, by five with Shift.
    pub fn scroll(&mut self, spot: Spot, up: bool, shift: bool) -> Option<(i32, i32, i32)> {
        match spot {
            Spot::Brush => {
                let at = Brush::ALL.iter().position(|brush| *brush == self.brush).unwrap_or(0) as i32;
                let last = Brush::ALL.len() as i32 - 1;
                let next = (at + if up { -1 } else { 1 }).clamp(0, last);
                if next == at {
                    return None;
                }
                self.brush = Brush::ALL[next as usize];
                self.brush_changed();
                Some((next, 0, last))
            }
            Spot::Number(index) => {
                let (min, max) = self.brush.range(index);
                let old = self.numbers[index];
                let mut next = old + if up { 1 } else { -1 } * if shift { 5 } else { 1 };
                if shift {
                    next -= next % 5;
                }
                self.numbers[index] = next.clamp(min, max);
                (self.numbers[index] != old).then_some((self.numbers[index], min, max))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn middle(rect: Rect) -> [f32; 2] {
        [(rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32]
    }

    #[test]
    fn the_parts_are_where_creates_screen_puts_them() {
        assert_eq!((pattern(4).x, pattern(4).y), (176, 39));
        assert_eq!((follow(1).x, tool(5).x, placement(2).x), (97, 97, 172));
        assert_eq!((CONFIRM.x, CONFIRM.y), (201, 79));
        assert_eq!((tool_icon(Tool::Flatten).u, tool_icon(Tool::Flatten).v), (12 * 16, 32));
        assert_eq!((placement_icon(Placement::Merged).u, pattern_icon(Pattern::Chance50).v), (64, 112));
        assert_eq!(corner([640, 360]), (193, 128));
    }

    #[test]
    fn the_pointer_finds_only_what_the_brush_has() {
        let mut choice = Choice::new(&Settings::NEW);
        assert_eq!(choice.spot(0, 0, middle(number(2))), Some(Spot::Number(2)));
        assert_eq!(choice.spot(0, 0, middle(tool(5))), Some(Spot::Tool(Tool::Flatten)));
        assert_eq!(choice.spot(0, 0, middle(placement(1))), Some(Spot::Placement(Placement::Attached)));
        for _ in 0..3 {
            choice.scroll(Spot::Brush, false, false);
        }
        assert_eq!((choice.brush, choice.tool), (Brush::Surface, Tool::Overlay));
        assert_eq!(choice.spot(0, 0, middle(number(2))), None);
        assert_eq!(choice.spot(0, 0, middle(tool(5))), Some(Spot::Follow(1)));
        assert_eq!(choice.spot(0, 0, middle(placement(1))), None);
    }

    #[test]
    fn the_wheel_steps_and_stops_at_the_ends() {
        let mut choice = Choice::new(&Settings::NEW);
        assert_eq!(choice.scroll(Spot::Brush, true, false), None);
        assert_eq!(choice.scroll(Spot::Number(0), false, false), None);
        assert_eq!(choice.scroll(Spot::Number(0), true, true), Some((5, 1, 32)));
        assert_eq!(choice.scroll(Spot::Number(0), true, true), Some((10, 1, 32)));
        for _ in 0..9 {
            choice.scroll(Spot::Number(0), true, true);
        }
        assert_eq!(choice.numbers, [32, 1, 1]);
        // A smaller brush takes the number down with it, for good.
        choice.scroll(Spot::Brush, false, false);
        assert_eq!((choice.brush, choice.numbers[0]), (Brush::Sphere, 10));
        choice.scroll(Spot::Brush, true, false);
        assert_eq!(choice.numbers[0], 10);
    }

    #[test]
    fn the_switches_are_saved_as_numbers() {
        let mut choice = Choice::new(&Settings { brush: Brush::Cluster, params: [4, 0, 1], tool: Tool::Clear, ..Settings::NEW });
        assert_eq!(choice.follow, [true, false]);
        choice.click(Spot::Follow(1));
        choice.click(Spot::Pattern(Pattern::Checkered));
        let set = choice.settings();
        assert_eq!((set.params, set.pattern, set.tool), ([4, 0, 0], Pattern::Checkered, Tool::Clear));
        assert_eq!(Settings::decode(&set.encode()), Some(set));
        // Every brush's first look is one the server takes.
        for brush in Brush::ALL {
            let set = Choice::new(&Settings { brush, ..Settings::NEW }).settings();
            assert_eq!(Settings::decode(&set.encode()), Some(set), "{brush:?}");
        }
    }
}
