//! The Toolbox's screen (`ToolboxScreen`, `ToolboxMenu`): where its parts are, what a click does, the lid and drawers
//! opening (`ToolboxBlockEntity.tick`), and the text the client is sent. No game types.
//!
//! Create's menu has all 32 slots, of which it shows the first of each compartment with the compartment's total. The
//! menu here has only those 8; [`click`] does what the click would have done on Create's 32.

use super::gui_textures::{gui, Gui};
use super::menu_input::{Drag, Menu, PICKUP, PLAYER_SLOTS};
use super::toolbox::{can_share, Stack, Toolbox, COMPARTMENTS, SLOTS, STACKS_PER_COMPARTMENT};
use super::trains::station_screen::Rect;

/// The menu type (`AllMenuTypes.TOOLBOX`; `data/create/horizon/menu/toolbox.json`).
pub const MENU: &str = "create:toolbox";
/// Server to client: a [`View`].
pub const VIEW_CHANNEL: &str = "create:toolbox_view";

// ---- the layout ---------------------------------------------------------------------------------------------------

/// `AllGuiTextures.TOOLBOX`.
pub const BACKGROUND: Gui = gui("toolbox", 0, 0, 188, 171);
/// The box's picture starts right of the player inventory's left edge (`setWindowSize(30 + BG.getWidth(), ..)`).
pub const LEFT: i32 = 30;
/// `setWindowOffset(-11, 0)`: Horizon centres a menu's screen, so the window is that much wider on both sides.
const OFFSET: i32 = 11;
pub const WIDTH: i32 = LEFT + BACKGROUND.w + 2 * OFFSET;
/// `BG.getHeight() + PLAYER.getHeight() - 24`.
pub const HEIGHT: i32 = BACKGROUND.h + 108 - 24;
/// The player inventory's picture, and its first slot (`addPlayerSlots(8, 165)`).
pub const INVENTORY: (i32, i32) = (0, HEIGHT - 108);
pub const INVENTORY_SLOTS: (i32, i32) = (8, 165);
pub const TITLE: (i32, i32) = (LEFT + 15, 4);
pub const TITLE_COLOUR: u32 = 0x59_2424;
pub const INVENTORY_TITLE: (i32, i32) = (INVENTORY.0 + 8, INVENTORY.1 + 6);
pub const INVENTORY_TITLE_COLOUR: u32 = 0x40_4040;
pub const CONFIRM: Rect = Rect { x: LEFT + BACKGROUND.w - 33, y: BACKGROUND.h - 24, w: 18, h: 18 };
/// `disposeButton`: everything the player carries that has a place goes into the box.
pub const DISPOSE: Rect = Rect { x: LEFT + 81, y: 69, w: 18, h: 18 };
/// Where the box itself is drawn. Create puts the block's corner 50 right and 12 below the background's own corner; this is
/// the same picture by its middle ([`PICTURE_CENTRE`], in blocks), with room for the open lid and drawers.
pub const PICTURE: Rect = Rect { x: LEFT + BACKGROUND.w + 17 - 50, y: BACKGROUND.h - 6 - 50, w: 100, h: 100 };
pub const PICTURE_CENTRE: [f32; 3] = [0.5, 0.28, 0.5];
/// Pixels to a block, and how it is turned from being seen from the north (Create's 202 degrees are from the south).
pub const PICTURE_SCALE: f32 = 50.0;
pub const PICTURE_YAW: f32 = 22.0;
pub const PICTURE_PITCH: f32 = 22.0;

/// The buttons as the client names them to the server.
pub const DISPOSE_BUTTON: i32 = 0;
pub const CONFIRM_BUTTON: i32 = 1;

/// `ToolboxMenu.addSlots`: the compartments, clockwise from the top left.
pub fn slot_at(compartment: usize) -> (i32, i32) {
    const X: i32 = 79;
    const Y: i32 = 37;
    const AT: [(i32, i32); COMPARTMENTS] = [
        (X, Y),
        (X + 33, Y - 6),
        (X + 66, Y),
        (X + 72, Y + 33),
        (X + 66, Y + 66),
        (X + 33, Y + 72),
        (X, Y + 66),
        (X - 6, Y + 33),
    ];
    AT[compartment]
}

/// The button at `at`, from the window's corner.
pub fn button_at(at: [f32; 2]) -> Option<i32> {
    if DISPOSE.contains(0, 0, at) {
        Some(DISPOSE_BUTTON)
    } else if CONFIRM.contains(0, 0, at) {
        Some(CONFIRM_BUTTON)
    } else {
        None
    }
}

/// Where the count of an item at `(x, y)` starts (`renderItemDecorations`): its right end is a pixel past the item's.
pub fn count_at(x: i32, y: i32, width: i32) -> (i32, i32) {
    (x + 17 - width, y + 9)
}

// ---- clicks -------------------------------------------------------------------------------------------------------

/// What a click in the menu works on besides the box.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hands {
    /// 27 main slots, then the 9 of the hotbar.
    pub player: Vec<Option<Stack>>,
    pub cursor: Option<Stack>,
    pub drag: Drag,
}

/// `ToolboxMenu.clicked` for the menu's `slot` (the 8 compartments, then the player's 36): what is thrown.
pub fn click(toolbox: &mut Toolbox, hands: &mut Hands, slot: i32, button: i32, mode: i32, creative: bool) -> Vec<Stack> {
    let mut menu = Menu::new(toolbox.slots.to_vec(), hands.player.clone(), 0..SLOTS);
    menu.filters = Some(toolbox.filters.clone());
    menu.cursor = hands.cursor.clone();
    menu.drag = hands.drag.clone();
    menu.creative = creative;
    let shown = usize::try_from(slot).ok();
    let target = match shown {
        Some(compartment) if compartment < COMPARTMENTS => {
            let first = compartment * STACKS_PER_COMPARTMENT;
            let there = &toolbox.slots[first];
            if mode == PICKUP && hands.cursor.is_none() && there.is_none() && !hands.drag.is_under_way() {
                // An empty hand on an empty compartment: it takes anything again.
                toolbox.filters[compartment] = None;
                return Vec::new();
            }
            let shares = matches!((there, &hands.cursor), (Some(a), Some(b)) if can_share(&a.item, &b.item));
            if mode == PICKUP && shares { first + STACKS_PER_COMPARTMENT - 1 } else { first }
        }
        Some(own) => own - COMPARTMENTS + SLOTS,
        None => 0,
    };
    menu.click(if shown.is_some() { target as i32 } else { slot }, button, mode);
    let player = menu.slots.split_off(SLOTS);
    for (slot, stack) in toolbox.slots.iter_mut().zip(menu.slots) {
        *slot = stack;
    }
    if let Some(filters) = menu.filters {
        toolbox.filters = filters;
    }
    for compartment in 0..COMPARTMENTS {
        toolbox.settle(compartment);
    }
    hands.player = player;
    hands.player.resize(PLAYER_SLOTS, None);
    hands.cursor = menu.cursor;
    hands.drag = menu.drag;
    menu.dropped
}

/// What the menu's 8 slots hold for the client: one of each compartment's first stack (its number is drawn from the
/// [`View`]: a compartment can hold more than a slot shows).
pub fn shown(toolbox: &Toolbox) -> Vec<Option<Stack>> {
    (0..COMPARTMENTS)
        .map(|c| toolbox.slots[c * STACKS_PER_COMPARTMENT].as_ref().map(|stack| Stack::new(stack.item.clone(), 1)))
        .collect()
}

// ---- what the client is told ----------------------------------------------------------------------------------------

/// What the slots can't say: how many each compartment holds, and what an empty one is kept for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub colour: String,
    pub counts: [u32; COMPARTMENTS],
    pub filters: [Option<String>; COMPARTMENTS],
    /// `ToolboxBlockEntity.customName`, empty for a box without one.
    pub name: String,
}

impl View {
    pub fn of(colour: &str, name: &str, toolbox: &Toolbox) -> View {
        View {
            colour: colour.to_owned(),
            counts: std::array::from_fn(|c| toolbox.total_in_compartment(c)),
            filters: std::array::from_fn(|c| toolbox.filters[c].as_ref().map(|item| item.id.clone())),
            name: name.to_owned(),
        }
    }

    pub fn encode(&self) -> String {
        let mut text = self.colour.clone();
        for (count, filter) in self.counts.iter().zip(&self.filters) {
            text.push_str(&format!("|{count} {}", filter.as_deref().unwrap_or("")));
        }
        text.push('|');
        text.push_str(&self.name);
        text
    }

    pub fn decode(text: &str) -> Option<View> {
        // The name comes last, whatever is in it.
        let mut parts = text.splitn(COMPARTMENTS + 2, '|');
        let mut view = View { colour: parts.next()?.to_owned(), ..View::default() };
        for compartment in 0..COMPARTMENTS {
            let (count, filter) = parts.next()?.split_once(' ')?;
            view.counts[compartment] = count.parse().ok()?;
            view.filters[compartment] = (!filter.is_empty()).then(|| filter.to_owned());
        }
        view.name = parts.next()?.to_owned();
        Some(view)
    }
}

// ---- the lid and the drawers ----------------------------------------------------------------------------------------

/// How far the lid (`LINEAR`, a fifth each tick) and the drawers (`EXP`, a fifth of the way each tick) are open: from
/// where they were when it last opened or closed, `ticks` ago.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Opening {
    pub open: bool,
    pub lid: f32,
    pub drawers: f32,
}

impl Opening {
    pub fn after(&self, ticks: f32) -> Opening {
        let ticks = ticks.max(0.0);
        let target = f32::from(u8::from(self.open));
        let step = ticks * 0.2;
        let lid = if self.open { (self.lid + step).min(1.0) } else { (self.lid - step).max(0.0) };
        // Between two ticks the game draws a straight line.
        let at = |tick: f32| target + (self.drawers - target) * 0.8_f32.powf(tick);
        let (whole, part) = (ticks.floor(), ticks.fract());
        let drawers = at(whole) + (at(whole + 1.0) - at(whole)) * part;
        // Settled within a thousandth, as `LerpedFloat` settles.
        let drawers = if (drawers - target).abs() < 1.0 / 1024.0 { target } else { drawers };
        Opening { open: self.open, lid, drawers }
    }

    /// The same, now opening or closing.
    pub fn set(&self, ticks: f32, open: bool) -> Opening {
        Opening { open, ..self.after(ticks) }
    }

    pub fn at_rest(&self) -> bool {
        let target = f32::from(u8::from(self.open));
        self.lid == target && self.drawers == target
    }
}

/// `ToolboxRenderer`: the lid turns by this many degrees about its hinge.
pub const LID_ANGLE: f32 = 135.0;
/// In the screen (`renderToolbox`).
pub const SCREEN_LID_ANGLE: f32 = 105.0;
/// The lid's hinge, in blocks, in the frame of the model facing north.
pub const HINGE: [f32; 3] = [0.0, 6.0 / 16.0, 12.0 / 16.0];

/// How far drawer `index` (0 the lower) slides out, in blocks.
pub fn drawer_out(open: f32, index: usize) -> f32 {
    open * 0.175 * (2 - index) as f32
}

/// `tickAudio`: ticks from the lid starting to close to the iron door's sound (the lid passes a sixteenth).
pub const CLOSE_SOUND_AFTER: i64 = 5;

/// How far a player can go from the box before its menu closes: vanilla's reach and 4 more.
pub fn in_reach(player: [f64; 3], pos: [i32; 3]) -> bool {
    let d: f64 = (0..3).map(|i| (player[i] - (f64::from(pos[i]) + 0.5)).powi(2)).sum();
    d < 9.0 * 9.0
}

#[cfg(test)]
mod tests {
    use super::super::menu_input::{OUTSIDE, PICKUP_ALL, QUICK_CRAFT, QUICK_MOVE, SWAP, THROW};
    use super::super::toolbox::Item;
    use super::*;

    fn item(id: &str, max: u32) -> Item {
        Item { id: id.into(), components: String::new(), max_stack: max, damageable: max == 1, fits: true }
    }
    fn stack(id: &str, count: u32) -> Option<Stack> {
        Some(Stack::new(item(id, 64), count))
    }
    fn hands(slots: &[(usize, Option<Stack>)], cursor: Option<Stack>) -> Hands {
        let mut player = vec![None; PLAYER_SLOTS];
        for (slot, stack) in slots {
            player[*slot] = stack.clone();
        }
        Hands { player, cursor, drag: Drag::default() }
    }
    fn filled(compartment: usize, id: &str, counts: [u32; 4]) -> Toolbox {
        let mut toolbox = Toolbox::default();
        toolbox.filters[compartment] = Some(item(id, 64));
        for (i, count) in counts.into_iter().enumerate() {
            toolbox.slots[compartment * 4 + i] = (count > 0).then(|| Stack::new(item(id, 64), count));
        }
        toolbox
    }

    #[test]
    fn a_stack_put_in_makes_the_compartment_its_own() {
        let (mut toolbox, mut hands) = (Toolbox::default(), hands(&[], stack("iron", 40)));
        click(&mut toolbox, &mut hands, 2, 0, PICKUP, false);
        assert_eq!((toolbox.total_in_compartment(2), hands.cursor.clone()), (40, None));
        assert_eq!(toolbox.filters[2].as_ref().map(|i| i.id.as_str()), Some("iron"));
        // Another stack of it goes on top, though the slot shown is not full yet.
        hands.cursor = stack("iron", 64);
        click(&mut toolbox, &mut hands, 2, 0, PICKUP, false);
        assert_eq!((toolbox.total_in_compartment(2), hands.cursor.clone()), (104, None));
        assert_eq!(toolbox.slots[8..11], [stack("iron", 64), stack("iron", 40), None]);
        // Something else doesn't go in, and isn't swapped.
        hands.cursor = stack("gold", 5);
        click(&mut toolbox, &mut hands, 2, 0, PICKUP, false);
        assert_eq!((toolbox.total_in_compartment(2), hands.cursor), (104, stack("gold", 5)));
    }

    #[test]
    fn a_full_compartment_leaves_the_rest_in_the_hand() {
        let (mut toolbox, mut hands) = (filled(0, "iron", [64, 64, 64, 60]), hands(&[], stack("iron", 10)));
        click(&mut toolbox, &mut hands, 0, 0, PICKUP, false);
        assert_eq!((toolbox.total_in_compartment(0), hands.cursor), (256, stack("iron", 6)));
    }

    #[test]
    fn taking_leaves_the_rest_moved_up() {
        let (mut toolbox, mut hands) = (filled(1, "iron", [64, 64, 10, 0]), hands(&[], None));
        click(&mut toolbox, &mut hands, 1, 0, PICKUP, false);
        assert_eq!(hands.cursor, stack("iron", 64));
        assert_eq!(toolbox.slots[4..7], [stack("iron", 64), stack("iron", 10), None]);
        hands.cursor = None;
        click(&mut toolbox, &mut hands, 1, 1, PICKUP, false);
        assert_eq!((hands.cursor.take(), toolbox.total_in_compartment(1)), (stack("iron", 32), 42));
        // The shift-click takes one stack at a time, into the hotbar's far end.
        click(&mut toolbox, &mut hands, 1, 0, QUICK_MOVE, false);
        assert_eq!((&hands.player[35], toolbox.total_in_compartment(1)), (&stack("iron", 42), 0));
        // Empty, it still keeps the compartment, until an empty hand clicks it.
        assert!(toolbox.filters[1].is_some());
        click(&mut toolbox, &mut hands, 1, 0, PICKUP, false);
        assert_eq!(toolbox.filters[1], None);
    }

    #[test]
    fn a_shift_click_puts_a_stack_where_its_kind_is() {
        let (mut toolbox, mut hands) = (filled(0, "iron", [60, 0, 0, 0]), hands(&[(0, stack("iron", 20)), (1, stack("gold", 7))], None));
        click(&mut toolbox, &mut hands, 8, 0, QUICK_MOVE, false);
        assert_eq!((toolbox.total_in_compartment(0), &hands.player[0]), (80, &None));
        click(&mut toolbox, &mut hands, 9, 0, QUICK_MOVE, false);
        assert_eq!((toolbox.total_in_compartment(1), &hands.player[1]), (7, &None));
        // A toolbox or shulker box stays out.
        let mut boxed = item("box", 1);
        boxed.fits = false;
        hands.player[2] = Some(Stack::new(boxed, 1));
        click(&mut toolbox, &mut hands, 10, 0, QUICK_MOVE, false);
        assert!(hands.player[2].is_some());
    }

    #[test]
    fn tools_worn_differently_share_a_compartment() {
        let tool = |worn: &str| Some(Stack::new(Item { components: worn.into(), ..item("pickaxe", 1) }, 1));
        let (mut toolbox, mut hands) = (Toolbox::default(), hands(&[], tool("0")));
        click(&mut toolbox, &mut hands, 3, 0, PICKUP, false);
        hands.cursor = tool("5");
        click(&mut toolbox, &mut hands, 3, 0, PICKUP, false);
        assert_eq!((hands.cursor.take(), toolbox.total_in_compartment(3)), (None, 2));
        assert_eq!(toolbox.slots[12..15], [tool("0"), tool("5"), None]);
        click(&mut toolbox, &mut hands, 3, 0, PICKUP, false);
        assert_eq!((hands.cursor, &toolbox.slots[12]), (tool("0"), &tool("5")));
    }

    #[test]
    fn number_keys_double_clicks_drags_and_the_drop_key_work_on_it() {
        let (mut toolbox, mut hands) = (filled(0, "iron", [64, 10, 0, 0]), hands(&[(0, stack("iron", 3))], None));
        click(&mut toolbox, &mut hands, 0, 4, SWAP, false);
        assert_eq!((&hands.player[31], toolbox.total_in_compartment(0)), (&stack("iron", 64), 10));
        assert_eq!(click(&mut toolbox, &mut hands, 0, 0, THROW, false), [Stack::new(item("iron", 64), 1)]);
        hands.cursor = stack("iron", 1);
        click(&mut toolbox, &mut hands, 20, 0, PICKUP_ALL, false);
        assert_eq!((hands.cursor.clone(), toolbox.total_in_compartment(0)), (stack("iron", 64), 0));
        for (slot, button) in [(OUTSIDE, 0), (12, 1), (13, 1), (OUTSIDE, 2)] {
            click(&mut toolbox, &mut hands, slot, button, QUICK_CRAFT, false);
        }
        assert_eq!((&hands.player[4], &hands.player[5], hands.cursor), (&stack("iron", 32), &stack("iron", 32), None));
    }

    #[test]
    fn the_view_reads_back() {
        let mut toolbox = filled(4, "minecraft:iron_ingot", [64, 64, 3, 0]);
        toolbox.filters[7] = Some(item("create:wrench", 1));
        let view = View::of("light_blue", "Nuts | bolts", &toolbox);
        assert_eq!((view.counts[4], view.filters[7].as_deref()), (131, Some("create:wrench")));
        assert_eq!(View::decode(&view.encode()), Some(view));
        assert_eq!(View::decode("brown|3 a"), None);
        assert_eq!(shown(&toolbox)[4], Some(Stack::new(item("minecraft:iron_ingot", 64), 1)));
    }

    #[test]
    fn the_lid_takes_five_ticks_and_the_drawers_ease() {
        let opening = Opening::default().set(0.0, true);
        assert_eq!((opening.after(0.0).lid, opening.after(2.5).lid, opening.after(9.0).lid), (0.0, 0.5, 1.0));
        assert!((opening.after(1.0).drawers - 0.2).abs() < 1e-6);
        assert!((opening.after(2.0).drawers - 0.36).abs() < 1e-6);
        assert!((opening.after(1.5).drawers - 0.28).abs() < 1e-6);
        assert!(!opening.after(20.0).at_rest() && opening.after(60.0).at_rest());
        // Closed again half way.
        let closing = opening.set(2.0, false);
        assert!((closing.after(1.0).lid - 0.2).abs() < 1e-6);
        assert!(closing.after(60.0).at_rest());
        assert!(Opening { open: false, lid: 1.0, drawers: 1.0 }.after(CLOSE_SOUND_AFTER as f32).lid < 1.0 / 16.0);
    }

    #[test]
    fn the_layout_is_creates() {
        assert_eq!((WIDTH, HEIGHT, INVENTORY), (240, 255, (0, 147)));
        assert_eq!((slot_at(0), slot_at(3), slot_at(5), slot_at(7)), ((79, 37), (151, 70), (112, 109), (73, 70)));
        assert_eq!((button_at([112.0, 70.0]), button_at([186.0, 150.0]), button_at([10.0, 10.0])), (Some(0), Some(1), None));
        assert_eq!(drawer_out(1.0, 0), 0.35);
        assert!(in_reach([0.5, 0.0, 5.0], [0, 0, 0]) && !in_reach([0.5, 0.0, 12.0], [0, 0, 0]));
    }
}
