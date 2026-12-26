//! The Elevator Contact's screen: the floor's short name, its description and the door control. Ported from
//! Create (MIT, the Creators of Create), `mc1.21.1/dev` at 4148fd8: `ElevatorContactScreen` and
//! `ElevatorContactEditPacket`. The glue is `machines/elevator_screen.rs`.
//!
//! Known difference from Create: the block beside the window is its flat item picture, as on the other screens.

use super::gui_textures::{Gui, gui};
use super::trains::station_screen::Rect;
use super::trains::train_doors::DoorControl;
use crate::Pos;

/// `AllGuiTextures.ELEVATOR_CONTACT`.
pub const WINDOW: Gui = gui("display_link", 20, 172, 233, 82);
/// The longest names (`EditBox.setMaxLength`).
pub const SHORT_MAX: usize = 4;
pub const LONG_MAX: usize = 30;

pub const CONFIRM: Rect = Rect { x: 200, y: 58, w: 18, h: 18 };
pub const DOOR: Rect = Rect { x: 58, y: 57, w: 53, h: 16 };
pub const DOOR_ITEM: (i32, i32) = (37, 58);
/// Where a click goes to a name, and where the pointer explains it.
pub const SHORT: Rect = Rect { x: 21, y: 23, w: 30, h: 18 };
pub const LONG: Rect = Rect { x: 57, y: 23, w: 147, h: 18 };
pub const LONG_X: i32 = 63;
pub const TEXT_Y: i32 = 30;

/// `guiLeft`, `guiTop`: the window and the 30 pixels beside it in the middle of the screen.
pub fn corner(size: [i32; 2]) -> (i32, i32) {
    ((size[0] - WINDOW.w - 30) / 2, (size[1] - WINDOW.h) / 2)
}

/// `centerInput`: the short name is written round the middle of its box.
pub fn short_x(width: f32) -> i32 {
    if width <= 0.0 { 34 } else { 36 - width as i32 / 2 }
}

/// The door control `steps` of the wheel on (`SelectionScrollInput`: down the list as the wheel goes down).
pub fn scroll_door(mode: DoorControl, up: bool) -> DoorControl {
    let all = DoorControl::ALL;
    let at = all.iter().position(|m| *m == mode).unwrap_or(0);
    all[if up { at.saturating_sub(1) } else { (at + 1).min(all.len() - 1) }]
}

/// What opens the screen (server to client) and what its button sends back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub pos: Pos,
    pub door: DoorControl,
    pub short: String,
    pub long: String,
}

fn name(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(most).collect()
}

impl Message {
    pub fn encode(&self) -> String {
        let [x, y, z] = self.pos;
        format!("{x} {y} {z}\n{}\n{}\n{}", self.door.id(), name(&self.short, SHORT_MAX), name(&self.long, LONG_MAX))
    }

    /// The names cut to what the boxes hold, whoever sent them.
    pub fn decode(text: &str) -> Option<Message> {
        let mut lines = text.split('\n');
        let mut at = lines.next()?.split(' ').map(|n| n.parse::<i32>().ok());
        let pos = [at.next()??, at.next()??, at.next()??];
        let door = DoorControl::parse(lines.next()?)?;
        Some(Message { pos, door, short: name(lines.next()?, SHORT_MAX), long: name(lines.next()?, LONG_MAX) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_comes_back_and_its_names_are_cut() {
        let sent = Message { pos: [-4, 70, 12], door: DoorControl::East, short: "B1".into(), long: "The cellar".into() };
        assert_eq!(Message::decode(&sent.encode()), Some(sent.clone()));
        let long = Message { short: "123456".into(), long: "x".repeat(50), ..sent };
        let read = Message::decode(&long.encode()).unwrap();
        assert_eq!((read.short.as_str(), read.long.len()), ("1234", LONG_MAX));
        for bad in ["", "1 2\nall\n\n", "1 2 3\nsideways\n\n", "1 2 3\nall\n"] {
            assert_eq!(Message::decode(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_wheel_steps_the_doors_and_stops_at_both_ends() {
        assert_eq!(scroll_door(DoorControl::All, false), DoorControl::North);
        assert_eq!(scroll_door(DoorControl::All, true), DoorControl::All);
        assert_eq!(scroll_door(DoorControl::None, false), DoorControl::None);
        assert_eq!(corner([640, 360]), (188, 139));
        assert_eq!((short_x(0.0), short_x(12.0)), (34, 30));
    }
}
