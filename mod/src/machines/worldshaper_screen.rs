//! The Creative Worldshaper's screen (`WorldshaperScreen`, `ZapperScreen`, `ConfigureWorldshaperPacket`): a sneaking click opens
//! it; closing it, by whatever way, sends the choice to the server. The layout and the steps are
//! `create_kinetics::rules::worldshaper_screen`; the tool is `worldshaper.rs`.

use create_kinetics::rules::worldshaper::{Brush, Pattern, Placement, Settings};
use create_kinetics::rules::worldshaper_screen::{self as rules, Choice, Spot};
use create_kinetics::rules::{gui_textures as tex, symmetry_wand, ui_sounds};

use super::screen_kit::{self, Ctx, ModScreen};
use super::worldshaper as tool;
use crate::compat::{Hooks, Host, NetFromClientEvent, NetFromServerEvent};

const OPEN: &str = "create:worldshaper_open";
const EDIT: &str = "create:worldshaper_edit";

struct Screen;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Screen)
}

fn hand(off: bool) -> &'static str {
    if off { "off" } else { "main" }
}

/// Opens the screen on the player's client, for the tool in the hand given; `name` is the name an anvil gave it.
pub(super) fn open(host: &mut dyn Host, player: u128, off: bool, set: &Settings, block: Option<String>, name: Option<String>) {
    let message = format!("{}\n{}\n{}\n{}", hand(off), set.encode(), block.unwrap_or_default(), name.unwrap_or_default());
    let _ = host.net_send_to_player(player, OPEN, message.as_bytes());
}

impl Hooks for Screen {
    fn net_from_server(&self, host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != OPEN {
            return;
        }
        let Ok(text) = std::str::from_utf8(event.data) else { return };
        let lines: Vec<&str> = text.splitn(4, '\n').collect();
        let [hand, set, block, name] = lines[..] else { return };
        let choice = Choice::new(&Settings::decode(set).unwrap_or(Settings::NEW));
        let block = symmetry_wand::item_for(block).filter(|item| !item.is_empty()).map(str::to_owned);
        screen_kit::open(host, Box::new(Window { off: hand == "off", choice, block, name: name.to_owned(), close: false }));
    }

    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel == EDIT
            && let Ok(text) = std::str::from_utf8(event.data)
            && let Some((hand, set)) = text.split_once('\n')
            && let Some(set) = Settings::decode(set)
        {
            tool::configure(event.player, hand == "off", set);
        }
    }
}

struct Window {
    off: bool,
    choice: Choice,
    /// The item of the block it works with.
    block: Option<String>,
    /// The tool's own name; empty for the item's.
    name: String,
    close: bool,
}

const WHITE: u32 = 0xFF_FFFF;

fn say(c: &Ctx<'_>, key: &str) -> String {
    super::goggles::lang(c.host).tr(key, &[])
}

impl ModScreen for Window {
    fn render(&mut self, c: &mut Ctx<'_>) {
        let (left, top) = rules::corner(c.size);
        let choice = self.choice;
        let brush = choice.brush;
        c.fill(0, 0, c.size[0], c.size[1], 0x60_101010);
        if !c.gui(&rules::WINDOW, left, top) {
            c.fill(left - 2, top - 2, rules::WINDOW.w + 4, rules::WINDOW.h + 4, 0xFF_8C7A5E);
            c.fill(left, top, rules::WINDOW.w, rules::WINDOW.h, 0xFF_D8CCB4);
            for r in [rules::BRUSH, rules::number(0), rules::number(1), rules::number(2)] {
                c.fill(left + r.x, top + r.y, r.w, r.h, 0xFF_5A4A38);
            }
        }
        let name = if self.name.is_empty() { super::goggles::lang(c.host).item_name(tool::ID) } else { self.name.clone() };
        let width = c.text_width(&name) as i32;
        c.text(&name, left + (rules::WINDOW.w - width) / 2, top + 4, rules::TITLE_COLOUR, false);
        for index in brush.amount()..3 {
            let at = rules::number(index);
            c.gui(&rules::UNUSED, left + at.x, top + at.y);
        }
        let section = say(c, "gui.terrainzapper.tool");
        c.text(&section, left + rules::TOOL_LABEL.0, top + rules::TOOL_LABEL.1, rules::SECTION_COLOUR, false);
        if brush.has_placement_options() {
            let section = say(c, "gui.terrainzapper.placement");
            c.text(&section, left + rules::PLACEMENT_LABEL.0, top + rules::PLACEMENT_LABEL.1, rules::SECTION_COLOUR, false);
        }
        if let Some(block) = &self.block {
            c.host.item(c.batch, block, [(left + rules::BLOCK_AT.0) as f32, (top + rules::BLOCK_AT.1) as f32], rules::BLOCK_SIZE as f32);
        }
        c.host.item(c.batch, tool::ID, [(left + rules::ZAPPER_AT.0) as f32, (top + rules::ZAPPER_AT.1) as f32], rules::ZAPPER_SIZE as f32);

        let label = say(c, &format!("gui.terrainzapper.brush.{}", brush.name()));
        c.text(&label, left + rules::BRUSH_LABEL.0, top + rules::BRUSH_LABEL.1, WHITE, true);
        for index in 0..brush.amount() {
            let (x, y) = rules::number_label(index);
            let number = choice.numbers[index].to_string();
            let half = c.text_width(&number) as i32 / 2;
            c.text(&number, left + x - half, top + y, WHITE, true);
        }
        let mut button = |at: create_kinetics::rules::trains::station_screen::Rect, icon: &tex::Gui, green: bool, short: &str| {
            c.icon_button(left + at.x, top + at.y, icon, true, green, short);
        };
        button(rules::CONFIRM, &tex::I_CONFIRM, false, "OK");
        for (index, pattern) in Pattern::ALL.into_iter().enumerate() {
            button(rules::pattern(index), &rules::pattern_icon(pattern), pattern == choice.pattern, &pattern.name()[..1]);
        }
        for (index, tool) in brush.tools().iter().enumerate() {
            button(rules::tool(index), &rules::tool_icon(*tool), *tool == choice.tool, &tool.name()[..1]);
        }
        if brush.has_placement_options() {
            for (index, placement) in Placement::ALL.into_iter().enumerate() {
                button(rules::placement(index), &rules::placement_icon(placement), placement == choice.placement, &placement.name()[..1]);
            }
        }
        if brush.follows() {
            for (index, on) in choice.follow.into_iter().enumerate() {
                let at = rules::follow(index);
                c.icon_button(left + at.x, top + at.y, &rules::FOLLOW_ICONS[index], true, false, if on { "x" } else { "" });
                c.gui(&rules::LIGHTS[usize::from(on)], left + at.x, top + at.y - 6);
            }
        }

        let lines = match choice.spot(left, top, c.mouse) {
            Some(Spot::Brush) => {
                let mut lines = vec![say(c, "gui.terrainzapper.brush")];
                lines.extend(Brush::ALL.iter().map(|other| {
                    let mark = if *other == brush { "->" } else { ">" };
                    format!("{mark} {}", say(c, &format!("gui.terrainzapper.brush.{}", other.name())))
                }));
                lines.push(say(c, "gui.scrollInput.scrollToSelect"));
                lines
            }
            Some(Spot::Number(index)) => {
                vec![say(c, brush.label(index)), say(c, "gui.scrollInput.scrollToModify"), say(c, "gui.scrollInput.shiftScrollsFaster")]
            }
            Some(Spot::Pattern(pattern)) => vec![say(c, &format!("gui.terrainzapper.pattern.{}", pattern.name()))],
            Some(Spot::Tool(tool)) => vec![say(c, &format!("gui.terrainzapper.tool.{}", tool.name()))],
            Some(Spot::Placement(placement)) => vec![say(c, &format!("gui.terrainzapper.placement.{}", placement.name()))],
            Some(Spot::Follow(index)) => vec![say(c, rules::FOLLOW_KEYS[index])],
            Some(Spot::Confirm) | None => return,
        };
        c.tooltip(lines);
    }

    fn click(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], button: i32, _: u32) {
        let (left, top) = rules::corner(size);
        match self.choice.spot(left, top, mouse) {
            Some(Spot::Confirm) if button == 0 => self.close = true,
            Some(spot) if button == 0 => self.choice.click(spot),
            _ => {}
        }
    }

    fn scroll(&mut self, _: &dyn Host, size: [i32; 2], mouse: [f32; 2], dy: f64, modifiers: u32) {
        let (left, top) = rules::corner(size);
        if dy == 0.0 {
            return;
        }
        if let Some(spot) = self.choice.spot(left, top, mouse)
            && let Some((state, min, max)) = self.choice.scroll(spot, dy > 0.0, modifiers & screen_kit::SHIFT != 0)
        {
            super::soundscape::ui_sound(ui_sounds::scroll_input(state, min, max));
        }
    }

    /// `ZapperScreen.removed`.
    fn closing(&mut self) {
        screen_kit::send(EDIT, format!("{}\n{}", hand(self.off), self.choice.settings().encode()));
    }

    fn wants_close(&self) -> bool {
        self.close
    }
}
