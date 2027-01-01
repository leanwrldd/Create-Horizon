//! The layouts and the typing of the schematic items' two screens: the name of a selection (`SchematicPromptScreen`) and the
//! place, turn and mirror of a written Schematic (`SchematicEditScreen`). No game types.
//!
//! Known difference from Create, for the README: coordinates are pasted with spaces after the commas too (Create means to,
//! and doesn't).

use crate::rules::gui_textures::{self as tex, Gui};
use crate::rules::gui_textures_logistics::{SCHEMATIC, SCHEMATIC_PROMPT};
use crate::rules::schematic_structure::Pos;
use crate::rules::schematic_tools::Settings;
use crate::rules::schematic_transform::{Mirror, Rotation};
use crate::rules::trains::station_screen::{Rect, TextField};

pub const TITLE_COLOUR: u32 = 0x50_5050;
/// The windows' parts start two pixels under their top.
pub const DOWN: i32 = 2;

/// Where a window of `gui`'s size goes, `by` pixels aside.
fn corner(size: [i32; 2], gui: &Gui, by: i32) -> (i32, i32) {
    ((size[0] - gui.w) / 2 + by, (size[1] - gui.h) / 2)
}

/// Where the title starts (`x + (background.getWidth() - 8 - font.width(title)) / 2`) in a window `w` wide.
pub fn title_x(w: i32, text: i32) -> i32 {
    (w - 8 - text) / 2
}

pub mod prompt {
    use super::*;

    pub const WINDOW: Gui = SCHEMATIC_PROMPT;
    pub const NAME: Rect = Rect::new(49, 26 + DOWN, 131, 10);
    pub const DISCARD: Rect = Rect::new(7, 53 + DOWN, 18, 18);
    pub const SAVE: Rect = Rect::new(158, 53 + DOWN, 18, 18);
    pub const CONVERT: Rect = Rect::new(180, 53 + DOWN, 18, 18);
    pub const I_SCHEMATIC: Gui = tex::icon(0, 8);
    /// The Schematic beside the name, and the big Quill beside the window.
    pub const ICON_AT: (i32, i32) = (22, 24);
    pub const ITEM_AT: (i32, i32) = (WINDOW.w + 6, WINDOW.h - 38);

    pub fn corner(size: [i32; 2]) -> (i32, i32) {
        super::corner(size, &WINDOW, 0)
    }
}

pub mod edit {
    use super::*;

    pub const WINDOW: Gui = SCHEMATIC;
    /// The x, y and z boxes.
    pub const FIELDS: [Rect; 3] = [Rect::new(50, 26 + DOWN, 34, 10), Rect::new(90, 26 + DOWN, 34, 10), Rect::new(130, 26 + DOWN, 34, 10)];
    pub const ROTATION: Rect = Rect::new(45, 43 + DOWN, 118, 18);
    pub const ROTATION_LABEL: (i32, i32) = (50, 48 + DOWN);
    pub const MIRROR: Rect = Rect::new(45, 65 + DOWN, 118, 18);
    pub const MIRROR_LABEL: (i32, i32) = (50, 70 + DOWN);
    pub const CONFIRM: Rect = Rect::new(WINDOW.w - 33, WINDOW.h - 26 + DOWN, 18, 18);
    pub const ITEM_AT: (i32, i32) = (WINDOW.w + 6, WINDOW.h - 40);

    pub const ROTATIONS: [&str; 4] =
        ["schematic.rotation.none", "schematic.rotation.cw90", "schematic.rotation.cw180", "schematic.rotation.cw270"];
    pub const MIRRORS: [&str; 3] = ["schematic.mirror.none", "schematic.mirror.leftRight", "schematic.mirror.frontBack"];

    pub fn corner(size: [i32; 2]) -> (i32, i32) {
        super::corner(size, &WINDOW, -6)
    }

    /// What is typed and chosen.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Edit {
        pub fields: [TextField; 3],
        /// Places in [`ROTATIONS`] and [`MIRRORS`].
        pub rotation: usize,
        pub mirror: usize,
    }

    /// `setFilter`: nothing, a minus, or a number.
    fn is_number(text: &str) -> bool {
        text.is_empty() || text == "-" || text.parse::<i32>().is_ok()
    }

    impl Edit {
        /// What the Schematic says; one that isn't placed starts where the player stands.
        pub fn new(settings: Settings, player: Pos) -> Edit {
            let at = if settings.deployed { settings.anchor } else { player };
            let fields = at.map(|n| {
                let mut field = TextField::new(6);
                field.set(&n.to_string());
                field
            });
            let mirror = match settings.mirror {
                Mirror::None => 0,
                Mirror::LeftRight => 1,
                Mirror::FrontBack => 2,
            };
            Edit { fields, rotation: settings.rotation.quarters() as usize, mirror }
        }

        /// The placement, when all three are numbers.
        pub fn settings(&self) -> Option<Settings> {
            let at: Vec<i32> = self.fields.iter().map(|field| field.value().parse().ok()).collect::<Option<_>>()?;
            Some(Settings {
                deployed: true,
                anchor: at.try_into().ok()?,
                rotation: Rotation::from_quarters(self.rotation as i32),
                mirror: [Mirror::None, Mirror::LeftRight, Mirror::FrontBack][self.mirror],
            })
        }

        pub fn focused(&self) -> Option<usize> {
            self.fields.iter().position(|field| field.focused)
        }

        pub fn focus(&mut self, at: Option<usize>) {
            for (i, field) in self.fields.iter_mut().enumerate() {
                field.focus(Some(i) == at);
            }
        }

        /// Tab, or with Shift the other way.
        pub fn focus_next(&mut self, back: bool) {
            let next = match self.focused() {
                None => if back { 2 } else { 0 },
                Some(at) => (at + if back { 2 } else { 1 }) % 3,
            };
            self.focus(Some(next));
        }

        /// A change to the box being typed in, taken back when it leaves no number.
        fn change(&mut self, by: impl FnOnce(&mut TextField) -> bool) -> bool {
            let Some(at) = self.focused() else { return false };
            let old = self.fields[at].clone();
            let took = by(&mut self.fields[at]);
            if !is_number(&self.fields[at].value()) {
                self.fields[at] = old;
            }
            took
        }

        pub fn typed(&mut self, c: char) {
            self.change(|field| field.insert(c));
        }

        pub fn key(&mut self, key: &str) -> bool {
            self.change(|field| field.key(key))
        }

        /// Ctrl+V: `x, y, z` fills all three; other text goes into the box being typed in.
        pub fn paste(&mut self, text: &str) {
            let parts: Vec<&str> = text.split(',').map(str::trim).collect();
            let fits = |part: &&str| part.len() <= 6 && part.parse::<i32>().is_ok();
            if parts.len() == 3 && parts.iter().all(fits) {
                for (field, part) in self.fields.iter_mut().zip(parts) {
                    field.set(part);
                }
                return;
            }
            self.change(|field| text.trim().chars().fold(false, |took, c| field.insert(c) || took));
        }

        /// The wheel over the rotation: up is the one before.
        pub fn scroll_rotation(&mut self, up: bool) {
            self.rotation = step(self.rotation, up, ROTATIONS.len());
        }

        pub fn scroll_mirror(&mut self, up: bool) {
            self.mirror = step(self.mirror, up, MIRRORS.len());
        }
    }

    fn step(at: usize, up: bool, count: usize) -> usize {
        if up { at.saturating_sub(1) } else { (at + 1).min(count - 1) }
    }
}

#[cfg(test)]
mod tests {
    use super::edit::Edit;
    use super::*;

    const THERE: Settings =
        Settings { deployed: true, anchor: [-12, 64, 300], rotation: Rotation::Counterclockwise90, mirror: Mirror::FrontBack };

    #[test]
    fn a_placed_one_shows_its_place_and_another_the_players() {
        assert_eq!(Edit::new(THERE, [0; 3]).settings(), Some(THERE));
        let fresh = Settings { deployed: false, anchor: [0; 3], rotation: Rotation::None, mirror: Mirror::None };
        assert_eq!(Edit::new(fresh, [7, 70, -7]).settings(), Some(Settings { deployed: true, anchor: [7, 70, -7], ..fresh }));
    }

    #[test]
    fn only_numbers_go_in() {
        let mut edit = Edit::new(THERE, [0; 3]);
        // Nowhere to type.
        edit.typed('5');
        assert_eq!(edit.fields[0].value(), "-12");
        edit.focus_next(false);
        edit.typed('5');
        edit.typed('x');
        edit.typed('-');
        assert_eq!(edit.fields[0].value(), "-125");
        for _ in 0..3 {
            edit.key("key.keyboard.backspace");
        }
        assert_eq!(edit.fields[0].value(), "-");
        assert_eq!(edit.settings(), None);
        edit.typed('3');
        assert_eq!(edit.settings().unwrap().anchor, [-3, 64, 300]);
        edit.focus_next(true);
        assert_eq!(edit.focused(), Some(2));
        for c in "4567".chars() {
            edit.typed(c);
        }
        assert_eq!(edit.fields[2].value(), "300456");
    }

    #[test]
    fn a_place_is_pasted_whole_and_a_number_where_the_cursor_is() {
        let mut edit = Edit::new(THERE, [0; 3]);
        edit.paste("10, -60,7");
        assert_eq!(edit.settings().unwrap().anchor, [10, -60, 7]);
        edit.paste("1,2");
        edit.paste("1234567,2,3");
        assert_eq!(edit.settings().unwrap().anchor, [10, -60, 7]);
        edit.focus(Some(2));
        edit.paste("nonsense");
        edit.paste(" 5\n");
        assert_eq!(edit.settings().unwrap().anchor, [10, -60, 75]);
    }

    #[test]
    fn the_wheel_goes_down_the_list_and_stops() {
        let mut edit = Edit::new(THERE, [0; 3]);
        edit.scroll_rotation(false);
        assert_eq!(edit.rotation, 3);
        edit.scroll_rotation(true);
        edit.scroll_mirror(true);
        let now = edit.settings().unwrap();
        assert_eq!((now.rotation, now.mirror), (Rotation::Clockwise180, Mirror::LeftRight));
        for _ in 0..5 {
            edit.scroll_mirror(true);
        }
        assert_eq!(edit.mirror, 0);
    }

    #[test]
    fn the_windows_stand_in_the_middle() {
        assert_eq!(prompt::corner([427, 240]), (107, 80));
        assert_eq!(edit::corner([427, 240]), (111, 58));
        assert_eq!(title_x(213, 65), 70);
    }
}
