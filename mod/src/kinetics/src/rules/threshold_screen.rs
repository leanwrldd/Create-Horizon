//! The Threshold Switch's screen: the two thresholds, items or stacks, and the flip button. Ported from Create (MIT, the
//! Creators of Create), `mc1.21.1/dev` at 4148fd8: `ThresholdSwitchScreen` and `ConfigureThresholdSwitchPacket`, with
//! `ScrollInput.mouseScrolled`. The glue is `machines/threshold_screen.rs`.
//!
//! Known differences from Create: a structure depth (`ThresholdType.CUSTOM`) always steps by one block, where Create steps it by 64
//! if the switch was set to stacks before; the block beside the window is its flat item picture, as on the other screens; a click on the
//! picture of the block it looks at opens no Ponder page.

use super::gui_textures::{Gui, gui, icon};
use super::stockpile_switch::{BUCKET, Kind, STACK};
use super::trains::station_screen::Rect;
use crate::Pos;

/// `AllGuiTextures.THRESHOLD_SWITCH` and its parts.
pub const WINDOW: Gui = gui("threshold_switch", 0, 0, 182, 103);
const ITEM_INPUTS: Gui = gui("threshold_switch", 0, 105, 115, 22);
const MISC_INPUTS: Gui = gui("threshold_switch", 0, 129, 115, 22);
pub const CURRENT_STATE: Gui = gui("threshold_switch", 0, 153, 24, 24);
pub const I_FLIP: Gui = icon(8, 4);

pub const CONFIRM: Rect = Rect { x: 149, y: 79, w: 18, h: 18 };
pub const FLIP: Rect = Rect { x: 120, y: 79, w: 18, h: 18 };
/// `inStacks`: one input over both rows.
pub const STACKS: Rect = Rect { x: 100, y: 23, w: 52, h: 42 };
/// The block it looks at.
pub const TARGET: Rect = Rect { x: 13, y: 80, w: 16, h: 16 };
/// Where the two input strips go.
pub const INPUTS: [(i32, i32); 2] = [(44, 21), (44, 45)];
/// The torches: the upper row's, the lower row's.
pub const TORCHES: [Rect; 2] = [Rect { x: 23, y: 24, w: 16, h: 16 }, Rect { x: 23, y: 50, w: 16, h: 16 }];
/// `lastModification >= 20`: ticks after the last change until it is sent.
const SEND_AFTER: i32 = 20;

/// `guiLeft`, `guiTop`: the window in the middle of the screen, 20 pixels to the left (`setWindowOffset(-20, 0)`).
pub fn corner(size: [i32; 2]) -> (i32, i32) {
    ((size[0] - WINDOW.w) / 2 - 20, (size[1] - WINDOW.h) / 2)
}

/// A threshold input: the upper one (`onAbove`) or the lower one (`offBelow`).
pub fn input(kind: Kind, lower: bool) -> Rect {
    Rect { x: 48, y: if lower { 47 } else { 23 }, w: if kind == Kind::Items { 48 } else { 103 }, h: 18 }
}

pub fn input_strip(kind: Kind) -> Gui {
    if kind == Kind::Items { ITEM_INPUTS } else { MISC_INPUTS }
}

/// The marker round the torch whose threshold holds now.
pub fn state_at(on: bool) -> (i32, i32) {
    (20, if on { 20 } else { 44 })
}

/// What the switch reads and gives now (server to client).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub kind: Kind,
    pub current: i32,
    pub min: i32,
    pub max: i32,
    /// `state`: past the upper threshold and not yet down to the lower one, before the flip.
    pub on: bool,
    /// The block it looks at, empty for none.
    pub target: String,
}

/// What the screen sets (`ConfigureThresholdSwitchPacket`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub on_above: i32,
    pub off_below: i32,
    pub inverted: bool,
    pub stacks: bool,
}

fn number(text: Option<&str>) -> Option<i32> {
    text?.parse().ok()
}

fn flag(text: Option<&str>) -> Option<bool> {
    match text? {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

impl View {
    pub fn encode(&self) -> String {
        let kind = match self.kind {
            Kind::Unsupported => 0,
            Kind::Items => 1,
            Kind::Fluids => 2,
            Kind::Height => 3,
        };
        format!("{kind} {} {} {} {} {}", self.current, self.min, self.max, i32::from(self.on), self.target)
    }

    pub fn decode(text: &str) -> Option<View> {
        let mut parts = text.splitn(6, ' ');
        let kind = match number(parts.next())? {
            0 => Kind::Unsupported,
            1 => Kind::Items,
            2 => Kind::Fluids,
            3 => Kind::Height,
            _ => return None,
        };
        let [current, min, max] = [number(parts.next())?, number(parts.next())?, number(parts.next())?];
        let on = flag(parts.next())?;
        Some(View { kind, current, min, max, on, target: parts.next()?.to_owned() })
    }
}

impl Settings {
    pub fn encode(&self) -> String {
        format!("{} {} {} {}", self.on_above, self.off_below, i32::from(self.inverted), i32::from(self.stacks))
    }

    pub fn decode(text: &str) -> Option<Settings> {
        let mut parts = text.split(' ');
        let settings = Settings {
            on_above: number(parts.next())?,
            off_below: number(parts.next())?,
            inverted: flag(parts.next())?,
            stacks: flag(parts.next())?,
        };
        parts.next().is_none().then_some(settings)
    }
}

/// What opens the screen: the block, its settings and what it reads.
pub fn encode_open(pos: Pos, settings: &Settings, view: &View) -> String {
    format!("{} {} {}\n{}\n{}", pos[0], pos[1], pos[2], settings.encode(), view.encode())
}

pub fn decode_open(text: &str) -> Option<(Pos, Settings, View)> {
    let mut lines = text.splitn(3, '\n');
    let mut at = lines.next()?.split(' ');
    let pos = [number(at.next())?, number(at.next())?, number(at.next())?];
    Some((pos, Settings::decode(lines.next()?)?, View::decode(lines.next()?)?))
}

/// The open screen's state.
#[derive(Clone, Debug)]
pub struct Screen {
    pub settings: Settings,
    pub view: View,
    /// `lastModification`: ticks since a threshold changed, or -1.
    changed: i32,
}

impl Screen {
    pub fn new(settings: Settings, view: View) -> Screen {
        let mut screen = Screen { settings, view, changed: -1 };
        // `init` calls both inputs' `onChanged`.
        screen.upper_changed();
        screen.lower_changed();
        screen.settle();
        screen
    }

    /// `getValueStep`.
    pub fn step(&self) -> i32 {
        match self.view.kind {
            Kind::Fluids => BUCKET,
            Kind::Items if self.settings.stacks => STACK,
            _ => 1,
        }
    }

    /// The upper input moved: the lower one stays under it.
    fn upper_changed(&mut self) {
        self.changed = 0;
        let step = self.step();
        let (on, off) = (self.settings.on_above, self.settings.off_below);
        if !(off / step == 0 && on / step == 0) && off / step >= on / step {
            self.settings.off_below = (on - step) / step * step;
        }
    }

    /// The lower input moved: the upper one stays over it.
    fn lower_changed(&mut self) {
        self.changed = 0;
        let step = self.step();
        let (on, off) = (self.settings.on_above, self.settings.off_below);
        if !(off / step == 0 && on / step == 0) && on / step <= off / step {
            self.settings.on_above = (off + step) / step * step;
        }
    }

    /// The range of the upper or the lower input, both ends included (`updateInputBoxes`).
    fn range(&self, lower: bool) -> (i32, i32) {
        let step = self.step();
        if lower { (self.view.min, self.view.max - step) } else { (self.view.min + step, self.view.max) }
    }

    /// `updateInputBoxes`: both thresholds in whole steps of what the block holds.
    fn settle(&mut self) {
        if self.view.kind == Kind::Unsupported {
            return;
        }
        let step = self.step();
        let round = |value: i32, (min, max): (i32, i32)| (value / step * step).min(max).max(min);
        let on = round(self.settings.on_above, self.range(false));
        if on != self.settings.on_above {
            self.settings.on_above = on;
            self.upper_changed();
        }
        let off = round(self.settings.off_below, self.range(true));
        if off != self.settings.off_below {
            self.settings.off_below = off;
            self.lower_changed();
        }
    }

    /// `ScrollInput.mouseScrolled` on the input under `mouse`; the new state and its range for the sound when it changed.
    pub fn scroll(&mut self, corner: (i32, i32), mouse: [f32; 2], up: bool, shift: bool) -> Option<(i32, i32, i32)> {
        if self.view.kind == Kind::Unsupported {
            return None;
        }
        let on = |rect: Rect| rect.contains(corner.0, corner.1, mouse);
        if self.view.kind == Kind::Items && on(STACKS) {
            // `SelectionScrollInput` is turned round: down the list as the wheel goes down.
            let stacks = !up;
            let changed = stacks != self.settings.stacks;
            self.settings.stacks = stacks;
            if changed {
                self.settle();
            }
            return changed.then_some((i32::from(stacks), 0, 2));
        }
        let lower = [false, true].into_iter().find(|lower| on(input(self.view.kind, *lower)))?;
        let (min, max) = self.range(lower);
        let before = if lower { self.settings.off_below } else { self.settings.on_above };
        let step = self.step() * if shift { 10 } else { 1 };
        let mut state = before + if up { step } else { -step };
        if shift {
            // `shiftStep`.
            state -= state % 5;
        }
        // `clampState`: the upper end first.
        state = state.min(max).max(min);
        if state == before {
            return None;
        }
        if lower {
            self.settings.off_below = state;
            self.lower_changed();
        } else {
            self.settings.on_above = state;
            self.upper_changed();
        }
        self.settle();
        Some((state, min, max + 1))
    }

    /// Once a client tick; true when the settings are to be sent.
    pub fn tick(&mut self) -> bool {
        self.settle();
        if self.changed >= 0 {
            self.changed += 1;
        }
        let due = self.changed >= SEND_AFTER;
        if due {
            self.changed = -1;
        }
        due
    }

    /// `flipSignals`: sent at once.
    pub fn flip(&mut self) {
        self.settings.inverted = !self.settings.inverted;
    }

    /// The number an input shows, in its steps; `None` with nothing to read.
    pub fn shown(&self, lower: bool) -> Option<i32> {
        let value = if lower { self.settings.off_below } else { self.settings.on_above };
        (self.view.kind != Kind::Unsupported).then(|| value / self.step())
    }

    /// `ThresholdSwitchBlockEntity.format`: the lang key a number of steps is written with; true when it takes the number itself.
    pub fn unit(&self) -> (&'static str, bool) {
        match self.view.kind {
            Kind::Height => ("gui.threshold_switch.pulley_y_level", true),
            Kind::Items if self.settings.stacks => ("schedule.condition.threshold.stacks", false),
            Kind::Items => ("schedule.condition.threshold.items", false),
            _ => ("schedule.condition.threshold.buckets", false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(kind: Kind, max: i32, on_above: i32, off_below: i32) -> Screen {
        let view = View { kind, current: 0, min: 0, max, on: false, target: "minecraft:chest".into() };
        Screen::new(Settings { on_above, off_below, inverted: false, stacks: false }, view)
    }

    const AT: (i32, i32) = (0, 0);

    fn over(kind: Kind, lower: bool) -> [f32; 2] {
        let rect = input(kind, lower);
        [rect.x as f32 + 1.0, rect.y as f32 + 1.0]
    }

    fn both(s: &Screen) -> (i32, i32) {
        (s.settings.on_above, s.settings.off_below)
    }

    #[test]
    fn the_messages_come_back() {
        let s = screen(Kind::Items, 1728, 128, 64);
        assert_eq!(decode_open(&encode_open([-4, 70, 12], &s.settings, &s.view)), Some(([-4, 70, 12], s.settings, s.view.clone())));
        let none = View { target: String::new(), kind: Kind::Unsupported, ..s.view };
        assert_eq!(View::decode(&none.encode()), Some(none));
        for bad in ["", "1 2 0", "1 2 0 0 5", "1 2 7 0", "x 2 0 0"] {
            assert_eq!(Settings::decode(bad), None, "{bad:?}");
        }
        assert_eq!(View::decode("9 0 0 0 0 a"), None);
    }

    #[test]
    fn the_wheel_moves_a_threshold_and_pushes_the_other() {
        let mut s = screen(Kind::Items, 1728, 128, 64);
        assert_eq!(s.scroll(AT, over(Kind::Items, false), true, false), Some((129, 1, 1729)));
        assert_eq!(both(&s), (129, 64));
        // Shift: ten at a time, to a multiple of five.
        s.scroll(AT, over(Kind::Items, false), true, true);
        assert_eq!(both(&s), (135, 64));
        for _ in 0..8 {
            s.scroll(AT, over(Kind::Items, true), true, true);
        }
        assert_eq!(both(&s), (141, 140));
        // The lower one can't pass the upper one downwards either.
        let mut s = screen(Kind::Items, 1728, 66, 64);
        s.scroll(AT, over(Kind::Items, false), false, false);
        s.scroll(AT, over(Kind::Items, false), false, false);
        assert_eq!(both(&s), (64, 63));
        // Nothing under the pointer.
        assert_eq!(s.scroll(AT, [0.0, 0.0], true, false), None);
    }

    #[test]
    fn stacks_and_buckets_go_in_whole_steps() {
        let mut s = screen(Kind::Items, 1728, 130, 64);
        let stacks = [STACKS.x as f32 + 1.0, STACKS.y as f32 + 1.0];
        assert_eq!(s.scroll(AT, stacks, false, false), Some((1, 0, 2)));
        assert_eq!(s.scroll(AT, stacks, false, false), None);
        assert_eq!((both(&s), s.shown(false), s.shown(true)), ((128, 64), Some(2), Some(1)));
        s.scroll(AT, over(Kind::Items, false), true, false);
        assert_eq!(s.shown(false), Some(3));
        let s = screen(Kind::Fluids, 8000, 128, 64);
        assert_eq!((both(&s), s.shown(false)), ((1000, 0), Some(1)));
        assert_eq!(screen(Kind::Unsupported, 0, 128, 64).shown(false), None);
    }

    #[test]
    fn a_threshold_stays_in_what_the_block_holds() {
        let mut s = screen(Kind::Items, 64, 128, 100);
        assert_eq!(both(&s), (64, 63));
        assert_eq!(s.scroll(AT, over(Kind::Items, false), true, false), None);
        for _ in 0..80 {
            s.scroll(AT, over(Kind::Items, true), false, false);
        }
        assert_eq!(both(&s), (64, 0));
    }

    #[test]
    fn a_change_is_sent_after_a_second() {
        let mut s = screen(Kind::Items, 1728, 128, 64);
        assert_eq!((0..40).filter(|_| s.tick()).count(), 1);
        s.scroll(AT, over(Kind::Items, false), true, false);
        assert_eq!((0..19).filter(|_| s.tick()).count(), 0);
        assert!(s.tick() && !s.tick());
    }
}
