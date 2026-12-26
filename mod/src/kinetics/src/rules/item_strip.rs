//! The strip of items over the hotbar (`BlueprintOverlayRenderer`): what a thing under the crosshair needs, an arrow, and
//! what comes out. A Crafting Blueprint's cell and a shop's Table Cloth show one. The server works it out, since it has the
//! recipes and the stock; the client says which block it looks at. No game types: the glue is `machines/item_strip.rs`.
//!
//! Known differences from Create, for the README:
//! - Goods that have more to say than their name don't show it beside the strip.

use super::gui_textures::{gui, Gui};
use crate::Pos;

/// Client to server: the block looked at (`x y z`), or nothing.
pub const LOOK_CHANNEL: &str = "create_rs:item_strip_look";
/// Server to client: [`encode`].
pub const STRIP_CHANNEL: &str = "create_rs:item_strip";
/// `AnimationTickHolder.getTicks() % 10`: how often what is shown is worked out again.
pub const EVERY: i64 = 10;

pub const HOTSLOT_ARROW: Gui = gui("widgets", 24, 51, 20, 12);
pub const HOTSLOT_ARROW_BAD: Gui = gui("widgets", 52, 51, 20, 15);
pub const HOTSLOT: Gui = gui("widgets", 0, 68, 22, 22);
pub const HOTSLOT_ACTIVE: Gui = gui("widgets", 0, 46, 22, 22);
pub const HOTSLOT_SUPER_ACTIVE: Gui = gui("widgets", 27, 67, 24, 24);
pub const TRADE_OVERLAY: Gui = gui("widgets", 128, 98, 96, 46);

const SHOPPING_LIST: &str = "create:shopping_list";
const BARRIER: &str = "minecraft:barrier";
const SHADE: u32 = 0x5500_0000;
const WHITE: u32 = 0xFF_FFFF;
const GOLD: u32 = 0xFF_AA00;
const PALE: u32 = 0xEE_EEEE;

/// An item and how many; an empty name is an empty slot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub item: String,
    pub count: u32,
}

/// `BlueprintOverlayShopContext`, for a cloth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shop {
    pub stock: i64,
    pub purchases: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Strip {
    /// Each with whether the player has it.
    pub ingredients: Vec<(Shown, bool)>,
    /// None at all: nothing can come of it.
    pub results: Vec<Shown>,
    pub craftable: bool,
    /// Only what is needed: no arrow, and nothing after it.
    pub no_output: bool,
    pub shop: Option<Shop>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// `x, y, width, height` and the colour.
    Fill([i32; 4], u32),
    Gui(Gui, i32, i32),
    Item(String, i32, i32),
    /// The text's left end, or its right one.
    Text { text: String, x: i32, y: i32, rgb: u32, to_right: bool },
}

/// `renderOverlay`: what is drawn, in order, on a screen of `size`.
pub fn layout(strip: &Strip, size: [i32; 2]) -> Vec<Piece> {
    let mut out = Vec::new();
    let bad_shop = strip.shop.is_some_and(|shop| {
        shop.stock == 0 || strip.ingredients.first().is_none_or(|(shown, _)| shown.item.is_empty())
    });
    let output = if strip.no_output { 0 } else { 21 * strip.results.len() as i32 + 30 };
    let w = 21 * strip.ingredients.len() as i32 + output;
    let mut x = (size[0] - w) / 2;
    let y = size[1] - 100;
    if let Some(shop) = strip.shop {
        // `TooltipRenderUtil.renderTooltipBackground`.
        let (left, top, wide, high) = (x - 5, y - 2, w + 10, 25);
        out.push(Piece::Fill([left, top - 1, wide, high + 2], SHADE));
        out.push(Piece::Fill([left - 1, top, 1, high], SHADE));
        out.push(Piece::Fill([left + wide, top, 1, high], SHADE));
        out.push(Piece::Gui(TRADE_OVERLAY, size[0] / 2 - 48, y - 19));
        if shop.purchases > 0 {
            let at = size[0] / 2 + 20;
            out.push(Piece::Item(SHOPPING_LIST.to_owned(), at, y - 20));
            let text = format!("x{}", shop.purchases);
            out.push(Piece::Text { text, x: at + 16, y: y - 16, rgb: PALE, to_right: false });
        }
    }
    for (shown, have) in &strip.ingredients {
        out.push(Piece::Gui(if *have { HOTSLOT_ACTIVE } else { HOTSLOT }, x, y));
        item(&mut out, shown, x, y, !have && strip.shop.is_none());
        x += 21;
    }
    if strip.no_output {
        return out;
    }
    x += 5;
    out.push(Piece::Gui(if bad_shop { HOTSLOT_ARROW_BAD } else { HOTSLOT_ARROW }, x, y + 4));
    x += 25;
    if strip.results.is_empty() {
        out.push(Piece::Gui(HOTSLOT, x, y));
        out.push(Piece::Item(BARRIER.to_owned(), x + 3, y + 3));
    }
    for shown in &strip.results {
        if strip.craftable {
            out.push(Piece::Gui(HOTSLOT_SUPER_ACTIVE, x - 1, y - 1));
        } else {
            let more = !bad_shop && strip.shop.is_some_and(|shop| shop.stock > i64::from(shop.purchases));
            out.push(Piece::Gui(if more { HOTSLOT_ACTIVE } else { HOTSLOT }, x, y));
        }
        item(&mut out, shown, x, y, false);
        x += 21;
    }
    out
}

/// `drawItemStack`: a `missing` one always has its number, in gold.
fn item(out: &mut Vec<Piece>, shown: &Shown, x: i32, y: i32, missing: bool) {
    if shown.item.is_empty() {
        return;
    }
    out.push(Piece::Item(shown.item.clone(), x + 3, y + 3));
    if missing || shown.count > 1 {
        let rgb = if missing { GOLD } else { WHITE };
        out.push(Piece::Text { text: shown.count.to_string(), x: x + 20, y: y + 12, rgb, to_right: true });
    }
}

// ---- the messages -------------------------------------------------------------------------------------------------

/// The y of a "place" that is really an entity ([`keeper`]).
const ENTITY: i32 = i32::MIN;

/// Looking at an entity, a shopkeeper maybe, is told as a place no block can be at.
pub fn keeper(entity: u32) -> Pos {
    [entity as i32, ENTITY, 0]
}

/// The entity such a place stands for.
pub fn entity_of(pos: Pos) -> Option<u32> {
    (pos[1] == ENTITY).then_some(pos[0] as u32)
}

pub fn encode_look(pos: Option<Pos>) -> String {
    pos.map(|[x, y, z]| format!("{x} {y} {z}")).unwrap_or_default()
}

pub fn decode_look(text: &str) -> Option<Pos> {
    let mut numbers = text.split(' ').map(|n| n.parse::<i32>().ok());
    let pos = [numbers.next()??, numbers.next()??, numbers.next()??];
    numbers.next().is_none().then_some(pos)
}

/// A line for the block, one for each item, and one for the shop. No strip is the block's line alone.
pub fn encode(pos: Pos, strip: Option<&Strip>) -> String {
    let mut out = encode_look(Some(pos));
    let Some(strip) = strip else { return out };
    out += match (strip.no_output, strip.craftable) {
        (true, _) => "\nneeds",
        (_, true) => "\nmakes",
        _ => "\nshows",
    };
    for (shown, have) in &strip.ingredients {
        out += &format!("\n{} {} {}", if *have { "have" } else { "need" }, shown.count, shown.item);
    }
    for shown in &strip.results {
        out += &format!("\nout {} {}", shown.count, shown.item);
    }
    if let Some(shop) = strip.shop {
        out += &format!("\nshop {} {}", shop.stock, shop.purchases);
    }
    out
}

pub fn decode(text: &str) -> Option<(Pos, Option<Strip>)> {
    let mut lines = text.lines();
    let pos = decode_look(lines.next()?)?;
    let Some(kind) = lines.next() else { return Some((pos, None)) };
    let mut strip = Strip { craftable: kind == "makes", no_output: kind == "needs", ..Strip::default() };
    for line in lines {
        let mut words = line.splitn(3, ' ');
        let (what, number, rest) = (words.next()?, words.next()?, words.next()?);
        let shown = || Some(Shown { item: rest.to_owned(), count: number.parse().ok()? });
        match what {
            "have" => strip.ingredients.push((shown()?, true)),
            "need" => strip.ingredients.push((shown()?, false)),
            "out" => strip.results.push(shown()?),
            "shop" => strip.shop = Some(Shop { stock: number.parse().ok()?, purchases: rest.parse().ok()? }),
            _ => return None,
        }
    }
    Some((pos, Some(strip)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(item: &str, count: u32) -> Shown {
        Shown { item: item.to_owned(), count }
    }

    #[test]
    fn a_recipe_stands_in_the_middle_with_what_is_missing_in_gold() {
        let strip = Strip {
            ingredients: vec![(shown("a", 1), true), (shown("b", 1), false)],
            results: vec![shown("c", 4)],
            ..Strip::default()
        };
        let pieces = layout(&strip, [400, 300]);
        // 3 slots and the arrow's 30 are 93 wide.
        assert_eq!(pieces[0], Piece::Gui(HOTSLOT_ACTIVE, 153, 200));
        assert_eq!(pieces[1], Piece::Item("a".into(), 156, 203));
        assert_eq!(pieces[2], Piece::Gui(HOTSLOT, 174, 200));
        assert_eq!(pieces[4], Piece::Text { text: "1".into(), x: 194, y: 212, rgb: GOLD, to_right: true });
        assert_eq!(pieces[5], Piece::Gui(HOTSLOT_ARROW, 200, 204));
        assert_eq!(pieces[6], Piece::Gui(HOTSLOT, 225, 200));
        assert_eq!(pieces[8], Piece::Text { text: "4".into(), x: 245, y: 212, rgb: WHITE, to_right: true });
        assert_eq!(pieces.len(), 9);
    }

    #[test]
    fn an_entity_is_looked_at_as_a_place_of_its_own() {
        for id in [0, 77, u32::MAX] {
            let there = decode_look(&encode_look(Some(keeper(id)))).unwrap();
            assert_eq!(entity_of(there), Some(id));
        }
        assert_eq!(entity_of([5, -64, 0]), None);
    }

    #[test]
    fn a_craftable_result_glows_and_none_is_a_barrier() {
        let mut strip = Strip { results: vec![shown("c", 1)], craftable: true, ..Strip::default() };
        let pieces = layout(&strip, [400, 300]);
        assert!(pieces.contains(&Piece::Gui(HOTSLOT_SUPER_ACTIVE, 203, 199)), "{pieces:?}");
        strip.results.clear();
        assert!(layout(&strip, [400, 300]).iter().any(|p| matches!(p, Piece::Item(id, ..) if id == BARRIER)));
    }

    #[test]
    fn a_shop_shows_its_state() {
        let shop = |stock, purchases| Strip {
            ingredients: vec![(shown("gold", 2), true)],
            results: vec![shown("cake", 1)],
            shop: Some(Shop { stock, purchases }),
            ..Strip::default()
        };
        let has = |strip: &Strip, gui: Gui| layout(strip, [400, 300]).iter().any(|p| matches!(p, Piece::Gui(g, ..) if *g == gui));
        assert!(has(&shop(3, 1), HOTSLOT_ARROW) && !has(&shop(3, 1), HOTSLOT));
        // Everything there is, is on the list.
        assert!(has(&shop(3, 3), HOTSLOT) && has(&shop(3, 3), HOTSLOT_ARROW));
        assert!(has(&shop(0, 0), HOTSLOT_ARROW_BAD));
        let listed = layout(&shop(3, 2), [400, 300]);
        assert!(listed.iter().any(|p| matches!(p, Piece::Text { text, .. } if text == "x2")));
    }

    #[test]
    fn the_messages_come_back_as_they_were() {
        let strip = Strip {
            ingredients: vec![(shown("minecraft:stone", 3), false), (shown("", 0), true)],
            results: vec![shown("create:shaft", 8)],
            craftable: true,
            no_output: false,
            shop: Some(Shop { stock: i64::from(i32::MAX), purchases: 2 }),
        };
        assert_eq!(decode(&encode([1, -2, 3], Some(&strip))), Some(([1, -2, 3], Some(strip))));
        assert_eq!(decode(&encode([1, -2, 3], None)), Some(([1, -2, 3], None)));
        let needs = Strip { ingredients: vec![(shown("chain", 4), true)], no_output: true, ..Strip::default() };
        assert_eq!(decode(&encode([0; 3], Some(&needs))), Some(([0; 3], Some(needs.clone()))));
        assert_eq!(layout(&needs, [400, 300])[0], Piece::Gui(HOTSLOT_ACTIVE, 189, 200));
        assert_eq!(layout(&needs, [400, 300]).len(), 3);
        assert_eq!(decode_look(&encode_look(None)), None);
        assert_eq!(decode_look("1 2"), None);
        assert_eq!(decode_look("1 2 3 4"), None);
    }
}
