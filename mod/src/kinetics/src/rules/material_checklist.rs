//! `MaterialChecklist` as it is written down: the pages of the book and of the clipboard a Schematicannon prints
//! (`createWrittenBook`, `createWrittenClipboard`). What is needed and what is there is counted by
//! [`super::schematic_printer::Checklist`].
//!
//! Known differences from Create, for the README:
//! - The list is sorted by the items' names as the server knows them: from their ids, since a server has no language here.
//! - A clipboard keeps plain text, so its entries are saved under those names and each player's screen shows them in the
//!   player's own language ([`localised`]).
//! - An item in the book has no tooltip under the pointer.

use super::clipboard::{Content, Entry};
use super::schematic_nbt::Nbt;
use super::schematic_printer::Checklist;

/// `MAX_ENTRIES_PER_PAGE` and `MAX_ENTRIES_PER_CLIPBOARD_PAGE`.
pub const PER_BOOK_PAGE: usize = 5;
pub const PER_CLIPBOARD_PAGE: usize = 7;

/// `CreateLang.translateDirect("materialChecklist")` and its disclaimer, and what they say in a game without the text.
pub const TITLE_KEY: &str = "create.materialChecklist";
pub const TITLE: &str = "Material Checklist";
pub const NOT_LOADED_KEY: &str = "create.materialChecklist.blocksNotLoaded";
pub const NOT_LOADED: &str = "Part of the target area is not loaded, so this list may be incomplete.";
/// The entry that says the list goes on.
pub const MORE: &str = ">>>";
/// `ChatFormatting.BLUE` in front of the book's title.
const BLUE_TITLE: &str = "\u{a7}9Material Checklist";
const AUTHOR: &str = "Schematicannon";

/// An item's English name as far as its id tells it.
pub fn server_name(item: &str) -> String {
    match item {
        "create:belt_connector" => "Mechanical Belt".to_owned(),
        item => super::filter::display_name(item),
    }
}

/// One line of the list: `amount` is what is still missing, or all that was needed once it is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub item: String,
    pub amount: u32,
    pub done: bool,
}

/// The list in its order: what is missing by name, then what is there by name.
pub fn rows(list: &Checklist, name: &dyn Fn(&str) -> String) -> Vec<Row> {
    let mut rows: Vec<(bool, String, Row)> = list
        .required
        .iter()
        .map(|(item, need)| {
            let missing = need.saturating_sub(list.gathered.get(item).copied().unwrap_or(0));
            let done = missing == 0;
            let row = Row { item: item.clone(), amount: if done { *need } else { missing }, done };
            (done, name(item).to_lowercase(), row)
        })
        .collect();
    rows.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    rows.into_iter().map(|(_, _, row)| row).collect()
}

/// A page and, when the list goes on, whether the row it goes on with is a finished one.
struct Page<'a> {
    rows: &'a [Row],
    more: Option<bool>,
}

/// The rows in pages of `size`; a list with nothing on it is one empty page.
fn pages(rows: &[Row], size: usize) -> Vec<Page<'_>> {
    if rows.is_empty() {
        return vec![Page { rows, more: None }];
    }
    let starts = (0..rows.len()).step_by(size);
    starts.map(|at| Page { rows: &rows[at..rows.len().min(at + size)], more: rows.get(at + size).map(|r| r.done) }).collect()
}

/// `entry`: the amount, and the same in stacks and what is over.
fn amounts(amount: u32) -> (String, String) {
    (format!("\n x{amount}"), format!(" | {}\u{25A4} +{}", amount / 64, amount % 64))
}

// --- the book -------------------------------------------------------------------------------------

fn part(text: &str, colour: &str) -> Nbt {
    let mut tag = Nbt::compound();
    tag.put("text", Nbt::string(text));
    tag.put("color", Nbt::string(colour));
    tag
}

fn translated(key: &str, fallback: &str) -> Nbt {
    let mut tag = Nbt::compound();
    tag.put("translate", Nbt::string(key));
    tag.put("fallback", Nbt::string(fallback));
    tag
}

fn raw(value: Nbt) -> Nbt {
    let mut tag = Nbt::compound();
    tag.put("raw", value);
    tag
}

/// `createWrittenBook`: the value of `minecraft:written_book_content`. `key` is an item's translation key.
pub fn book(list: &Checklist, name: &dyn Fn(&str) -> String, key: &dyn Fn(&str) -> String) -> Nbt {
    let mut written = Vec::new();
    if list.not_loaded {
        let mut page = part("\n", "red");
        page.put("extra", Nbt::List(vec![translated(NOT_LOADED_KEY, NOT_LOADED)]));
        written.push(raw(page));
    }
    for page in pages(&rows(list, name), PER_BOOK_PAGE) {
        let mut parts = Vec::new();
        for row in page.rows {
            let mut item = translated(&key(&row.item), &name(&row.item));
            item.put("color", Nbt::string(if row.done { "dark_green" } else { "blue" }));
            parts.push(item);
            if row.done {
                parts.push(part(" \u{2714}", "dark_green"));
            }
            let (count, stacks) = amounts(row.amount);
            parts.push(part(&count, "black"));
            parts.push(part(&format!("{stacks}\n"), "gray"));
        }
        if let Some(done) = page.more {
            parts.push(part(&format!("\n {MORE}"), if done { "dark_green" } else { "blue" }));
        }
        let mut text = Nbt::compound();
        text.put("text", Nbt::string(""));
        if !parts.is_empty() {
            text.put("extra", Nbt::List(parts));
        }
        written.push(raw(text));
    }
    let mut content = Nbt::compound();
    content.put("title", raw(Nbt::string(BLUE_TITLE)));
    content.put("author", Nbt::string(AUTHOR));
    content.put("pages", Nbt::List(written));
    content.put("resolved", Nbt::Byte(1));
    content
}

/// The name the book (blue) or the clipboard carries: `minecraft:custom_name`.
pub fn custom_name(book: bool) -> Nbt {
    let mut tag = translated(TITLE_KEY, TITLE);
    if book {
        tag.put("color", Nbt::string("blue"));
    }
    tag.put("italic", Nbt::Byte(0));
    tag
}

// --- the clipboard --------------------------------------------------------------------------------

fn note(checked: bool, text: &str) -> Entry {
    Entry { checked, text: text.to_owned(), icon: None }
}

/// `createWrittenClipboard`: what is missing with its icon and amount, then, ticked, what is there with an amount of 0
/// (a Stock Ticker orders the amounts).
pub fn clipboard(list: &Checklist, name: &dyn Fn(&str) -> String) -> Content {
    let mut written = Vec::new();
    for page in pages(&rows(list, name), PER_CLIPBOARD_PAGE) {
        let mut entries = Vec::new();
        if list.not_loaded && written.is_empty() {
            entries.push(note(false, NOT_LOADED));
        }
        for row in page.rows {
            let (count, stacks) = amounts(row.amount);
            entries.push(Entry {
                checked: row.done,
                text: format!("{}{count}{stacks}", name(&row.item)),
                icon: Some((row.item.clone(), if row.done { 0 } else { i32::try_from(row.amount).unwrap_or(i32::MAX) })),
            });
        }
        if let Some(done) = page.more {
            entries.push(note(done, MORE));
        }
        written.push(entries);
    }
    Content { pages: written, read_only: true, page: 0 }
}

/// A printed clipboard in the reader's language: `name` is an item's name, `text` what a translation key says (if anything).
pub fn localised(mut content: Content, name: &dyn Fn(&str) -> String, text: &dyn Fn(&str) -> Option<String>) -> Content {
    if !content.read_only {
        return content;
    }
    for entry in content.pages.iter_mut().flatten() {
        match &entry.icon {
            Some((item, _)) => {
                if let Some((_, rest)) = entry.text.split_once('\n') {
                    entry.text = format!("{}\n{rest}", name(item));
                }
            }
            None if entry.text == NOT_LOADED => {
                if let Some(said) = text(NOT_LOADED_KEY) {
                    entry.text = said;
                }
            }
            None => {}
        }
    }
    content
}

/// What a Stock Ticker is asked for from a clipboard (`isSchematicListMode`, `requestSchematicList`): the entries' items and
/// amounts, or nothing for a clipboard with no items on it. An item listed twice counts once with both amounts.
pub fn wanted(content: &Content) -> Option<Vec<(String, u32)>> {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut any = false;
    for (item, amount) in content.pages.iter().flatten().filter_map(|e| e.icon.as_ref()) {
        any = true;
        let Some(amount) = u32::try_from(*amount).ok().filter(|n| *n > 0) else { continue };
        match out.iter_mut().find(|(known, _)| known == item) {
            Some((_, count)) => *count = count.saturating_add(amount),
            None => out.push((item.clone(), amount)),
        }
    }
    any.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(id: &str) -> String {
        match id.split_once(':').map_or(id, |(_, path)| path) {
            "a" => "Zinc".to_owned(),
            path => path.to_uppercase(),
        }
    }

    fn list(items: &[(&str, u32, u32)]) -> Checklist {
        let mut list = Checklist::default();
        for (item, need, have) in items {
            list.require(item, *need);
            list.collect(item, *have);
        }
        list
    }

    fn many(n: u32, have: u32) -> Checklist {
        let mut list = Checklist::default();
        for i in 0..n {
            list.require(&format!("m:i{i:02}"), 10);
            list.collect(&format!("m:i{i:02}"), have);
        }
        list
    }

    #[test]
    fn missing_items_come_first_each_part_by_name() {
        let list = list(&[("m:a", 5, 2), ("m:c", 4, 4), ("m:b", 70, 0), ("m:d", 3, 9)]);
        let rows = rows(&list, &name);
        let seen: Vec<_> = rows.iter().map(|r| (r.item.as_str(), r.amount, r.done)).collect();
        // `a` is called Zinc; what is there shows all that was needed.
        assert_eq!(seen, [("m:b", 70, false), ("m:a", 3, false), ("m:c", 4, true), ("m:d", 3, true)]);
    }

    #[test]
    fn a_book_page_holds_five_and_says_when_it_goes_on() {
        let content = book(&many(6, 0), &name, &|id| format!("k.{id}"));
        let written = content.get("pages").and_then(Nbt::as_list).unwrap();
        assert_eq!(written.len(), 2);
        let parts = |i: usize| written[i].get("raw").and_then(|p| p.get("extra")).and_then(Nbt::as_list).unwrap().to_vec();
        let first = parts(0);
        // Name, amount and stacks of five rows, and the arrow.
        assert_eq!(first.len(), 16);
        assert_eq!(first[0].get("translate").and_then(Nbt::as_str), Some("k.m:i00"));
        assert_eq!(first[0].get("fallback").and_then(Nbt::as_str), Some("I00"));
        assert_eq!(first[1].get("text").and_then(Nbt::as_str), Some("\n x10"));
        assert_eq!(first[2].get("text").and_then(Nbt::as_str), Some(" | 0\u{25A4} +10\n"));
        assert_eq!(first[15].get("text").and_then(Nbt::as_str), Some("\n >>>"));
        assert_eq!(first[15].get("color").and_then(Nbt::as_str), Some("blue"));
        assert_eq!(parts(1).len(), 3);
        // Exactly five fill one page with nothing after it.
        let five = book(&many(5, 0), &name, &|id| id.to_owned());
        assert_eq!(five.get("pages").and_then(Nbt::as_list).map(<[Nbt]>::len), Some(1));
    }

    #[test]
    fn a_book_ticks_what_is_there_and_warns_of_unloaded_ground() {
        let mut list = list(&[("m:x", 130, 130)]);
        list.not_loaded = true;
        let content = book(&list, &name, &|id| id.to_owned());
        let written = content.get("pages").and_then(Nbt::as_list).unwrap();
        assert_eq!(written.len(), 2);
        assert_eq!(written[0].get("raw").and_then(|p| p.get("color")).and_then(Nbt::as_str), Some("red"));
        let parts = written[1].get("raw").and_then(|p| p.get("extra")).and_then(Nbt::as_list).unwrap();
        assert_eq!(parts[0].get("color").and_then(Nbt::as_str), Some("dark_green"));
        assert_eq!(parts[1].get("text").and_then(Nbt::as_str), Some(" \u{2714}"));
        assert_eq!(parts[3].get("text").and_then(Nbt::as_str), Some(" | 2\u{25A4} +2\n"));
    }

    #[test]
    fn a_clipboard_page_holds_seven_with_icons() {
        let written = clipboard(&many(8, 0), &name);
        assert!(written.read_only);
        assert_eq!(written.pages.iter().map(Vec::len).collect::<Vec<_>>(), [8, 1]);
        assert_eq!(written.pages[0][0], Entry { checked: false, text: "I00\n x10 | 0\u{25A4} +10".into(), icon: Some(("m:i00".into(), 10)) });
        assert_eq!(written.pages[0][7], note(false, MORE));
        // What is there is ticked and asks for nothing.
        let done = clipboard(&many(1, 64), &name);
        assert!(done.pages[0][0].checked);
        assert_eq!(done.pages[0][0].icon, Some(("m:i00".into(), 0)));
        // Nothing to list is one empty page.
        assert_eq!(clipboard(&Checklist::default(), &name).pages, [Vec::new()]);
    }

    #[test]
    fn a_reader_sees_their_own_language() {
        let mut list = many(1, 0);
        list.not_loaded = true;
        let written = clipboard(&list, &name);
        let shown = localised(written.clone(), &|id| format!("<{id}>"), &|key| Some(key.to_owned()));
        assert_eq!(shown.pages[0][0].text, NOT_LOADED_KEY);
        assert_eq!(shown.pages[0][1].text, "<m:i00>\n x10 | 0\u{25A4} +10");
        // Without the text the warning stays, and a player's own clipboard is left alone.
        assert_eq!(localised(written.clone(), &name, &|_| None), written);
        let own = Content { read_only: false, ..written };
        assert_eq!(localised(own.clone(), &|_| String::new(), &|_| Some(String::new())), own);
    }

    #[test]
    fn a_stock_ticker_is_asked_for_what_is_missing() {
        let written = clipboard(&list(&[("m:b", 70, 6), ("m:c", 4, 4)]), &name);
        assert_eq!(wanted(&written), Some(vec![("m:b".to_owned(), 64)]));
        // All there: still a list, with nothing to ask for.
        assert_eq!(wanted(&clipboard(&many(2, 10), &name)), Some(vec![]));
        assert_eq!(wanted(&Content { pages: vec![vec![note(false, "eggs")]], ..Content::default() }), None);
        let twice = Content { pages: vec![vec![written.pages[0][0].clone()], vec![written.pages[0][0].clone()]], ..Content::default() };
        assert_eq!(wanted(&twice), Some(vec![("m:b".to_owned(), 128)]));
    }
}
