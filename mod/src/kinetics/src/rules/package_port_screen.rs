//! The screen of a Postbox and a Package Frogport (`PackagePortScreen`, `PackagePortMenu`, `PackagePortConfigurationPacket`):
//! where its parts are, the address line over the window, the clicks on the port's 18 slots, and the texts the two sides
//! send each other. No game types.

use super::gui_textures::{gui, icon, Gui};
use super::menu_input::{Drag, Menu, PLAYER_SLOTS};
use super::toolbox::Stack;
use super::trains::station_screen::{name_box_x, Rect, TextField};

/// The menu type (`AllMenuTypes.PACKAGE_PORT`; `data/create/horizon/menu/package_port.json`).
pub const MENU: &str = "create:package_port";
/// Server to client: a [`View`].
pub const VIEW_CHANNEL: &str = "create:package_port_view";
/// Client to server, when the screen closes: an [`Edit`].
pub const EDIT_CHANNEL: &str = "create:package_port_edit";
/// `PackagePortBlockEntity.inventory`.
pub const SLOTS: usize = 18;
/// `addressBox.setMaxLength(25)`.
pub const ADDRESS_LENGTH: usize = 25;

// ---- the layout ---------------------------------------------------------------------------------------------------

/// `AllGuiTextures.FROGPORT_BG`, `FROGPORT_HEADER`, `POSTBOX_HEADER`, `FROGPORT_SLOT`, `FROGPORT_EDIT_NAME`.
pub const BACKGROUND: Gui = gui("frogport_and_mailbox", 0, 47, 220, 82);
pub const FROGPORT_HEADER: Gui = gui("frogport_and_mailbox", 0, 0, 214, 17);
pub const POSTBOX_HEADER: Gui = gui("frogport_and_mailbox", 0, 23, 214, 24);
pub const TARGET_SLOT: Gui = gui("frogport_and_mailbox", 26, 55, 18, 18);
pub const PENCIL: Gui = gui("frogport_and_mailbox", 230, 3, 13, 13);
/// `AllIcons.I_SEND_AND_RECEIVE`, `I_SEND_ONLY`.
pub const ICON_RECEIVE: Gui = icon(1, 12);
pub const ICON_SEND_ONLY: Gui = icon(0, 12);

/// `setWindowSize(background, background + PLAYER_INVENTORY)`. The header is drawn above the window, and the player's
/// inventory ends 8 below it.
pub const WIDTH: i32 = BACKGROUND.w;
pub const HEIGHT: i32 = BACKGROUND.h + 108;
/// The player inventory's picture, and its first slot (`addPlayerSlots(38, 108)`).
pub const INVENTORY: (i32, i32) = (30, 8 + HEIGHT - 108);
pub const INVENTORY_SLOTS: (i32, i32) = (38, 108);
pub const INVENTORY_TITLE: (i32, i32) = (INVENTORY.0 + 8, INVENTORY.1 + 6);
pub const INVENTORY_TITLE_COLOUR: u32 = 0x40_4040;
pub const CONFIRM: Rect = Rect { x: BACKGROUND.w - 33, y: BACKGROUND.h - 24, w: 18, h: 18 };
pub const RECEIVE: Rect = Rect { x: 37, y: BACKGROUND.h - 24, w: 18, h: 18 };
pub const SEND_ONLY: Rect = Rect { x: 37 + 18, y: BACKGROUND.h - 24, w: 18, h: 18 };
/// The item of what the port serves, in its slot.
pub const TARGET: (i32, i32) = (13, 58);
/// The port itself beside the window, four times an item's size.
pub const PICTURE: (i32, i32) = (BACKGROUND.w + 6, BACKGROUND.h - 56);
pub const PICTURE_SIZE: i32 = 64;

pub const ADDRESS_Y: i32 = -11;
pub const ADDRESS_WIDTH: i32 = BACKGROUND.w - 20;
pub const ADDRESS_HEIGHT: i32 = 10;
pub const ADDRESS_COLOUR: u32 = 0x3D_3C48;
pub const PENCIL_Y: i32 = -14;
/// `AbstractSimiWidget.HEADER_RGB` and `ChatFormatting.GRAY`, of the address's tooltip.
pub const HEADER_COLOUR: u32 = 0x53_91E1;
pub const HINT_COLOUR: u32 = 0xAA_AAAA;
/// The address's tooltip, top line first.
pub const ADDRESS_TIPS: [&str; 3] =
    ["gui.package_port.catch_packages", "gui.package_port.catch_packages_empty", "gui.package_port.catch_packages_wildcard"];

/// The buttons as the client names them to the server, which acts on [`CONFIRM_BUTTON`] only.
pub const RECEIVE_BUTTON: i32 = 0;
pub const SEND_ONLY_BUTTON: i32 = 1;
pub const CONFIRM_BUTTON: i32 = 2;

/// `PackagePortMenu.addSlots`.
pub fn slot_at(slot: usize) -> (i32, i32) {
    (27 + (slot % 9) as i32 * 18, 9 + (slot / 9) as i32 * 18)
}

/// `BlockEntityConfigurationPacket.maxRange`.
pub fn can_configure(player: [i32; 3], pos: [i32; 3]) -> bool {
    let d: f64 = (0..3).map(|i| f64::from(player[i] - pos[i]).powi(2)).sum();
    d < 20.0 * 20.0
}

// ---- the clicks ---------------------------------------------------------------------------------------------------

/// What a click in the menu works on besides the port.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hands {
    /// 27 main slots, then the 9 of the hotbar.
    pub player: Vec<Option<Stack>>,
    pub cursor: Option<Stack>,
    pub drag: Drag,
}

/// `PackagePortMenu.clicked` for the menu's `slot` (the port's 18, then the player's 36): what is thrown. The port takes
/// packages only.
pub fn click(port: &mut Vec<Option<Stack>>, hands: &mut Hands, slot: i32, button: i32, mode: i32, creative: bool) -> Vec<Stack> {
    port.resize(SLOTS, None);
    let mut menu = Menu::new(std::mem::take(port), std::mem::take(&mut hands.player), 0..SLOTS);
    menu.packages_only = true;
    menu.cursor = hands.cursor.take();
    menu.drag = std::mem::take(&mut hands.drag);
    menu.creative = creative;
    menu.click(slot, button, mode);
    hands.player = menu.slots.split_off(SLOTS);
    hands.player.resize(PLAYER_SLOTS, None);
    *port = menu.slots;
    hands.cursor = menu.cursor;
    hands.drag = menu.drag;
    menu.dropped
}

// ---- what the sides tell each other -------------------------------------------------------------------------------

fn write_pos(pos: [i32; 3]) -> String {
    format!("{} {} {}", pos[0], pos[1], pos[2])
}

fn read_pos(text: &str) -> Option<[i32; 3]> {
    let mut parts = text.split(' ').map(str::parse);
    let pos = [parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?];
    parts.next().is_none().then_some(pos)
}

/// What the screen shows besides the slots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub pos: [i32; 3],
    /// The port's own item.
    pub item: String,
    /// `PackagePortTarget.getIcon`: nothing for a port that serves nothing.
    pub target: Option<String>,
    pub accepts: bool,
    pub address: String,
}

impl View {
    pub fn encode(&self) -> String {
        let target = self.target.as_deref().unwrap_or("");
        format!("{}|{}|{target}|{}|{}", write_pos(self.pos), self.item, u8::from(self.accepts), self.address)
    }

    pub fn decode(text: &str) -> Option<View> {
        // The address comes last, whatever is in it.
        let mut parts = text.splitn(5, '|');
        Some(View {
            pos: read_pos(parts.next()?)?,
            item: parts.next()?.to_owned(),
            target: Some(parts.next()?).filter(|target| !target.is_empty()).map(str::to_owned),
            accepts: parts.next()? == "1",
            address: parts.next()?.to_owned(),
        })
    }
}

/// `PackagePortConfigurationPacket`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub pos: [i32; 3],
    pub accepts: bool,
    pub address: String,
}

impl Edit {
    pub fn encode(&self) -> String {
        format!("{}|{}|{}", write_pos(self.pos), u8::from(self.accepts), self.address)
    }

    pub fn decode(text: &str) -> Option<Edit> {
        let mut parts = text.splitn(3, '|');
        Some(Edit {
            pos: read_pos(parts.next()?)?,
            accepts: parts.next()? == "1",
            address: parts.next()?.chars().filter(|c| !c.is_control()).take(ADDRESS_LENGTH).collect(),
        })
    }
}

// ---- the screen ---------------------------------------------------------------------------------------------------

/// The open screen (`addressBox`, `acceptPackages.green`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub view: View,
    pub address: TextField,
    pub accepts: bool,
}

impl Screen {
    pub fn new(view: View) -> Screen {
        let mut address = TextField::new(ADDRESS_LENGTH);
        address.set(&view.address);
        Screen { accepts: view.accepts, address, view }
    }

    /// `nameBoxX`, from the window's left edge, of a text this wide.
    pub fn address_x(text_width: f32) -> i32 {
        name_box_x(0, BACKGROUND.w, text_width, ADDRESS_WIDTH)
    }

    /// The address box at `at`, from the window's corner; the box moves with the text in it.
    pub fn over_address(&self, at: [f32; 2], measure: &dyn Fn(&str) -> f32) -> bool {
        let x = Self::address_x(measure(&self.address.value()));
        Rect { x, y: ADDRESS_Y, w: ADDRESS_WIDTH, h: ADDRESS_HEIGHT }.contains(0, 0, at)
    }

    /// A press anywhere on the screen: true when the address box took it. A press elsewhere lets go of it.
    pub fn press(&mut self, at: [f32; 2], button: i32, measure: &dyn Fn(&str) -> f32) -> bool {
        if !self.over_address(at, measure) {
            self.address.focus(false);
            return false;
        }
        if button == 0 {
            let text: Vec<char> = self.address.value().chars().collect();
            let along = at[0] - Self::address_x(measure(&self.address.value())) as f32;
            // `Font.plainSubstrByWidth`: the letters that fit before the pointer.
            let fits = |n: usize| measure(&text[..n].iter().collect::<String>()) <= along;
            let cursor = (0..=text.len()).rev().find(|n| fits(*n)).unwrap_or(0);
            self.address.focus(true);
            self.address.place_cursor(cursor);
        }
        true
    }

    /// The button at `at`; the two switches are only there when the port serves something.
    pub fn button_at(&self, at: [f32; 2]) -> Option<i32> {
        if CONFIRM.contains(0, 0, at) {
            Some(CONFIRM_BUTTON)
        } else if self.view.target.is_none() {
            None
        } else if RECEIVE.contains(0, 0, at) {
            Some(RECEIVE_BUTTON)
        } else if SEND_ONLY.contains(0, 0, at) {
            Some(SEND_ONLY_BUTTON)
        } else {
            None
        }
    }

    pub fn pressed(&mut self, button: i32) {
        match button {
            RECEIVE_BUTTON => self.accepts = true,
            SEND_ONLY_BUTTON => self.accepts = false,
            _ => {}
        }
    }

    /// A key; true when it must not reach the game (the inventory key would close the screen under a typed letter).
    pub fn key(&mut self, key: &str) -> bool {
        if !self.address.focused || key == "key.keyboard.escape" {
            return false;
        }
        if key.ends_with("enter") {
            self.address.focus(false);
        } else {
            self.address.key(key);
        }
        true
    }

    /// `removed`.
    pub fn edit(&self) -> Edit {
        Edit { pos: self.view.pos, accepts: self.accepts, address: self.address.value() }
    }
}

// ---- the frog's mouth ---------------------------------------------------------------------------------------------

/// `manualOpenAnimationProgress`: how far a frog opens its mouth in a tick while somebody looks into it.
pub const MOUTH_STEP: f32 = 0.35;
/// When it is shut again, the ticks after the last one left: `sounds.close`.
pub const MOUTH_SHUT_AFTER: i64 = 3;

/// The mouth `ticks` after it stood at `from` and began to open or to shut.
pub fn mouth(from: f32, open: bool, ticks: f32) -> f32 {
    let moved = ticks.max(0.0) * MOUTH_STEP;
    if open { (from + moved).min(1.0) } else { (from - moved).max(0.0) }
}

#[cfg(test)]
mod tests {
    use super::super::menu_input::{PICKUP, QUICK_MOVE};
    use super::super::toolbox::Item;
    use super::*;

    fn stack(id: &str, count: u32) -> Option<Stack> {
        let max_stack = if id.contains("package") { 1 } else { 64 };
        Some(Stack::new(Item { id: id.into(), components: String::new(), max_stack, damageable: false, fits: true }, count))
    }

    const BOX: &str = "create:cardboard_package_12x12";

    fn measure(text: &str) -> f32 {
        text.chars().count() as f32 * 6.0
    }

    fn screen(address: &str, target: bool) -> Screen {
        Screen::new(View {
            pos: [1, -2, 3],
            item: "create:white_postbox".into(),
            target: target.then(|| "create:track_station".into()),
            accepts: true,
            address: address.into(),
        })
    }

    #[test]
    fn the_slots_are_two_rows_of_nine() {
        assert_eq!(slot_at(0), (27, 9));
        assert_eq!(slot_at(8), (171, 9));
        assert_eq!(slot_at(17), (171, 27));
        assert_eq!((WIDTH, HEIGHT, INVENTORY), (220, 190, (30, 90)));
        assert_eq!((ICON_SEND_ONLY.v, ICON_RECEIVE.u), (192, 16));
    }

    #[test]
    fn only_packages_go_in() {
        let mut port = vec![None; SLOTS];
        let mut hands = Hands { player: vec![None; PLAYER_SLOTS], ..Hands::default() };
        hands.player[0] = stack("minecraft:stone", 5);
        hands.player[1] = stack(BOX, 1);
        assert!(click(&mut port, &mut hands, SLOTS as i32, 0, QUICK_MOVE, false).is_empty());
        assert!(port.iter().all(Option::is_none));
        click(&mut port, &mut hands, SLOTS as i32 + 1, 0, QUICK_MOVE, false);
        assert_eq!(port[0], stack(BOX, 1));
        // A stone on the cursor doesn't swap with the package either.
        hands.cursor = stack("minecraft:stone", 1);
        click(&mut port, &mut hands, 0, 0, PICKUP, false);
        assert_eq!((port[0].clone(), hands.cursor.clone()), (stack(BOX, 1), stack("minecraft:stone", 1)));
        hands.cursor = None;
        click(&mut port, &mut hands, 0, 0, PICKUP, false);
        assert_eq!((port[0].clone(), hands.cursor.clone()), (None, stack(BOX, 1)));
    }

    #[test]
    fn a_quick_move_out_fills_the_hotbar_from_the_right() {
        let mut port = vec![None; SLOTS];
        port[3] = stack(BOX, 1);
        let mut hands = Hands { player: vec![None; PLAYER_SLOTS], ..Hands::default() };
        click(&mut port, &mut hands, 3, 0, QUICK_MOVE, false);
        assert!(port[3].is_none());
        assert_eq!(hands.player[PLAYER_SLOTS - 1], stack(BOX, 1));
    }

    #[test]
    fn the_texts_survive_the_way() {
        let view = screen("a|b *", true).view;
        assert_eq!(View::decode(&view.encode()), Some(view.clone()));
        let none = View { target: None, accepts: false, ..view };
        assert_eq!(View::decode(&none.encode()), Some(none));
        let edit = screen("a|b", false).edit();
        assert_eq!(Edit::decode(&edit.encode()), Some(edit));
        assert_eq!(Edit::decode("1 2 3|1|\u{7}ok").unwrap().address, "ok");
        assert_eq!(Edit::decode(&format!("1 2 3|0|{}", "x".repeat(99))).unwrap().address.len(), ADDRESS_LENGTH);
        assert_eq!(Edit::decode("1 2|1|x"), None);
        assert_eq!(Edit::decode("1 2 3 4|1|x"), None);
    }

    #[test]
    fn the_address_is_typed_in_its_centred_box() {
        let mut s = screen("home", true);
        // 110 - (24 + 10) / 2.
        assert_eq!(Screen::address_x(measure("home")), 93);
        assert!(!s.press([93.0, 5.0], 0, &measure));
        assert!(s.press([93.0 + 13.0, -5.0], 0, &measure) && s.address.focused);
        assert_eq!(s.address.cursor(), 2);
        s.address.insert('x');
        assert!(s.key("key.keyboard.e"), "the inventory key is a letter here");
        assert!(!s.key("key.keyboard.escape"));
        assert!(s.key("key.keyboard.enter") && !s.address.focused);
        assert!(!s.key("key.keyboard.e"));
        assert_eq!(s.edit().address, "hoxme");
        s.press([100.0, -5.0], 0, &measure);
        assert!(!s.press([5.0, 5.0], 0, &measure) && !s.address.focused);
    }

    #[test]
    fn the_switches_need_a_target() {
        let at = [RECEIVE.x as f32 + 1.0, RECEIVE.y as f32 + 1.0];
        assert_eq!(screen("", false).button_at(at), None);
        let mut s = screen("", true);
        assert_eq!(s.button_at(at), Some(RECEIVE_BUTTON));
        assert_eq!(s.button_at([at[0] + 18.0, at[1]]), Some(SEND_ONLY_BUTTON));
        s.pressed(SEND_ONLY_BUTTON);
        assert!(!s.edit().accepts);
        s.pressed(RECEIVE_BUTTON);
        assert!(s.edit().accepts);
        assert_eq!(s.button_at([CONFIRM.x as f32, CONFIRM.y as f32]), Some(CONFIRM_BUTTON));
    }

    #[test]
    fn the_mouth_opens_in_three_ticks() {
        assert_eq!(mouth(0.0, true, 0.0), 0.0);
        assert!((mouth(0.0, true, 1.0) - 0.35).abs() < 1e-6);
        assert_eq!(mouth(0.0, true, MOUTH_SHUT_AFTER as f32), 1.0);
        assert_eq!(mouth(1.0, false, MOUTH_SHUT_AFTER as f32), 0.0);
        assert!((mouth(0.5, false, 1.0) - 0.15).abs() < 1e-6);
    }

    #[test]
    fn it_is_set_from_nearby_only() {
        assert!(can_configure([0, 0, 0], [19, 0, 0]));
        assert!(!can_configure([0, 0, 0], [20, 0, 0]));
    }
}
