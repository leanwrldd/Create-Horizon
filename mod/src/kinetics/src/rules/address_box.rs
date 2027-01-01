//! The list of suggestions under a text box that takes an address or a station's name (`DestinationSuggestions` over vanilla's
//! `CommandSuggestions.SuggestionsList`, `AddressEditBox`, `AddressEditBoxHelper`, `ScheduleScreen.getViableStations`).
//!
//! The box itself is the window's own `TextField`; this holds what is offered, which offers fit what was typed, and the list that
//! shows them: seven lines, the wheel and the arrow keys go through it, Tab or a click takes the picked one, Escape puts it away.
//!
//! Known differences from Create, for the README:
//! - The offers come from the server (`machines/address_box.rs`), which knows the clipboards and the tracks, a moment after the window
//!   opens. A Schedule is offered the stations of the dimension the player is in, not of all of them.

use std::collections::BTreeSet;

use super::clipboard::Content;
use super::clipboard_screen::is_address;
use super::package::Glob;
use super::trains::station_screen::TextField;

pub const ASK_CHANNEL: &str = "create:address_ask";
pub const OFFER_CHANNEL: &str = "create:address_offer";
/// `suggestionLineLimit`.
const LINES: usize = 7;
const LINE: i32 = 12;
const FILL: u32 = 0xEE_303030;
const INK: u32 = 0xFF_AAAAAA;
const PICKED: u32 = 0xFF_FFFF00;
/// `EditBox`'s suggestion, after the text.
const GHOST: u32 = 0xFF_808080;
/// How far a clipboard is read from (`advertiseClipboard`).
pub const REACH: f64 = 32.0;
/// More than this is not sent.
const MOST: usize = 1000;

// --- what is offered -------------------------------------------------------------------------------------------------

/// What a window wants offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The addresses on the clipboards carried and nearby.
    Addresses,
    /// Those, and first the address of the Frogport on the Packager of the gauge at this panel (`gauge_screen::panel_text`).
    Gauge(String),
    Stations,
}

impl Ask {
    pub fn encode(&self) -> String {
        match self {
            Ask::Addresses => "addresses".to_owned(),
            Ask::Gauge(panel) => format!("gauge {panel}"),
            Ask::Stations => "stations".to_owned(),
        }
    }

    pub fn decode(text: &str) -> Option<Ask> {
        match text {
            "addresses" => Some(Ask::Addresses),
            "stations" => Some(Ask::Stations),
            _ => text.strip_prefix("gauge ").map(|panel| Ask::Gauge(panel.to_owned())),
        }
    }
}

/// One offer: the lowest `weight` comes first. `network` is the track network of a station.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub network: usize,
    pub weight: i32,
    pub name: String,
}

pub fn encode_offers(offers: &[Offer]) -> String {
    let clean = |name: &str| name.chars().filter(|c| !c.is_control()).collect::<String>();
    offers.iter().take(MOST).map(|o| format!("{}\t{}\t{}\n", o.network, o.weight, clean(&o.name))).collect()
}

pub fn decode_offers(text: &str) -> Vec<Offer> {
    let offer = |line: &str| {
        let mut parts = line.splitn(3, '\t');
        Some(Offer { network: parts.next()?.parse().ok()?, weight: parts.next()?.parse().ok()?, name: parts.next()?.to_owned() })
    };
    text.lines().filter_map(offer).collect()
}

/// `AddressEditBoxHelper.createSuggestions`: `local` first, then every address on the clipboards that isn't ticked off.
pub fn addresses<'a>(local: Option<&str>, clipboards: impl IntoIterator<Item = &'a Content>) -> Vec<Offer> {
    let mut seen = BTreeSet::new();
    let mut offers = Vec::new();
    if let Some(local) = local {
        seen.insert(local.to_owned());
        offers.push(Offer { network: 0, weight: -1, name: local.to_owned() });
    }
    for entry in clipboards.into_iter().flat_map(|content| content.pages.iter().flatten()) {
        if entry.checked || !is_address(&entry.text) {
            continue;
        }
        let name = entry.text[1..].trim();
        if seen.insert(name.to_owned()) {
            offers.push(Offer { network: 0, weight: 0, name: name.to_owned() });
        }
    }
    offers
}

/// `getViableStations`: the stations of the networks where a train finds every other stop of the schedule (`filters`), or of all
/// networks when there is none; each name once.
pub fn viable(stations: &[Offer], filters: &[&str]) -> Vec<Offer> {
    let globs: Vec<Glob> = filters.iter().filter(|f| !f.trim().is_empty()).map(|f| Glob::new(f)).collect();
    let mut networks: BTreeSet<usize> = stations.iter().map(|s| s.network).collect();
    let all = networks.clone();
    networks.retain(|n| globs.iter().all(|glob| stations.iter().any(|s| s.network == *n && glob.matches(&s.name))));
    let networks = if networks.is_empty() { all } else { networks };
    let mut seen = BTreeSet::new();
    stations.iter().filter(|s| networks.contains(&s.network) && seen.insert(s.name.as_str())).cloned().collect()
}

// --- the list ----------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct List {
    picks: Vec<String>,
    offset: usize,
    at: usize,
    /// `lastMouse`: the pointer picks a line only when it moved.
    mouse: [i32; 2],
}

impl List {
    fn shown(&self) -> usize {
        self.picks.len().min(LINES)
    }

    fn last_offset(&self) -> usize {
        self.picks.len() - self.shown()
    }

    /// `cycle`.
    fn step(&mut self, by: i32) {
        self.at = (self.at as i32 + by).rem_euclid(self.picks.len() as i32) as usize;
        if self.at < self.offset {
            self.offset = self.at.min(self.last_offset());
        } else if self.at > self.offset + LINES - 1 {
            self.offset = (self.at + 1 - LINES).min(self.last_offset());
        }
    }
}

/// Where the box is: its text starts at `x`, `y` and has `width`; the list starts at `list_y` and goes down, or `up` from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub list_y: i32,
    pub up: bool,
}

impl Anchor {
    /// The list right under a box.
    pub fn below(x: i32, y: i32, width: i32, height: i32) -> Anchor {
        Anchor { x, y, width, list_y: y + height, up: false }
    }

    /// The list on top of a box.
    pub fn above(x: i32, y: i32, width: i32) -> Anchor {
        Anchor { x, y, width, list_y: y, up: true }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// x, y, width, height.
    Fill([i32; 4], u32),
    /// With a shadow.
    Text(String, i32, i32, u32),
}

#[derive(Clone, Debug, Default)]
pub struct Suggestions {
    offers: Vec<Offer>,
    /// `previous`: the text the offers were last sorted out for.
    previous: Option<String>,
    /// `currentSuggestions`.
    fitting: Vec<String>,
    active: bool,
    list: Option<List>,
    /// The value the box had last time: a change is what `EditBox`'s responder hears.
    value: String,
    /// Where the list was drawn.
    area: [i32; 4],
}

impl Suggestions {
    /// The offers, in place of those before. They are sorted out anew for a box being typed in.
    pub fn offer(&mut self, mut offers: Vec<Offer>, field: &TextField) {
        offers.sort_by_key(|o| o.weight);
        self.offers = offers;
        self.previous = None;
        self.update(field);
    }

    /// `isEmpty`: nothing is offered at all, whatever is typed.
    pub fn is_empty(&self) -> bool {
        self.offers.is_empty()
    }

    pub fn is_open(&self) -> bool {
        self.list.is_some()
    }

    /// `updateCommandInfo`: the offers that start with what stands before the cursor, without a selected text.
    fn update(&mut self, field: &TextField) {
        let typed: String = if field.is_selected() { String::new() } else { field.value().chars().take(field.cursor()).collect() };
        if self.previous.as_ref() == Some(&typed) {
            return;
        }
        if !self.active {
            self.list = None;
            return;
        }
        let start = typed.to_lowercase();
        let fits = |name: &&String| **name != typed && name.to_lowercase().starts_with(&start);
        self.fitting = self.offers.iter().map(|o| &o.name).filter(fits).cloned().collect();
        self.previous = Some(typed);
        self.show();
    }

    /// `showSuggestions`.
    fn show(&mut self) {
        self.list = (!self.fitting.is_empty()).then(|| List { picks: self.fitting.clone(), offset: 0, at: 0, mouse: [0, 0] });
    }

    /// The box's responder: its value changed.
    fn hear(&mut self, field: &TextField) {
        let value = field.value();
        if value != self.value {
            self.value = value;
            self.update(field);
        }
    }

    /// `AddressEditBox.tick` and `DestinationSuggestions.tick`.
    pub fn tick(&mut self, field: &TextField) {
        self.hear(field);
        if !field.focused {
            self.list = None;
        } else if self.list.is_none() {
            self.update(field);
        }
        if self.active != field.focused {
            self.active = field.focused;
            self.update(field);
        }
    }

    /// `useSuggestion`.
    fn take(&mut self, field: &mut TextField) {
        if let Some(pick) = self.list.as_ref().and_then(|list| list.picks.get(list.at)) {
            field.set(pick);
            self.hear(field);
        }
    }

    /// `keyPressed`, before the box hears of the key; whether the key was the list's.
    pub fn key(&mut self, field: &mut TextField, key: &str) -> bool {
        if !field.focused {
            return false;
        }
        self.hear(field);
        let Some(list) = &mut self.list else {
            let tab = key == "key.keyboard.tab";
            if tab {
                self.show();
            }
            return tab;
        };
        match key {
            "key.keyboard.up" => list.step(-1),
            "key.keyboard.down" => list.step(1),
            "key.keyboard.tab" => self.take(field),
            "key.keyboard.escape" => self.list = None,
            _ => return false,
        }
        true
    }

    /// Whether the pointer is on the list (`Rect2i.contains`, which has its far edges too).
    pub fn holds(&self, mouse: [f32; 2]) -> bool {
        let [x, y, w, h] = self.area;
        let (mx, my) = (mouse[0] as i32, mouse[1] as i32);
        self.list.is_some() && mx >= x && mx <= x + w && my >= y && my <= y + h
    }

    /// `mouseClicked`: a click on the list takes the line under it. Whether it was on the list.
    pub fn click(&mut self, field: &mut TextField, mouse: [f32; 2]) -> bool {
        if !self.holds(mouse) {
            return false;
        }
        let line = (mouse[1] as i32 - self.area[1]) / LINE;
        if let Some(list) = &mut self.list {
            let at = line as usize + list.offset;
            if at < list.picks.len() {
                list.at = at;
                self.take(field);
            }
        }
        true
    }

    /// `mouseScrolled`.
    pub fn scroll(&mut self, mouse: [f32; 2], dy: f64) -> bool {
        if !self.holds(mouse) {
            return false;
        }
        if let Some(list) = &mut self.list {
            list.offset = (list.offset as f64 - dy.clamp(-1.0, 1.0)).clamp(0.0, list.last_offset() as f64) as usize;
        }
        true
    }

    /// The rest of the picked offer after what is typed, and the list (`SuggestionsList.render`).
    pub fn draw(&mut self, field: &TextField, anchor: Anchor, mouse: [f32; 2], measure: &dyn Fn(&str) -> f32) -> Vec<Part> {
        self.hear(field);
        let mut parts = Vec::new();
        let Some(list) = &mut self.list else { return parts };
        let value = field.value();
        let length = value.chars().count();
        if let Some(rest) = list.picks[list.at].strip_prefix(value.as_str())
            && field.cursor() == length
            && length < field.max_len
        {
            let x = anchor.x + (measure(&value).ceil() as i32).min(anchor.width);
            parts.push(Part::Text(rest.to_owned(), x, anchor.y, GHOST));
        }

        let wide = list.picks.iter().map(|pick| measure(pick).ceil() as i32).max().unwrap_or(0);
        let lines = list.shown();
        let height = lines as i32 * LINE;
        let x = anchor.x.min(anchor.x + anchor.width - wide).max(0) - 1;
        let y = if anchor.up { anchor.list_y - 3 - height } else { anchor.list_y };
        let w = wide + 1;
        self.area = [x, y, w, height];

        let (before, after) = (list.offset > 0, list.offset + lines < list.picks.len());
        if before || after {
            for (more, y) in [(before, y - 1), (after, y + height)] {
                parts.push(Part::Fill([x, y, w, 1], FILL));
                if more {
                    parts.extend((0..w).step_by(2).map(|k| Part::Fill([x + k, y, 1, 1], 0xFF_FFFFFF)));
                }
            }
        }
        let pointer = [mouse[0] as i32, mouse[1] as i32];
        let moved = std::mem::replace(&mut list.mouse, pointer) != pointer;
        for line in 0..lines {
            let top = y + LINE * line as i32;
            parts.push(Part::Fill([x, top, w, LINE], FILL));
            if moved && pointer[0] > x && pointer[0] < x + w && pointer[1] > top && pointer[1] < top + LINE {
                list.at = line + list.offset;
            }
        }
        for line in 0..lines {
            let at = line + list.offset;
            let ink = if at == list.at { PICKED } else { INK };
            parts.push(Part::Text(list.picks[at].clone(), x + 1, y + 2 + LINE * line as i32, ink));
        }
        parts
    }
}

/// The Clipboard beside a box that has nothing to offer: its picture's corner (`AddressEditBox.renderWidget`).
pub fn hint_at(anchor: Anchor) -> (i32, i32) {
    (anchor.x + anchor.width + 4, anchor.y - 4)
}

#[cfg(test)]
mod tests {
    use super::super::clipboard::Entry;
    use super::*;

    const AT: Anchor = Anchor { x: 100, y: 50, width: 90, list_y: 60, up: false };

    fn measure(text: &str) -> f32 {
        text.chars().count() as f32 * 6.0
    }

    fn named(names: &[&str]) -> Vec<Offer> {
        names.iter().map(|name| Offer { network: 0, weight: 0, name: (*name).to_owned() }).collect()
    }

    /// A box with the cursor in it, as a click leaves it, and its offers.
    fn open(value: &str, names: &[&str]) -> (Suggestions, TextField) {
        let (mut s, mut field) = (Suggestions::default(), TextField::new(25));
        field.set(value);
        s.tick(&field);
        s.offer(named(names), &field);
        assert!(!s.is_open(), "only a box being typed in has a list");
        field.focus(true);
        field.select_all();
        s.tick(&field);
        (s, field)
    }

    fn lines(s: &mut Suggestions, field: &TextField) -> Vec<(String, bool)> {
        let parts = s.draw(field, AT, [0.0, 0.0], &measure);
        parts
            .into_iter()
            .filter_map(|p| match p {
                Part::Text(text, _, _, ink) if ink != GHOST => Some((text, ink == PICKED)),
                _ => None,
            })
            .collect()
    }

    fn names(s: &mut Suggestions, field: &TextField) -> Vec<String> {
        lines(s, field).into_iter().map(|(name, _)| name).collect()
    }

    #[test]
    fn a_question_and_its_answer_survive_the_wire() {
        for ask in [Ask::Addresses, Ask::Gauge("1 2 3 0".into()), Ask::Stations] {
            assert_eq!(Ask::decode(&ask.encode()), Some(ask));
        }
        assert_eq!(Ask::decode("nonsense"), None);
        let offers = vec![Offer { network: 2, weight: -1, name: "A b, c".into() }, Offer { network: 0, weight: 40, name: "D".into() }];
        assert_eq!(decode_offers(&encode_offers(&offers)), offers);
        let odd = [Offer { network: 0, weight: 0, name: "a\nb\tc".into() }];
        assert_eq!(decode_offers(&encode_offers(&odd))[0].name, "abc");
    }

    #[test]
    fn a_clipboard_offers_its_open_addresses_once() {
        let entry = |text: &str, checked| Entry { text: text.into(), checked, icon: None };
        let first = Content {
            pages: vec![vec![entry("# storage", false), entry("#done", true), entry("buy iron", false)], vec![entry("#", false), entry("#  ", false)]],
            ..Content::default()
        };
        let second = Content { pages: vec![vec![entry("#storage", false), entry("#factory ", false)]], ..Content::default() };
        let got: Vec<(i32, String)> = addresses(Some("port"), [&first, &second]).into_iter().map(|o| (o.weight, o.name)).collect();
        assert_eq!(got, [(-1, "port".to_owned()), (0, "storage".to_owned()), (0, "factory".to_owned())]);
    }

    #[test]
    fn only_networks_with_every_other_stop_offer_their_stations() {
        let at = |network, name: &str| Offer { network, weight: 0, name: name.into() };
        let all = [at(0, "North"), at(0, "South"), at(1, "North"), at(1, "Mine 1"), at(1, "Mine 1")];
        let names = |filters: &[&str]| viable(&all, filters).into_iter().map(|o| o.name).collect::<Vec<_>>();
        assert_eq!(names(&["Mine *"]), ["North", "Mine 1"]);
        assert_eq!(names(&["", "  "]), ["North", "South", "Mine 1"]);
        assert_eq!(names(&["Nowhere"]), ["North", "South", "Mine 1"], "no network has them all: any will do");
    }

    #[test]
    fn a_click_into_the_box_shows_all_and_typing_narrows_them() {
        let (mut s, mut field) = open("", &["Storage", "Factory", "store 2"]);
        assert_eq!(names(&mut s, &field), ["Storage", "Factory", "store 2"]);
        for c in "sto".chars() {
            field.insert(c);
        }
        assert_eq!(lines(&mut s, &field), [("Storage".to_owned(), true), ("store 2".to_owned(), false)]);
        for c in "x".chars() {
            field.insert(c);
        }
        assert!(names(&mut s, &field).is_empty());
        field.backspace();
        assert_eq!(names(&mut s, &field).len(), 2);
    }

    #[test]
    fn the_nearest_comes_first() {
        let (mut s, field) = open("", &[]);
        assert!(s.is_empty() && !s.is_open());
        let at = |weight, name: &str| Offer { network: 0, weight, name: name.into() };
        s.offer(vec![at(40, "Far"), at(3, "Near"), at(3, "Near too")], &field);
        assert_eq!(names(&mut s, &field), ["Near", "Near too", "Far"]);
    }

    #[test]
    fn tab_takes_the_picked_line_and_the_arrows_pick() {
        let (mut s, mut field) = open("", &["a", "b", "c"]);
        assert!(s.key(&mut field, "key.keyboard.down") && s.key(&mut field, "key.keyboard.down"));
        assert!(s.key(&mut field, "key.keyboard.down"), "round to the first");
        assert!(s.key(&mut field, "key.keyboard.up"));
        assert!(s.key(&mut field, "key.keyboard.tab"));
        assert_eq!(field.value(), "c");
        assert!(!s.is_open() && field.focused);
        assert!(!s.key(&mut field, "key.keyboard.down"), "the box's own again");
        field.focus(false);
        assert!(!s.key(&mut field, "key.keyboard.tab"));
    }

    #[test]
    fn escape_puts_the_list_away_and_tab_brings_it_back() {
        let (mut s, mut field) = open("", &["a", "b"]);
        assert!(s.key(&mut field, "key.keyboard.escape"));
        s.tick(&field);
        assert!(!s.is_open());
        assert!(!s.key(&mut field, "key.keyboard.escape"), "the next one closes the window");
        assert!(s.key(&mut field, "key.keyboard.tab"));
        assert!(s.is_open());
        field.focus(false);
        s.tick(&field);
        assert!(!s.is_open());
    }

    #[test]
    fn seven_lines_show_and_the_wheel_moves_them() {
        let all: Vec<String> = (0..10).map(|n| format!("n{n}")).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let (mut s, mut field) = open("", &all);
        assert_eq!(names(&mut s, &field), all[..7]);
        assert!(!s.scroll([10.0, 10.0], -1.0), "not on the list");
        for _ in 0..5 {
            assert!(s.scroll([105.0, 65.0], -1.0));
        }
        assert_eq!(names(&mut s, &field), all[3..]);
        assert!(s.click(&mut field, [105.0, 60.0 + 12.0 * 2.0 + 1.0]));
        assert_eq!(field.value(), "n5");
        assert!(!s.click(&mut field, [105.0, 65.0]), "the list is gone");
    }

    #[test]
    fn the_arrows_pull_the_lines_along() {
        let all: Vec<String> = (0..10).map(|n| format!("n{n}")).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let (mut s, mut field) = open("", &all);
        s.key(&mut field, "key.keyboard.up");
        assert_eq!(lines(&mut s, &field).last(), Some(&("n9".to_owned(), true)));
        for _ in 0..7 {
            s.key(&mut field, "key.keyboard.up");
        }
        assert_eq!(lines(&mut s, &field)[0], ("n2".to_owned(), true));
    }

    #[test]
    fn a_pointer_that_moves_picks_the_line_under_it() {
        let (mut s, field) = open("", &["a", "b", "c"]);
        s.draw(&field, AT, [102.0, 60.0 + 12.0 + 5.0], &measure);
        assert_eq!(lines(&mut s, &field)[1], ("b".to_owned(), true));
    }

    #[test]
    fn the_rest_of_the_picked_offer_stands_after_the_text() {
        let (mut s, mut field) = open("", &["Storage"]);
        for c in "Sto".chars() {
            field.insert(c);
        }
        let parts = s.draw(&field, AT, [0.0, 0.0], &measure);
        assert_eq!(parts[0], Part::Text("rage".into(), 118, 50, GHOST));
        field.home();
        assert!(!s.draw(&field, AT, [0.0, 0.0], &measure).iter().any(|p| matches!(p, Part::Text(_, _, _, GHOST))));
    }

    #[test]
    fn the_list_lies_under_the_box_or_on_top_of_it() {
        let (mut s, field) = open("", &["abc", "abcde"]);
        s.draw(&field, AT, [0.0, 0.0], &measure);
        assert_eq!(s.area, [99, 60, 31, 24]);
        s.draw(&field, Anchor::above(100, 200, 90), [0.0, 0.0], &measure);
        assert_eq!(s.area, [99, 200 - 3 - 24, 31, 24]);
        // Wider than the box: moved to the left.
        s.draw(&field, Anchor::below(100, 50, 20, 10), [0.0, 0.0], &measure);
        assert_eq!(s.area, [89, 60, 31, 24]);
    }
}
