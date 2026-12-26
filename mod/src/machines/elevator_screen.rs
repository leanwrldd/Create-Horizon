//! The Elevator Contact's screen (`ElevatorContactScreen`, `ElevatorContactEditPacket`): an empty hand on a contact opens a
//! window with the floor's short name, its description and the door control; the tick (or Enter) sends them back and the
//! server writes them into the contact. Escape changes nothing. The layout, the lengths and the messages are
//! `create_kinetics::rules::elevator_screen`; `elevator.rs` holds the block (`contact_screen`, `edit_contact`).

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::elevator_screen::{self as rules, Message};
use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::trains::station_screen::TextField;
use create_kinetics::rules::trains::train_doors::DoorControl;

use super::elevator;
use super::screen_kit::{self, Ctx, ModScreen};
use crate::compat::{Hooks, Host, LevelTickPostEvent, NetFromClientEvent, NetFromServerEvent};

const OPEN: &str = "create:elevator_contact_open";
const EDIT: &str = "create:elevator_contact_edit";

struct Screen;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Screen)
}

/// The contact each player has open: only that one is edited.
static VIEWERS: Mutex<BTreeMap<u128, (String, Pos)>> = Mutex::new(BTreeMap::new());
static INBOX: Mutex<Vec<(u128, Message)>> = Mutex::new(Vec::new());

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Opens the screen of the contact at `pos` on the player's client.
pub(super) fn open(host: &mut dyn Host, player: u128, pos: Pos) {
    let Some(message) = elevator::contact_screen(&*host, pos) else { return };
    if host.net_send_to_player(player, OPEN, message.encode().as_bytes()).is_ok() {
        lock(&VIEWERS).insert(player, (host.dimension().to_owned(), pos));
    }
}

impl Hooks for Screen {
    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != OPEN {
            return;
        }
        if let Some(message) = std::str::from_utf8(event.data).ok().and_then(Message::decode) {
            screen_kit::open(host, Box::new(Window::new(message)));
        }
    }

    /// Kept for the tick: a message arrives with no level at hand.
    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != EDIT {
            return;
        }
        let Some(message) = std::str::from_utf8(event.data).ok().and_then(Message::decode) else { return };
        let mut inbox = lock(&INBOX);
        if inbox.len() < 64 {
            inbox.push((event.player, message));
        }
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() || lock(&INBOX).is_empty() {
            return;
        }
        let dimension = host.dimension().to_owned();
        let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut *lock(&INBOX))
            .into_iter()
            .filter_map(|(player, message)| {
                let (at, pos) = lock(&VIEWERS).get(&player).cloned()?;
                (pos == message.pos).then_some((at == dimension, player, message))
            })
            .partition(|(here, _, _)| *here);
        lock(&INBOX).extend(others.into_iter().map(|(_, player, message)| (player, message)));
        for (_, player, message) in mine {
            lock(&VIEWERS).remove(&player);
            elevator::edit_contact(host, &message);
        }
    }
}

struct Window {
    pos: Pos,
    short: TextField,
    long: TextField,
    door: DoorControl,
    close: bool,
}

const WHITE: u32 = 0xFF_FFFF;

impl Window {
    fn new(message: Message) -> Window {
        let mut short = TextField::new(rules::SHORT_MAX);
        short.set(&message.short);
        short.focus(true);
        short.select_all();
        let mut long = TextField::new(rules::LONG_MAX);
        long.set(&message.long);
        Window { pos: message.pos, short, long, door: message.door, close: false }
    }

    fn focused(&mut self) -> &mut TextField {
        if self.long.focused { &mut self.long } else { &mut self.short }
    }

    fn confirm(&mut self) {
        let message = Message { pos: self.pos, door: self.door, short: self.short.value(), long: self.long.value() };
        screen_kit::send(EDIT, message.encode());
        self.close = true;
    }
}

fn field(c: &mut Ctx<'_>, f: &TextField, x: i32, y: i32) {
    let text = f.value();
    if f.is_selected() {
        let width = c.text_width(&text) as i32;
        c.fill(x - 1, y - 1, width + 1, 10, 0xFF_3A5FCD);
    }
    c.text(&text, x, y, WHITE, true);
    if f.focused {
        let before: String = text.chars().take(f.cursor()).collect();
        let at = x + c.text_width(&before) as i32;
        c.fill(at, y - 1, 1, 10, 0xFF_D0D0D0);
    }
}

impl ModScreen for Window {
    fn render(&mut self, c: &mut Ctx<'_>) {
        let (left, top) = rules::corner(c.size);
        let say = |c: &Ctx<'_>, key: &str| super::goggles::lang(c.host).tr(key, &[]);
        c.fill(0, 0, c.size[0], c.size[1], 0x60_101010);
        if !c.gui(&rules::WINDOW, left, top) {
            c.fill(left - 2, top - 2, rules::WINDOW.w + 4, rules::WINDOW.h + 4, 0xFF_8C7A5E);
            c.fill(left, top, rules::WINDOW.w, rules::WINDOW.h, 0xFF_D8CCB4);
            for r in [rules::SHORT, rules::LONG, rules::DOOR] {
                c.fill(left + r.x, top + r.y, r.w, r.h, 0xFF_5A4A38);
            }
        }
        let title = say(c, "elevator_contact.title");
        let width = c.text_width(&title) as i32;
        c.text(&title, left + (rules::WINDOW.w - 8) / 2 - width / 2, top + 6, 0x2F_3738, false);

        let width = c.text_width(&self.short.value());
        field(c, &self.short, left + rules::short_x(width), top + rules::TEXT_Y);
        field(c, &self.long, left + rules::LONG_X, top + rules::TEXT_Y);

        c.item("create:train_door", left + rules::DOOR_ITEM.0, top + rules::DOOR_ITEM.1);
        let door = |mode: DoorControl, short: bool| format!("contraption.door_control.{}{}", mode.id(), if short { ".short" } else { "" });
        let label = say(c, &door(self.door, true));
        c.text(&label, left + rules::DOOR.x + 4, top + rules::DOOR.y + 6, WHITE, true);
        c.icon_button(left + rules::CONFIRM.x, top + rules::CONFIRM.y, &tex::I_CONFIRM, true, false, "OK");
        c.host.item(
            c.batch,
            create_kinetics::rules::elevator::CONTACT,
            [(left + rules::WINDOW.w + 6) as f32, (top + rules::WINDOW.h - 56) as f32],
            80.0,
        );

        let edit = say(c, "gui.schedule.lmb_edit");
        let mouse = c.mouse;
        let on = |r: &create_kinetics::rules::trains::station_screen::Rect| r.contains(left, top, mouse);
        if on(&rules::SHORT) {
            let lines = vec![say(c, "elevator_contact.floor_identifier"), edit];
            c.tooltip(lines);
        } else if on(&rules::LONG) {
            let lines = vec![say(c, "elevator_contact.floor_description"), say(c, "crafting_blueprint.optional"), edit];
            c.tooltip(lines);
        } else if on(&rules::DOOR) {
            let mut lines = vec![say(c, "contraption.door_control")];
            for mode in DoorControl::ALL {
                lines.push(format!("{} {}", if mode == self.door { "->" } else { ">" }, say(c, &door(mode, false))));
            }
            c.tooltip(lines);
        }
    }

    fn click(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], button: i32, _: u32) {
        if button != 0 {
            return;
        }
        let (left, top) = rules::corner(size);
        if rules::CONFIRM.contains(left, top, mouse) {
            self.confirm();
        } else if rules::SHORT.contains(left, top, mouse) {
            self.long.focus(false);
            self.short.focus(true);
            self.short.end();
        } else if rules::LONG.contains(left, top, mouse) {
            self.short.focus(false);
            self.long.focus(true);
            self.long.end();
        }
    }

    fn scroll(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], dy: f64, _: u32) {
        let (left, top) = rules::corner(size);
        if dy != 0.0 && rules::DOOR.contains(left, top, mouse) {
            self.door = rules::scroll_door(self.door, dy > 0.0);
        }
    }

    fn char_typed(&mut self, _: &dyn Host, c: char) {
        self.focused().insert(c);
    }

    fn key(&mut self, _: &dyn Host, key: &str, _: u32) -> bool {
        match key {
            "key.keyboard.escape" => return false,
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => self.confirm(),
            "key.keyboard.tab" => {
                let long = self.long.focused;
                self.short.focus(long);
                self.long.focus(!long);
            }
            _ => {
                self.focused().key(key);
            }
        }
        // The inventory's key is a letter here.
        true
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}
