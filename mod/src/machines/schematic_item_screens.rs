//! The schematic items' two windows (`SchematicPromptScreen`, `SchematicEditScreen`): the name to save a selection under, and
//! the place, the turn and the mirror of a written Schematic typed in. Layout and typing are
//! `create_kinetics::rules::schematic_item_screens`; what they work on is `schematic_client.rs`.

use create_kinetics::rules::gui_textures::{self as tex, Gui};
use create_kinetics::rules::schematic_item_screens::{self as rules, edit, prompt};
use create_kinetics::rules::schematic_tools::{Ask, NAME_LENGTH};
use create_kinetics::rules::trains::station_screen::{Rect, TextField};

use super::screen_kit::{self, Ctx, ModScreen};
use super::{schematic as items, schematic_client as tools};
use crate::compat::{Adapter, Hooks, Host};

struct Shared;

impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

const WHITE: u32 = 0xFF_FFFF;
const SHIFT: u32 = 1;
const CONTROL: u32 = 2;
/// An item drawn three times its size.
const BIG: f32 = 48.0;

pub(super) fn open_edit(client: &mut dyn mod_api::ClientHost) {
    let Some((file, settings)) = tools::held() else { return };
    let edit = edit::Edit::new(settings, tools::feet(&*client));
    screen_kit::open(&mut Adapter::ClientMut(client), Box::new(EditWindow { file, edit, close: false }));
}

pub(super) fn open_prompt(client: &mut dyn mod_api::ClientHost) {
    let mut name = TextField::new(NAME_LENGTH);
    name.focus(true);
    screen_kit::open(&mut Adapter::ClientMut(client), Box::new(PromptWindow { name, close: false }));
}

/// The window's sheet, or a flat one where it is missing.
fn window(c: &mut Ctx<'_>, gui: &Gui, left: i32, top: i32, fields: &[Rect]) {
    c.fill(0, 0, c.size[0], c.size[1], 0x60_101010);
    if !c.gui(gui, left, top) {
        c.fill(left - 2, top - 2, gui.w + 4, gui.h + 4, 0xFF_8C7A5E);
        c.fill(left, top, gui.w, gui.h, 0xFF_D8CCB4);
        for r in fields {
            c.fill(left + r.x - 3, top + r.y - 3, r.w + 6, r.h + 4, 0xFF_5A4A38);
        }
    }
}

fn title(c: &mut Ctx<'_>, text: &str, gui: &Gui, left: i32, top: i32) {
    let x = rules::title_x(gui.w, c.text_width(text) as i32);
    c.text(text, left + x, top + 4, rules::TITLE_COLOUR, false);
}

fn big_item(c: &mut Ctx<'_>, item: &str, left: i32, top: i32, at: (i32, i32)) {
    c.host.item(c.batch, item, [(left + at.0) as f32, (top + at.1) as f32], BIG);
}

/// An `EditBox` without a border: as much of the text's end as fits, and the cursor.
fn field(c: &mut Ctx<'_>, field: &TextField, r: Rect, left: i32, top: i32) {
    let text = field.value();
    let from = first_shown(c.host, field, r.w);
    let shown: String = text.chars().skip(from).collect();
    let (x, y) = (left + r.x, top + r.y);
    c.text(&shown, x, y, WHITE, true);
    if field.focused {
        let before: String = text.chars().skip(from).take(field.cursor() - from).collect();
        c.fill(x + c.text_width(&before) as i32, y - 1, 1, 10, 0xFFD0_D0D0);
    }
}

/// The first letter seen, so the cursor is.
fn first_shown(host: &dyn Host, field: &TextField, width: i32) -> usize {
    let before: Vec<char> = field.value().chars().take(field.cursor()).collect();
    (0..before.len())
        .find(|from| host.text_width(&before[*from..].iter().collect::<String>()) as i32 <= width - 2)
        .unwrap_or(before.len())
}

/// The cursor goes where the text is clicked.
fn place_cursor(host: &dyn Host, field: &mut TextField, r: Rect, left: i32, mouse: [f32; 2]) {
    let from = first_shown(host, field, r.w);
    let text: Vec<char> = field.value().chars().skip(from).collect();
    let at = mouse[0] - (left + r.x) as f32;
    let fits = (0..=text.len()).rev().find(|n| host.text_width(&text[..*n].iter().collect::<String>()) <= at + 2.0);
    field.place_cursor(from + fits.unwrap_or(0));
}

/// `Screen.isPaste`: what the clipboard holds.
fn pasted(host: &dyn Host, key: &str, modifiers: u32) -> Option<String> {
    if key != "key.keyboard.v" || modifiers & (CONTROL | SHIFT) != CONTROL {
        return None;
    }
    clipboard(host).filter(|text| !text.is_empty())
}

#[cfg(not(target_arch = "wasm32"))]
fn clipboard(host: &dyn Host) -> Option<String> {
    host.new_client()?.clipboard_text()
}

/// Horizon's wasm API keeps the clipboard from a mod. The mod is built natively; `cargo horizon-mod check` compiles it for wasm too.
#[cfg(target_arch = "wasm32")]
fn clipboard(_: &dyn Host) -> Option<String> {
    None
}

// --- the name of a selection ----------------------------------------------------------------------------------------

struct PromptWindow {
    name: TextField,
    close: bool,
}

impl PromptWindow {
    /// `confirm`.
    fn save(&mut self, convert: bool) {
        tools::ask(&Ask::Save { name: self.name.value(), convert });
        self.close = true;
    }
}

impl ModScreen for PromptWindow {
    fn render(&mut self, c: &mut Ctx<'_>) {
        let (left, top) = prompt::corner(c.size);
        window(c, &prompt::WINDOW, left, top, &[prompt::NAME]);
        let text = super::goggles::lang(c.host).tr("schematicAndQuill.title", &[]);
        title(c, &text, &prompt::WINDOW, left, top);
        c.item(items::SCHEMATIC, left + prompt::ICON_AT.0, top + prompt::ICON_AT.1);
        big_item(c, items::QUILL, left, top, prompt::ITEM_AT);
        field(c, &self.name, prompt::NAME, left, top);
        for (r, icon, key, label) in [
            (prompt::DISCARD, &tex::I_TRASH, "action.discard", "X"),
            (prompt::SAVE, &tex::I_CONFIRM, "action.saveToFile", "OK"),
            (prompt::CONVERT, &prompt::I_SCHEMATIC, "schematicAndQuill.convert", "S"),
        ] {
            if c.icon_button(left + r.x, top + r.y, icon, true, false, label) {
                let tip = super::goggles::lang(c.host).tr(key, &[]);
                c.tooltip(vec![tip]);
            }
        }
    }

    fn click(&mut self, host: &dyn Host, size: [i32; 2], mouse: [f32; 2], button: i32, _: u32) {
        let (left, top) = prompt::corner(size);
        let on = |r: Rect| button == 0 && r.contains(left, top, mouse);
        if on(prompt::SAVE) {
            self.save(false);
        } else if on(prompt::CONVERT) {
            self.save(true);
        } else if on(prompt::DISCARD) {
            tools::discard();
            self.close = true;
        } else if on(prompt::NAME) {
            place_cursor(host, &mut self.name, prompt::NAME, left, mouse);
        }
    }

    fn char_typed(&mut self, _: &dyn Host, c: char) {
        self.name.insert(c);
    }

    fn key(&mut self, host: &dyn Host, key: &str, modifiers: u32) -> bool {
        if key == "key.keyboard.escape" {
            return false;
        }
        if key.ends_with("enter") {
            self.save(false);
        } else if let Some(text) = pasted(host, key, modifiers) {
            text.chars().for_each(|c| {
                self.name.insert(c);
            });
        } else {
            self.name.key(key);
        }
        // The inventory's key is a letter here.
        true
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}

// --- the place of a Schematic -----------------------------------------------------------------------------------------

struct EditWindow {
    file: String,
    edit: edit::Edit,
    close: bool,
}

/// A `SelectionScrollInput`'s tooltip.
fn options(c: &mut Ctx<'_>, title: &str, keys: &[&str], chosen: usize) {
    let lang = super::goggles::lang(c.host);
    let mut lines = vec![lang.tr(title, &[])];
    lines.extend(keys.iter().enumerate().map(|(i, key)| format!("{} {}", if i == chosen { "->" } else { ">" }, lang.tr(key, &[]))));
    lines.push(lang.tr("gui.scrollInput.scrollToSelect", &[]));
    c.tooltip(lines);
}

impl ModScreen for EditWindow {
    fn render(&mut self, c: &mut Ctx<'_>) {
        let (left, top) = edit::corner(c.size);
        window(c, &edit::WINDOW, left, top, &[edit::FIELDS[0], edit::FIELDS[1], edit::FIELDS[2], edit::ROTATION, edit::MIRROR]);
        title(c, &self.file, &edit::WINDOW, left, top);
        big_item(c, items::SCHEMATIC, left, top, edit::ITEM_AT);
        for (text, r) in self.edit.fields.iter().zip(edit::FIELDS) {
            field(c, text, r, left, top);
        }
        let (rotation, mirror) = (self.edit.rotation, self.edit.mirror);
        for (key, at) in [(edit::ROTATIONS[rotation], edit::ROTATION_LABEL), (edit::MIRRORS[mirror], edit::MIRROR_LABEL)] {
            let label = super::goggles::lang(c.host).tr(key, &[]);
            c.text(&label, left + at.0, top + at.1, WHITE, true);
        }
        c.icon_button(left + edit::CONFIRM.x, top + edit::CONFIRM.y, &tex::I_CONFIRM, true, false, "OK");
        if edit::ROTATION.contains(left, top, c.mouse) {
            options(c, "schematic.rotation", &edit::ROTATIONS, rotation);
        } else if edit::MIRROR.contains(left, top, c.mouse) {
            options(c, "schematic.mirror", &edit::MIRRORS, mirror);
        }
    }

    fn click(&mut self, host: &dyn Host, size: [i32; 2], mouse: [f32; 2], button: i32, _: u32) {
        let (left, top) = edit::corner(size);
        if button != 0 {
            return;
        }
        if edit::CONFIRM.contains(left, top, mouse) {
            self.close = true;
            return;
        }
        let at = edit::FIELDS.iter().position(|r| r.contains(left, top, mouse));
        self.edit.focus(at);
        if let Some(at) = at {
            place_cursor(host, &mut self.edit.fields[at], edit::FIELDS[at], left, mouse);
        }
    }

    fn scroll(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], dy: f64, _: u32) {
        let (left, top) = edit::corner(size);
        if dy == 0.0 {
            return;
        }
        if edit::ROTATION.contains(left, top, mouse) {
            self.edit.scroll_rotation(dy > 0.0);
        } else if edit::MIRROR.contains(left, top, mouse) {
            self.edit.scroll_mirror(dy > 0.0);
        }
    }

    fn char_typed(&mut self, _: &dyn Host, c: char) {
        self.edit.typed(c);
    }

    fn key(&mut self, host: &dyn Host, key: &str, modifiers: u32) -> bool {
        if key == "key.keyboard.escape" {
            return false;
        }
        if let Some(text) = pasted(host, key, modifiers) {
            self.edit.paste(&text);
            return true;
        }
        if key == "key.keyboard.tab" {
            self.edit.focus_next(modifiers & SHIFT != 0);
            return true;
        }
        self.edit.key(key);
        self.edit.focused().is_some()
    }

    /// `removed`: numbers that are no place change nothing.
    fn closing(&mut self) {
        if let Some(settings) = self.edit.settings() {
            tools::edited(&self.file, settings);
        }
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}
