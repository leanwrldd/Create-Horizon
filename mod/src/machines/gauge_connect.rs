//! Connecting the panels of Factory Gauges and moving them (`FactoryPanelConnectionHandler`, `FactoryPanelConnectionPacket`): the
//! gauge's screen lets go with a panel chosen, which stays outlined until the player clicks another panel, a Redstone or Display Link,
//! or the place to move to. The checks and the changes are `factory_gauge.rs`'s; the places are `rules::factory_gauge_geometry`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::factory_gauge::{Issue, PanelPosition};
use create_kinetics::rules::factory_gauge_geometry as geometry;
use create_kinetics::rules::gauge_screen::{CONNECT_CHANNEL, Connect};
use create_kinetics::rules::outliner::Outline;
use create_kinetics::Pos;

use crate::compat::{self, Adapter, Hooks, Host, NativeServerPlayer, Text, TextExt};
use crate::util;

use super::factory_gauge as gauge;
use super::{outliner, panel_support};

struct Shared;

impl Hooks for Shared {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Shared)
}

/// The outliner's group of the panel chosen and the place aimed at.
const GROUP: &str = "gauge_connect";
/// `AnimationTickHolder.getTicks() % 16 > 8`.
const COLOURS: [u32; 2] = [0xA7_F070, 0x38_B764];
const TARGET: u32 = 0xEE_EEEE;
const WIDTH: f32 = 1.0 / 16.0;
const GOOD: u32 = 0x55_FF55;
const BAD: u32 = 0xFF_5555;
/// How far from the panel chosen the player may go.
const LEASH: i64 = 16;
/// `FactoryPanelConnectionPacket.maxRange`.
const RANGE: f64 = 40.0;

// --- the client ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Chosen {
    at: PanelPosition,
    relocating: bool,
    /// The place it can go to, where the look is.
    target: Option<PanelPosition>,
    ticks: u32,
}

static CHOSEN: Mutex<Option<Chosen>> = Mutex::new(None);

fn chosen() -> MutexGuard<'static, Option<Chosen>> {
    CHOSEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `startConnection` and `startRelocating`.
pub(super) fn start(at: PanelPosition, relocating: bool) {
    *chosen() = Some(Chosen { at, relocating, target: None, ticks: 0 });
}

fn line(key: &str, english: &str, args: Vec<Text>) -> Text {
    Text::translate_with_fallback(format!("create.factory_panel.{key}"), english.to_owned(), args)
}

fn outline(host: &dyn Host, id: u64, like: Pos, at: &PanelPosition, colour: u32) -> Option<Outline> {
    let (face, facing) = gauge::face_and_facing(host, like)?;
    let (low, high) = geometry::panel_box(face, facing, at.slot);
    let world = |v: [f64; 3]| std::array::from_fn(|i| v[i] + f64::from(at.pos[i]));
    Some(Outline::around(id, world(low), world(high), colour, WIDTH))
}

pub(crate) fn client_tick(client: &mut dyn mod_api::ClientHost) {
    let Some(mut now) = *chosen() else { return };
    now.ticks += 1;
    let mut outlines = Vec::new();
    {
        let host = Adapter::Client(&*client);
        let near = compat::player_eye(&*client).is_some_and(|eye| {
            (0..3).map(|i| (eye[i].floor() as i64 - i64::from(now.at.pos[i])).pow(2)).sum::<i64>() < LEASH * LEASH
        });
        if near && gauge::panel_at(&host, &now.at).is_some() {
            outlines.extend(outline(&host, 0, now.at.pos, &now.at, COLOURS[usize::from(now.ticks % 16 > 8)]));
            now.target = if now.relocating { aimed_at(&*client, &host, &now.at) } else { None };
            if let Some(target) = &now.target {
                outlines.extend(outline(&host, 1, now.at.pos, target, TARGET));
            }
        }
    }
    let gone = outlines.is_empty();
    outliner::show_here(GROUP, outlines);
    *chosen() = (!gone).then_some(now);
    let text = match (gone, now.relocating) {
        (true, _) => Text::literal(String::new()),
        (_, true) => line("click_to_relocate", "Choose where the gauge goes", vec![]),
        (_, false) => line("click_second_panel", "Choose the gauge to connect", vec![]),
    };
    let _ = client.show_action_bar(text);
}

/// The place under the look where the panel can go (`clientTick`'s second half).
fn aimed_at(client: &dyn mod_api::ClientHost, host: &dyn Host, at: &PanelPosition) -> Option<PanelPosition> {
    let Some(mod_api::CrosshairTarget::Block { hit, .. }) = client.crosshair_target() else { return None };
    let point: [f64; 3] = std::array::from_fn(|i| hit.point[i] + f64::from(hit.face[i]) / 32.0);
    let pos = point.map(|v| v.floor() as i32);
    let (face, facing) = gauge::face_and_facing(host, at.pos)?;
    let axis = gauge::connected_direction(host, at.pos)?.axis().index();
    if pos[axis] != at.pos[axis] || !gauge::can_hang(host, at.pos, pos) {
        return None;
    }
    let slot = geometry::targeted_slot(face, facing, std::array::from_fn(|i| point[i] - f64::from(pos[i])));
    Some(PanelPosition { pos, slot })
}

fn item_of(host: &dyn Host, at: &PanelPosition) -> String {
    let item = gauge::panel_at(host, at).and_then(|(panel, _)| panel.filter).map(|key| key.item.to_string());
    item.map(|id| super::goggles::lang(host).item_name(&id)).unwrap_or_default()
}

/// `onRightClick` and `panelClicked`: what a click means while a panel is chosen.
pub(crate) fn interaction_key(
    client: &mut dyn mod_api::ClientHost,
    event: &mod_api::InteractionKeyMappingTriggeredEvent,
) -> mod_api::Flow {
    if event.key != mod_api::InteractionKey::Use {
        return mod_api::Flow::Continue;
    }
    let Some(now) = *chosen() else { return mod_api::Flow::Continue };
    if event.hand != mod_api::Hand::Main || event.attempt != mod_api::InteractionAttempt::Press {
        return mod_api::Flow::Cancel;
    }
    let sneaking = client.camera_entity().and_then(|entity| entity.is_shift_key_down(&*client)).unwrap_or(false);
    let (ask, text, sound) = {
        let host = Adapter::Client(&*client);
        if now.relocating {
            match now.target.filter(|_| !sneaking) {
                Some(to) => (Some(Connect::Move { of: now.at, to }), None, None),
                None => (None, Some(line("relocation_aborted", "The gauge stays where it is", vec![])), None),
            }
        } else {
            answer(&*client, &host, &now.at, sneaking)
        }
    };
    *chosen() = None;
    outliner::show_here(GROUP, Vec::new());
    if let Some(ask) = ask {
        let _ = Adapter::ClientMut(client).net_send_to_server(CONNECT_CHANNEL, ask.encode().as_bytes());
    }
    let _ = client.show_action_bar(text.unwrap_or_else(|| Text::literal(String::new())));
    if let Some((sound, volume, pitch)) = sound {
        client.play_local_sound(&mod_api::SoundPlay::ui(sound).with_volume(volume).with_pitch(pitch), 0);
    }
    mod_api::Flow::Cancel
}

type Answer = (Option<Connect>, Option<Text>, Option<(&'static str, f32, f32)>);

fn refused(issue: Issue) -> Answer {
    let text = Text::translate_with_fallback(format!("create.{}", issue.lang_key()), issue.message(), vec![]).with_color(BAD);
    (None, Some(text), Some(("create:deny", 1.0, 1.0)))
}

fn answer(client: &dyn mod_api::ClientHost, host: &dyn Host, at: &PanelPosition, sneaking: bool) -> Answer {
    let made = Some(("minecraft:block.amethyst_block.place", 0.5, 0.5));
    let aborted = || (None, Some(line("connection_aborted", "Nothing was connected", vec![])), None);
    let Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) = client.crosshair_target() else { return aborted() };
    let pos: Pos = [pos.x, pos.y, pos.z];
    let block = host.block(pos);
    if panel_support::is_support(&block) {
        if let Some(issue) = gauge::link_issue(host, at, pos) {
            return refused(issue);
        }
        let name = super::goggles::lang(host).block_name(&block);
        let text = line("link_connected", &format!("Connected to {name}"), vec![Text::literal(name.clone())]).with_color(GOOD);
        return (Some(Connect::Link { of: *at, link: pos }), Some(text), made);
    }
    if block != gauge::ID || sneaking {
        return aborted();
    }
    let Some((face, facing)) = gauge::face_and_facing(host, pos) else { return aborted() };
    let from = PanelPosition { pos, slot: geometry::targeted_slot(face, facing, std::array::from_fn(|i| hit.point[i] - f64::from(pos[i]))) };
    let Some((target, _)) = gauge::panel_at(host, at) else { return (None, None, None) };
    if from == *at {
        return (None, None, None);
    }
    if let Some(issue) = gauge::connect_issue(host, at, &target, &from) {
        return refused(issue);
    }
    let (input, output) = (item_of(host, &from), item_of(host, at));
    let text = line("panels_connected", &format!("{input} goes into {output}"), vec![Text::literal(input.clone()), Text::literal(output.clone())]);
    (Some(Connect::Input { of: *at, from }), Some(text.with_color(GOOD)), made)
}

// --- the server ---------------------------------------------------------------------------------------------------------------

/// `FactoryPanelConnectionPacket.applySettings`.
pub(super) fn apply(host: &mut dyn Host, player: &NativeServerPlayer, ask: Connect) {
    let (Connect::Input { of, .. } | Connect::Link { of, .. } | Connect::Move { of, .. }) = ask;
    let centre = util::centre(of.pos);
    let away = (0..3).map(|i| (player.position[i] - centre[i]).powi(2)).sum::<f64>();
    if player.game_mode >= 2 || away >= RANGE * RANGE {
        return;
    }
    let Some((panel, restocker)) = gauge::panel_at(host, &of) else { return };
    if !super::logistics::may_interact(host, panel.network, player.uuid) {
        return;
    }
    match ask {
        Connect::Input { from, .. } => {
            if gauge::connect_issue(host, &of, &panel, &from).is_none() {
                gauge::connect_input(host, of, from, restocker);
            }
        }
        Connect::Link { link, .. } => {
            let _ = gauge::connect_link(host, &of, restocker, link);
        }
        Connect::Move { to, .. } => {
            if gauge::move_panel(host, &of, &panel, to).is_ok() {
                host.action_bar(player.uuid, line("relocated", "The gauge moved", vec![]).with_color(GOOD));
            }
        }
    }
}
