//! The Threshold Switch's screen (`ThresholdSwitchScreen`, `ConfigureThresholdSwitchPacket`) on a kit screen (`screen_kit.rs`): a click
//! on the switch opens it (`stockpile_switch.rs` asks `open`), the server keeps what the switch reads up to date while it is open, and
//! gets the settings a second after a change, at once for the flip button, and when the screen closes. The layout, the wheel and the
//! messages are `create_kinetics::rules::threshold_screen`; `stockpile_switch.rs` holds the block (`screen_view`, `configure`).

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::stockpile_switch::Kind;
use create_kinetics::rules::threshold_screen::{self as rules, Screen, Settings, View};
use create_kinetics::rules::ui_sounds;

use super::content_observer_target::SWITCH;
use super::screen_kit::{self, Ctx, ModScreen};
use super::stockpile_switch as block;
use crate::compat::{Hooks, Host, LevelTickPostEvent, NetFromClientEvent, NetFromServerEvent};
use crate::util;

const OPEN: &str = "create:threshold_switch_open";
const VIEW: &str = "create:threshold_switch_view";
const EDIT: &str = "create:threshold_switch_edit";
/// The last message of a screen, after which the player looks at no switch.
const CLOSED: &str = "closed";
/// How often the view is looked at again: as often as the switch looks at its block.
const EVERY: i64 = create_kinetics::rules::stockpile_switch::LAZY_TICK;

struct Hook;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Hook)
}

/// The switch a player has open and the view they were sent last.
struct Viewer {
    dimension: String,
    pos: Pos,
    sent: String,
}

static VIEWERS: Mutex<BTreeMap<u128, Viewer>> = Mutex::new(BTreeMap::new());
static INBOX: Mutex<Vec<(u128, String)>> = Mutex::new(Vec::new());

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Opens the screen of the switch at `pos` on the player's client.
pub(super) fn open(host: &mut dyn Host, player: u128, pos: Pos) {
    let Some((settings, view)) = block::screen_view(host, pos) else { return };
    let text = rules::encode_open(pos, &settings, &view);
    if host.net_send_to_player(player, OPEN, text.as_bytes()).is_ok() {
        let dimension = host.dimension().to_owned();
        lock(&VIEWERS).insert(player, Viewer { dimension, pos, sent: view.encode() });
    }
}

impl Hooks for Hook {
    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != OPEN {
            return;
        }
        if let Some((_, settings, view)) = std::str::from_utf8(event.data).ok().and_then(rules::decode_open) {
            screen_kit::open(host, Box::new(Window { screen: Screen::new(settings, view), close: false }));
        }
    }

    /// Kept for the tick: a message arrives with no level at hand.
    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != EDIT {
            return;
        }
        let Ok(text) = std::str::from_utf8(event.data) else { return };
        let mut inbox = lock(&INBOX);
        if inbox.len() < 64 && text.len() < 64 {
            inbox.push((event.player, text.to_owned()));
        }
    }

    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        if host.window() || lock(&VIEWERS).is_empty() {
            return;
        }
        let dimension = host.dimension().to_owned();
        let mine: BTreeMap<u128, Pos> = lock(&VIEWERS)
            .iter()
            .filter(|(_, viewer)| viewer.dimension == dimension)
            .map(|(player, viewer)| (*player, viewer.pos))
            .collect();
        if mine.is_empty() {
            return;
        }
        let (here, others): (Vec<_>, Vec<_>) =
            std::mem::take(&mut *lock(&INBOX)).into_iter().partition(|(player, _)| mine.contains_key(player));
        // A message of a player who looks at no switch any more is dropped; one for another level waits for its tick.
        lock(&INBOX).extend(others.into_iter().filter(|(player, _)| lock(&VIEWERS).contains_key(player)));
        for (player, text) in here {
            if text == CLOSED {
                lock(&VIEWERS).remove(&player);
            } else if let Some(settings) = Settings::decode(&text) {
                block::configure(host, mine[&player], &settings);
            }
        }
        if util::game_time(&*host).rem_euclid(EVERY) != 0 {
            return;
        }
        for (player, pos) in mine {
            let view = block::screen_view(host, pos).map(|(_, view)| view.encode());
            let fresh = match (lock(&VIEWERS).get_mut(&player), &view) {
                (Some(viewer), Some(view)) if viewer.sent != *view => {
                    viewer.sent.clone_from(view);
                    true
                }
                _ => false,
            };
            let gone = match &view {
                Some(view) if fresh => host.net_send_to_player(player, VIEW, view.as_bytes()).is_err(),
                Some(_) => false,
                None => true,
            };
            if gone {
                lock(&VIEWERS).remove(&player);
            }
        }
    }
}

struct Window {
    screen: Screen,
    close: bool,
}

const WHITE: u32 = 0xFF_FFFF;

impl Window {
    fn send(&self) {
        screen_kit::send(EDIT, self.screen.settings.encode());
    }
}

/// `format`: a number of steps with its unit.
fn amount(c: &Ctx<'_>, screen: &Screen, value: i32) -> String {
    let lang = super::goggles::lang(c.host);
    match screen.unit() {
        (key, true) => lang.tr(key, &[value.to_string()]),
        (key, false) => format!("{value} {}", lang.tr(key, &[])),
    }
}

impl ModScreen for Window {
    fn render(&mut self, c: &mut Ctx<'_>) {
        let corner = rules::corner(c.size);
        let (left, top) = corner;
        let kind = self.screen.view.kind;
        let say = |c: &Ctx<'_>, key: &str, args: &[String]| super::goggles::lang(c.host).tr(key, args);
        c.fill(0, 0, c.size[0], c.size[1], 0x60_101010);
        let textured = c.gui(&rules::WINDOW, left, top);
        if !textured {
            c.fill(left - 2, top - 2, rules::WINDOW.w + 4, rules::WINDOW.h + 4, 0xFF_8C7A5E);
            c.fill(left, top, rules::WINDOW.w, rules::WINDOW.h, 0xFF_D8CCB4);
        }
        let title = say(c, "gui.threshold_switch.title", &[]);
        let width = c.text_width(&title) as i32;
        c.text(&title, left + rules::WINDOW.w / 2 - width / 2, top + 4, 0x59_2424, false);

        let strip = rules::input_strip(kind);
        for (lower, (x, y)) in [false, true].into_iter().zip(rules::INPUTS) {
            if !c.gui(&strip, left + x, top + y) {
                c.fill(left + x, top + y, strip.w, strip.h, 0xFF_5A4A38);
            }
            let sign = if lower { '\u{2264}' } else { '\u{2265}' };
            let value = match self.screen.shown(lower) {
                None => String::new(),
                Some(value) if kind == Kind::Items => value.to_string(),
                Some(value) => amount(c, &self.screen, value),
            };
            c.text(&format!("{sign} {value}"), left + 53, top + y + 7, WHITE, true);
            if kind == Kind::Items {
                let unit = say(c, self.screen.unit().0, &[]);
                c.text(&unit, left + 105, top + y + 7, WHITE, true);
            }
        }

        let hovered = c.icon_button(left + rules::FLIP.x, top + rules::FLIP.y, &rules::I_FLIP, true, false, "\u{21C5}");
        c.icon_button(left + rules::CONFIRM.x, top + rules::CONFIRM.y, &tex::I_CONFIRM, true, false, "OK");
        c.host.item(c.batch, SWITCH, [(left + rules::WINDOW.w + 6) as f32, (top + rules::WINDOW.h - 56) as f32], 80.0);

        let target = self.screen.view.target.clone();
        // A block with no item of its own (a tank of a structure, a fluid) shows as the barrier too.
        if target.is_empty() || !c.item(&target, left + rules::TARGET.x, top + rules::TARGET.y) {
            c.item("minecraft:barrier", left + rules::TARGET.x, top + rules::TARGET.y);
        }

        let (x, y) = rules::state_at(self.screen.view.on);
        c.gui(&rules::CURRENT_STATE, left + x, top + y);
        let inverted = self.screen.settings.inverted;
        for (power, at) in [true, false].into_iter().zip(rules::TORCHES) {
            let model = if inverted != power { "create:threshold_switch/torch_on" } else { "create:threshold_switch/torch_off" };
            if !c.item_model("minecraft:redstone_torch", model, left + at.x - 5, top + at.y - 6, 20) && inverted != power {
                c.item("minecraft:redstone_torch", left + at.x, top + at.y);
            }
        }

        // The tooltips.
        let mouse = c.mouse;
        let on = |r: &create_kinetics::rules::trains::station_screen::Rect| r.contains(left, top, mouse);
        if hovered {
            let lines = vec![say(c, "gui.threshold_switch.invert_signal", &[])];
            c.tooltip(lines);
        } else if on(&rules::TARGET) {
            let mut lines = Vec::new();
            if target.is_empty() {
                lines.push(say(c, "gui.threshold_switch.not_attached", &[]));
            } else {
                lines.push(super::goggles::lang(c.host).item_name(&target));
                if kind == Kind::Unsupported {
                    lines.push(say(c, "gui.threshold_switch.incompatible", &[]));
                } else {
                    let (step, view) = (self.screen.step(), &self.screen.view);
                    let (current, max) = (amount(c, &self.screen, view.current / step), amount(c, &self.screen, view.max / step));
                    lines.push(say(c, "gui.threshold_switch.currently", &[current]));
                    lines.push(match view.min / step {
                        0 => say(c, "gui.threshold_switch.range_max", &[max]),
                        min => say(c, "gui.threshold_switch.range", &[min.to_string(), max]),
                    });
                }
            }
            c.tooltip(lines);
        } else if let Some(power) = [true, false].into_iter().zip(&rules::TORCHES).find(|(_, at)| on(at)).map(|(power, _)| power) {
            let key = if power != inverted { "gui.threshold_switch.power_on_when" } else { "gui.threshold_switch.power_off_when" };
            let lines = vec![say(c, key, &[])];
            c.tooltip(lines);
        } else if kind == Kind::Items && on(&rules::STACKS) {
            let mut lines = vec![say(c, "schedule.condition.threshold.item_measure", &[])];
            for (stacks, key) in [(false, "schedule.condition.threshold.items"), (true, "schedule.condition.threshold.stacks")] {
                lines.push(format!("{} {}", if stacks == self.screen.settings.stacks { "->" } else { ">" }, say(c, key, &[])));
            }
            c.tooltip(lines);
        } else if kind != Kind::Unsupported
            && let Some(lower) = [false, true].into_iter().find(|lower| on(&rules::input(kind, *lower)))
        {
            let key = if lower { "gui.threshold_switch.lower_threshold" } else { "gui.threshold_switch.upper_threshold" };
            let lines =
                vec![say(c, key, &[]), say(c, "gui.scrollInput.scrollToModify", &[]), say(c, "gui.scrollInput.shiftScrollsFaster", &[])];
            c.tooltip(lines);
        }
    }

    fn click(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], button: i32, _: u32) {
        let (left, top) = rules::corner(size);
        if button != 0 {
            return;
        }
        if rules::CONFIRM.contains(left, top, mouse) {
            self.close = true;
        } else if rules::FLIP.contains(left, top, mouse) {
            self.screen.flip();
            self.send();
        }
    }

    fn scroll(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], dy: f64, modifiers: u32) {
        if dy == 0.0 {
            return;
        }
        let shift = modifiers & screen_kit::SHIFT != 0;
        if let Some((state, min, max)) = self.screen.scroll(rules::corner(size), mouse, dy > 0.0, shift) {
            super::soundscape::ui_sound(ui_sounds::scroll_input(state, min, max));
        }
    }

    fn net(&mut self, channel: &str, text: &str) {
        if channel == VIEW
            && let Some(view) = View::decode(text)
        {
            self.screen.view = view;
        }
    }

    fn tick(&mut self, _: &dyn Host) {
        if self.screen.tick() {
            self.send();
        }
    }

    /// `removed()`.
    fn closing(&mut self) {
        self.send();
        screen_kit::send(EDIT, CLOSED.to_owned());
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}
