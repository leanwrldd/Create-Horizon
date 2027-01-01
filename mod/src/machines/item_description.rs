//! The lines Create adds to its items' tooltips (`ItemDescription.Modifier`, `KineticStats`): the summary behind Shift,
//! the controls behind Ctrl and a kinetic block's stress. What they say is `create_kinetics::rules::item_description`.

use create_kinetics::rules::goggles::Line;
use create_kinetics::rules::item_description::{self as rules, Held};

use super::goggles;
use crate::compat::{self, Adapter, EquipmentSlot, Hooks, Host, Text, TextExt};

struct Descriptions;

impl Hooks for Descriptions {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Descriptions)
}

/// One tooltip line in its colours; `u32::MAX` keeps them.
pub(super) fn text(line: &Line) -> (Text, u32) {
    let mut whole = Text::literal(String::new());
    whole.children = line.iter().map(|seg| Text::colored(seg.text.clone(), seg.color)).collect();
    (whole, u32::MAX)
}

/// `ClientEvents.addToItemTooltip`: the description under the name, the stress at the end.
pub fn item_tooltip(client: &dyn mod_api::ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
    let Some(stack) = compat::events::stack_old(client, event.stack) else { return };
    if !stack.item.starts_with("create:") {
        return;
    }
    let host = Adapter::Client(client);
    let lang = goggles::lang(&host);
    let held = Held::of(host.has_shift_down(), host.has_control_down());
    let width = |text: &str| host.text_width(text);
    let description = rules::description(&lang, &stack.item, held, &width);
    let at = event.lines.len().min(1);
    event.lines.splice(at..at, description.iter().map(text));

    // `ZapperItem.appendHoverText`.
    if let Some(block) = super::worldshaper::block_used(&stack) {
        let line = Text::colored(lang.tr("terrainzapper.usingBlock", &[lang.block_name(&block)]), 0x55_5555);
        event.lines.push((line, u32::MAX));
    }

    for line in super::table_cloth::tooltip(&host, &stack) {
        use create_kinetics::rules::table_cloth::Word;
        let mut whole = Text::literal(String::new());
        whole.children = line
            .0
            .into_iter()
            .map(|(word, colour)| match word {
                Word::Key(key) => Text::colored(lang.tr(key, &[]), colour),
                Word::Plain(text) => Text::colored(text, colour),
            })
            .collect();
        event.lines.push((whole, u32::MAX));
    }

    let wearing = host.equipment(EquipmentSlot::Head).is_some_and(|worn| &*worn.item == goggles::GOGGLES);
    let stats = rules::kinetic_stats(&lang, &stack.item, wearing);
    if !stats.is_empty() {
        event.lines.push((Text::literal(String::new()), u32::MAX));
        event.lines.extend(stats.iter().map(text));
    }
}
