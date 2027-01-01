//! The suggestions under the text boxes that take an address or a station's name (`AddressEditBox`, `AddressEditBoxHelper`,
//! `ScheduleScreen`'s `DestinationSuggestions`): a window that has one keeps an [`AddressBox`], which asks the server what there is to
//! offer, draws the list and takes the keys and clicks meant for it. What fits and how the list behaves is
//! `create_kinetics::rules::address_box`; the rules' header lists what differs from Create.
//!
//! The server reads the clipboards in the player's inventory and those standing within 32 blocks, and the stations of the
//! dimension's track networks.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::Pos;
use create_kinetics::rules::address_box::{self as rules, Anchor, Ask, Offer, Part, Suggestions};
use create_kinetics::rules::gauge_screen::panel_of;
use create_kinetics::rules::trains::graph::{EdgePointType, PointData};
use create_kinetics::rules::trains::station_screen::TextField;

use crate::compat::{
    ClientTickPostEvent, Hooks, Host, HudBatch, NativeServerPlayer, NetFromClientEvent, NetFromServerEvent, PlayerTickEvent, Text, TextExt,
};

use super::{clipboard, factory_gauge, train_net};

const CLIPBOARD: &str = "create:clipboard";
/// The slots a clipboard is looked for in (`Inventory.INVENTORY_SIZE`).
const SLOTS: usize = 36;
/// Bytes of a question the server takes.
const LONGEST: usize = 200;
/// `ScrollInput.HEADER_RGB`.
const HEADER: u32 = 0x53_91E1;
const GRAY: u32 = 0xAA_AAAA;
const DARK_GRAY: u32 = 0x55_5555;

struct Boxes;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Boxes)
}

fn lock<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// --- the client ---------------------------------------------------------------------------------------------------------

static NEXT: AtomicU32 = AtomicU32::new(1);
static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The last answer, with the number of its question.
static ANSWER: Mutex<Option<(u32, Vec<Offer>)>> = Mutex::new(None);

/// The suggestions of one window's box.
pub(super) struct AddressBox {
    list: Suggestions,
    question: u32,
    /// Everything the server offered.
    pub offers: Vec<Offer>,
}

impl AddressBox {
    /// Asks for what there is to offer.
    pub fn new(ask: &Ask) -> AddressBox {
        let question = NEXT.fetch_add(1, Ordering::Relaxed);
        lock(&ASKED).push(format!("{question} {}", ask.encode()));
        AddressBox { list: Suggestions::default(), question, offers: Vec::new() }
    }

    /// The answer, once.
    pub fn answer(&mut self) -> bool {
        let Some((_, offers)) = lock(&ANSWER).take_if(|(question, _)| *question == self.question) else { return false };
        self.offers = offers;
        true
    }

    /// Offers `offers` under `field`, in a fresh list.
    pub fn offer(&mut self, offers: Vec<Offer>, field: &TextField) {
        self.list = Suggestions::default();
        self.list.offer(offers, field);
    }

    pub fn follow(&mut self, field: &TextField) {
        self.list.tick(field);
    }

    /// Once a tick, for a box that is offered all there is.
    pub fn tick(&mut self, field: &TextField) {
        if self.answer() {
            self.offer(self.offers.clone(), field);
        }
        self.list.tick(field);
    }

    pub fn key(&mut self, field: &mut TextField, key: &str) -> bool {
        self.list.key(field, key)
    }

    pub fn click(&mut self, field: &mut TextField, mouse: [f32; 2]) -> bool {
        self.list.click(field, mouse)
    }

    pub fn scroll(&mut self, mouse: [f32; 2], dy: f64) -> bool {
        self.list.scroll(mouse, dy)
    }

    /// Draws the list. Whether the pointer is on it, so nothing behind it shows its tooltip.
    pub fn draw(&mut self, host: &dyn Host, batch: &mut HudBatch, field: &TextField, anchor: Anchor, mouse: [f32; 2]) -> bool {
        for part in self.list.draw(field, anchor, mouse, &|text| host.text_width(text)) {
            match part {
                Part::Fill([x, y, w, h], argb) => host.fill(batch, [x as f32, y as f32, w as f32, h as f32], argb),
                Part::Text(text, x, y, argb) => host.text(batch, &text, [x as f32, y as f32], argb & 0xFF_FFFF, true),
            }
        }
        self.list.holds(mouse)
    }

    /// With nothing to offer, a Clipboard beside the box says how to keep addresses.
    pub fn draw_hint(&self, host: &dyn Host, batch: &mut HudBatch, anchor: Anchor, mouse: [f32; 2]) {
        if !self.list.is_empty() {
            return;
        }
        let (x, y) = rules::hint_at(anchor);
        host.item(batch, CLIPBOARD, [x as f32, y as f32], 16.0);
        let on = |at: f32, from: i32| at >= from as f32 && at < (from + 16) as f32;
        if !(on(mouse[0], x) && on(mouse[1], y)) {
            return;
        }
        let lang = super::goggles::lang(host);
        let line = |key: &str, rgb: u32| Text::literal(lang.tr(&format!("gui.address_box.{key}"), &[])).with_color(rgb);
        let lines = [
            line("clipboard_tip", HEADER),
            line("clipboard_tip_1", GRAY),
            line("clipboard_tip_2", GRAY),
            line("clipboard_tip_3", GRAY),
            line("clipboard_tip_4", DARK_GRAY),
        ];
        host.gui_tooltip(batch, &lines, mouse);
    }
}

// --- the server ---------------------------------------------------------------------------------------------------------

static INBOX: Mutex<Option<HashMap<u128, String>>> = Mutex::new(None);

fn squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// The clipboards standing around `at` (`advertiseClipboard`).
fn standing(host: &dyn Host, at: [f64; 3]) -> Vec<Pos> {
    let reach = rules::REACH as i32 + 1;
    let corner = |by: i32| at.map(|n| n.floor() as i32 + by);
    let near = |pos: &Pos| squared(pos.map(|n| f64::from(n) + 0.5), at) <= rules::REACH * rules::REACH;
    let Some(level) = host.level(host.dimension()) else { return Vec::new() };
    let all = level.block_entities(host.new_host(), corner(-reach), corner(reach + 1)).unwrap_or_default();
    all.into_iter().filter(|entity| entity.id == CLIPBOARD).map(|entity| entity.pos).filter(near).collect()
}

fn addresses(host: &dyn Host, player: &NativeServerPlayer, local: Option<&str>) -> Vec<Offer> {
    let carried = host.player_stacks(player.uuid).unwrap_or_default();
    let mut clipboards: Vec<_> =
        carried.iter().take(SLOTS).flatten().filter(|s| clipboard::is_clipboard_item(s)).map(clipboard::content_of_stack).collect();
    clipboards.extend(standing(host, player.position).into_iter().filter_map(|pos| clipboard::content_of_block(host, pos)));
    rules::addresses(local, &clipboards)
}

/// `getViableStations`' stations, each with its network and how far away it stands.
fn stations(host: &dyn Host, player: &NativeServerPlayer) -> Vec<Offer> {
    train_net::with_nets(host, |nets| {
        let mut offers = Vec::new();
        for (network, graph) in nets.graphs.values().enumerate() {
            for point in graph.points(EdgePointType::Station) {
                let PointData::Station(station) = &point.data else { continue };
                let Some([x, y, z]) = station.block_entity_pos else { continue };
                let stand = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
                let weight = squared(stand, player.position).sqrt() as i32;
                offers.push(Offer { network, weight, name: station.name.clone() });
            }
        }
        offers
    })
    .unwrap_or_default()
}

impl Hooks for Boxes {
    fn client_tick_post(&self, host: &mut dyn Host, _: &mut ClientTickPostEvent) {
        if !host.window() {
            return;
        }
        for question in std::mem::take(&mut *lock(&ASKED)) {
            let _ = host.net_send_to_server(rules::ASK_CHANNEL, question.as_bytes());
        }
    }

    fn net_from_server(&self, _: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != rules::OFFER_CHANNEL {
            return;
        }
        let Some((question, offers)) = std::str::from_utf8(event.data).ok().and_then(|text| text.split_once('\n')) else { return };
        if let Ok(question) = question.parse() {
            *lock(&ANSWER) = Some((question, rules::decode_offers(offers)));
        }
    }

    fn net_from_client(&self, _: &mut dyn Host, event: &mut NetFromClientEvent<'_>) {
        if event.channel != rules::ASK_CHANNEL || event.data.len() > LONGEST {
            return;
        }
        if let Ok(text) = std::str::from_utf8(event.data) {
            lock(&INBOX).get_or_insert_default().insert(event.player, text.to_owned());
        }
    }

    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let Some(player) = host.acting_player() else { return };
        let Some(text) = lock(&INBOX).as_mut().and_then(|inbox| inbox.remove(&player.uuid)) else { return };
        let Some((question, ask)) = text.split_once(' ') else { return };
        let (Ok(question), Some(ask)) = (question.parse::<u32>(), Ask::decode(ask)) else { return };
        let offers = match ask {
            Ask::Addresses => addresses(&*host, &player, None),
            Ask::Gauge(panel) => {
                // Only a gauge the player can reach says what stands behind it.
                let near = |pos: &Pos| squared(pos.map(|n| f64::from(n) + 0.5), player.position) <= rules::REACH * rules::REACH;
                let port = panel_of(&panel).map(|at| at.pos).filter(near).and_then(|pos| factory_gauge::port_address(&*host, pos));
                addresses(&*host, &player, port.as_deref())
            }
            Ask::Stations => stations(&*host, &player),
        };
        let answer = format!("{question}\n{}", rules::encode_offers(&offers));
        let _ = host.net_send_to_player(player.uuid, rules::OFFER_CHANNEL, answer.as_bytes());
    }
}
