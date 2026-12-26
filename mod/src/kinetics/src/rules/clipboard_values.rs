//! Copying a block's settings with a Clipboard (`ClipboardValueSettingsHandler`, `ClipboardCloneable`): under which name each
//! setting of a block lies in the clipboard, and what a clipboard takes over from another one. A right click copies, a left
//! click pastes; what is pasted onto a block with other settings is only what both have a name for.

use super::clipboard::{Content, Entry};
use super::value_box_blocks::{self as table, BoxDef, FilterKind, Kind};
use super::value_box_board::Behaviour;

/// `ClipboardContent.copiedValues`, beside the pages in the component.
pub const COPIED: &str = "copied_values";
/// `ValueSettingsBehaviour.writeToClipboard`.
pub const VALUE: &str = "Value";
pub const ROW: &str = "Row";
/// `FilteringBehaviour.writeToClipboard`.
pub const FILTER: &str = "Filter";
/// `BrassDiodeBlockEntity.getClipboardKey` and what it writes, beside its interval.
pub const DIODE: &str = "Block";
pub const INVERTED: &str = "Inverted";
/// `LinkBehaviour.getClipboardKey` and what it writes.
pub const LINK: &str = "Frequencies";
pub const FIRST: &str = "First";
pub const LAST: &str = "Last";

const REDSTONE_LINK: &str = "create:redstone_link";
/// The most entries a page is filled up to with those of another clipboard (`freePage.size() > 11`).
const FULL_PAGE: usize = 12;

/// `ClipboardCloneable.getClipboardKey` of a value box; none for a Factory Gauge's panels, which copy nothing.
pub fn key(block: &str, def: &BoxDef) -> Option<&'static str> {
    Some(match def.kind {
        Kind::Filter { kind: FilterKind::Panel, .. } => return None,
        Kind::Filter { .. } => "Filtering",
        Kind::Value { behaviour, .. } => match behaviour {
            Behaviour::Kinetic { .. } => "Speed",
            Behaviour::Interval { .. } => "Timings",
            Behaviour::Range { .. } => "Chassis",
            // `ScrollOptionBehaviour`: the options' class.
            Behaviour::Options { .. } => match block {
                "create:brass_tunnel" | "create:mechanical_arm" => "SelectionMode",
                "create:cart_assembler" => "CartMovementMode",
                "create:mechanical_roller" => "RollingMode",
                "create:windmill_bearing" | "create:steam_engine" => "RotationDirection",
                "create:clockwork_bearing" => "ClockHands",
                "create:mechanical_bearing" => "RotationMode",
                _ => "MovementMode",
            },
            _ => "Settings",
        },
    })
}

pub fn is_link(block: &str) -> bool {
    block == REDSTONE_LINK
}

/// Whether a brass diode keeps whether it is inverted beside its interval.
pub fn is_diode(block: &str) -> bool {
    matches!(block, "create:pulse_repeater" | "create:pulse_extender" | "create:pulse_timer")
}

/// Whether the block takes a click with a Clipboard at all (`anyValid`).
pub fn takes_clicks(block: &str) -> bool {
    table::has_boxes(block) || is_link(block)
}

/// Whether there is something to copy from the block (`writeToClipboard` of any of its settings).
pub fn can_copy(block: &str) -> bool {
    is_link(block) || table::boxes(block).iter().any(|def| key(block, def).is_some())
}

/// A click with a clipboard on a placed one: the entries `held` doesn't have yet go onto its first page with room, or a new
/// one. Answers whether there were any.
pub fn take_entries(held: &mut Content, placed: &Content) -> bool {
    let missing: Vec<Entry> = placed
        .pages
        .iter()
        .flatten()
        .filter(|entry| !held.pages.iter().flatten().any(|have| have.text == entry.text))
        // Only the tick and the text go over.
        .map(|entry| Entry { checked: entry.checked, text: entry.text.clone(), icon: None })
        .collect();
    let any = !missing.is_empty();
    for entry in missing {
        match held.pages.iter_mut().find(|page| page.len() < FULL_PAGE) {
            Some(page) => page.push(entry),
            None => held.pages.push(vec![entry]),
        }
    }
    any
}

/// What the client tells the server of a left click with a Clipboard, which never reaches the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paste {
    pub pos: [i32; 3],
    /// `Direction.get3DDataValue`.
    pub side: u8,
}

pub const CHANNEL: &str = "create:clipboard_paste";

impl Paste {
    pub fn encode(&self) -> Vec<u8> {
        self.pos.iter().flat_map(|n| n.to_be_bytes()).chain([self.side]).collect()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; 13] = bytes.try_into().ok()?;
        let number = |i: usize| i32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        (bytes[12] < 6).then(|| Self { pos: [number(0), number(4), number(8)], side: bytes[12] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(block: &str) -> Vec<&'static str> {
        table::boxes(block).iter().filter_map(|def| key(block, def)).collect()
    }

    #[test]
    fn blocks_with_the_same_setting_share_its_name() {
        assert_eq!(keys("create:creative_motor"), keys("create:rotation_speed_controller"));
        assert_eq!(keys("create:mechanical_piston"), keys("create:rope_pulley"));
        assert_eq!(keys("create:brass_funnel"), ["Filtering"]);
        assert_eq!(keys("create:brass_tunnel"), ["SelectionMode", "Filtering"]);
        assert_eq!(keys("create:pulse_timer"), ["Timings"]);
        assert_eq!(keys("create:weighted_ejector"), ["Settings"]);
        // A bearing's mode isn't a piston's.
        assert_ne!(keys("create:mechanical_bearing"), keys("create:mechanical_piston"));
    }

    #[test]
    fn a_gauge_takes_the_click_and_copies_nothing() {
        assert!(takes_clicks("create:factory_gauge") && !can_copy("create:factory_gauge"));
        assert!(takes_clicks("create:redstone_link") && can_copy("create:redstone_link"));
        assert!(!takes_clicks("create:shaft") && !can_copy("minecraft:chest"));
    }

    fn page(texts: &[&str]) -> Vec<Entry> {
        texts.iter().map(|text| Entry { text: (*text).into(), ..Entry::default() }).collect()
    }

    #[test]
    fn another_clipboards_entries_are_added_once() {
        let mut held = Content { pages: vec![page(&["a", "b"])], ..Content::default() };
        let placed = Content { pages: vec![page(&["b", "c"]), page(&["d"])], ..Content::default() };
        assert!(take_entries(&mut held, &placed));
        assert_eq!(held.pages, [page(&["a", "b", "c", "d"])]);
        assert!(!take_entries(&mut held, &placed));
    }

    #[test]
    fn a_full_page_is_followed_by_a_new_one() {
        let numbers: Vec<String> = (0..13).map(|n| n.to_string()).collect();
        let texts: Vec<&str> = numbers.iter().map(String::as_str).collect();
        let mut held = Content::default();
        take_entries(&mut held, &Content { pages: vec![page(&texts)], ..Content::default() });
        assert_eq!(held.pages.iter().map(Vec::len).collect::<Vec<_>>(), [12, 1]);
    }

    #[test]
    fn a_paste_comes_back_as_it_was_sent() {
        let paste = Paste { pos: [-3, 70, 1_000_000], side: 4 };
        assert_eq!(Paste::decode(&paste.encode()), Some(paste));
        assert_eq!(Paste::decode(&[0; 12]), None);
        assert_eq!(Paste::decode(&[9; 13]), None);
    }
}
