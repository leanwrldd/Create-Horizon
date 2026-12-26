//! The Wand of Symmetry's screen (`SymmetryWandScreen`, `ConfigureSymmetryWandPacket`): a sneaking click with the wand opens
//! a window with the mirror's type and its orientation, stepped with the wheel, and the mirror beside them. Closing it, by
//! whatever way, sends the choice to the server, which writes it into the wand in that hand. The layout and the steps are
//! `create_kinetics::rules::symmetry_wand`; the wand is `symmetry_wand.rs`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::symmetry_wand::{self as rules, Mirror};

use super::screen_kit::{self, Ctx, ModScreen};
use super::symmetry_wand as wand;
use crate::compat::{Hooks, Host, LevelTickPostEvent, NetFromClientEvent, NetFromServerEvent};

const OPEN: &str = "create:symmetry_wand_open";
const EDIT: &str = "create:symmetry_wand_edit";

struct Screen;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Screen)
}

/// What the players chose, kept for the tick: a message arrives with no level at hand.
static INBOX: Mutex<Vec<(u128, String)>> = Mutex::new(Vec::new());

fn inbox() -> MutexGuard<'static, Vec<(u128, String)>> {
    INBOX.lock().unwrap_or_else(PoisonError::into_inner)
}

fn hand(off: bool) -> &'static str {
    if off { "off" } else { "main" }
}

/// Opens the screen on the player's client, for the wand in the hand given; `name` is the name an anvil gave it.
pub(super) fn open(host: &mut dyn Host, player: u128, off: bool, mirror: &Mirror, name: Option<String>) {
    let message = format!("{}\n{}\n{}", hand(off), mirror.encode(), name.unwrap_or_default());
    let _ = host.net_send_to_player(player, OPEN, message.as_bytes());
}

impl Hooks for Screen {
    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != OPEN {
            return;
        }
        let Ok(text) = std::str::from_utf8(event.data) else { return };
        let mut lines = text.splitn(3, '\n');
        let (Some(hand), Some(mirror)) = (lines.next(), lines.next().and_then(Mirror::decode)) else { return };
        let name = lines.next().unwrap_or_default().to_owned();
        screen_kit::open(host, Box::new(Window { off: hand == "off", mirror: rules::shown(mirror), name, close: false }));
    }

    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != EDIT {
            return;
        }
        let Ok(text) = std::str::from_utf8(event.data) else { return };
        let mut inbox = inbox();
        if inbox.len() < 64 {
            inbox.push((event.player, text.to_owned()));
        }
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() {
            return;
        }
        let edits = std::mem::take(&mut *inbox());
        for (player, text) in edits {
            if let Some((hand, mirror)) = text.split_once('\n')
                && let Some(mirror) = Mirror::decode(mirror)
            {
                wand::configure(host, player, hand == "off", mirror);
            }
        }
    }
}

struct Window {
    off: bool,
    mirror: Mirror,
    /// The wand's own name; empty for the item's.
    name: String,
    close: bool,
}

const WHITE: u32 = 0xFF_FFFF;

/// A `SelectionScrollInput`'s tooltip: the title, every option with the chosen one marked, and how to change it.
fn options(c: &mut Ctx<'_>, title: &str, keys: &[&str], chosen: usize) {
    let lang = super::goggles::lang(c.host);
    let mut lines = vec![lang.tr(title, &[])];
    lines.extend(keys.iter().enumerate().map(|(i, key)| format!("{} {}", if i == chosen { "->" } else { ">" }, lang.tr(key, &[]))));
    lines.push(lang.tr("gui.scrollInput.scrollToSelect", &[]));
    c.tooltip(lines);
}

impl ModScreen for Window {
    fn render(&mut self, c: &mut Ctx<'_>) {
        let (left, top) = rules::corner(c.size);
        c.fill(0, 0, c.size[0], c.size[1], 0x60_101010);
        if !c.gui(&rules::WINDOW, left, top) {
            c.fill(left - 2, top - 2, rules::WINDOW.w + 4, rules::WINDOW.h + 4, 0xFF_8C7A5E);
            c.fill(left, top, rules::WINDOW.w, rules::WINDOW.h, 0xFF_D8CCB4);
            for r in [rules::TYPE, rules::ALIGN] {
                c.fill(left + r.x, top + r.y, r.w, r.h, 0xFF_5A4A38);
            }
        }
        let name = if self.name.is_empty() { super::goggles::lang(c.host).item_name(wand::ID) } else { self.name.clone() };
        let width = c.text_width(&name) as i32;
        c.text(&name, left + (rules::WINDOW.w - width) / 2, top + 4, rules::TITLE_COLOUR, false);

        let aligns = self.mirror.kind.orientation_labels();
        let align = usize::try_from(self.mirror.orientation).unwrap_or(0).min(aligns.len() - 1);
        for (key, at) in [(self.mirror.kind.label(), rules::TYPE_LABEL), (aligns[align], rules::ALIGN_LABEL)] {
            let label = super::goggles::lang(c.host).tr(key, &[]);
            c.text(&label, left + at.0, top + at.1, WHITE, true);
        }
        c.item_model(wand::ID, rules::icon(&self.mirror), left + rules::MODEL_AT.0, top + rules::MODEL_AT.1, 16);
        c.icon_button(left + rules::CONFIRM.x, top + rules::CONFIRM.y, &tex::I_CONFIRM, true, false, "OK");

        if rules::TYPE.contains(left, top, c.mouse) {
            let at = rules::KINDS.iter().position(|kind| *kind == self.mirror.kind).unwrap_or(0);
            options(c, "gui.symmetryWand.mirrorType", &rules::KINDS.map(rules::Kind::label), at);
        } else if rules::ALIGN.contains(left, top, c.mouse) {
            options(c, "gui.symmetryWand.orientation", aligns, align);
        }
    }

    fn click(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], button: i32, _: u32) {
        let (left, top) = rules::corner(size);
        if button == 0 && rules::CONFIRM.contains(left, top, mouse) {
            self.close = true;
        }
    }

    fn scroll(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], dy: f64, _: u32) {
        let (left, top) = rules::corner(size);
        if dy == 0.0 {
            return;
        }
        if rules::TYPE.contains(left, top, mouse) {
            self.mirror = rules::scroll_kind(self.mirror, dy > 0.0);
        } else if rules::ALIGN.contains(left, top, mouse) {
            self.mirror = rules::scroll_orientation(self.mirror, dy > 0.0);
        }
    }

    /// `SymmetryWandScreen.removed`.
    fn closing(&mut self) {
        screen_kit::send(EDIT, format!("{}\n{}", hand(self.off), self.mirror.encode()));
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}
