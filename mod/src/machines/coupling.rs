//! Minecart Coupling (`MinecartCouplingItem`, `CouplingHandler`, `CouplingPhysics`,
//! `CouplingRenderer`): click one minecart and then another with the item to chain them; they keep
//! their distance and pull each other along. The Wrench on a coupled cart removes its couplings
//! and gives the items back. The rules are `create_kinetics::rules::coupling`; its header lists the
//! known differences from Create (the couplings are a list saved with the level, only the soft
//! velocity step runs). A cart is known by its uuid: its entity id is looked up again after a restart or when
//! its chunk loads (`entity_by_uuid`), and a coupling goes only when one of its carts is destroyed.
//!
//! Horizon lets a server mod set a minecart's velocity (`Host::entity_set_velocity`: carts are in
//! the entities it simulates), which is all the pull needs; the game's own rail movement keeps the cart
//! on its track.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::AttachmentQueries;

use create_kinetics::rules::coupling::{self as rules, Link};
use create_kinetics::rules::coupling_draw as ends;
use crate::compat::{
    Adapter, AttachmentCodec, AttachmentType, BlockEntityDraw, Compound, EquipmentSlot, Flow, Holder, Hooks, Host,
    InteractEntityEvent, LevelTickPostEvent, ParticleOptions, ParticleType, PlayerTickEvent, StandaloneModelsEvent, Tag, Text,
};

use crate::util;

pub const ID: &str = "create:minecart_coupling";

/// `AllPartialModels.COUPLING_ATTACHMENT`, `COUPLING_RING` and `COUPLING_CONNECTOR`.
const ATTACHMENT: &str = "create:entity/minecart_coupling/attachment";
const RING: &str = "create:entity/minecart_coupling/ring";
const CONNECTOR: &str = "create:entity/minecart_coupling/connector";

/// The level's couplings, saved with it and sent to the clients that draw them.
static COUPLINGS: AttachmentType<Compound> = AttachmentType {
    namespace: "create",
    name: "couplings",
    default: Compound::new,
    codec: Some(AttachmentCodec {
        encode: |data| Ok(data.clone()),
        decode: |data| Ok(data.clone()),
    }),
    copy_on_death: false,
    sync: true,
};

const LINKS: &str = "Links";

/// A coupling as saved: the cart ids and, to know them again, their uuids.
#[derive(Clone, Debug, PartialEq)]
struct Saved {
    link: Link,
    uuids: [String; 2],
    /// `hasContraptionCoupling`: made by a structure that spans the two carts, so it isn't drawn and gives no item.
    structure: bool,
}

/// The first cart each player clicked.
static FIRST: LazyLock<Mutex<HashMap<u128, u32>>> = LazyLock::new(Default::default);
/// Where each coupled cart was last seen on the server, for the item a destroyed one's coupling drops.
static LAST: LazyLock<Mutex<HashMap<u32, [f64; 3]>>> = LazyLock::new(Default::default);

/// What a client knows of the level's couplings.
#[derive(Default)]
struct Seen {
    data: Compound,
    /// The couplings to draw (`renderAll` leaves out a structure's own).
    links: Vec<Link>,
    /// Their carts' positions of the last tick and this one.
    carts: HashMap<u32, [[f64; 3]; 2]>,
}

static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Default::default);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct Coupling;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Coupling)
}

fn int(tag: &Tag, key: &str) -> Option<i32> {
    match tag.get(key) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    }
}

fn text(tag: &Tag, key: &str) -> String {
    match tag.get(key) {
        Some(Tag::String(v)) => v.to_string_lossy(),
        _ => String::new(),
    }
}

fn read(nbt: &Compound) -> Vec<Saved> {
    let Some(Tag::List(list)) = util::get(nbt, LINKS) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|entry| {
            Some(Saved {
                link: Link {
                    a: int(entry, "A")? as u32,
                    b: int(entry, "B")? as u32,
                    length: int(entry, "Length")?,
                },
                uuids: [text(entry, "UA"), text(entry, "UB")],
                structure: matches!(entry.get("Structure"), Some(Tag::Byte(1))),
            })
        })
        .collect()
}

fn write(saved: &[Saved]) -> Compound {
    let list = saved
        .iter()
        .map(|s| {
            let mut entry = Compound::new();
            entry.insert("A".into(), Tag::Int(s.link.a as i32));
            entry.insert("B".into(), Tag::Int(s.link.b as i32));
            entry.insert("Length".into(), Tag::Int(s.link.length));
            entry.insert("UA".into(), Tag::String(s.uuids[0].as_str().into()));
            entry.insert("UB".into(), Tag::String(s.uuids[1].as_str().into()));
            entry.insert("Structure".into(), Tag::Byte(i8::from(s.structure) as _));
            Tag::Compound(entry)
        })
        .collect();
    let mut nbt = Compound::new();
    nbt.insert(LINKS.into(), Tag::List(list));
    nbt
}

fn load(host: &mut dyn Host) -> Vec<Saved> {
    // A client has no level attachment to read (the new API gives it no `ServerHost`): nothing to load there.
    if host.window() {
        return Vec::new();
    }
    match COUPLINGS.get_existing(host.new_server(), Holder::Level) {
        Ok(Some(nbt)) => read(&nbt),
        _ => Vec::new(),
    }
}

fn store(host: &mut dyn Host, saved: &[Saved]) {
    if host.window() {
        return;
    }
    let _ = COUPLINGS.set(host.new_server(), Holder::Level, write(saved));
}

fn is_minecart(kind: &str) -> bool {
    kind.starts_with("minecraft:") && kind.ends_with("minecart")
}

/// `CouplingHandler.status`: Create's line, or `english` where its language file isn't there.
fn tell(host: &mut dyn Host, (key, english): (&str, &str)) {
    if let Some(player) = host.acting_player() {
        let key = format!("create.minecart_coupling.{key}");
        host.action_bar(player.uuid, Text::translate_with_fallback(key, english.to_owned(), vec![]));
    }
}

fn uuid_of(host: &mut dyn Host, id: u32) -> Option<String> {
    let entity = host.entity(id)?;
    host.entity_uuid(entity).map(|uuid| format!("{uuid:032x}"))
}

/// The carts coupled to `cart` (`MinecartController.getCoupledCart`).
pub(super) fn partners_of(host: &mut dyn Host, cart: u32) -> Vec<u32> {
    load(host)
        .iter()
        .filter_map(|s| {
            if s.link.a == cart {
                Some(s.link.b)
            } else if s.link.b == cart {
                Some(s.link.a)
            } else {
                None
            }
        })
        .collect()
}

/// `MinecartController.removeConnection` on both carts: the coupling between `a` and `b` is dropped (no item is
/// returned: it is not a player's).
pub(super) fn decouple(host: &mut dyn Host, a: u32, b: u32) {
    let mut saved = load(host);
    let before = saved.len();
    saved.retain(|s| !((s.link.a == a && s.link.b == b) || (s.link.a == b && s.link.b == a)));
    if saved.len() != before {
        store(host, &saved);
    }
}

/// Whether the entity is an `AbstractMinecart`.
pub(super) fn is_cart(host: &dyn Host, id: u32) -> bool {
    host.entity(id).and_then(|entity| host.entity_kind(entity)).is_some_and(|kind| is_minecart(&kind))
}

/// Couples two carts for a structure that spans them. True when they are coupled afterwards (an existing coupling counts).
pub(super) fn couple(host: &mut dyn Host, first: u32, second: u32) -> bool {
    matches!(join(host, first, second, true), Ok(()) | Err(Some(rules::Refusal::Already)))
}

/// `CouplingHandler.tryToCoupleCarts` for the command: a coupling as the item makes it, and why not, told to the player.
pub(super) fn couple_by_command(host: &mut dyn Host, first: u32, second: u32) {
    if let Err(Some(refusal)) = join(host, first, second, false)
        && let Some(line) = refusal.message()
    {
        tell(host, line);
    }
}

/// Couples two carts with no item; `Err(None)` when one of them isn't there.
fn join(host: &mut dyn Host, first: u32, second: u32, structure: bool) -> Result<(), Option<rules::Refusal>> {
    let mut saved = load(host);
    let links: Vec<Link> = saved.iter().map(|s| s.link).collect();
    let positions = host
        .entity(first)
        .zip(host.entity(second))
        .and_then(|(a, b)| host.entity_position(a).zip(host.entity_position(b)));
    let (pa, pb) = positions.ok_or(None)?;
    let distance = ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2) + (pa[2] - pb[2]).powi(2)).sqrt();
    let link = rules::try_couple(&links, first, second, distance, rules::MAX_LENGTH)?;
    let uuids = [uuid_of(host, first).ok_or(None)?, uuid_of(host, second).ok_or(None)?];
    saved.push(Saved { link, uuids, structure });
    store(host, &saved);
    Ok(())
}

/// `spawnSelectionParticles`, for the player who picked the cart alone. Whether the cart is there.
fn specks(host: &mut dyn Host, uuid: u128, cart: u32, clicked: bool) -> bool {
    let Some(at) = host.entity(cart).and_then(|cart| host.entity_position(cart)) else { return false };
    let (options, amount) = if clicked {
        (ParticleOptions::simple(ParticleType::EndRod), ends::CLICKED_SPECKS)
    } else {
        (ParticleOptions::dust([1.0; 3], 1.0), ends::PICKED_SPECKS)
    };
    for _ in 0..amount {
        let random = std::array::from_fn(|_| f64::from(util::random_unit()));
        host.send_particles_to(uuid, &options, None, ends::speck(at, random), [0.0; 3], 0.0, 1, false);
    }
    true
}

impl Hooks for Coupling {
    /// `CouplingHandlerClient.tick`: the picked cart, until the coupling leaves the hands.
    fn player_tick(&self, host: &mut dyn Host, _: &mut PlayerTickEvent) {
        let Some(player) = host.acting_player() else { return };
        let Some(cart) = lock(&FIRST).get(&player.uuid).copied() else { return };
        let shown = specks(host, player.uuid, cart, false);
        let held = [EquipmentSlot::MainHand, EquipmentSlot::OffHand]
            .into_iter()
            .any(|slot| host.player_equipment(player.uuid, slot).is_some_and(|stack| &*stack.item == ID));
        if !shown || !held {
            lock(&FIRST).remove(&player.uuid);
        }
    }

    /// `MinecartCouplingItem.handleInteractionWithMinecart`.
    fn interact_entity(&self, host: &mut dyn Host, event: &mut InteractEntityEvent<'_>) -> Flow {
        if !is_minecart(event.kind) {
            return Flow::Continue;
        }
        let Some(stack) = event.stack else {
            return Flow::Continue;
        };
        let wrench = &*stack.item == util::WRENCH;
        if &*stack.item != ID && !wrench {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let cart = event.entity as u32;
        let mut saved = load(host);
        if wrench {
            // `onWrenchInteractOnMinecart`.
            // A structure's own coupling gives no item back.
            let items = saved.iter().filter(|s| !s.structure && (s.link.a == cart || s.link.b == cart)).count();
            let mut links: Vec<Link> = saved.iter().map(|s| s.link).collect();
            if rules::decouple(&mut links, cart) == 0 {
                return Flow::Continue;
            }
            if util::click_repeated_anywhere(host, player.uuid) {
                return Flow::Cancel;
            }
            util::click_taken(host, player.uuid, [0, 0, 0]);
            saved.retain(|s| links.contains(&s.link));
            store(host, &saved);
            if player.game_mode != util::CREATIVE && items > 0 {
                host.give_items(ID, items as u32);
            }
            tell(host, ("removed", "The minecart is free of couplings"));
            return Flow::Cancel;
        }
        if util::click_repeated_anywhere(host, player.uuid) {
            return Flow::Cancel;
        }
        util::click_taken(host, player.uuid, [0, 0, 0]);
        let links: Vec<Link> = saved.iter().map(|s| s.link).collect();
        if rules::is_fully_coupled(&links, cart) {
            if let Some(line) = rules::Refusal::TwoCouplingsMax.message() {
                tell(host, line);
            }
            return Flow::Cancel;
        }
        specks(host, player.uuid, cart, true);
        let first = lock(&FIRST).remove(&player.uuid);
        let Some(first) = first.filter(|first| *first != cart) else {
            // `CouplingHandlerClient.onCartClicked`: the first click picks the cart.
            lock(&FIRST).insert(player.uuid, cart);
            return Flow::Cancel;
        };
        let positions = host
            .entity(first)
            .zip(host.entity(cart))
            .and_then(|(a, b)| host.entity_position(a).zip(host.entity_position(b)));
        let Some((pa, pb)) = positions else {
            tell(host, ("unloaded", "Part of the train isn't loaded"));
            return Flow::Cancel;
        };
        let distance = ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2) + (pa[2] - pb[2]).powi(2)).sqrt();
        match rules::try_couple(&links, first, cart, distance, rules::MAX_LENGTH) {
            Ok(link) => {
                let (Some(ua), Some(ub)) = (uuid_of(host, first), uuid_of(host, cart)) else {
                    return Flow::Cancel;
                };
                // `heldItem.shrink(1)` unless creative.
                if player.game_mode != util::CREATIVE && host.take_items(ID, 1) != 1 {
                    return Flow::Cancel;
                }
                saved.push(Saved { link, uuids: [ua, ub], structure: false });
                store(host, &saved);
            }
            Err(refusal) => {
                if let Some(line) = refusal.message() {
                    tell(host, line);
                }
            }
        }
        Flow::Cancel
    }

    /// `CouplingPhysics.tick`: pulls each coupled pair together. A cart whose chunk isn't loaded keeps its coupling.
    fn level_tick_post(&self, host: &mut dyn Host, _: &mut LevelTickPostEvent<'_>) {
        let mut saved = load(host);
        if saved.is_empty() {
            return;
        }
        let mut moved = false;
        let mut last = HashMap::new();
        for s in &mut saved {
            let [Some(a), Some(b)] = [resolve(host, s.link.a, &s.uuids[0]), resolve(host, s.link.b, &s.uuids[1])] else {
                continue;
            };
            if (s.link.a, s.link.b) != (a.id(), b.id()) {
                s.link.a = a.id();
                s.link.b = b.id();
                moved = true;
            }
            let (Some(pa), Some(pb), Some(va), Some(vb)) = (
                host.entity_position(a),
                host.entity_position(b),
                host.entity_velocity(a),
                host.entity_velocity(b),
            ) else {
                continue;
            };
            last.insert(a.id(), pa);
            last.insert(b.id(), pb);
            let [na, nb] = rules::soft_step([pa, pb], [va, vb], f64::from(s.link.length));
            if na != va {
                host.entity_set_velocity(a, na);
            }
            if nb != vb {
                host.entity_set_velocity(b, nb);
            }
        }
        *lock(&LAST) = last;
        if moved {
            store(host, &saved);
        }
    }

    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        for model in [ATTACHMENT, RING, CONNECTOR] {
            if !event.models.iter().any(|m| m == model) {
                event.models.push(model.to_owned());
            }
        }
    }
}

/// The cart a coupling's end names: by entity id while that is still the cart with `uuid`, else by the uuid.
fn resolve(host: &mut dyn Host, id: u32, uuid: &str) -> Option<mod_api::EntityRef> {
    let wanted = u128::from_str_radix(uuid, 16).ok()?;
    if let Some(entity) = host.entity(id) {
        if host.entity_uuid(entity) == Some(wanted) {
            return Some(entity);
        }
    }
    let dimension = host.dimension().to_owned();
    let server = host.new_server();
    server.level(&dimension)?.entity_by_uuid(&*server, mod_api::EntityUuid(wanted))
}

/// `CapabilityMinecartController.handleKilledMinecart`: a destroyed cart's couplings go, and each drops its item halfway
/// to the other cart. One that is only unloaded keeps them.
pub fn entity_leave_level(host: &mut dyn mod_api::ServerHost, event: &mod_api::EntityLeaveLevelEvent<'_>) {
    if !is_minecart(event.kind) || !event.reason.should_destroy() {
        return;
    }
    let mut adapter = Adapter::Server(host);
    let host: &mut dyn Host = &mut adapter;
    let cart = event.entity;
    let (gone, kept): (Vec<Saved>, Vec<Saved>) =
        load(host).into_iter().partition(|s| s.link.a == cart || s.link.b == cart);
    if gone.is_empty() {
        return;
    }
    store(host, &kept);
    for s in gone.iter().filter(|s| !s.structure) {
        let ends = {
            let last = lock(&LAST);
            last.get(&s.link.a).copied().zip(last.get(&s.link.b).copied())
        };
        if let Some((a, b)) = ends {
            let middle = std::array::from_fn(|i| (a[i] + b[i]) / 2.0);
            util::spawn_item(host, middle, &crate::compat::ItemStack::new(ID, 1), [0.0; 3], 10);
        }
    }
}

// --- the client: drawing ------------------------------------------------------------------------------------

/// Reads the couplings the server sent and where their carts are, once a client tick.
pub fn client_tick(host: &dyn mod_api::ClientHost) {
    let mut seen = lock(&SEEN);
    let Ok(query) = host.query(&COUPLINGS) else {
        *seen = Seen::default();
        return;
    };
    let mut found = false;
    for row in query.iter().flatten() {
        if !matches!(row.holder, mod_api::AttachmentHolder::Level(_)) {
            continue;
        }
        found = true;
        if seen.data != *row.value {
            seen.data = row.value.clone();
            seen.links = read(row.value).into_iter().filter(|s| !s.structure).map(|s| s.link).collect();
        }
    }
    if !found {
        *seen = Seen::default();
        return;
    }
    let adapter = Adapter::Client(host);
    let mut carts = HashMap::new();
    for id in seen.links.iter().flat_map(|l| [l.a, l.b]) {
        if let Some(now) = adapter.entity(id).and_then(|e| adapter.entity_position(e)) {
            let before = seen.carts.get(&id).map_or(now, |at| at[1]);
            carts.insert(id, [before, now]);
        }
    }
    seen.carts = carts;
}

/// `CouplingRenderer.renderCoupling`: each cart draws its own end, and the first of the two the bar between them.
pub fn render_non_living_post(host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderNonLivingPostEvent<'_>) {
    if !is_minecart(event.kind) {
        return;
    }
    let id = event.entity.id;
    let partial = f64::from(event.entity.partial);
    let pairs: Vec<(Link, [[f64; 3]; 2])> = {
        let seen = lock(&SEEN);
        let at = |cart: u32| -> Option<[f64; 3]> {
            let [before, now] = *seen.carts.get(&cart)?;
            Some(std::array::from_fn(|i| before[i] + (now[i] - before[i]) * partial))
        };
        let mine = seen.links.iter().filter(|l| l.a == id || l.b == id);
        mine.filter_map(|l| Some((*l, [at(l.a)?, at(l.b)?]))).collect()
    };
    if pairs.is_empty() {
        return;
    }
    let adapter = Adapter::Client(host);
    let rail = |pos: [i32; 3]| {
        let block = Host::block(&adapter, pos);
        super::minecart_contraption::is_rail(&block).then(|| Host::block_property(&adapter, pos, "shape")).flatten()
    };
    let yaw = |cart: u32| adapter.entity(cart).and_then(|e| e.rotation(host)).map_or(0.0, |r| r[0]);
    // SAFETY: `draw` is dropped before this function returns, inside the borrow of `event.draw`.
    let mut draw = unsafe { BlockEntityDraw::new(&mut *event.draw) };
    for (link, at) in pairs {
        let centre: [f64; 3] = std::array::from_fn(|i| (at[0][i] + at[1][i]) / 2.0);
        let first = ends::endpoint(at[0], yaw(link.a), centre, &rail);
        let second = ends::endpoint(at[1], yaw(link.b), centre, &rail);
        let bar = ends::connector(first.point(), second.point());
        let (mine, origin) = if link.a == id { (first, at[0]) } else { (second, at[1]) };
        let local = |p: [f64; 3]| -> [f32; 3] { std::array::from_fn(|i| (p[i] - origin[i]) as f32) };
        const Y: [f32; 3] = [0.0, 1.0, 0.0];
        const Z: [f32; 3] = [0.0, 0.0, 1.0];
        draw.push();
        draw.translate(local(mine.at));
        draw.rotate_about(Y, mine.yaw, [0.0; 3]);
        draw.rotate_about(Z, mine.pitch, [0.0; 3]);
        draw.translate([mine.offset, 0.0, 0.0]);
        if mine.flip {
            draw.rotate_about(Y, 180.0, [0.0; 3]);
        }
        adapter.draw_model(&mut draw, ATTACHMENT, 0xFF_FFFF);
        draw.rotate_about(Y, bar.yaw - mine.yaw, [0.0; 3]);
        adapter.draw_model(&mut draw, RING, 0xFF_FFFF);
        draw.pop();
        if link.a == id {
            draw.push();
            draw.translate(local(first.point()));
            draw.rotate_about(Y, bar.yaw, [0.0; 3]);
            draw.rotate_about(Z, bar.pitch, [0.0; 3]);
            draw.scale([bar.length, 1.0, 1.0]);
            adapter.draw_model(&mut draw, CONNECTOR, 0xFF_FFFF);
            draw.pop();
        }
    }
}
