//! What the value box of a Factory Gauge's panel says (`FactoryPanelBehaviour.getLabel`, `getTip`, `getAmountTip`,
//! `getCountLabelForValueBox`). The box itself is a `Slot::Panel` of `value_box_blocks`, its board `value_box_board`'s
//! `Behaviour::Target`.

use super::factory_gauge::Gauge;
use super::package::INF;

/// `ValueSettingsBehaviour.netId` of the first panel (`2 + slot.ordinal()`).
pub const FIRST_NET_ID: u8 = 2;
/// The board's title.
pub const TITLE: &str = "create.factory_panel.target_amount";
const RED: u32 = 0xFF_5555;
const PLAIN: u32 = 0xF1_EFE8;

/// The box's first line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    /// A language key, red when it says what is missing.
    Line { key: &'static str, colour: Option<u32> },
    /// The item's name, with a word on what it is doing.
    Item { state: Option<&'static str> },
}

pub fn label<K: PartialEq + Clone>(panel: &Gauge<K>, restocker: bool) -> Label {
    let line = |key, colour| Label::Line { key, colour };
    if !panel.targeted_by.is_empty() && panel.count == 0 {
        return line("create.gui.factory_panel.no_target_amount_set", Some(RED));
    }
    if panel.is_missing_address(restocker) {
        return line("create.gui.factory_panel.address_missing", Some(RED));
    }
    if panel.filter.is_none() {
        return line("create.factory_panel.new_factory_task", None);
    }
    if panel.waiting_for_network {
        return line("create.factory_panel.some_links_unloaded", None);
    }
    let state = if panel.count == 0 || panel.targeted_by.is_empty() {
        None
    } else if panel.redstone_powered {
        Some("create.factory_panel.redstone_paused")
    } else if !panel.satisfied {
        Some("create.factory_panel.in_progress")
    } else {
        None
    };
    Label::Item { state }
}

/// What a click does, and holding it.
pub fn tips(watches: bool) -> &'static [&'static str] {
    if watches {
        &["create.factory_panel.click_to_configure", "create.factory_panel.hold_to_set_amount"]
    } else {
        &["create.logistics.filter.click_to_set"]
    }
}

/// The amounts on the box, each piece in its colour (none: the box's own).
pub fn amounts<K: PartialEq + Clone>(panel: &Gauge<K>, max_stack: u32) -> Vec<(String, Option<u32>)> {
    if panel.filter.is_none() {
        return Vec::new();
    }
    if panel.waiting_for_network {
        return vec![("?".to_owned(), None)];
    }
    let level = panel.last_reported_level_in_storage;
    let stored = level / if panel.up_to { 1 } else { max_stack.max(1) };
    let stacks = if panel.up_to { "" } else { "\u{25a4}" };
    let endless = "  \u{221e}";
    if panel.count == 0 {
        let text = if level >= INF { endless.to_owned() } else { format!("{stored}{stacks}") };
        return vec![(text, Some(PLAIN))];
    }
    let colour = if panel.satisfied {
        0xD7_FFA8
    } else if panel.promised_satisfied {
        0xFF_CD75
    } else {
        0xFF_BFA8
    };
    let mut text = if level >= INF { endless.to_owned() } else { format!("   {stored}{stacks}") };
    if panel.last_reported_promises > 0 {
        text.push('\u{23f6}');
    }
    vec![
        (text, Some(colour)),
        ("/".to_owned(), Some(0xFF_FFFF)),
        (format!("{}{stacks}  ", panel.count), Some(PLAIN)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::factory_gauge::{Connection, PanelPosition, Slot};

    fn panel() -> Gauge<&'static str> {
        let mut panel = Gauge::new(Slot::TopLeft, 1);
        panel.active = true;
        panel.filter = Some("piston");
        panel
    }

    fn fed(mut panel: Gauge<&'static str>) -> Gauge<&'static str> {
        panel.targeted_by.push(Connection::new(PanelPosition { pos: [0; 3], slot: Slot::TopRight }, 1));
        panel
    }

    #[test]
    fn the_label_names_what_is_missing_first() {
        let mut p = panel();
        assert_eq!(label(&p, false), Label::Item { state: None });
        p.filter = None;
        assert_eq!(label(&p, false), Label::Line { key: "create.factory_panel.new_factory_task", colour: None });
        let mut p = fed(panel());
        assert_eq!(label(&p, false), Label::Line { key: "create.gui.factory_panel.no_target_amount_set", colour: Some(RED) });
        p.count = 5;
        assert_eq!(label(&p, false), Label::Line { key: "create.gui.factory_panel.address_missing", colour: Some(RED) });
        p.recipe_address = "Home".to_owned();
        assert_eq!(label(&p, false), Label::Item { state: Some("create.factory_panel.in_progress") });
        p.redstone_powered = true;
        assert_eq!(label(&p, false), Label::Item { state: Some("create.factory_panel.redstone_paused") });
        p.waiting_for_network = true;
        assert_eq!(label(&p, false), Label::Line { key: "create.factory_panel.some_links_unloaded", colour: None });
    }

    #[test]
    fn a_restocker_wants_an_address_too() {
        let mut p = panel();
        p.count = 1;
        assert_eq!(label(&p, false), Label::Item { state: None });
        assert_eq!(label(&p, true), Label::Line { key: "create.gui.factory_panel.address_missing", colour: Some(RED) });
    }

    #[test]
    fn the_amounts_are_what_is_stored_over_what_is_wanted() {
        let text = |p: &Gauge<&'static str>| amounts(p, 64).into_iter().map(|(t, _)| t).collect::<String>();
        let mut p = panel();
        p.last_reported_level_in_storage = 130;
        assert_eq!(text(&p), "130");
        p.count = 200;
        assert_eq!(text(&p), "   130/200  ");
        assert_eq!(amounts(&p, 64)[0].1, Some(0xFF_BFA8));
        p.last_reported_promises = 3;
        p.promised_satisfied = true;
        assert_eq!(text(&p), "   130\u{23f6}/200  ");
        assert_eq!(amounts(&p, 64)[0].1, Some(0xFF_CD75));
        // By the stack.
        p.up_to = false;
        p.count = 2;
        p.satisfied = true;
        assert_eq!(text(&p), "   2\u{25a4}\u{23f6}/2\u{25a4}  ");
        p.waiting_for_network = true;
        assert_eq!(text(&p), "?");
        p.filter = None;
        assert_eq!(text(&p), "");
    }
}
